use std::path::Path;

pub fn embed(root: &str, name: &str, description: &str) {
    let number = |part: &str| std::env::var(format!("CARGO_PKG_VERSION_{part}")).expect("cargo sets the version");
    let (major, minor, patch) = (number("MAJOR"), number("MINOR"), number("PATCH"));
    let macros = [
        format!("NUMBERS={major},{minor},{patch},0"),
        format!("VERSION=\"{major}.{minor}.{patch}\""),
        format!("NAME=\"{name}\""),
        format!("FILE=\"{name}.exe\""),
        format!("DESCRIPTION=\"{description}\""),
    ];
    println!("cargo::rerun-if-changed={root}/desktop/windows/tessera.ico");
    embed_resource::compile(Path::new(root).join("desktop/windows/tessera.rc"), &macros)
        .manifest_required()
        .expect("the Windows resources compile");
}
