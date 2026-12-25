//! The icon of the program, that Windows takes from inside of it.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const ICON: &str = "../../src-tauri/icons/icon.ico";
    println!("cargo:rerun-if-changed={ICON}");
    #[cfg(windows)]
    {
        // With the whole path: the compiler of resources looks for a relative one in more than a place.
        let icon = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR")?).join(ICON);
        let script = std::path::Path::new(&std::env::var("OUT_DIR")?).join("icon.rc");
        std::fs::write(&script, format!("1 ICON \"{}\"\n", icon.display().to_string().replace('\\', "/")))?;
        embed_resource::compile(&script, embed_resource::NONE).manifest_optional()?;
    }
    Ok(())
}
