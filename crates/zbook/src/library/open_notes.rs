//! Ghi chú đang mở trong giao diện: chuyển tin của đường lưu tới đúng tab, và giữ dòng trong kho khi file mất.

use super::{Backend, lock};
use anyhow::Result;
use gpui::{App, SharedString, Task};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use zbook_core::NoteId;
use zbook_store::note_key;
use zbook_store::notes::service::Reply;
use zbook_store::notes::{
    self, Durability, NoteEditor, NoteError, NoteEvent, NoteRef, NoteState, Offer,
};
use zbook_ui::views::note::{
    Choice, Draft, DraftChoice, NoteBuffer, NoteChange, NoteSource, OpenError, OpenNote, Reload,
    SaveState,
};

/// Luồng lưu vừa dựng lại thì mở lại chừng này lần.
const OPEN_TRIES: usize = 3;

struct View {
    /// Phân biệt lần mở này với lần mở lại ngay sau đó.
    turn: u64,
    changes: flume::Sender<NoteChange>,
    /// File đã mất trong lúc đang mở.
    lost: bool,
}

pub(super) struct OpenNotes {
    views: Arc<Mutex<Views>>,
    /// Ghi chú vừa đóng mà file đã mất, xem [`Backend::note_closed`].
    closed: flume::Sender<NoteId>,
}

#[derive(Default)]
struct Views {
    turns: u64,
    open: HashMap<NoteId, View>,
}

impl OpenNotes {
    pub fn new() -> (Self, flume::Receiver<NoteId>) {
        let (closed, seen) = flume::unbounded();
        let views = Arc::default();
        (Self { views, closed }, seen)
    }

    /// Đăng ký trước khi mở, để không lỡ tin nào.
    fn listen(&self, note: NoteId) -> (Listening, flume::Receiver<NoteChange>) {
        let (changes, seen) = flume::unbounded();
        let mut views = lock(&self.views);
        views.turns += 1;
        let turn = views.turns;
        let view = View {
            turn,
            changes,
            lost: false,
        };
        views.open.insert(note, view);
        let listening = Listening {
            note,
            turn,
            views: self.views.clone(),
            closed: self.closed.clone(),
        };
        (listening, seen)
    }

    /// Ghi chú không còn file có đang mở không. Đang mở thì khi đóng sẽ được xem lại.
    pub fn keep(&self, note: NoteId) -> bool {
        match lock(&self.views).open.get_mut(&note) {
            Some(view) => {
                view.lost = true;
                true
            }
            None => false,
        }
    }

    pub fn tell(&self, event: &NoteEvent) {
        let (note, change) = match event {
            NoteEvent::State { note, .. } => (note, NoteChange::State),
            NoteEvent::Saved { note, .. } => (note, NoteChange::Saved),
            NoteEvent::Reload { note, offer } => {
                let text = offer.text.clone();
                let key = offer.clone();
                (note, NoteChange::Reload(Reload { text, key }))
            }
            NoteEvent::OnDisk { note, .. } => (note, NoteChange::OnDisk),
            NoteEvent::Renamed { .. } | NoteEvent::Folder { .. } | NoteEvent::Restarted => return,
        };
        if let Some(view) = lock(&self.views).open.get(&NoteId(note.0)) {
            let _ = view.changes.send(change);
        }
    }
}

/// Bỏ đi là thôi nghe.
struct Listening {
    note: NoteId,
    turn: u64,
    views: Arc<Mutex<Views>>,
    closed: flume::Sender<NoteId>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        let mut views = lock(&self.views);
        if views
            .open
            .get(&self.note)
            .is_some_and(|v| v.turn == self.turn)
            && let Some(view) = views.open.remove(&self.note)
            && view.lost
        {
            let _ = self.closed.send(self.note);
        }
    }
}

fn save_state(state: NoteState) -> SaveState {
    match state {
        NoteState::Ok => SaveState::Ok,
        NoteState::Conflict => SaveState::Conflict,
        NoteState::Missing => SaveState::Missing,
        NoteState::Blocked => SaveState::Blocked,
        NoteState::Deleted => SaveState::Deleted,
    }
}

async fn done<T>(reply: Reply<T>) -> Result<T, NoteError> {
    (reply.recv_async().await).unwrap_or(Err(NoteError::Interrupted))
}

impl Backend {
    /// File đã mất mà còn nháp thì vẫn mở được, thành ghi chú trống kèm bản nháp.
    fn ref_now(&self, note: NoteId) -> Result<NoteRef> {
        let n = self.note_now(note)?;
        let p = self.project_now(n.project)?;
        let at = Self::note_ref(&p, &n);
        let fresh = !p.folder.join(&at.rel_path).exists()
            && p.folder.is_dir()
            && self.drafted(&p)?.contains(&note_key(&n.rel_path));
        Ok(NoteRef { fresh, ..at })
    }

