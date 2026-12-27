//! The icon of the program, that Windows takes from inside of it, and what the Mac leaves out.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const ICON: &str = "../../src-tauri/icons/icon.ico";
    println!("cargo:rerun-if-changed={ICON}");
    // Nobody links to the program: without this the Mac keeps the names of all that is in it, that weigh 9 MB.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-no_exported_symbols");
        println!("cargo:rustc-link-arg-examples=-Wl,-no_exported_symbols");
    }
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
