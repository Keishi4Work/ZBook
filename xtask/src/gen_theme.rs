//! Sinh `crates/zbook-ui/src/theme/tokens.rs` từ `design/tokens.json`, chép icon từ `design/icons/` sang
//! `assets/icons/` và sinh `icons.rs`. `--check` chỉ so sánh, dùng cho CI.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const HEADER: &str =
    "// @generated bởi `cargo xtask gen-theme`. Không sửa tay: sửa `design/` rồi chạy lại.\n\n";

pub fn run(check: bool) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("xtask nằm trong gốc repo")?;
    let mut tokens: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("design/tokens.json"))?)?;
    // Xếp theo tên: `zbook-ai` bật `preserve_order` cho `serde_json`, kết quả không được đổi theo.
    tokens.sort_all_objects();

    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let theme = root.join("crates/zbook-ui/src/theme");
    out.push((theme.join("tokens.rs"), rustfmt(&tokens_rs(&tokens)?)?));

    let mut names = Vec::new();
    for entry in std::fs::read_dir(root.join("design/icons"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "svg") {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .context("tên icon")?
                .to_owned();
            let svg = strip_svg(&std::fs::read_to_string(&path)?);
            out.push((root.join(format!("assets/icons/{name}.svg")), svg));
            names.push(name);
        }
    }
    names.sort();
    out.push((theme.join("icons.rs"), rustfmt(&icons_rs(&names))?));

    let mut stale = Vec::new();
    for (path, text) in out {
        if std::fs::read_to_string(&path).is_ok_and(|old| old.replace("\r\n", "\n") == text) {
            continue;
        }
        if check {
            stale.push(path.display().to_string());
        } else {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, text)?;
            println!("ghi {}", path.display());
        }
    }
    if !stale.is_empty() {
        bail!(
            "lệch với design/, chạy `cargo xtask gen-theme`:\n{}",
            stale.join("\n")
        );
    }
    Ok(())
}

fn rustfmt(src: &str) -> Result<String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("cần rustfmt")?;
    std::io::Write::write_all(&mut child.stdin.take().context("stdin")?, src.as_bytes())?;
    let done = child.wait_with_output()?;
    if !done.status.success() {
        bail!("rustfmt lỗi");
    }
    Ok(String::from_utf8(done.stdout)?.replace("\r\n", "\n"))
}

/// Bỏ khối `<metadata>`, comment và khoảng trắng thừa.
fn strip_svg(svg: &str) -> String {
    let mut s = svg.to_owned();
    for (open, close) in [("<metadata", "</metadata>"), ("<!--", "-->")] {
        while let Some(a) = s.find(open) {
            let Some(b) = s[a..].find(close) else { break };
            s.replace_range(a..a + b + close.len(), "");
        }
    }
    let mut out = s.split_whitespace().collect::<Vec<_>>().join(" ");
    for (from, to) in [("> <", "><"), (" >", ">"), (" />", "/>")] {
        out = out.replace(from, to);
    }
    out.push('\n');
    out
}

/// Tên trường Rust. `match` là từ khóa nên thành `match_bg`.
fn ident(key: &str) -> String {
    match key {
        "match" => "match_bg".to_owned(),
        _ => key.replace('-', "_"),
    }
}

fn konst(key: &str) -> String {
    ident(key).to_uppercase()
}

fn camel(key: &str) -> String {
    key.split('-')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// `#RRGGBB` hoặc `#RRGGBBAA` thành `0xRRGGBBAA`.
fn hex(v: &Value) -> Result<String> {
    let s = v
        .as_str()
        .and_then(|s| s.strip_prefix('#'))
        .with_context(|| format!("màu {v}"))?;
    let full = match s.len() {
        6 => format!("{s}FF"),
        8 => s.to_owned(),
        _ => bail!("màu {v}"),
    };
    u32::from_str_radix(&full, 16)?;
    Ok(format!("0x{}_{}", &full[..4], &full[4..]))
}

fn obj<'a>(v: &'a Value, key: &str) -> Result<&'a Map<String, Value>> {
    v[key]
        .as_object()
        .with_context(|| format!("thiếu `{key}` trong tokens.json"))
}

fn num(v: &Value) -> Result<String> {
    let n = v.as_f64().with_context(|| format!("số {v}"))?;
    Ok(format!("{n:?}"))
}

