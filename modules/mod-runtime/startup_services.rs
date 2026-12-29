//! Host-owned selected startup. Package declarations express demand, not readiness.
use mod_loader::{Capability, ModEnvironment};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

pub const METADATA: u32 = 1;
pub const GENERIC_HOOKS: u32 = 2;
pub const MAP: u32 = 4;
pub const GRAPHICS: u32 = 16;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanV2 {
    pub struct_bytes: u32,
    pub version: u32,
    pub services: u32,
    pub process_role: u32,
    pub opt_ins: u32,
    pub reserved: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Admitted,
    Deferred,
    Loading,
    Taken,
    Committed,
    Creating,
    Running,
    Failed,
}

struct Input {
    path: PathBuf,
    digest: [u8; 32],
    // On Windows this reference denies replacement and writes through native loading.
    _lease: fs::File,
}

struct Admission {
    root: PathBuf,
    plan: PlanV2,
    environment: ModEnvironment,
    identity: serde_json::Value,
    inputs: Vec<Input>,
    plugins: Vec<crate::native_dlls::RegisteredNativePlugin>,
    phase: Phase,
}

static ADMISSION: Mutex<Option<Admission>> = Mutex::new(None);

fn state() -> Result<MutexGuard<'static, Option<Admission>>, String> {
    ADMISSION
        .lock()
        .map_err(|_| "Startup admission lock poisoned".into())
}

fn canonical(root: &Path) -> Result<PathBuf, String> {
    // Reject junctions/symlinks before canonicalization can hide their identity.
    for path in root.ancestors() {
        let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err("Startup path contains a reparse point".into());
            }
        }
        if metadata.file_type().is_symlink() {
            return Err("Startup path contains a symbolic link".into());
        }
    }
    fs::canonicalize(root).map_err(|e| e.to_string())
}

fn environment(root: &Path) -> Result<ModEnvironment, String> {
    let root = root.to_str().ok_or("Startup root is not UTF-8")?;
    ModEnvironment::load(root).map_err(|e| format!("Startup package discovery failed: {e:?}"))
}

fn package_code(path: &Path, package_root: &Path) -> bool {
    // Only executable inputs and the authored manifest are immutable here.
    // extended.mod.json and [Plugin] declarations have parsed identity below;
    // other package data belongs to the mod and may be writable during init.
    path == package_root.join("mod.json")
        || path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|extension| {
                ["lua", "luac", "dll", "exe"]
                    .iter()
                    .any(|code| extension.eq_ignore_ascii_case(code))
            })
}

fn inspect(
    env: &ModEnvironment,
    server: bool,
    plugins: &[crate::native_dlls::RegisteredNativePlugin],
) -> Result<(u32, serde_json::Value, BTreeSet<PathBuf>), String> {
    let root = env.game_dir().as_std_path();
    let (packages, issues) = env.plan_report(server, crate::API_VERSION);
    let mut services = 0;
    let mut manifest_identity = Vec::new();
    let mut files = BTreeSet::new();
    for package in &packages {
        let info = package.info();
        for capability in &info.capabilities {
            services |= match capability {
                Capability::RuntimeMap => MAP,
                Capability::RuntimeOverlay => GRAPHICS,
                _ => 0,
            };
        }
        manifest_identity.push(serde_json::to_value(info).map_err(|e| e.to_string())?);
    }
    let dll_plan = mod_loader::dll_manager::resolve_load_plan(root, server);
    // Only manifest-backed native runtime packages can request SDK phases.
    // Ordinary DLL-only plans retain their established startup route.
    let may_register_callbacks = dll_plan.entries.iter().any(|entry| {
        packages.iter().any(|package| {
            entry.mod_id.as_deref() == Some(package.info().id.as_str())
                && package
                    .info()
                    .capabilities
                    .contains(&Capability::RuntimeRegisterDll)
        })
    });
    if services == 0 && !may_register_callbacks {
        return Ok((0, serde_json::Value::Null, files));
    }
    for package in &packages {
        let package_root = package.fs().root().as_std_path().to_path_buf();
        if package_root.is_file() {
            files.insert(package_root);
        } else {
            for item in walkdir::WalkDir::new(&package_root).follow_links(false) {
                let item = item.map_err(|e| e.to_string())?;
                if item.file_type().is_symlink() {
                    return Err("Selected package contains a symbolic link".into());
                }
                if item.file_type().is_file() && package_code(item.path(), &package_root) {
                    files.insert(item.into_path());
                }
            }
        }
    }
    for plugin in plugins {
        let package = packages
            .iter()
            .find(|p| plugin.entry.mod_id.as_deref() == Some(p.info().id.as_str()))
            .ok_or("Approved native plugin is absent from the executable package plan")?;
        if !package
            .info()
            .capabilities
            .contains(&Capability::RuntimeRegisterDll)
        {
            return Err("Native service consumer lacks runtime-register-dll capability".into());
        }
        files.insert(plugin.entry.path.clone());
    }
    if services != 0 && (!issues.is_empty() || !dll_plan.issues.is_empty()) {
        return Err("Selected startup has unresolved package or DLL selections".into());
    }
    if server && services & (MAP | GRAPHICS) != 0 {
        return Err("Client map and graphics services cannot start in a server process".into());
    }
    // Include ordinary DLL-only packages as well as manifest-backed packages.
    files.extend(dll_plan.entries.iter().map(|entry| entry.path.clone()));
    files.insert(shroudforge_loader_config::paths::native_runtime_library(
        root,
    ));
    let dll_identity = mod_loader::dll_manager::load_plan_identity(&dll_plan);
    // Profiles can provide virtual Lua/package files outside the physical mod
    // directory. Bind their contents as well as the resolved manifests.
    let profiles =
        mod_loader::mod_profiles::read_profiles(root).map_err(|errors| errors.join("; "))?;
    let identity =
        serde_json::json!({"packages":manifest_identity,"dlls":dll_identity,"profiles":profiles});
    Ok((services, identity, files))
}

