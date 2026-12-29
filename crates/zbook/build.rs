//! Icon và thông tin phiên bản của `zbook.exe`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = "../../packaging/windows";
    for file in ["zbook.rc", "zbook.ico"] {
        println!("cargo:rerun-if-changed={dir}/{file}");
    }
    let part = |name| std::env::var(name).unwrap_or_else(|_| "0".into());
    let version = format!(
        "ZBOOK_VERSION={},{},{},0",
        part("CARGO_PKG_VERSION_MAJOR"),
        part("CARGO_PKG_VERSION_MINOR"),
        part("CARGO_PKG_VERSION_PATCH")
    );
    let built = embed_resource::compile_for(format!("{dir}/zbook.rc"), ["zbook"], [version]);
    if let Err(e) = built.manifest_required() {
        panic!("không gắn được icon: {e}");
    }
}
