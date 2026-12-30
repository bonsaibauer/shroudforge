//! Canonical Steam roots for installation and save discovery.
use std::path::PathBuf;

pub fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        if let Ok(path) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .and_then(|key| key.get_value::<String, _>("SteamPath"))
        {
            roots.push(PathBuf::from(path.replace('/', "\\")));
        }
        roots.push(
            std::env::var_os("ProgramFiles(x86)")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"))
                .join("Steam"),
        );
        if let Some(dir) = std::env::var_os("ProgramFiles") {
            roots.push(PathBuf::from(dir).join("Steam"));
        }
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for dir in [
            ".local/share/Steam",
            ".steam/steam",
            ".steam/root",
            ".steam/debian-installation",
            ".var/app/com.valvesoftware.Steam/data/Steam",
            "snap/steam/common/.local/share/Steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            "Library/Application Support/Steam",
        ] {
            roots.push(home.join(dir));
        }
        #[cfg(target_os = "macos")]
        for base in std::iter::once(home.join("Library/Application Support/CrossOver/Bottles"))
            .chain(
                std::env::split_paths(&std::env::var_os("CX_BOTTLE_PATH").unwrap_or_default())
                    .filter(|p| p.is_absolute()),
            )
        {
            let Ok(bottles) = base.read_dir() else {
                continue;
            };
            for bottle in bottles.flatten() {
                roots.push(bottle.path().join("drive_c/Program Files (x86)/Steam"));
            }
        }
    }
    roots
}
