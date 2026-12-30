use super::read_activity_log::read_activity;
use super::read_game_version::read_game_version;
use super::read_missing_updater_announcement;
use super::read_release_status::read_release_status;
use super::read_runtime_profiles::active_runtime_profile;
use super::read_runtime_profiles::runtime_profile_ids;
use super::read_storage_paths::storage_paths;
use super::ui_snapshot_types::ModInfo;
use super::ui_snapshot_types::Snapshot;
use super::ui_snapshot_types::SnapshotSettings;
use super::ui_snapshot_types::{PackInfo, PackMemberInfo};
use super::validate_message_name::default_message_name_fallback;
use super::validate_message_name::normalize_message_name;
use shroudforge_loader_config::runtime_status::runtime_pid;
use shroudforge_package::config_revision;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SnapshotTarget {
    Client,
    Server,
    FollowGame,
}

pub(crate) fn read_ui_snapshot(
    root: &Path,
    game_pid: u32,
    desktop: bool,
    target: SnapshotTarget,
    vanilla_session: bool,
    provider: &serde_json::Value,
    release: &Arc<Mutex<serde_json::Value>>,
    release_announcement: &Arc<Mutex<serde_json::Value>>,
    catalog: &Arc<Mutex<serde_json::Value>>,
    central: serde_json::Value,
    mods: Vec<ModInfo>,
    player_name_detection: &shroudforge_player_name::DetectionReport,
) -> (Snapshot, shroudforge_player_name::ResolvedName) {
    let logging_level = central
        .pointer("/logging/minimumLevel")
        .and_then(|v| v.as_str())
        .unwrap_or("INFO")
        .to_owned();
    let locale_setting = shroudforge_loader_config::locale::normalized_locale_setting(
        central
            .pointer("/general/locale")
            .and_then(|value| value.as_str()),
    );
    let locale = shroudforge_loader_config::locale::resolve_ui_locale(Some(&locale_setting));
    let export_enabled = central
        .pointer("/exports/enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let release_snapshot = read_release_status(root, &central, release);
    let version = release_snapshot["currentVersion"]
        .as_str()
        .unwrap_or(env!("CARGO_PKG_VERSION"))
        .to_owned();
    let username_mode = central
        .pointer("/general/usernameMode")
        .and_then(|value| value.as_str())
        .filter(|value| matches!(*value, "auto" | "manual"))
        .unwrap_or("auto")
        .to_owned();
    let fallback_username = central
        .pointer("/general/messageNameFallback")
        .and_then(|value| value.as_str())
        .and_then(|value| normalize_message_name(value).ok())
        .unwrap_or_else(default_message_name_fallback);
    let resolved_username =
        player_name_detection.resolve_name(username_mode == "manual", &fallback_username);
    let detected_username = player_name_detection.name.clone();
    let diagnostic_jobs = shroudforge_runtime_diagnostics::diagnostic_job_catalog(
        root,
        &central["modules"]["runtimeDiagnostics"],
    );
    let sentry_remote = shroudforge_loader_config::config::read_loader_file(
        root,
        &shroudforge_loader_config::paths::remote_server_config(root),
    )
    .ok()
    .and_then(|config| config.pointer("/modules/sentry").cloned())
    .unwrap_or_else(|| {
        shroudforge_loader_config::config::read_loader_defaults()
            .ok()
            .and_then(|defaults| defaults.pointer("/modules/sentry").cloned())
            .unwrap_or_else(|| serde_json::json!({}))
    });
    let server = target == SnapshotTarget::Server;
    let remote_target = match target {
        SnapshotTarget::Server => "server",
        SnapshotTarget::Client => central
            .pointer("/modules/modloaderUi/remoteTarget")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("client"),
        SnapshotTarget::FollowGame => central
            .pointer("/modules/modloaderUi/remoteTarget")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("client"),
    };
    let discord_presence_available = cfg!(windows) && !server;
    let discord_presence_enabled = discord_presence_available
        && central["general"]["discordRichPresence"] == true;
    let local_runtime_pid = runtime_pid(root);
    let diagnostics = shroudforge_runtime_diagnostics::status(root);
    let runtime_status = shroudforge_loader_config::config::read_document(
        root,
        shroudforge_runtime_diagnostics::documents::MOD_STATUS,
    )
    .unwrap_or(serde_json::Value::Null);
    let connected = local_runtime_pid.is_some();
    let network_enabled = central
        .pointer("/modules/network/enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let runtime_status_fresh = local_runtime_pid.is_some()
        && runtime_status["running"] == true
        && runtime_status["pid"].as_u64() == local_runtime_pid.map(u64::from)
        && runtime_status["updatedAt"]
            .as_u64()
            .is_some_and(|updated_at| updated_at <= now && now - updated_at <= 5);
    let discord_presence_status = if !runtime_status_fresh {
        "waitingForGame"
    } else {
        match runtime_status["discordPresence"].as_str() {
            Some("discordNotRunning") => "discordNotRunning",
            Some("published") => "published",
            Some("unavailable") => "unavailable",
            _ => "connecting",
        }
    };
    let remote_server_state = if network_enabled && connected && runtime_status_fresh {
        match runtime_status["network"]["remoteServerState"].as_str() {
            Some("connected") => "connected",
            Some("disconnected") => "disconnected",
            _ => "connecting",
        }
    } else {
        "disconnected"
    };
    let remote_server_peer = (remote_server_state == "connected")
        .then(|| runtime_status["network"]["remoteServerSteamId"].as_str().map(str::to_owned))
        .flatten();
    let mut module_preferences = if remote_target == "server" && !server {
        let path = shroudforge_loader_config::paths::remote_server_config(root);
        shroudforge_loader_config::config::read_loader_file(root, &path)
            .ok()
            .and_then(|config| config.get("modules").cloned())
            .unwrap_or_else(|| central["modules"].clone())
    } else {
        central["modules"].clone()
    };
    module_preferences["modloaderUi"]["remoteTarget"] = remote_target.into();
    module_preferences["themes"]["christmas"] = central["modules"]["themes"]["christmas"].clone();
    let notification_mods: Vec<_> = mods
        .iter()
        .map(|item| shroudforge_news::ModNotification {
            id: &item.id,
            name: &item.name,
            version: &item.version,
            ecosystem: item.ecosystem,
            changelog: &item.changelog,
        })
        .collect();
    let hotkey_conflicts = hotkey_conflicts(&central, &mods, server);
    let schematics = shroudforge_schematics::schematic_library::list(root).unwrap_or_default();
    let snapshot = Snapshot {
        vanilla_session: (!desktop).then_some(vanilla_session),
        installation_target: if server { "server" } else { "client" },
        discord_presence_available,
        discord_presence_status: discord_presence_enabled.then_some(discord_presence_status),
        diagnostics,
        sentry_local: central["modules"]["sentry"].clone(),
        sentry_remote,
        dll_candidates: shroudforge_package::dll_manager::discover_dll_candidates(root),
        dll_chain_entries: shroudforge_package::dll_manager::chain_load_entries(root),
        windows: shroudforge_loader_config::config::window_state(root),
        configuration: shroudforge_package::compatibility_status::configuration(
            root,
            server,
            env!("CARGO_PKG_VERSION"),
            (!desktop).then_some(game_pid),
        ),
        connected,
        remote_server_state,
        remote_server_peer,
        mode: if desktop {
            "DESKTOP"
        } else if !server {
            "CLIENT"
        } else {
            "SERVER"
        },
        game_version: read_game_version(root),
        version,
        notices: shroudforge_news::read_notifications(root, &notification_mods),
        mods,
        modpacks: read_installed_packs(root),
        schematics,
        schematics_path: shroudforge_schematics::schematic_library::directory(root)
            .display()
            .to_string(),
        schematics_enabled: central
            .pointer("/modules/schematics/enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true),
        hotkey_conflicts,
        activity: read_activity(root, !server && remote_target == "server").unwrap_or_default(),
        news_templates: shroudforge_news::read(root)
            .ok()
            .and_then(|value| value.get("templates").cloned())
            .unwrap_or_else(|| serde_json::json!({})),
        read_notice_ids: shroudforge_news::read_news_state(root),
        read_notice_ids_server: shroudforge_news::read_server_ids(root).unwrap_or_default(),
        release: release_snapshot,
        release_announcement: release_announcement
            .lock()
            .map(|value| value.clone())
            .unwrap_or_else(|_| read_missing_updater_announcement::read_cached(root)),
        update_queue: read_update_queue(root),
        backup_management: shroudforge_game_assets::originals::management_status(
            root,
            if server { "server" } else { "client" },
        ),
        settings: SnapshotSettings {
            config_revision: config_revision(&central),
            module_preferences,
            target_ui: central
                .pointer("/general/uiTargets")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({})),
            protected_hotkeys: shroudforge_package::protected_hotkeys(&central),
            compact_mode: central
                .pointer("/general/compactMode")
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            reduced_motion: central
                .pointer("/general/reducedMotion")
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            show_native_mod_menu: central
                .pointer("/general/showNativeModMenu")
                .and_then(|value| value.as_bool())
                .unwrap_or(true),
            discord_rich_presence: central["general"]["discordRichPresence"]
                .as_bool()
                .unwrap_or(false),
            zoom_percent: central
                .pointer("/general/zoomPercent")
                .and_then(|value| value.as_u64())
                .filter(|value| (70..=150).contains(value))
                .unwrap_or(100) as u16,
            username_mode,
            detected_username,
            effective_username: resolved_username.name.clone(),
            username_source: resolved_username.source.key().to_owned(),
            message_name_fallback: fallback_username,
            log_level: logging_level,
            export_enabled,
            runtime_profile_id: central
                .pointer("/runtime/profileId")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
            active_runtime_profile: active_runtime_profile(root),
            runtime_profiles: runtime_profile_ids(root),
            runtime_profile_directory: shroudforge_loader_config::paths::runtime_profiles_dir(root)
                .display()
                .to_string(),
            diagnostic_jobs: diagnostic_jobs.jobs,
            diagnostic_job_errors: diagnostic_jobs.errors,
            diagnostic_job_directory: diagnostic_jobs.directory,
            diagnostic_selected_job_id: diagnostic_jobs.selected_job_id,
            base_url: provider["baseUrl"].as_str().unwrap_or_default().to_owned(),
            project_id: provider["projectId"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            paths: storage_paths(root),
        },
        catalog: catalog
            .lock()
            .map(|value| value.clone())
            .unwrap_or_else(|_| default_catalog_state()),
        locale,
        locale_setting,
    };
    (snapshot, resolved_username)
}

fn read_installed_packs(root: &Path) -> Vec<PackInfo> {
    let mods_dir = shroudforge_loader_config::paths::mods_dir(root);
    let receipts = std::fs::read(shroudforge_loader_config::paths::state_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|state| state.pointer("/catalog/packs").cloned())
        .unwrap_or_default();
    shroudforge_package::modpack::installed_packs(&mods_dir)
        .into_iter()
        .map(|pack| {
            let selected_optionals = receipts
                .as_object()
                .and_then(|packs| {
                    packs
                        .values()
                        .find(|receipt| receipt["packId"] == pack.manifest.id)
                })
                .and_then(|receipt| receipt["selectedOptionalIds"].as_array());
            PackInfo {
                id: pack.manifest.id,
                name: pack.manifest.name,
                version: pack.manifest.version,
                mods: pack
                    .manifest
                    .mods
                    .iter()
                    .map(|item| PackMemberInfo {
                        id: item.id().into(),
                        source: item.source(),
                        optional: item.optional(),
                        selected: !item.optional()
                            || selected_optionals.map_or_else(
                                || pack.path.join("mods").join(item.id()).is_dir(),
                                |items| {
                                    items
                                        .iter()
                                        .any(|selected| selected.as_str() == Some(item.id()))
                                },
                            ),
                        installed: pack.path.join("mods").join(item.id()).is_dir(),
                    })
                    .collect(),
            }
        })
        .collect()
}

fn hotkey_conflicts(
    central: &serde_json::Value,
    mods: &[ModInfo],
    server: bool,
) -> Vec<shroudforge_package::HotkeyConflict> {
    if server {
        return Vec::new();
    }
    let mut bindings = Vec::new();
    if let Some(modules) = central
        .get("modules")
        .and_then(serde_json::Value::as_object)
    {
        for (id, module) in modules {
            if module.get("enabled").and_then(serde_json::Value::as_bool) == Some(false) {
                continue;
            }
            if let Some(binding) = module
                .get("toggleKey")
                .and_then(|value| shroudforge_hotkeys::parse_value(value).ok().flatten())
            {
                bindings.push((format!("modules.{id}.toggleKey"), binding));
            }
        }
    }
    for item in mods {
        if !item.enabled
            || item.target == "server"
            || (item.id == "world-editor"
                && central
                    .pointer("/modules/worldEditor/enabled")
                    .and_then(serde_json::Value::as_bool)
                    == Some(false))
        {
            continue;
        }
        let definitions: Vec<shroudforge_package::SettingDefinition> =
            serde_json::from_value(serde_json::Value::Array(item.settings.clone()))
                .unwrap_or_default();
        for setting in &definitions {
            if !matches!(
                setting.control,
                Some(shroudforge_package::SettingControl::Keybind)
            ) || !shroudforge_package::setting_is_enabled(
                &setting.key,
                &definitions,
                &item.setting_values,
            ) {
                continue;
            }
            if let Some(binding) = item
                .setting_values
                .get(&setting.key)
                .and_then(|value| shroudforge_hotkeys::parse_value(value).ok().flatten())
            {
                bindings.push((format!("{}.{}", item.id, setting.key), binding));
            }
        }
    }
    shroudforge_package::find_hotkey_conflicts(&bindings)
}

fn read_update_queue(root: &std::path::Path) -> serde_json::Value {
    std::fs::read(shroudforge_loader_config::paths::updates_dir(root).join("update-queue.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|value: &serde_json::Value| value["items"].is_array())
        .unwrap_or_else(|| serde_json::json!({"schemaVersion":1,"items":[],"run":null}))
}

pub(crate) fn default_catalog_state() -> serde_json::Value {
    serde_json::json!({"state":"idle","query":"","loader":"shroudforge","category":"","gameVersion":"","sort":"relevance","page":1,"limit":20,"total":0,"message":null,"items":[],"categories":[],"gameVersions":[],"detail":null,"detailState":"idle","detailError":null,"packPreview":null,"packPreviewState":"idle","packPreviewError":null})
}
