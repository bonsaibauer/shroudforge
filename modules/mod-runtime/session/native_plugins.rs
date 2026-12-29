use super::*;
use crate::native_bridge::RegisteredLifecycle;
use crate::session::native_plugin_abi::{
    NativePluginHostMetadata, NativePluginInstance, NativePluginMode,
};
use mod_loader::Capability;
use mod_loader::dll_manager::DllLoadMode;
use std::path::PathBuf as NativePathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

static NEXT_RUNTIME_PACKAGE_GENERATION: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_runtime_package_generation() -> u64 {
    NEXT_RUNTIME_PACKAGE_GENERATION
        .fetch_add(1, Ordering::Relaxed)
        .max(1)
}

enum NativeLibraryLoadError {
    Load(String),
    Bridge { detail: String },
}

fn canonical_native_path(path: &std::path::Path) -> Result<NativePathBuf, String> {
    path.canonicalize()
        .map_err(|error| format!("could not resolve native startup path: {error}"))
}

impl NativePluginMode {
    fn is_lifecycle_managed(self) -> bool {
        self == Self::ShroudForgeV1
    }
}
fn normalize_plugin_path(path: &str) -> String {
    path.trim_start_matches("./")
        .replace('\\', "/")
        .to_ascii_lowercase()
}

impl AppState {
    /// Install the runtime-owned service gate before opted-in plugins are
    /// initialized. Render callbacks must use this gate without touching Lua
    /// or the AppState RefCell.
    pub(crate) fn set_native_plugin_service_lifetime(
        &self,
        services: std::sync::Arc<
            dyn crate::session::native_plugin_abi::NativePluginServiceLifetime,
        >,
    ) -> Result<(), String> {
        if self
            .native_dlls
            .borrow()
            .iter()
            .any(NativeDll::is_lifecycle_managed)
            || self
                .pending_native_dlls
                .borrow()
                .iter()
                .any(|item| item.mode.is_lifecycle_managed())
        {
            return Err(
                "native plugin service lifetime must be installed before plugin initialization"
                    .into(),
            );
        }
        *self.native_plugin_services.borrow_mut() = services;
        Ok(())
    }

