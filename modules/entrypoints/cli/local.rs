use serde_json::json;
use shroudforge_loader_config::paths;
use shroudforge_server_management::Package;
use shroudforge_updater as updater;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "shroudforgectl local status|check|update|cancel|serve|maintain ROOT\nshroudforgectl local install ROOT [SERVER.zip SHA256]\nshroudforgectl local apply ROOT ITEM_ID...";

pub fn server_root(path: &Path) -> Result<PathBuf, String> {
    let path = path.canonicalize().map_err(|error| error.to_string())?;
    if !paths::is_game_root(&path) || !paths::is_dedicated_server(&path) {
        return Err("Select an Enshrouded dedicated server directory".into());
    }
    Ok(path)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [action, root, extra @ ..] = args else {
        return Err(USAGE.into());
    };
    let root = server_root(Path::new(root))?;
    super::initialize_telemetry(shroudforge_logging::TelemetryProcess::Cli, &root);
    #[cfg(windows)]
    updater::use_desktop_worker()?;
    let output = match (action.as_str(), extra) {
        ("status", []) => {
            let installed = updater::installed_release(&root);
            json!({
                "root":root,
                "installed":paths::shroudforge_program_files_present(&root),
                "version":installed.version,
                "build":installed.build,
                "queue":updater::read_update_queue(&root)
            })
        }
        ("serve", []) => {
            let status = updater::installation::start_server(&root)?
                .wait()
                .map_err(|error| error.to_string())?;
            return if status.success() {
                Ok(())
            } else {
                Err(format!("Dedicated server exited with {status}"))
            };
        }
        ("maintain", []) => updater::installation::maintain_server(&root)?,
        ("check", []) => {
            let system = updater::run_request(
                &root,
                &json!({"command":"check-system-update","manual":true}),
            )?;
            let mods =
                updater::run_request(&root, &json!({"command":"check-mod-updates","manual":true}))?;
            json!({"shroudforge":system,"mods":mods})
        }
        ("apply", ids) if !ids.is_empty() => updater::run_request(
            &root,
            &json!({"command":"start-update-queue","ids":ids,"showWindow":false}),
        )?,
        ("cancel", []) => updater::run_request(&root, &json!({"command":"cancel-update"}))?,
        ("update", []) => {
            updater::run_request(
                &root,
                &json!({"command":"check-system-update","manual":true}),
            )?;
            let config = shroudforge_loader_config::config::read_loader(&root)?;
            let release = &config["modules"]["updates"]["system"]["latestRelease"];
            if release["repairRequired"] == true {
                updater::start_latest_server_installation(&root)?
            } else if release["updateAvailable"] == true {
                let version = release["version"]
                    .as_str()
                    .ok_or("Missing release version")?;
                updater::enqueue_system_update(&root, release.clone())?;
                updater::start_update_queue(&root, &[format!("system:{version}")], true, false)?;
                json!({"queued":true,"version":version})
            } else {
                json!({"queued":false})
            }
        }
        ("install", []) => updater::start_latest_server_installation(&root)?,
        ("install", [archive, checksum]) => {
            let archive = Path::new(archive);
            let package = Package::open(archive, checksum)?;
            let (version, build) = package
                .version()
                .ok_or("Missing release version or build")?;
            updater::start_local_server_installation(&root, archive, checksum, version, build)?;
            json!({"queued":true,"version":version,"build":build})
        }
        _ => return Err(USAGE.into()),
    };
    println!("{output}");
    Ok(())
}
