fn main() {
    // the tests of this crate need the Vosk library too
    let lib_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/windows/amd64");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-link-search=native={}", lib_path.display());
}