fn input_digest(file: &mut fs::File) -> Result<[u8; 32], String> {
    let mut hash = Sha256::new();
    std::io::copy(file, &mut hash).map_err(|e| e.to_string())?;
    Ok(hash.finalize().into())
}

impl Admission {
    fn capture(root: &Path, server: bool) -> Result<Option<Self>, String> {
        let root = canonical(root)?;
        let environment = environment(&root)?;
        let (services, identity, paths) = inspect(&environment, server, &[])?;
        if services == 0 && paths.is_empty() {
            return Ok(None);
        }
        let mods_root = canonical(&shroudforge_loader_config::paths::mods_dir(&root))?;
        let mut inputs = Vec::new();
        for path in paths {
            let path = canonical(&path)?;
            if !path.starts_with(&root) && !path.starts_with(&mods_root) {
                return Err(
                    "Startup input escapes the installation and configured mod directory".into(),
                );
            }
            let mut options = fs::OpenOptions::new();
            options.read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.share_mode(1);
            }
            let mut lease = options
                .open(&path)
                .map_err(|e| format!("Could not retain startup input {}: {e}", path.display()))?;
            inputs.push(Input {
                path,
                digest: input_digest(&mut lease)?,
                _lease: lease,
            });
        }
        let admitted = Self {
            root,
            plan: PlanV2 {
                struct_bytes: 24,
                version: 2,
                services: services | METADATA,
                process_role: if server { 2 } else { 1 },
                opt_ins: 0,
                reserved: 0,
            },
            environment,
            identity,
            inputs,
            plugins: Vec::new(),
            phase: Phase::Admitted,
        };
        admitted.verify()?;
        Ok(Some(admitted))
    }
    fn verify(&self) -> Result<(), String> {
        let (services, identity, paths) = inspect(
            &environment(&self.root)?,
            self.plan.process_role == 2,
            &self.plugins,
        )?;
        if services | METADATA != self.plan.services || identity != self.identity {
            return Err("Selected startup composition changed; restart is required".into());
        }
        let expected: BTreeSet<_> = paths
            .iter()
            .map(|p| canonical(p))
            .collect::<Result<_, _>>()?;
        if expected != self.inputs.iter().map(|i| i.path.clone()).collect() {
            return Err("Selected startup file membership changed".into());
        }
        // Windows leases prevent mutations; this also checks non-Windows fixtures.
        for input in &self.inputs {
            let mut file = fs::File::open(&input.path).map_err(|e| e.to_string())?;
            if input_digest(&mut file)? != input.digest {
                return Err("Selected startup input bytes changed".into());
            }
        }
        Ok(())
    }
    fn transition(&mut self, root: &Path, from: Phase, to: Phase) -> Result<(), String> {
        let result = (|| {
            if self.phase == Phase::Failed || self.phase != from || canonical(root)? != self.root {
                return Err("Selected startup phase or root differs".into());
            }
            self.verify()?;
            Ok(())
        })();
        self.phase = if result.is_ok() { to } else { Phase::Failed };
        result
    }
}

