//! Embeds a Windows application manifest. Without one, wxWidgets 3.3 opens a warning dialog at
//! startup and the native controls are the old, unthemed Common Controls v5.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest = embed_manifest::new_manifest("Namplivi");
        if let Err(error) = embed_manifest::embed_manifest(manifest) {
            println!("cargo:warning=Could not embed the manifest: {error}");
        }
    }
}
