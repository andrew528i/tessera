#[cfg(windows)]
#[path = "../../desktop/windows/resource.rs"]
mod resource;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(windows)]
    resource::embed("../..", "tessera-browser-host", "Tessera browser helper");
}
