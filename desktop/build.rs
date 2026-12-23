use std::fmt::Write;
use std::path::Path;

#[path = "../core/rv-desktop/winres.rs"]
mod winres;

fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        println!("cargo:rustc-link-arg-bins={}", winres::build("rynet", "ryNet", env!("CARGO_PKG_VERSION")));
    }
    let config =
        slint_build::CompilerConfiguration::new().with_style("fluent".into()).embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("ui/main.slint", config).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/flags").canonicalize().unwrap();
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
    names.sort();
    let mut out = String::from("[\n");
    for n in names.iter().filter_map(|n| n.strip_suffix(".png")) {
        writeln!(out, "({n:?}, include_bytes!({:?}).as_slice()),", dir.join(format!("{n}.png"))).unwrap();
    }
    out.push(']');
    let to = std::env::var("OUT_DIR").unwrap();
    std::fs::write(Path::new(&to).join("flags.rs"), out).unwrap();
    std::fs::write(Path::new(&to).join("services.rs"), services()).unwrap();
}

fn services() -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../android/app/src/main/res/drawable");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut out = String::from("[\n");
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let name = e.file_name().into_string().unwrap();
        let Some(key) = name.strip_prefix("ic_service_").and_then(|n| n.strip_suffix(".xml")) else { continue };
        let text = std::fs::read_to_string(e.path()).unwrap();
        let path = text.split("android:pathData=\"").nth(1).and_then(|x| x.split('"').next()).unwrap();
        writeln!(out, "({key:?}, {path:?}),").unwrap();
    }
    out.push(']');
    out
}
