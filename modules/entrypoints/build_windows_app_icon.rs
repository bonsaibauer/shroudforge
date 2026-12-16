use std::{error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }

    let manifest_directory = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR")
            .ok_or("Cargo did not provide the package directory for the Windows app icon build")?,
    );
    let icon_path = manifest_directory
        .ancestors()
        .map(|directory| directory.join("assets/shroudforge.ico"))
        .find(|path| path.is_file())
        .ok_or("Could not find assets/shroudforge.ico above the application package")?;
    println!("cargo:rerun-if-changed={}", icon_path.display());

    let icon_path = icon_path
        .to_str()
        .ok_or("The ShroudForge icon path is not valid Unicode")?;
    let output_directory = PathBuf::from(
        std::env::var_os("OUT_DIR")
            .ok_or("Cargo did not provide the output directory for the Windows app icon build")?,
    );
    let resource_script_path = output_directory.join("shroudforge-app-icon.rc");
    let resource_icon_path = icon_path.replace('\\', "/").replace('"', "\\\"");
    fs::write(
        &resource_script_path,
        format!("1 ICON \"{resource_icon_path}\"\n"),
    )?;
    let executable = match std::env::var("CARGO_PKG_NAME")?.as_str() {
        "shroudforge-modloader" => "shroudforge",
        "shroudforge-updater" => "shroudforge-updater",
        _ => return Err("Missing Windows app icon target".into()),
    };
    // The Tauri executable owns its resource table. Keep this icon on the
    // standalone binary so it never travels through the shared Rust library.
    embed_resource::compile_for(&resource_script_path, [executable], embed_resource::NONE)
        .manifest_required()?;
    Ok(())
}