/// Called after asset preparation, before any native loading. A selected plan
/// never falls back to legacy startup after admission or native preparation fails.
pub fn prepare(root: &Path, server: bool) -> Result<(), String> {
    let Some(admission) = Admission::capture(root, server)? else {
        return crate::native_dlls::prepare_startup(root, server);
    };
    // Map preflight must see the original image before any renderer can register.
    let mut current = state()?;
    if current.is_some() {
        return Err("Selected startup was already admitted".into());
    }
    let defer = admission.plan.services & MAP != 0;
    *current = Some(admission);
    if defer {
        return Ok(());
    }
    load_libraries(root, current, Phase::Admitted)
}

/// Called while the entry thread is still parked, after native preparation.
pub fn load_deferred_libraries(root: &Path) -> Result<(), String> {
    load_libraries(root, state()?, Phase::Taken)
}

fn load_libraries(
    root: &Path,
    mut current: MutexGuard<'_, Option<Admission>>,
    next: Phase,
) -> Result<(), String> {
    let admission = current.as_mut().ok_or("No admitted startup")?;
    if next == Phase::Taken {
        admission.transition(root, Phase::Deferred, Phase::Loading)?;
    } else {
        admission.phase = Phase::Loading;
    }
    let server = admission.plan.process_role == 2;
    let dll_identity = admission.identity["dlls"].clone();
    drop(current);
    // Never hold the admission lock while calling package code.
    let result = crate::native_dlls::prepare_selected_startup(root, server, &dll_identity)
        .and_then(|()| crate::native_dlls::registered_native_plugins(root, server));
    let mut current = state()?;
    let admission = current.as_mut().ok_or("Startup admission is unavailable")?;
    result
        .and_then(|plugins| {
            admission.plugins = plugins;
            admission.transition(root, Phase::Loading, next)
        })
        .inspect_err(|_| admission.phase = Phase::Failed)?;
    if admission.plan.services == METADATA {
        // The ordered executor already loaded the DLLs. No provider work remains.
        *current = None;
    }
    Ok(())
}

