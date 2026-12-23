//! Puts the icon, the version and the manifest into the exe.

fn main() {
    println!("cargo:rerun-if-env-changed=HUMMINGBIRD_VERSION");
    println!("cargo:rerun-if-changed=hummingbird.manifest");
    println!("cargo:rerun-if-changed=assets/hummingbird.ico");
    let version = std::env::var("HUMMINGBIRD_VERSION")
        .or_else(|_| std::env::var("CARGO_PKG_VERSION"))
        .unwrap();
    let macros = [
        format!("VERSION_NUMBERS={},0", version.replace('.', ",")),
        format!("VERSION_TEXT=\"{version}\""),
    ];
    embed_resource::compile("hummingbird.rc", macros)
        .manifest_required()
        .unwrap();
}
