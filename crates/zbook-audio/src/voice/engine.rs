//! Nối với `libaudiocpp` qua C API của nó. Chỉ tiến trình con làm giọng nạp thư viện này: nó sập thì app vẫn chạy.

use anyhow::{Context as _, Result, anyhow, ensure};
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::Arc;

/// C API còn ở bản 0: đổi số giữa là đổi chữ ký hàm.
const ABI: (u32, u32) = (0, 8);

#[repr(C)]
struct ModelConfig {
    family: *const c_char,
    config: *const c_char,
    weight: *const c_char,
    spec: *const c_char,
}

#[repr(C)]
struct BackendConfig {
    backend: *const c_char,
    device: c_int,
    threads: c_int,
}

type Status = c_int;
type Handle = *mut c_void;

macro_rules! api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Api {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            /// Con trỏ hàm ở trên trỏ vào đây.
            _library: Library,
        }

        impl Api {
            fn load(path: &Path) -> Result<Self> {
                // SAFETY: thư viện của app, chữ ký chép từ `audiocpp.h` đúng ABI; `check` soát số bản ngay sau đó
                unsafe {
                    let library = Library::new(path)
                        .with_context(|| format!("không nạp được {}", path.display()))?;
                    Ok(Self {
                        $($name: *library
                            .get(concat!("audiocpp_", stringify!($name)))
                            .with_context(|| concat!("thiếu hàm ", stringify!($name)))?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

api! {
    abi_version: fn() -> u32;
    last_error: fn() -> *const c_char;
    registry_create: fn(*const c_char, *mut Handle) -> Status;
    registry_free: fn(Handle);
    model_load: fn(Handle, *const c_char, *const ModelConfig, *const c_void, *mut Handle) -> Status;
    model_free: fn(Handle);
    session_create: fn(Handle, *const c_char, *const c_char, *const BackendConfig, *const c_void, *mut Handle) -> Status;
    session_free: fn(Handle);
    session_run: fn(Handle, Handle, *mut Handle) -> Status;
    request_create: fn() -> Handle;
    request_free: fn(Handle);
    request_set_text: fn(Handle, *const c_char, *const c_char) -> Status;
    request_set_audio: fn(Handle, *const c_float, usize, c_int, c_int) -> Status;
    request_set_option: fn(Handle, *const c_char, *const c_char) -> Status;
    result_free: fn(Handle);
    result_audio: fn(Handle, *mut *const c_float, *mut usize, *mut c_int, *mut c_int) -> Status;
    result_word_count: fn(Handle) -> usize;
    result_word: fn(Handle, usize, *mut *const c_char, *mut i64, *mut i64, *mut c_float) -> Status;
}

impl Api {
    fn check(&self, status: Status) -> Result<()> {
        if status == 0 {
            return Ok(());
        }
        // SAFETY: chuỗi sống tới lần gọi kế tiếp trên cùng luồng
        let text = unsafe {
            let p = (self.last_error)();
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        };
        Err(anyhow!("audio.cpp lỗi {status}: {text}"))
    }
}

/// Tiếng một kênh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pcm {
    pub samples: Vec<f32>,
    pub rate: u32,
}

/// Một từ và khoảng của nó, tính bằng mẫu của tiếng đưa vào.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub word: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Clone)]
pub struct Engine {
    api: Arc<Api>,
}

impl Engine {
    pub fn load(library: &Path) -> Result<Self> {
        let api = Api::load(library)?;
        // SAFETY: hàm không tham số
        let v = unsafe { (api.abi_version)() };
        let got = (v >> 16, (v >> 8) & 0xff);
        ensure!(
            got == ABI,
            "libaudiocpp có ABI {}.{}, cần {}.{}",
            got.0,
            got.1,
            ABI.0,
            ABI.1
        );
        Ok(Self { api: Arc::new(api) })
    }

    /// `task`: "tts" hay "align".
    pub fn open(&self, model: &Path, family: &str, task: &str, threads: usize) -> Result<Session> {
        let api = self.api.clone();
        let path = CString::new(model.to_str().context("đường dẫn model không phải UTF-8")?)?;
        let (family, task) = (CString::new(family)?, CString::new(task)?);
        let mut session = Session {
            api,
            registry: null_mut(),
            model: null_mut(),
            session: null_mut(),
        };
        let api = &session.api;
        // SAFETY: mọi con trỏ vào đều sống qua lời gọi; tay cầm ra được `Session::drop` trả lại, kể cả khi lỗi giữa chừng
        unsafe {
            api.check((api.registry_create)(null(), &mut session.registry))?;
            let config = ModelConfig {
                family: family.as_ptr(),
                config: null(),
                weight: null(),
                spec: null(),
            };
            api.check((api.model_load)(
                session.registry,
                path.as_ptr(),
                &config,
                null(),
                &mut session.model,
            ))
            .with_context(|| format!("không nạp được {}", model.display()))?;
            let backend = BackendConfig {
                backend: c"cpu".as_ptr(),
                device: 0,
                threads: c_int::try_from(threads)?,
            };
            api.check((api.session_create)(
                session.model,
                task.as_ptr(),
                c"offline".as_ptr(),
                &backend,
                null(),
                &mut session.session,
            ))?;
        }
        Ok(session)
    }
}

pub struct Session {
    api: Arc<Api>,
    registry: Handle,
    model: Handle,
    session: Handle,
}

impl Session {
    pub fn speak(&mut self, phonemes: &str, options: &[(&str, &str)]) -> Result<Pcm> {
        let request = self.request(phonemes, options)?;
        let result = self.run(&request)?;
        let (mut data, mut frames, mut rate, mut channels) = (null(), 0, 0, 0);
        // SAFETY: con trỏ mẫu thuộc `result`, chép ra trước khi nó bị trả lại
        let samples = unsafe {
            self.api.check((self.api.result_audio)(
                result.handle,
                &mut data,
                &mut frames,
                &mut rate,
                &mut channels,
            ))?;
            ensure!(channels > 0 && rate > 0, "tiếng không có kênh hay tần số");
            if frames == 0 {
                &[]
            } else {
                ensure!(!data.is_null(), "tiếng rỗng");
                std::slice::from_raw_parts(data, frames * channels as usize)
            }
        };
        let samples = samples
            .chunks_exact(channels as usize)
            .map(|c| c.iter().sum::<f32>() / channels as f32)
            .collect();
        Ok(Pcm {
            samples,
            rate: rate as u32,
        })
    }

    pub fn align(&mut self, text: &str, language: &str, audio: &Pcm) -> Result<Vec<Heard>> {
        let request = self.request("", &[])?;
        let (text, language) = (CString::new(text)?, CString::new(language)?);
        // SAFETY: thư viện chép mẫu và chữ vào `request`
        unsafe {
            self.api.check((self.api.request_set_text)(
                request.handle,
                text.as_ptr(),
                language.as_ptr(),
            ))?;
            self.api.check((self.api.request_set_audio)(
                request.handle,
                audio.samples.as_ptr(),
                audio.samples.len(),
                c_int::try_from(audio.rate)?,
                1,
            ))?;
        }
        let result = self.run(&request)?;
        // SAFETY: `result` còn sống suốt vòng lặp, chữ được chép ra ngay
        unsafe {
            (0..(self.api.result_word_count)(result.handle))
                .map(|i| {
                    let (mut word, mut start, mut end, mut sure) = (null(), 0, 0, 0.0);
                    self.api.check((self.api.result_word)(
                        result.handle,
                        i,
                        &mut word,
                        &mut start,
                        &mut end,
                        &mut sure,
                    ))?;
                    ensure!(!word.is_null(), "từ rỗng");
                    let word = CStr::from_ptr(word).to_string_lossy().into_owned();
                    Ok(Heard { word, start, end })
                })
                .collect()
        }
    }

    fn request(&self, text: &str, options: &[(&str, &str)]) -> Result<Owned<'_>> {
        // SAFETY: thư viện chép mọi chuỗi vào
        unsafe {
            let request = Owned {
                handle: (self.api.request_create)(),
                free: self.api.request_free,
                _api: &self.api,
            };
            ensure!(!request.handle.is_null(), "không tạo được yêu cầu");
            let text = CString::new(text)?;
            self.api.check((self.api.request_set_text)(
                request.handle,
                text.as_ptr(),
                null(),
            ))?;
            for (key, value) in options {
                let (key, value) = (CString::new(*key)?, CString::new(*value)?);
                self.api.check((self.api.request_set_option)(
                    request.handle,
                    key.as_ptr(),
                    value.as_ptr(),
                ))?;
            }
            Ok(request)
        }
    }

    fn run(&self, request: &Owned<'_>) -> Result<Owned<'_>> {
        let mut result = Owned {
            handle: null_mut(),
            free: self.api.result_free,
            _api: &self.api,
        };
        // SAFETY: hai tay cầm còn sống; `result` tự trả lại
        self.api.check(unsafe {
            (self.api.session_run)(self.session, request.handle, &mut result.handle)
        })?;
        Ok(result)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: mỗi tay cầm trả lại một lần, từ trong ra ngoài
        unsafe {
            if !self.session.is_null() {
                (self.api.session_free)(self.session);
            }
            if !self.model.is_null() {
                (self.api.model_free)(self.model);
            }
            if !self.registry.is_null() {
                (self.api.registry_free)(self.registry);
            }
        }
    }
}

struct Owned<'a> {
    handle: Handle,
    free: unsafe extern "C" fn(Handle),
    _api: &'a Api,
}

impl Drop for Owned<'_> {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: tay cầm do chính thư viện tạo, trả lại một lần
            unsafe { (self.free)(self.handle) }
        }
    }
}