    pub(super) fn native_dll_state(&self, id: &str) -> Option<&'static str> {
        if self
            .native_dlls
            .borrow()
            .iter()
            .any(|dll| dll.mod_id == id && dll.is_retained())
        {
            Some("retained")
        } else if self
            .native_dlls
            .borrow()
            .iter()
            .any(|dll| dll.mod_id == id && dll.is_lifecycle_managed() && !dll.is_active())
        {
            Some("prepared")
        } else if self.native_dlls.borrow().iter().any(|dll| dll.mod_id == id) {
            Some("loaded")
        } else if self
            .pending_native_dlls
            .borrow()
            .iter()
            .any(|dll| dll.mod_id == id)
        {
            Some("loading")
        } else {
            None
        }
    }

    pub(super) fn native_dll_status(
        &self,
        id: &str,
    ) -> Option<crate::native_dlls::NativeDllStatus> {
        crate::native_dlls::statuses()
            .into_iter()
            .find(|status| status.id == id)
    }

    pub(super) fn report_native_dll_effect(&self, status: &crate::native_dlls::NativeDllStatus) {
        self.report_runtime_effect(&status.id, status.state, &status.detail);
        if let Some(effect) = self.runtime_effects.borrow_mut().get_mut(&status.id) {
            effect["nativeSource"] = status.source.clone().into();
        }
    }

    pub(crate) fn prepare_native_plugin_callbacks(
        &self,
        target_mod: &Mod,
        authorized: &crate::native_dlls::RegisteredNativePlugin,
    ) -> Result<bool, String> {
        let current = crate::native_dlls::authorize_registered_plugin(
            self.env.game_dir().as_std_path(),
            self.is_server(),
            &authorized.entry,
        )?;
        if current.registration.mode != authorized.registration.mode
            || current.registration.factory as usize != authorized.registration.factory as usize
        {
            return Err("Native SDK registration changed after DLL plan authorization".into());
        }
        if authorized.entry.mod_id.as_deref() != Some(target_mod.info().id.as_str()) {
            return Err("Native SDK registration belongs to a different package".into());
        }
        self.validate_native_plugin_package(target_mod)?;
        let package_root = canonical_native_path(target_mod.fs().root().as_std_path())?;
        let relative = authorized
            .entry
            .path
            .strip_prefix(&package_root)
            .map_err(|_| "Native DLL is outside its package")?
            .to_str()
            .ok_or("Native DLL path is not UTF-8")?;
        self.queue_mod_native_dll(
            target_mod,
            relative,
            authorized.registration.mode,
            authorized.entry.clone(),
        )?;
        Ok(true)
    }

    fn prepare_native_plugin(&self, mod_id: &str) -> Result<bool, String> {
        if !crate::native_dlls::package_has_registered_lifecycle(mod_id) {
            return Ok(false);
        }
        let Some(target_mod) = self.env.mod_registry().get(mod_id) else {
            return Ok(false);
        };
        let Some(plugin) = crate::native_dlls::registered_native_plugins(
            self.env.game_dir().as_std_path(),
            self.is_server(),
        )?
        .into_iter()
        .find(|plugin| plugin.entry.mod_id.as_deref() == Some(mod_id)) else {
            return Ok(false);
        };
        self.prepare_native_plugin_callbacks(target_mod, &plugin)
    }

    pub(super) fn validate_native_plugin_package(&self, target_mod: &Mod) -> Result<(), String> {
        if !self.has_feature(AppFeatures::RUNTIME_DLL) {
            return Err(
                "ShroudForge native plugin lifecycle is unavailable in this execution phase".into(),
            );
        }
        if !target_mod
            .info()
            .capabilities
            .contains(&Capability::RuntimeRegisterDll)
        {
            return Err(
                "ShroudForge native plugins require runtime-register-dll capability".into(),
            );
        }
        if !target_mod.info().target.supports_process(self.is_server()) {
            return Err(format!(
                "native plugin package target does not include the {} process",
                if self.is_server() { "server" } else { "client" }
            ));
        }
        Ok(())
    }

    /// Lua registrations retain their EML execution phase and package boundary.
    /// Lifecycle plugins must also be in the exact current DLL Manager plan.
    pub(crate) fn load_mod_native_dll(
        &self,
        target_mod: &Mod,
        relative_path: &str,
    ) -> Result<(), String> {
        if !target_mod.info().enabled {
            self.report_runtime_effect(
                &target_mod.info().id,
                "restart-required",
                "Native DLL was skipped because the mod is disabled. Enable it and restart the game",
            );
            return Ok(());
        }
        if !self.has_feature(AppFeatures::RUNTIME_DLL) {
            return Err("native DLL loading is unavailable in this execution phase".into());
        }
        let package_directory = target_mod.dll_directory();
        if mod_loader::dll_manager::read_selections(self.env.game_dir().as_std_path())
            .iter()
            .find(|selection| {
                selection
                    .package_directory
                    .eq_ignore_ascii_case(package_directory)
            })
            .is_some_and(|selection| !selection.target.applies_to(self.is_server()))
        {
            return Err("The DLL Manager selection targets a different game process".into());
        }
        let relative_path = normalize_plugin_path(relative_path);
        let selected = mod_loader::dll_manager::resolve_package_dll_path(
            self.env.game_dir().as_std_path(),
            package_directory,
            &mod_loader::dll_manager::DllProfileFile {
                path: relative_path.clone(),
                mode: DllLoadMode::Library,
            },
        )?;
        let mod_id = target_mod.info().id.clone();
        let status_id = format!(
            "dll:{}:{}",
            package_directory.to_ascii_lowercase(),
            relative_path.to_ascii_lowercase()
        );
        let entry = mod_loader::dll_manager::DllLoadEntry {
            status_id,
            mod_id: Some(mod_id),
            package_directory: package_directory.to_owned(),
            path: selected,
            mode: DllLoadMode::Library,
            source: "Lua register_dll".into(),
        };
        self.queue_mod_native_dll(
            target_mod,
            &relative_path,
            NativePluginMode::LegacyLoadOnly,
            entry,
        )?;
        self.poll_native_dll_loads();
        Ok(())
    }
    pub(super) fn queue_mod_native_dll(
        &self,
        target_mod: &Mod,
        relative_path: &str,
        mode: NativePluginMode,
        entry: mod_loader::dll_manager::DllLoadEntry,
    ) -> Result<(), String> {
        if !self.has_feature(AppFeatures::RUNTIME_DLL) {
            return Err("native DLL loading is unavailable in this execution phase".into());
        }
        let relative_path = relative_path.replace(std::path::MAIN_SEPARATOR, "/");
        let canonical = mod_loader::dll_manager::resolve_package_dll_path(
            self.env.game_dir().as_std_path(),
            &entry.package_directory,
            &mod_loader::dll_manager::DllProfileFile {
                path: relative_path.clone(),
                mode: DllLoadMode::Library,
            },
        )?;
        if canonical != entry.path
            || entry.mod_id.as_deref() != Some(target_mod.info().id.as_str())
            || entry.mode != DllLoadMode::Library
        {
            return Err("Native DLL request differs from its authorized package entry".into());
        }
        let mod_id = target_mod.info().id.to_string();
        let is_duplicate = {
            let loaded = self.native_dlls.borrow();
            if mode.is_lifecycle_managed()
                && loaded
                    .iter()
                    .any(|dll| dll.mod_id == mod_id && dll.is_retained())
            {
                return Err("Native activation resources are still retained. Restart the process before reactivating this mod".into());
            }
            let pending = self.pending_native_dlls.borrow();
            loaded.iter().any(|dll| {
                is_duplicate_request(
                    mode,
                    &mod_id,
                    &canonical,
                    dll.mode(),
                    &dll.mod_id,
                    &dll.path,
                )
            }) || pending.iter().any(|dll| {
                is_duplicate_request(mode, &mod_id, &canonical, dll.mode, &dll.mod_id, &dll.path)
            })
        };
        if is_duplicate {
            return Ok(());
        }

        let settings_json = serde_json::to_vec(&target_mod.info().setting_values)
            .map_err(|error| format!("could not encode native plugin settings: {error}"))?;
        if settings_json.len() > crate::session::native_plugin_abi::NATIVE_MAX_SETTINGS_JSON_BYTES {
            return Err("native plugin settings JSON exceeds 65536 bytes".into());
        }
        let package_generation = self
            .runtime_package_generation(&mod_id)
            .unwrap_or_else(next_runtime_package_generation);
        let receiver = crate::native_dlls::queue_package_library(
            self.env.game_dir().as_std_path(),
            entry,
            mode.is_lifecycle_managed(),
        )?;
        self.pending_native_dlls
            .borrow_mut()
            .push(PendingNativeDll {
                mod_id,
                path: canonical,
                package_relative_path: relative_path,
                mode,
                package: target_mod.clone(),
                package_generation,
                settings_json,
                queued_at: std::time::Instant::now(),
                warned_stall: false,
                receiver,
            });
        Ok(())
    }

    pub(crate) fn poll_native_dll_loads(&self) {
        let mut completed = Vec::new();
        {
            let mut pending = self.pending_native_dlls.borrow_mut();
            let mut index = 0;
            while index < pending.len() {
                match pending[index].receiver.try_recv() {
                    Ok(result) => completed
                        .push((pending.remove(index), Some(loaded_process_library(result)))),
                    Err(TryRecvError::Disconnected) => {
                        completed.push((pending.remove(index), None))
                    }
                    Err(TryRecvError::Empty) => {
                        if !pending[index].warned_stall
                            && pending[index].queued_at.elapsed()
                                >= std::time::Duration::from_secs(5)
                        {
                            tracing::warn!(target: "shroudforge::runtime", mod_id = %pending[index].mod_id,
                                dll = %pending[index].path.display(), elapsed_ms = pending[index].queued_at.elapsed().as_millis(),
                                "Native DLL load is still pending on the ordered process worker. Runtime updates continue");
                            pending[index].warned_stall = true;
                        }
                        index += 1;
                    }
                }
            }
        }
        for (item, result) in completed {
            let result = result.unwrap_or_else(|| {
                Err(NativeLibraryLoadError::Load(
                    "native DLL loader worker exited without a result".into(),
                ))
            });
            match result {
                Ok(library) => self.finish_native_library_load(item, library),
                Err(NativeLibraryLoadError::Load(error)) => {
                    tracing::error!(target: "shroudforge::runtime", mod_id = %item.mod_id,
                        dll = %item.path.display(), "Native DLL load failed: {error}");
                    self.report_runtime_effect(&item.mod_id, "error", &error);
                }
                Err(NativeLibraryLoadError::Bridge { detail }) => {
                    self.report_runtime_effect(
                        &item.mod_id,
                        "error",
                        &format!("{detail}; the native module is retained until process exit"),
                    );
                }
            }
        }
        for status in crate::native_dlls::statuses() {
            self.report_native_dll_effect(&status);
        }
    }

    fn finish_native_library_load(
        &self,
        mut item: PendingNativeDll,
        registered_factory: Option<RegisteredLifecycle>,
    ) {
        if item.mode == NativePluginMode::LegacyLoadOnly && registered_factory.is_none() {
            self.native_dlls.borrow_mut().push(NativeDll {
                mod_id: item.mod_id.clone(),
                path: item.path.clone(),
                mode: item.mode,
                module: NativeModule::LegacyLoadOnly,
            });
            tracing::info!(target: "shroudforge::runtime", mod_id = %item.mod_id,
                dll = %item.path.display(), "Legacy native DLL load completed without lifecycle initialization");
            self.report_runtime_effect(
                &item.mod_id,
                "loaded",
                "legacy native DLL loaded; lifecycle callbacks were not negotiated",
            );
            return;
        }
        if let Some(registration) = registered_factory {
            item.mode = registration.mode;
        }
        match self.pending_plugin_is_current(&item) {
            Ok(true) => {}
            Ok(false) => {
                self.report_runtime_effect(&item.mod_id, "stopped",
                    "native plugin was disabled or changed before activation; DLL code remains mapped until process exit");
                return;
            }
            Err(error) => {
                self.report_runtime_effect(&item.mod_id, "error", &error);
                return;
            }
        }
        let factory = match super::native_plugin_abi::lifecycle_factory_for_mode(item.mode, || {
            registered_factory.map(|registration| registration.factory)
        }) {
            Ok(Some(factory)) => factory,
            Ok(None) => {
                self.report_runtime_effect(
                    &item.mod_id,
                    "error",
                    "native lifecycle factory was not registered through ShroudforgeModNativeInit",
                );
                return;
            }
            Err(error) => {
                self.report_runtime_effect(&item.mod_id, "error", &error);
                return;
            }
        };
        let metadata = NativePluginHostMetadata {
            game_root: self.env().game_dir().as_std_path().to_path_buf(),
            package_id: item.mod_id.clone(),
            package: item.package,
            package_generation: item.package_generation,
            is_server: self.is_server(),
            settings_json: item.settings_json,
            services: self.native_plugin_services.borrow().clone(),
        };
        let instance = match NativePluginInstance::load(factory, metadata) {
            Ok(instance) => instance,
            Err(error) => {
                tracing::error!(target: "shroudforge::runtime", mod_id = %item.mod_id,
                    "Native lifecycle ABI negotiation failed: {error}");
                self.report_runtime_effect(&item.mod_id, "error", &error);
                return;
            }
        };
        self.native_dlls.borrow_mut().push(NativeDll {
            mod_id: item.mod_id.clone(),
            path: item.path,
            mode: item.mode,
            module: NativeModule::Lifecycle(Box::new(instance)),
        });
        self.report_runtime_effect(
            &item.mod_id,
            "prepared",
            "native callbacks prepared; package activation has not run",
        );
    }
    fn pending_plugin_is_current(&self, item: &PendingNativeDll) -> Result<bool, String> {
        if !item.mode.is_lifecycle_managed() {
            return Ok(true);
        }
        let package_root = item.package.fs().root().as_std_path().to_path_buf();
        let current_manifest = mod_loader::config::read_manifest_path(
            self.env.game_dir().as_std_path(),
            &package_root,
        )
        .map_err(|error| {
            format!("could not revalidate native plugin package before init: {error}")
        })?;
        if current_manifest.id != item.mod_id || !current_manifest.enabled {
            return Ok(false);
        }
        if !current_manifest
            .capabilities
            .contains(&Capability::RuntimeRegisterDll)
            || !current_manifest.target.supports_process(self.is_server())
        {
            return Ok(false);
        }
        let package_directory = item.package.dll_directory();
        let selected = mod_loader::dll_manager::resolve_package_dll_path(
            self.env.game_dir().as_std_path(),
            package_directory,
            &mod_loader::dll_manager::DllProfileFile {
                path: item.package_relative_path.clone(),
                mode: DllLoadMode::Library,
            },
        )?;
        Ok(selected == item.path)
    }
    pub(crate) fn native_plugin_has_callbacks(&self, mod_id: &str) -> bool {
        self.native_dlls
            .borrow()
            .iter()
            .any(|dll| dll.mod_id == mod_id && dll.is_lifecycle_managed())
    }

    #[cfg(test)]
    pub(crate) fn attach_native_lifecycle_fixture(
        &self,
        mod_id: &str,
        probe: super::NativeLifecycleProbe,
    ) {
        let metadata = NativePluginHostMetadata {
            game_root: self.env.game_dir().as_std_path().to_path_buf(),
            package_id: mod_id.to_owned(),
            package: self.env.mod_registry().get(mod_id).unwrap().clone(),
            package_generation: next_runtime_package_generation(),
            is_server: false,
            settings_json: b"{}".to_vec(),
            services: self.native_plugin_services.borrow().clone(),
        };
        let instance = super::native_plugin_abi::package_lifecycle_fixture(metadata, probe);
        self.native_dlls.borrow_mut().push(NativeDll {
            mod_id: mod_id.to_owned(),
            path: self.env.game_dir().as_std_path().join("fixture.dll"),
            mode: NativePluginMode::ShroudForgeV1,
            module: NativeModule::Lifecycle(Box::new(instance)),
        });
    }

    pub(crate) fn activate_native_plugin(&self, mod_id: &str) -> Result<(), String> {
        let expected = if self
            .native_dlls
            .borrow()
            .iter()
            .any(|dll| dll.mod_id == mod_id && dll.is_lifecycle_managed())
        {
            true
        } else {
            self.prepare_native_plugin(mod_id)?
        };
        self.poll_native_dll_loads();
        let pending = self
            .pending_native_dlls
            .borrow()
            .iter()
            .any(|dll| dll.mod_id == mod_id && dll.mode.is_lifecycle_managed());
        if pending {
            return Err("Native DLL initialization has not completed; restart the process after correcting its startup selection".into());
        }
        let mut instance = {
            let mut dlls = self.native_dlls.borrow_mut();
            let Some(dll) = dlls
                .iter_mut()
                .find(|dll| dll.mod_id == mod_id && dll.is_lifecycle_managed())
            else {
                if expected {
                    let effects = self.runtime_effects.borrow();
                    let detail = effects
                        .get(mod_id)
                        .and_then(|effect| effect["detail"].as_str())
                        .unwrap_or("native callback preparation did not produce an activation");
                    return Err(detail.to_owned());
                }
                return Ok(());
            };
            if dll.is_active() {
                return Ok(());
            }
            match std::mem::replace(&mut dll.module, NativeModule::Transitioning) {
                NativeModule::Lifecycle(instance) => instance,
                previous => {
                    dll.module = previous;
                    return Err("Native activation is retained or already transitioning".into());
                }
            }
        };
        let (module, result) = match instance.start() {
            Ok(()) => (Some(NativeModule::Lifecycle(instance)), Ok(())),
            Err(failure) => {
                let detail = format!(
                    "native initialization failed with status {}; {}",
                    failure.status,
                    failure.cleanup.description()
                );
                let module = match failure.cleanup {
                    crate::session::native_plugin_lifecycle::TeardownOutcome::Quiescent => None,
                    crate::session::native_plugin_lifecycle::TeardownOutcome::Retain {
                        stage,
                        status,
                    } => Some(NativeModule::Retained {
                        instance: Some(instance),
                        stage,
                        status,
                    }),
                };
                (module, Err(detail))
            }
        };
        let mut module = module;
        let mut dlls = self.native_dlls.borrow_mut();
        let Some(index) = dlls.iter().position(|dll| {
            dll.mod_id == mod_id && matches!(&dll.module, NativeModule::Transitioning)
        }) else {
            std::mem::forget(module);
            return Err(
                "Native activation ownership changed during initialization; context retained"
                    .into(),
            );
        };
        if let Some(module) = module.take() {
            dlls[index].module = module;
        } else {
            dlls.remove(index);
        }
        drop(dlls);
        self.report_runtime_effect(
            mod_id,
            if result.is_ok() { "loaded" } else { "error" },
            result
                .as_ref()
                .err()
                .map(String::as_str)
                .unwrap_or("native callbacks active in the package lifecycle"),
        );
        result
    }

    pub(crate) fn update_native_plugin(
        &self,
        mod_id: &str,
        delta_seconds: f64,
    ) -> Result<(), String> {
        if self
            .native_dlls
            .borrow()
            .iter()
            .any(|dll| dll.mod_id == mod_id && dll.is_lifecycle_managed() && !dll.is_active())
        {
            self.activate_native_plugin(mod_id)?;
        }
        let elapsed = if delta_seconds.is_finite() && delta_seconds > 0.0 {
            (delta_seconds * 1_000_000.0).min(u64::MAX as f64) as u64
        } else {
            0
        };
        let instance = {
            let mut dlls = self.native_dlls.borrow_mut();
            let Some(dll) = dlls
                .iter_mut()
                .find(|dll| dll.mod_id == mod_id && dll.is_active())
            else {
                return Ok(());
            };
            match std::mem::replace(&mut dll.module, NativeModule::Transitioning) {
                NativeModule::Lifecycle(instance) => instance,
                _ => unreachable!("active native instance"),
            }
        };
        let mut instance = Some(instance);
        let status = instance.as_mut().unwrap().update(elapsed);
        let mut dlls = self.native_dlls.borrow_mut();
        let Some(dll) = dlls
            .iter_mut()
            .find(|dll| dll.mod_id == mod_id && matches!(&dll.module, NativeModule::Transitioning))
        else {
            std::mem::forget(instance);
            return Err(
                "Native activation ownership changed during update; context retained".into(),
            );
        };
        dll.module = NativeModule::Lifecycle(instance.take().unwrap());
        if status == crate::session::native_plugin_abi::NATIVE_STATUS_OK {
            Ok(())
        } else {
            Err(format!("native update failed with status {status}"))
        }
    }
    pub(crate) fn update_native_plugin_settings(
        &self,
        mod_id: &str,
        setting_values: &serde_json::Value,
    ) -> Result<(), String> {
        let pending = self
            .pending_native_dlls
            .borrow()
            .iter()
            .any(|pending| pending.mod_id == mod_id);
        let active =
            self.native_dlls.borrow().iter().any(|dll| {
                dll.mod_id == mod_id && matches!(&dll.module, NativeModule::Lifecycle(_))
            });
        if !pending && !active {
            return Ok(());
        }
        let settings_json = serde_json::to_vec(setting_values)
            .map_err(|error| format!("could not encode native plugin settings: {error}"))?;
        if settings_json.len() > crate::session::native_plugin_abi::NATIVE_MAX_SETTINGS_JSON_BYTES {
            return Err("native plugin settings JSON exceeds 65536 bytes".into());
        }
        for pending in self
            .pending_native_dlls
            .borrow_mut()
            .iter_mut()
            .filter(|pending| pending.mod_id == mod_id)
        {
            pending.settings_json = settings_json.clone();
        }
        let mut dlls = self.native_dlls.borrow_mut();
        let Some(dll) = dlls
            .iter_mut()
            .find(|dll| dll.mod_id == mod_id && dll.is_lifecycle_managed())
        else {
            return Ok(());
        };
        match &mut dll.module {
            NativeModule::Lifecycle(instance) => instance.update_settings_json(settings_json),
            _ => Ok(()),
        }
    }

    pub(crate) fn native_package_generation(&self, mod_id: &str) -> Option<u64> {
        self.native_dlls
            .borrow()
            .iter()
            .find_map(|dll| {
                if dll.mod_id != mod_id {
                    return None;
                }
                match &dll.module {
                    NativeModule::Lifecycle(instance) => Some(instance.package_generation()),
                    NativeModule::Retained {
                        instance: Some(instance),
                        ..
                    } => Some(instance.package_generation()),
                    _ => None,
                }
            })
            .or_else(|| {
                self.pending_native_dlls
                    .borrow()
                    .iter()
                    .find(|dll| dll.mod_id == mod_id)
                    .map(|dll| dll.package_generation)
            })
    }
    /// Stop one opted-in plugin. Ordinary DLLs remain process resident.
    pub(crate) fn stop_native_plugin(&self, mod_id: &str) -> Result<bool, String> {
        let cancelled = {
            let mut pending = self.pending_native_dlls.borrow_mut();
            cancel_pending_plugin_load(&mut pending, mod_id)
        };

        let active_index = self
            .native_dlls
            .borrow()
            .iter()
            .position(|dll| dll.mod_id == mod_id && dll.is_lifecycle_managed());
        let Some(index) = active_index else {
            if cancelled {
                self.report_runtime_effect(
                    mod_id,
                    "stopped",
                    "pending native plugin load was cancelled",
                );
            }
            return Ok(cancelled);
        };
        let instance = {
            let mut dlls = self.native_dlls.borrow_mut();
            let dll = &mut dlls[index];
            let previous = std::mem::replace(&mut dll.module, NativeModule::Transitioning);
            match previous {
                NativeModule::Lifecycle(instance) => instance,
                NativeModule::Retained {
                    instance,
                    stage,
                    status,
                } => {
                    dll.module = NativeModule::Retained {
                        instance,
                        stage,
                        status,
                    };
                    let error =
                        format!("native plugin remains retained at {stage} with status {status}");
                    self.report_runtime_effect(mod_id, "retained", &error);
                    return Err(error);
                }
                other => {
                    dll.module = other;
                    return Ok(cancelled);
                }
            }
        };

        let mut instance = Some(instance);
        let outcome = instance
            .as_mut()
            .expect("native plugin instance is available")
            .stop();
        let (remove, module, result) = match outcome {
            crate::session::native_plugin_lifecycle::TeardownOutcome::Quiescent => {
                drop(instance.take());
                (true, None, Ok(()))
            }
            crate::session::native_plugin_lifecycle::TeardownOutcome::Retain { stage, status } => (
                false,
                Some(NativeModule::Retained {
                    instance: Some(
                        instance
                            .take()
                            .expect("native plugin instance is available"),
                    ),
                    stage,
                    status,
                }),
                Err(format!(
                    "native plugin retained at {stage} with status {status}"
                )),
            ),
        };
        let mut module = module;

        let restored = {
            let mut dlls = self.native_dlls.borrow_mut();
            if let Some(index) = dlls.iter().position(|dll| {
                dll.mod_id == mod_id && matches!(&dll.module, NativeModule::Transitioning)
            }) {
                if remove {
                    dlls.remove(index);
                } else {
                    let dll = &mut dlls[index];
                    dll.module = module
                        .take()
                        .expect("retained native module state is present");
                }
                true
            } else {
                false
            }
        };
        if !restored {
            // A reentrant owner mutation makes callback ownership uncertain.
            if let Some(module) = module.take() {
                std::mem::forget(module);
            }
            if let Some(instance) = instance.take() {
                std::mem::forget(instance);
            }
            return Err(
                "native plugin ownership changed during lifecycle teardown; module retained".into(),
            );
        }

        match result {
            Ok(()) => {
                self.report_runtime_effect(
                    mod_id,
                    "stopped",
                    "native plugin services drained; DLL code remains mapped until process exit",
                );
                Ok(true)
            }
            Err(error) => {
                self.report_runtime_effect(mod_id, "retained", &error);
                Err(error)
            }
        }
    }

    pub(crate) fn shutdown_native_dlls(&mut self) {
        self.pending_native_dlls.get_mut().clear();
        let dlls = self.native_dlls.get_mut();
        for mut dll in dlls.drain(..).rev() {
            let module = std::mem::replace(&mut dll.module, NativeModule::Transitioning);
            match module {
                NativeModule::Lifecycle(mut instance) => match instance.stop() {
                    crate::session::native_plugin_lifecycle::TeardownOutcome::Quiescent => {
                        drop(instance);
                    }
                    crate::session::native_plugin_lifecycle::TeardownOutcome::Retain {
                        stage,
                        status,
                    } => {
                        tracing::error!(target: "shroudforge::runtime", mod_id = %dll.mod_id,
                                "Retaining native plugin through process exit: teardown stopped at {stage} with status {status}");
                        std::mem::forget((dll, instance));
                    }
                },
                NativeModule::Retained {
                    instance,
                    stage,
                    status,
                } => {
                    tracing::error!(target: "shroudforge::runtime", mod_id = %dll.mod_id,
                        "Retaining native plugin through process exit: teardown stopped at {stage} with status {status}");
                    std::mem::forget((dll, instance));
                }
                NativeModule::LegacyLoadOnly => {}
                NativeModule::Transitioning => {
                    tracing::error!(target: "shroudforge::runtime", mod_id = %dll.mod_id,
                        "Retaining native plugin in an incomplete lifecycle transition");
                    std::mem::forget(dll);
                }
            }
        }
    }
}