    async fn open_note(self: Arc<Self>, note: NoteId) -> Result<OpenNote, OpenError> {
        let failed = |e: String| OpenError::Failed(e.into());
        let find = || self.ref_now(note).map_err(|e| failed(format!("{e:#}")));
        let mut at = find()?;
        let (listening, changes) = self.open_notes.listen(note);
        let mut tries = 1;
        let opened = loop {
            match done(self.notes.open(at.clone())).await {
                Err(NoteError::Interrupted) if tries < OPEN_TRIES => tries += 1,
                Err(NoteError::Missing) => {
                    // Vừa được dời sang thư mục khác trong lúc đang mở
                    let now = find()?;
                    if now.rel_path == at.rel_path || tries >= OPEN_TRIES {
                        return Err(OpenError::Missing);
                    }
                    (at, tries) = (now, tries + 1);
                }
                Err(NoteError::NotText) => return Err(OpenError::NotText),
                Err(e) => return Err(failed(e.to_string())),
                Ok(opened) => break opened,
            }
        };
        let drafts = (opened.drafts.into_iter())
            .map(|d| Draft {
                text: d.file.text.as_str().into(),
                at_ms: d.file.saved_at_ms as i64,
                key: Arc::new(d),
            })
            .collect();
        Ok(OpenNote {
            text: opened.text,
            drafts,
            buffer: Box::new(Buffer {
                editor: opened.editor,
                note,
                backend: self,
                _listening: listening,
            }),
            changes,
        })
    }
}

/// Đường lưu thật cho [`NoteContent`](zbook_ui::views::note::NoteContent).
pub struct StoreNotes {
    backend: Arc<Backend>,
}

impl StoreNotes {
    pub fn new(backend: Arc<Backend>) -> Self {
        Self { backend }
    }
}

impl NoteSource for StoreNotes {
    fn open(&self, note: NoteId, cx: &App) -> Task<Result<OpenNote, OpenError>> {
        (cx.background_executor()).spawn(self.backend.clone().open_note(note))
    }

    fn retry(&self) {
        drop(self.backend.notes.check_disk());
    }

    fn settle(&self, cx: &App) -> Task<Vec<NoteId>> {
        let backend = self.backend.clone();
        cx.background_executor().spawn(async move {
            let left = backend.notes.flush().into_iter();
            left.filter(|(_, at)| *at == Durability::Nowhere)
                .map(|(note, _)| NoteId(note.0))
                .collect()
        })
    }
}

/// Thứ tự bỏ: editor đóng trước, rồi mới thôi nghe.
struct Buffer {
    editor: NoteEditor,
    note: NoteId,
    backend: Arc<Backend>,
    _listening: Listening,
}

impl Buffer {
    fn wait<T: Send + 'static>(&self, reply: Reply<T>, cx: &App) -> Task<Result<T>> {
        cx.background_executor()
            .spawn(async move { Ok(done(reply).await?) })
    }
}

impl NoteBuffer for Buffer {
    fn edit(&mut self, text: Arc<str>) {
        self.editor.edit(text);
    }

    fn accept(&mut self, reload: &Reload) -> bool {
        (reload.key.downcast_ref::<Offer>()).is_some_and(|o| self.editor.accept_reload(o))
    }

    fn state(&self) -> SaveState {
        save_state(self.editor.state())
    }

    fn lost(&self) -> Option<SharedString> {
        (self.editor.draft_error()).map(|why| why.as_str().to_owned().into())
    }

    fn in_file(&self) -> bool {
        self.editor.in_file()
    }

    fn other(&self, cx: &App) -> Task<Result<Arc<str>>> {
        self.wait(self.backend.notes.other(self.editor.note()), cx)
    }

    fn choose(&self, choice: Choice, cx: &App) -> Task<Result<()>> {
        let choice = match choice {
            Choice::KeepBoth => notes::Choice::KeepBoth,
            Choice::KeepMine => notes::Choice::KeepMine,
            Choice::KeepOther => notes::Choice::KeepOther,
        };
        self.wait(self.backend.notes.resolve(self.editor.note(), choice), cx)
    }

    fn settle_draft(&self, draft: &Draft, choice: DraftChoice, cx: &App) -> Task<Result<()>> {
        let choice = match choice {
            DraftChoice::Restore => notes::DraftChoice::Restore,
            DraftChoice::KeepBoth => notes::DraftChoice::KeepBoth,
            DraftChoice::Discard => notes::DraftChoice::Discard,
        };
        let draft = draft.key.downcast_ref::<notes::DraftInfo>().cloned();
        let (backend, note) = (self.backend.clone(), self.note);
        cx.background_executor().spawn(async move {
            let draft = draft.ok_or(NoteError::BadDraft)?;
            // Ghi chú có thể đã đổi tên từ lúc mở
            let at = backend.ref_now(note)?;
            Ok(done(backend.notes.resolve_draft(at, draft, choice)).await?)
        })
    }

    fn save_as(&self, path: PathBuf, cx: &App) -> Task<Result<()>> {
        self.wait(self.backend.notes.save_as(self.editor.note(), path), cx)
    }
}