fn tokens_rs(t: &Value) -> Result<String> {
    let mut s = String::from(HEADER);
    s.push_str("use gpui::{BoxShadow, Hsla, point, px, rgba};\n\n");

    let color = obj(t, "color")?;
    let light = color["light"].as_object().context("light")?;
    s.push_str("/// Màu của một theme.\n#[derive(Clone, Debug, PartialEq)]\npub struct Colors {\n");
    for k in light.keys() {
        writeln!(s, "pub {}: Hsla,", ident(k))?;
    }
    s.push_str("}\n\nimpl Colors {\n");
    for (name, map) in color {
        let map = map.as_object().context("theme")?;
        if map.len() != light.len() {
            bail!("theme `{name}` thiếu hoặc thừa màu so với `light`");
        }
        writeln!(s, "pub fn {}() -> Self {{ Self {{", ident(name))?;
        for k in light.keys() {
            writeln!(s, "{}: rgba({}).into(),", ident(k), hex(&map[k])?)?;
        }
        s.push_str("}}\n\n");
    }
    s.push_str("}\n\n");

    s.push_str("/// Màu trang PDF, độc lập với theme của app.\npub mod paper {\nuse super::*;\n");
    for (name, map) in obj(t, "paper")? {
        for (k, v) in map.as_object().context("paper")? {
            let (n, k) = (ident(name), ident(k));
            writeln!(s, "pub fn {n}_{k}() -> Hsla {{ rgba({}).into() }}", hex(v)?)?;
        }
    }
    s.push_str("}\n\n");

    s.push_str("pub mod shadow {\nuse super::*;\n");
    for (theme, map) in obj(t, "shadow")? {
        for (k, v) in map.as_object().context("shadow")? {
            let parts: Vec<&str> = v.as_str().context("shadow")?.split_whitespace().collect();
            let [x, y, blur, c] = parts[..] else {
                bail!("bóng {v}")
            };
            let n = |s: &str| -> Result<String> {
                Ok(format!("{:?}", s.trim_end_matches("px").parse::<f32>()?))
            };
            writeln!(
                s,
                "pub fn {}_{}() -> BoxShadow {{ BoxShadow {{ color: rgba({}).into(), offset: point(px({}), px({})), blur_radius: px({}), spread_radius: px(0.0), inset: false }} }}",
                ident(theme),
                ident(k),
                hex(&Value::String(c.to_owned()))?,
                n(x)?,
                n(y)?,
                n(blur)?
            )?;
        }
    }
    s.push_str("}\n\n");

    s.push_str("pub mod font {\n");
    for (k, v) in obj(t, "font")? {
        writeln!(
            s,
            "pub const {}: &str = {:?};",
            konst(k),
            v.as_str().context("font")?
        )?;
    }
    s.push_str("}\n\n");

    s.push_str(
        "/// Cỡ chữ, chiều cao dòng, độ đậm.\n#[derive(Clone, Copy, Debug, PartialEq)]\npub struct TextStep { pub size: f32, pub line: f32, pub weight: f32 }\n\npub mod text {\nuse super::TextStep;\n",
    );
    for (k, v) in obj(t, "type")? {
        writeln!(
            s,
            "pub const {}: TextStep = TextStep {{ size: {}, line: {}, weight: {} }};",
            konst(k),
            num(&v["size"])?,
            num(&v["line"])?,
            num(&v["weight"])?
        )?;
    }
    s.push_str("}\n\n/// Thang khoảng cách.\npub mod space {\n");
    for v in t["space"].as_array().context("space")? {
        writeln!(s, "pub const S{}: f32 = {};", v, num(v)?)?;
    }
    s.push_str("}\n\npub mod radius {\n");
    for (k, v) in obj(t, "radius")? {
        writeln!(s, "pub const {}: f32 = {};", konst(k), num(v)?)?;
    }
    s.push_str("}\n\npub mod size {\n");
    for (k, v) in obj(t, "size")? {
        match v.as_array() {
            Some(a) => writeln!(
                s,
                "pub const {}: (f32, f32) = ({}, {});",
                konst(k),
                num(&a[0])?,
                num(&a[1])?
            )?,
            None => writeln!(s, "pub const {}: f32 = {};", konst(k), num(v)?)?,
        }
    }
    s.push_str("}\n\n");

    s.push_str(
        "/// Thời lượng và đường cong `cubic-bezier`.\n#[derive(Clone, Copy, Debug, PartialEq)]\npub struct Motion { pub ms: u64, pub curve: [f32; 4] }\n\npub mod motion {\nuse super::Motion;\n",
    );
    for (k, v) in obj(t, "motion")? {
        if let Some(a) = v.as_array() {
            let curve = a[1].as_str().context("motion")?;
            let curve = match curve
                .strip_prefix("cubic-bezier(")
                .and_then(|c| c.strip_suffix(')'))
            {
                None if curve == "linear" => "[0.0, 0.0, 1.0, 1.0]".to_owned(),
                None => bail!("đường cong {curve}"),
                Some(c) => {
                    let p: Vec<f32> = c
                        .split(',')
                        .map(|n| n.trim().parse::<f32>())
                        .collect::<Result<_, _>>()?;
                    format!("{p:?}")
                }
            };
            writeln!(
                s,
                "pub const {}: Motion = Motion {{ ms: {}, curve: {curve} }};",
                konst(k),
                a[0]
            )?;
        } else {
            for (part, ms) in v.as_object().context("motion")? {
                writeln!(s, "pub const {}_{}_MS: u64 = {ms};", konst(k), konst(part))?;
            }
        }
    }
    writeln!(
        s,
        "pub const DRAG_THRESHOLD: f32 = {};",
        num(&t["drag-threshold"])?
    )?;
    writeln!(
        s,
        "pub const EDGE_ZONE: f32 = {};\n}}",
        num(&t["edge-zone"])?
    )?;
    Ok(s)
}

fn icons_rs(names: &[String]) -> String {
    let mut s = String::from(HEADER);
    s.push_str("/// Icon riêng của Zbook, vẽ trong `design/icons.py`.\n#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\npub enum IconName {\n");
    for n in names {
        let _ = writeln!(s, "{},", camel(n));
    }
    s.push_str("}\n\nimpl IconName {\npub const ALL: &[Self] = &[\n");
    for n in names {
        let _ = writeln!(s, "Self::{},", camel(n));
    }
    s.push_str("];\n\npub fn file(self) -> &'static str {\nmatch self {\n");
    for n in names {
        let _ = writeln!(s, "Self::{} => {n:?},", camel(n));
    }
    s.push_str("}\n}\n\npub fn svg(self) -> &'static str {\nmatch self {\n");
    for n in names {
        let _ = writeln!(
            s,
            "Self::{} => include_str!(\"../../../../assets/icons/{n}.svg\"),",
            camel(n)
        );
    }
    s.push_str("}\n}\n}\n");
    s
}