fn is_duplicate_request(
    mode: NativePluginMode,
    mod_id: &str,
    path: &std::path::Path,
    existing_mode: NativePluginMode,
    existing_mod_id: &str,
    existing_path: &std::path::Path,
) -> bool {
    if mode.is_lifecycle_managed() && existing_mode.is_lifecycle_managed() {
        mod_id == existing_mod_id
    } else {
        path == existing_path
    }
}

fn cancel_pending_plugin_load(pending: &mut Vec<PendingNativeDll>, mod_id: &str) -> bool {
    let mut cancelled = false;
    pending.retain(|item| {
        let remove = item.mod_id == mod_id;
        cancelled |= remove;
        !remove
    });
    cancelled
}

pub(super) struct NativeDll {
    pub(super) mod_id: String,
    pub(super) path: NativePathBuf,
    mode: NativePluginMode,
    module: NativeModule,
}

impl NativeDll {
    fn mode(&self) -> NativePluginMode {
        self.mode
    }

    fn is_lifecycle_managed(&self) -> bool {
        matches!(
            &self.module,
            NativeModule::Lifecycle(_) | NativeModule::Retained { .. }
        )
    }

    fn is_active(&self) -> bool {
        matches!(&self.module, NativeModule::Lifecycle(instance) if instance.is_active())
    }

