#[cfg(windows)]
mod apply_key_reservation;
#[cfg(windows)]
mod apply_language_change;
#[cfg(windows)]
mod apply_loader_setting;
#[cfg(windows)]
mod apply_loader_settings;
#[cfg(windows)]
mod apply_mod_enabled;
#[cfg(windows)]
mod apply_mod_settings;
#[cfg(windows)]
mod assess_hotkey_change;
#[cfg(windows)]
mod change_notice_read_state;
#[cfg(windows)]
mod change_storage_folder;
#[cfg(windows)]
mod choose_storage_folder;
#[cfg(windows)]
mod claim_control_actions;
#[cfg(windows)]
mod copy_activity_log;
pub(crate) mod desktop;
#[cfg(windows)]
mod dispatch_control_actions;
#[cfg(windows)]
mod handoff_to_client;
mod hotkey_result;
#[cfg(windows)]
mod invoke_updater_request;
mod loader_settings_input;
#[cfg(windows)]
mod log_configuration_changes;
#[cfg(windows)]
mod log_configuration_errors;
#[cfg(windows)]
mod log_player_name_detection;
mod manage_blueprint;
mod import_package;
#[cfg(windows)]
mod mark_control_action;
#[cfg(windows)]
mod native_menu_toggle;
#[cfg(windows)]
mod notify_command_result;
#[cfg(windows)]
mod open_external_link;
#[cfg(windows)]
mod open_requested_folder;
#[cfg(windows)]
mod open_requested_link;
mod open_storage_folder;
mod parse_ui_command;
mod read_activity_log;
#[cfg(windows)]
mod read_client_ui_process;
mod read_game_version;
#[cfg(windows)]
mod read_host_arguments;
mod read_installed_mods;
mod read_missing_updater_announcement;
mod read_mod_icons;
mod read_release_status;
mod read_runtime_profiles;
mod read_storage_paths;
mod read_ui_configuration;
mod read_ui_snapshot;
#[cfg(windows)]
mod read_window_focus;
mod record_ui_log;
mod remote_ui_command;
#[cfg(windows)]
mod refresh_activity_log;
#[cfg(windows)]
mod refresh_installed_mod;
#[cfg(windows)]
mod refresh_ui_snapshot;
#[cfg(windows)]
mod reload_loader_settings;
mod report_command_result;
#[cfg(windows)]
mod request_diagnostics;
#[cfg(windows)]
mod request_mod_action;
#[cfg(windows)]
mod request_module_visibility;
mod save_language;
mod save_loader_setting;
mod save_loader_settings;
mod ui_snapshot_types;
mod validate_message_name;
#[cfg(windows)]
mod watch_toggle_key;
#[cfg(windows)]
pub(crate) mod window;