pub fn take(root: &Path) -> Result<Option<PlanV2>, String> {
    let mut state = state()?;
    let Some(admission) = state.as_mut() else {
        return Ok(None);
    };
    let next = if admission.plan.services & MAP != 0 {
        Phase::Deferred
    } else {
        Phase::Taken
    };
    admission.transition(root, Phase::Admitted, next)?;
    Ok(Some(admission.plan))
}
pub fn commit(root: &Path, completed: u32) -> Result<(), String> {
    let mut state = state()?;
    let admission = state.as_mut().ok_or("No admitted startup")?;

    if completed != admission.plan.services {
        admission.phase = Phase::Failed;
        return Err("Native startup completed a different service mask".into());
    }
    admission.transition(root, Phase::Taken, Phase::Committed)
}
pub fn before_create(root: &Path) -> Result<Option<ModEnvironment>, String> {
    let mut state = state()?;
    let Some(admission) = state.as_mut() else {
        return Ok(None);
    };
    admission.transition(root, Phase::Committed, Phase::Creating)?;
    Ok(Some(admission.environment.clone()))
}
pub fn after_create(success: bool) -> Result<(), String> {
    let mut current = state()?;
    let Some(admission) = current.as_mut() else {
        return Ok(());
    };
    admission.phase = if success && admission.phase == Phase::Creating {
        Phase::Running
    } else {
        Phase::Failed
    };
    // Startup-only package leases no longer block runtime settings.
    admission.inputs.clear();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use shroudforge_loader_config::paths::native_runtime_library;
    use std::io::Read;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new(capabilities: &[&str]) -> Self {
            let root =
                std::env::temp_dir().join(format!("sf-selected-startup-{}", uuid::Uuid::new_v4()));
            let package = root.join("mods/probe");
            fs::create_dir_all(&package).unwrap();
            fs::create_dir_all(root.join("shroudforge")).unwrap();
            fs::write(
                native_runtime_library(&root),
                b"inert fixture; never loaded",
            )
            .unwrap();
            fs::write(
                package.join("mod.json"),
                serde_json::to_vec(&serde_json::json!({
                    "id":"probe","name":"Probe","version":"1.0.0","capabilities":capabilities
                }))
                .unwrap(),
            )
            .unwrap();
            fs::write(
                package.join("extended.mod.json"),
                br#"{"schemaVersion":1,"enabled":true,"targets":["client"]}"#,
            )
            .unwrap();
            Self(root)
        }

        fn select_dll(&self, directory: &str, path: &str) {
            let mut config = shroudforge_loader_config::config::read_loader_defaults().unwrap();
            config["modules"]["dllManager"]["enabled"] = true.into();
            config["modules"]["dllManager"]["profiles"] = serde_json::json!([{
                "id":"fixture-native-plugin",
                "packageDirectory":directory,
                "name":"Fixture native plugin",
                "target":"client",
                "enabled":true,
                "approved":true,
                "files":[{"path":path,"mode":"library"}]
            }]);
            let config_path = shroudforge_loader_config::paths::loader_config(&self.0);
            fs::create_dir_all(config_path.parent().unwrap()).unwrap();
            fs::write(config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn selected_startup_uses_actual_package_demand_and_refuses_changed_inputs() {
        let legacy = Fixture::new(&["runtime"]);
        assert!(Admission::capture(&legacy.0, false).unwrap().is_none());
        let fixture = Fixture::new(&["runtime-map", "runtime-overlay"]);
        let config = fixture.0.join("mods/probe/config.ini");
        let log = fixture.0.join("mods/probe/runtime.log");
        fs::write(&config, b"[Settings]\nValue=1\n").unwrap();
        fs::write(&log, b"old log").unwrap();
        let mut admission = Admission::capture(&fixture.0, false).unwrap().unwrap();
        let runtime = canonical(&native_runtime_library(&fixture.0)).unwrap();
        assert!(admission.inputs.iter().any(|input| input.path == runtime));
        // Existing mod-owned outputs remain writable before initialization.
        fs::write(&config, b"[Settings]\nValue=2\n").unwrap();
        fs::write(&log, b"initialized").unwrap();
        fs::write(
            fixture.0.join("mods/probe/extended.mod.json"),
            b"{ \"schemaVersion\":1, \"enabled\":true, \"targets\":[\"client\"] }\n",
        )
        .unwrap();
        assert_eq!(admission.plan.services, METADATA | MAP | GRAPHICS);
        assert!(
            admission
                .transition(&fixture.0, Phase::Admitted, Phase::Taken)
                .is_ok()
        );
        fs::write(fixture.0.join("mods/probe/new.lua"), b"return nil").unwrap();
        assert!(
            admission
                .transition(&fixture.0, Phase::Taken, Phase::Committed)
                .is_err()
        );
        assert_eq!(admission.phase, Phase::Failed);
        assert!(
            admission
                .transition(&fixture.0, Phase::Failed, Phase::Committed)
                .is_err()
        );
        let fixture = Fixture::new(&["runtime-map"]);
        let mut admission = Admission::capture(&fixture.0, false).unwrap().unwrap();
        let profiles = shroudforge_loader_config::paths::mod_profiles_dir(&fixture.0);
        fs::create_dir_all(&profiles).unwrap();
        fs::write(
            profiles.join("probe.json"),
            br#"{
            "schemaVersion":1,"id":"probe","packageDirectory":"probe","name":"Probe",
            "packageFiles":{"src/mod.lua":"return {}"}
        }"#,
        )
        .unwrap();
        assert!(
            admission
                .transition(&fixture.0, Phase::Admitted, Phase::Taken)
                .is_err()
        );
    }

    #[test]
    fn obsolete_ini_services_cannot_request_map_or_graphics_preparation() {
        let fixture = Fixture::new(&["runtime", "runtime-register-dll"]);
        let package = fixture.0.join("mods/probe");
        fs::write(package.join("probe.dll"), b"inert fixture; never loaded").unwrap();
        fs::write(package.join("native-plugin.ini"),
            b"[Plugin]\nDll=probe.dll\nLifecycle=shroudforge-v1\nServices=shroudforge.map,shroudforge.overlay\n"
        ).unwrap();
        fixture.select_dll("probe", "probe.dll");
        assert_eq!(
            Admission::capture(&fixture.0, false)
                .unwrap()
                .unwrap()
                .plan
                .services,
            METADATA
        );
    }

    #[test]
    fn native_map_and_graphics_demand_comes_from_the_existing_manifest_plan() {
        let fixture = Fixture::new(&[
            "runtime",
            "runtime-register-dll",
            "runtime-map",
            "runtime-overlay",
        ]);
        let pack = fixture.0.join("mods/sample");
        let package = pack.join("mods/probe");
        fs::create_dir_all(package.parent().unwrap()).unwrap();
        fs::rename(fixture.0.join("mods/probe"), &package).unwrap();
        fs::write(pack.join("modpack.json"), br#"{"id":"sample","name":"Sample","version":"1.0.0","gameVersions":["1"],"mods":[{"path":"mods/probe"}]}"#).unwrap();
        // A standalone folder with the same name must not receive the registration.
        fs::create_dir(fixture.0.join("mods/probe")).unwrap();
        fs::write(package.join("probe.dll"), b"inert fixture; never loaded").unwrap();
        fs::write(
            package.join("native-plugin.ini"),
            b"[Plugin]\nDll=probe.dll\nLifecycle=shroudforge-v1\n",
        )
        .unwrap();
        fixture.select_dll("pack:sample:probe", "probe.dll");
        let mut admission = Admission::capture(&fixture.0, false).unwrap().unwrap();
        assert_eq!(admission.plan.services, METADATA | MAP | GRAPHICS);
        let owner = admission.environment.mod_registry().get("probe").unwrap();
        assert_eq!(owner.dll_directory(), "pack:sample:probe");
        let path =
            mod_loader::dll_manager::resolve_package_directory(&fixture.0, owner.dll_directory())
                .unwrap();
        assert_eq!(path, package);
        // The obsolete INI field has no second identity or demand authority.
        fs::write(package.join("native-plugin.ini"),
            b"[Plugin]\nDll=probe.dll\nLifecycle=shroudforge-v1\nServices=unknown,shroudforge.overlay\n"
        ).unwrap();
        admission
            .transition(&fixture.0, Phase::Admitted, Phase::Taken)
            .unwrap();
    }

    #[test]
    fn package_sdk_cannot_request_a_second_preentry_lifecycle() {
        unsafe extern "C" fn factory(
            _: u32,
            _: u32,
            _: *mut crate::session::SFNativePluginV1,
        ) -> i32 {
            panic!("reserved slot must never invoke a factory")
        }
        let fixture = Fixture::new(&["runtime", "runtime-register-dll"]);
        let package = fixture.0.join("mods/probe");
        let record = crate::native_bridge::open_host("probe", &package).unwrap();
        let host = record.host();
        assert_eq!(
            unsafe { ((*host).reserved_preentry_registration)(host, Some(factory)) },
            0
        );
        assert!(
            crate::native_bridge::close_registration(record, true)
                .lifecycle_factory
                .is_none()
        );
        let env = environment(&fixture.0).unwrap();
        assert_eq!(inspect(&env, false, &[]).unwrap().0, 0);
    }

    #[test]
    fn ini_lifecycle_cannot_request_preentry_preparation() {
        let fixture = Fixture::new(&["runtime-register-dll"]);
        let package = fixture.0.join("mods/probe");
        fs::write(
            package.join("native-plugin.ini"),
            b"[Plugin]\nEnabled=true\nDll=probe.dll\nLifecycle=shroudforge-v2\n",
        )
        .unwrap();
        fs::write(package.join("probe.dll"), b"inert fixture; never loaded").unwrap();
        fixture.select_dll("probe", "probe.dll");

        let admission = Admission::capture(&fixture.0, false).unwrap().unwrap();
        assert_eq!(admission.plan.services, METADATA);
        assert_eq!(admission.plan.process_role, 1);
    }

    #[test]
    fn startup_rejects_wrong_root_and_phase_but_retains_ordinary_dll_inputs() {
        let fixture = Fixture::new(&["runtime-map"]);
        let other = Fixture::new(&["runtime-map"]);
        for (root, from) in [(&other.0, Phase::Admitted), (&fixture.0, Phase::Committed)] {
            let mut admission = Admission::capture(&fixture.0, false).unwrap().unwrap();
            assert!(admission.transition(root, from, Phase::Creating).is_err());
        }
        let ordinary = fixture.0.join("mods/ordinary");
        fs::create_dir_all(&ordinary).unwrap();
        fs::write(
            ordinary.join("native-plugin.ini"),
            b"[Plugin]\nEnabled=true\nDll=original.dll\n",
        )
        .unwrap();
        fs::write(ordinary.join("original.dll"), b"must never execute").unwrap();
        let plan = mod_loader::dll_manager::resolve_load_plan(&fixture.0, false);
        assert_eq!(plan.entries.len(), 1);
        assert!(plan.issues.is_empty());
        let admission = Admission::capture(&fixture.0, false).unwrap().unwrap();
        assert!(
            admission
                .inputs
                .iter()
                .any(|input| input.path == canonical(&ordinary.join("original.dll")).unwrap())
        );
        drop(admission);
        // Without a runtime DLL capability or other early demand, an ordinary
        // DLL retains the normal route without additional admission.
        let manifest = fixture.0.join("mods/probe/mod.json");
        fs::write(
            manifest,
            br#"{"id":"probe","name":"Probe","version":"1.0.0","capabilities":["runtime"]}"#,
        )
        .unwrap();
        assert!(Admission::capture(&fixture.0, false).unwrap().is_none());
    }

    #[test]
    fn startup_retains_configured_external_mod_inputs_and_rejects_retargeting() {
        let installation = Fixture::new(&[]);
        let external = Fixture::new(&["runtime-map"]);
        let mut config = shroudforge_loader_config::config::read_loader_defaults().unwrap();
        config["paths"]["mods"] = external
            .0
            .join("mods")
            .to_string_lossy()
            .into_owned()
            .into();
        let config_path = shroudforge_loader_config::paths::loader_config(&installation.0);
        fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        let mut admission = Admission::capture(&installation.0, false).unwrap().unwrap();
        let manifest = canonical(&external.0.join("mods/probe/mod.json")).unwrap();
        assert!(admission.inputs.iter().any(|input| input.path == manifest));
        assert!(!manifest.starts_with(&admission.root));
        admission
            .transition(&installation.0, Phase::Admitted, Phase::Taken)
            .unwrap();
        config["paths"]["mods"] = serde_json::Value::Null;
        fs::write(config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        assert!(
            admission
                .transition(&installation.0, Phase::Taken, Phase::Committed)
                .is_err()
        );
    }

    #[test]
    fn removed_capability_cannot_enter_the_executable_package_plan() {
        let fixture = Fixture::new(&["runtime-first-person"]);
        let env = environment(&fixture.0).unwrap();
        assert!(!env.mod_registry().contains_key("probe"));
        assert!(env.plan(false, crate::API_VERSION).is_empty());
    }

    #[test]
    fn selected_startup_public_sequence_commits_once_before_create_without_loading_code() {
        let fixture = Fixture::new(&[]);
        let profiles = shroudforge_loader_config::paths::mod_profiles_dir(&fixture.0);
        fs::create_dir_all(&profiles).unwrap();
        fs::write(
            profiles.join("probe.json"),
            br#"{
            "schemaVersion":1,"id":"probe","packageDirectory":"probe","name":"Probe",
            "modJson":{"capabilities":["runtime-map"]},
            "packageFiles":{"src/mod.lua":"return {}"}
        }"#,
        )
        .unwrap();
        prepare(&fixture.0, false).unwrap();
        let plan = take(&fixture.0).unwrap().unwrap();
        assert_eq!(plan.services, METADATA | MAP);
        assert!(commit(&fixture.0, plan.services).is_err());
        assert!(load_deferred_libraries(&fixture.0).is_err());
        *state().unwrap() = None;

        prepare(&fixture.0, false).unwrap();
        assert_eq!(take(&fixture.0).unwrap().unwrap(), plan);
        load_deferred_libraries(&fixture.0).unwrap();
        commit(&fixture.0, plan.services).unwrap();
        let env = before_create(&fixture.0).unwrap().unwrap();
        assert!(env.mod_registry().contains_key("probe"));
        let mut script = String::new();
        env.mod_registry()["probe"]
            .fs()
            .read_file("src/mod.lua")
            .unwrap()
            .read_to_string(&mut script)
            .unwrap();
        assert_eq!(script, "return {}");
        after_create(true).unwrap();
        assert!(before_create(&fixture.0).is_err());
        assert!(take(&fixture.0).is_err());
        // Clear only this test-owned singleton; ordinary DLL executor was never started.
        *state().unwrap() = None;
    }
}