    fn is_retained(&self) -> bool {
        matches!(&self.module, NativeModule::Retained { .. })
    }
}

enum NativeModule {
    LegacyLoadOnly,
    Lifecycle(Box<NativePluginInstance>),
    Retained {
        instance: Option<Box<NativePluginInstance>>,
        stage: &'static str,
        status: i32,
    },
    Transitioning,
}

pub(super) struct PendingNativeDll {
    pub(super) mod_id: String,
    pub(super) path: NativePathBuf,
    package_relative_path: String,
    mode: NativePluginMode,
    package: Mod,
    package_generation: u64,
    settings_json: Vec<u8>,
    queued_at: std::time::Instant,
    warned_stall: bool,
    receiver: Receiver<crate::native_dlls::ProcessLibraryResult>,
}

fn loaded_process_library(
    result: crate::native_dlls::ProcessLibraryResult,
) -> Result<Option<RegisteredLifecycle>, NativeLibraryLoadError> {
    match (result.handle, result.initialization) {
        (Some(_), Ok(_)) => Ok(result.lifecycle_factory),
        (Some(_), Err(detail)) => Err(NativeLibraryLoadError::Bridge { detail }),
        (None, Err(detail)) => Err(NativeLibraryLoadError::Load(detail)),
        (None, Ok(_)) => Err(NativeLibraryLoadError::Load(
            "native DLL worker returned no module".into(),
        )),
    }
}
#[cfg(test)]
mod tests {
    use super::{
        NativePluginMode, PendingNativeDll, cancel_pending_plugin_load, is_duplicate_request,
    };

    #[cfg(windows)]
    #[test]
    fn native_queue_releases_the_package_filesystem_before_worker_setup() {
        let (finished, completion) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let fixture = crate::session::asset_tests::Fixture::new();
            fs::create_dir(fixture.root.join("mods/fixture/bin")).unwrap();
            fs::write(
                fixture.root.join("mods/fixture/bin/invalid.dll"),
                b"invalid",
            )
            .unwrap();
            let mut state = fixture
                .lua
                .app_data_mut::<crate::session::AppState>()
                .unwrap();
            state
                .config
                .feature_flags
                .insert(crate::session::AppFeatures::RUNTIME_DLL);
            let package = state.env.mod_registry().get("fixture").unwrap().clone();
            let entry = mod_loader::dll_manager::DllLoadEntry {
                status_id: "dll:fixture:bin/invalid.dll".into(),
                mod_id: Some("fixture".into()),
                package_directory: "fixture".into(),
                path: fixture
                    .root
                    .join("mods/fixture/bin/invalid.dll")
                    .canonicalize()
                    .unwrap(),
                mode: mod_loader::dll_manager::DllLoadMode::Library,
                source: "test".into(),
            };
            state
                .queue_mod_native_dll(
                    &package,
                    r"bin\invalid.dll",
                    NativePluginMode::ShroudForgeV1,
                    entry,
                )
                .unwrap();
            let request = state.pending_native_dlls.borrow_mut().pop().unwrap();
            assert_eq!(request.package_relative_path, "bin/invalid.dll");
            assert!(matches!(
                request
                    .receiver
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap(),
                crate::native_dlls::ProcessLibraryResult {
                    handle: None,
                    initialization: Err(_),
                    ..
                }
            ));
            drop(state);
            drop(fixture);
            finished.send(()).unwrap();
        });
        completion
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("queueing a native DLL must release the package filesystem");
        worker.join().unwrap();
    }

    use std::{
        fs,
        path::{Path, PathBuf},
        sync::Arc,
        sync::mpsc,
        time::Instant,
    };

    #[test]
    fn ordinary_helpers_do_not_hide_or_delay_the_package_callback_owner() {
        let fixture = crate::session::asset_tests::Fixture::with_capabilities(&[
            "runtime",
            "runtime-register-dll",
        ]);
        let probe = Arc::new(std::sync::Mutex::new(
            crate::session::NativeLifecycleTestState::default(),
        ));
        let state = fixture
            .lua
            .app_data_ref::<crate::session::AppState>()
            .unwrap();
        state.attach_native_lifecycle_fixture("fixture", probe.clone());
        state.native_dlls.borrow_mut().insert(
            0,
            super::NativeDll {
                mod_id: "fixture".into(),
                path: fixture.root.join("mods/fixture/helper.dll"),
                mode: NativePluginMode::LegacyLoadOnly,
                module: super::NativeModule::LegacyLoadOnly,
            },
        );
        let (_pending_sender, receiver) = mpsc::channel();
        state
            .pending_native_dlls
            .borrow_mut()
            .push(PendingNativeDll {
                mod_id: "fixture".into(),
                path: fixture.root.join("mods/fixture/pending.dll"),
                package_relative_path: "pending.dll".into(),
                mode: NativePluginMode::LegacyLoadOnly,
                package: state.env().mod_registry().get("fixture").unwrap().clone(),
                package_generation: 2,
                settings_json: b"{}".to_vec(),
                queued_at: Instant::now(),
                warned_stall: false,
                receiver,
            });
        state
            .update_native_plugin_settings("fixture", &serde_json::json!({"visible":false}))
            .unwrap();
        assert_eq!(
            state.pending_native_dlls.borrow()[0].settings_json,
            br#"{"visible":false}"#
        );
        state.activate_native_plugin("fixture").unwrap();
        state.update_native_plugin("fixture", 0.016).unwrap();
        state
            .update_native_plugin_settings("fixture", &serde_json::json!({"visible":true}))
            .unwrap();
        assert_eq!(
            state.pending_native_dlls.borrow()[0].settings_json,
            br#"{"visible":true}"#
        );
        state.stop_native_plugin("fixture").unwrap();
        assert_eq!(
            probe.lock().unwrap().events,
            [
                "native.load",
                "native.update",
                "native.stop",
                "native.shutdown"
            ]
        );
        assert!(state.pending_native_dlls.borrow().is_empty());
        assert!(!state.native_plugin_has_callbacks("fixture"));
        assert_eq!(state.native_dll_state("fixture"), Some("loaded"));
    }

    #[test]
    fn retained_activation_cannot_report_a_successful_reactivation() {
        let fixture = crate::session::asset_tests::Fixture::new();
        let path = fixture.root.join("mods/fixture/retained.dll");
        fs::write(&path, b"invalid").unwrap();
        let path = path.canonicalize().unwrap();
        let mut state = fixture
            .lua
            .app_data_mut::<crate::session::AppState>()
            .unwrap();
        state
            .config
            .feature_flags
            .insert(crate::session::AppFeatures::RUNTIME_DLL);
        let package = state.env.mod_registry().get("fixture").unwrap().clone();
        state.native_dlls.borrow_mut().push(super::NativeDll {
            mod_id: "fixture".into(),
            path: path.clone(),
            mode: NativePluginMode::ShroudForgeV1,
            module: super::NativeModule::Retained {
                instance: None,
                stage: "final service drain",
                status: 6,
            },
        });
        let entry = mod_loader::dll_manager::DllLoadEntry {
            status_id: "dll:fixture:retained.dll".into(),
            mod_id: Some("fixture".into()),
            package_directory: "fixture".into(),
            path,
            mode: mod_loader::dll_manager::DllLoadMode::Library,
            source: "test".into(),
        };
        let error = state
            .queue_mod_native_dll(
                &package,
                "retained.dll",
                NativePluginMode::ShroudForgeV1,
                entry,
            )
            .unwrap_err();
        assert!(error.contains("resources are still retained"));
        assert!(state.pending_native_dlls.borrow().is_empty());
        assert_eq!(state.native_dll_state("fixture"), Some("retained"));
    }

    #[test]
    fn duplicate_opted_in_start_is_rejected_by_package_identity() {
        assert!(is_duplicate_request(
            NativePluginMode::ShroudForgeV1,
            "example",
            Path::new("one.dll"),
            NativePluginMode::ShroudForgeV1,
            "example",
            Path::new("other.dll"),
        ));
        assert!(is_duplicate_request(
            NativePluginMode::ShroudForgeV1,
            "example",
            Path::new("one.dll"),
            NativePluginMode::LegacyLoadOnly,
            "example",
            Path::new("one.dll"),
        ));
    }

    #[test]
    fn disable_cancels_completed_pending_load_before_owner_thread_initialization() {
        let root = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("native-plugin-cancel-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let (sender, receiver) = mpsc::channel();
        assert!(
            sender
                .send(crate::native_dlls::ProcessLibraryResult {
                    handle: Some(0),
                    initialization: Ok(false),
                    lifecycle_factory: None,
                })
                .is_ok()
        );
        let package_root = root.join("mods").join("example");
        fs::create_dir_all(&package_root).unwrap();
        fs::write(
            package_root.join("mod.json"),
            r#"{"id":"example","name":"Example","version":"1.0.0","capabilities":["runtime-register-dll"]}"#,
        )
        .unwrap();
        fs::write(
            package_root.join("extended.mod.json"),
            r#"{"schemaVersion":1,"enabled":true,"targets":["client"],"settings":{}}"#,
        )
        .unwrap();
        let environment =
            mod_loader::ModEnvironment::load(camino::Utf8Path::from_path(&root).unwrap()).unwrap();
        let package = environment.mod_registry().get("example").unwrap().clone();
        let (other_sender, other_receiver) = mpsc::channel();
        let mut pending = vec![
            PendingNativeDll {
                mod_id: "example".into(),
                path: PathBuf::from("example.dll"),
                package_relative_path: "example.dll".into(),
                mode: NativePluginMode::ShroudForgeV1,
                package,
                package_generation: 1,
                settings_json: b"{}".to_vec(),
                queued_at: Instant::now(),
                warned_stall: false,
                receiver,
            },
            PendingNativeDll {
                mod_id: "example".into(),
                path: PathBuf::from("legacy.dll"),
                package_relative_path: "legacy.dll".into(),
                mode: NativePluginMode::LegacyLoadOnly,
                package: environment.mod_registry().get("example").unwrap().clone(),
                package_generation: 2,
                settings_json: b"{}".to_vec(),
                queued_at: Instant::now(),
                warned_stall: false,
                receiver: other_receiver,
            },
        ];

        assert!(cancel_pending_plugin_load(&mut pending, "example"));
        assert!(
            pending.is_empty(),
            "unknown SDK registrations must also be cancelled before activation"
        );
        assert!(
            root.exists(),
            "cancelling an activation does not remove its package inputs"
        );
        drop(other_sender);
        drop(pending);
        let _ = fs::remove_dir_all(root);
    }
}
