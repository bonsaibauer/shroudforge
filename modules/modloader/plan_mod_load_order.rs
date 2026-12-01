#[cfg(test)]
use std::fs;
use std::{collections::HashSet, sync::Arc};

use crate::{
    ModEnvironmentErrorReport, ModRegistry,
    alias::{Path, PathBuf},
};

struct ModEnvironmentInner {
    game_dir: PathBuf,
    cache_dir: PathBuf,
    mods_dir: PathBuf,

    registry: ModRegistry,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModPlanIssue {
    pub mod_id: String,
    pub code: String,
    pub detail: String,
}

impl ModPlanIssue {
    fn new(mod_id: &str, detail: String) -> Self {
        let lower = detail.to_ascii_lowercase();
        let code = if lower.contains("missing ") {
            "missing-dependency"
        } else if lower.contains("disabled dependency") {
            "dependency-disabled"
        } else if lower.contains("incompatible") {
            "dependency-version"
        } else if lower.contains("dependency cycle") {
            "dependency-cycle"
        } else if lower.contains("wrong process target") {
            "wrong-target"
        } else {
            "conflict-or-plan-error"
        };
        Self {
            mod_id: mod_id.into(),
            code: code.into(),
            detail,
        }
    }
}

impl std::fmt::Display for ModPlanIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.mod_id, self.detail)
    }
}

#[derive(Clone)]
pub struct ModEnvironment {
    inner: Arc<ModEnvironmentInner>,
}

impl ModEnvironment {
    pub fn load(game_dir: impl AsRef<Path>) -> Result<Self, ModEnvironmentErrorReport> {
        let game_dir = game_dir.as_ref().to_path_buf();
        let cache_dir = PathBuf::from_path_buf(shroudforge_loader_config::paths::cache_dir(
            game_dir.as_std_path(),
        ))
        .expect("a UTF-8 game path joined with fixed loader paths remains UTF-8");
        let mods_dir = PathBuf::from_path_buf(shroudforge_loader_config::paths::mods_dir(
            game_dir.as_std_path(),
        ))
        .expect("a UTF-8 game path joined with fixed loader paths remains UTF-8");
        let registry = match ModRegistry::load(&mods_dir, &game_dir) {
            Ok(registry) => registry,
            Err(report) if report.error.is_none() => {
                for error in &report.mods {
                    tracing::error!(path = %error.path, error = %error.error, "Mod rejected");
                }
                report.mod_registry
            }
            Err(report) => return Err(report),
        };
        Ok(Self {
            inner: Arc::new(ModEnvironmentInner {
                game_dir,
                cache_dir,
                mods_dir,
                registry,
            }),
        })
    }

    pub fn game_dir(&self) -> &Path {
        &self.inner.game_dir
    }

    pub fn cache_dir(&self) -> &Path {
        &self.inner.cache_dir
    }

    pub fn mods_dir(&self) -> &Path {
        &self.inner.mods_dir
    }

    pub fn mod_registry(&self) -> &ModRegistry {
        &self.inner.registry
    }

    pub fn is_mod_enabled(&self, id: &str) -> bool {
        self.inner
            .registry
            .get(id)
            .is_some_and(|item| item.info().enabled)
    }

    pub fn enabled_mods(&self) -> impl Iterator<Item = &crate::Mod> {
        self.inner
            .registry
            .values()
            .filter(|r#mod| r#mod.info().enabled)
    }

    /// Shared dependency and target plan for asset execution and live mods.
    pub fn plan(&self, is_server: bool, api_version: &str) -> Vec<&crate::Mod> {
        self.plan_report(is_server, api_version).0
    }

    pub fn plan_report(
        &self,
        is_server: bool,
        api_version: &str,
    ) -> (Vec<&crate::Mod>, Vec<String>) {
        let (plan, issues) = self.plan_report_detailed(is_server, api_version);
        (
            plan,
            issues.into_iter().map(|issue| issue.to_string()).collect(),
        )
    }

    /// Return the executable plan and per-mod reasons without logging. Status
    /// callers may invoke this repeatedly, so diagnostics belong to the actual
    /// startup path rather than plan calculation.
    pub fn plan_report_detailed(
        &self,
        is_server: bool,
        api_version: &str,
    ) -> (Vec<&crate::Mod>, Vec<ModPlanIssue>) {
        self.plan_report_inner(is_server, api_version, false)
    }

    /// Build the live runtime's candidate plan, including disabled mods so their
    /// callbacks can be activated later without restarting the game.
    pub fn runtime_plan_report(
        &self,
        is_server: bool,
        api_version: &str,
    ) -> (Vec<&crate::Mod>, Vec<String>) {
        let (plan, issues) = self.runtime_plan_report_detailed(is_server, api_version);
        (
            plan,
            issues.into_iter().map(|issue| issue.to_string()).collect(),
        )
    }

    /// Runtime candidate plan. Disabled packages stay available for live
    /// activation; callers must separately check whether their dependencies
    /// are active before invoking lifecycle callbacks.
    pub fn runtime_plan_report_detailed(
        &self,
        is_server: bool,
        api_version: &str,
    ) -> (Vec<&crate::Mod>, Vec<ModPlanIssue>) {
        let (mut plan, issues) = self.plan_report_inner(is_server, api_version, true);

        // Asset-only and export-only mods have already run in the pregame
        // phase. Do not build live Lua environments for them; the in-game
        // runner only activates runtime-capable mods and their dependencies.
        let mut runtime_ids: HashSet<String> = plan
            .iter()
            .filter(|item| {
                item.info()
                    .capabilities
                    .iter()
                    .any(|capability| capability.requires_runtime())
            })
            .map(|item| item.info().id.clone())
            .collect();
        loop {
            let before = runtime_ids.len();
            for item in &plan {
                if !runtime_ids.contains(&item.info().id) {
                    continue;
                }
                for dependency in &item.info().dependencies {
                    if plan
                        .iter()
                        .any(|candidate| candidate.info().id == dependency.id)
                    {
                        runtime_ids.insert(dependency.id.clone());
                    }
                }
            }
            if runtime_ids.len() == before {
                break;
            }
        }
        plan.retain(|item| runtime_ids.contains(&item.info().id));
        (plan, issues)
    }

    fn plan_report_inner(
        &self,
        is_server: bool,
        api_version: &str,
        include_disabled: bool,
    ) -> (Vec<&crate::Mod>, Vec<ModPlanIssue>) {
        let blocked = match crate::compatibility::conflicts(self) {
            Ok(blocked) => blocked,
            Err(error) => {
                return (
                    Vec::new(),
                    vec![ModPlanIssue {
                        mod_id: "__loader__".into(),
                        code: "compatibility-rules".into(),
                        detail: format!("compatibility rules: {error}"),
                    }],
                );
            }
        };
        fn visit<'a>(
            env: &'a ModEnvironment,
            blocked: &std::collections::HashMap<String, String>,
            id: &str,
            server: bool,
            include_disabled: bool,
            version: &semver::Version,
            release: Option<&semver::Version>,
            visiting: &mut HashSet<String>,
            done: &mut HashSet<String>,
            order: &mut Vec<&'a crate::Mod>,
        ) -> Result<(), String> {
            if let Some(reason) = blocked.get(id) {
                return Err(format!("{id}: {reason}"));
            }
            if done.contains(id) {
                return Ok(());
            }
            if !visiting.insert(id.into()) {
                return Err(format!("dependency cycle: {id}"));
            }
            let item = env
                .mod_registry()
                .get(id)
                .ok_or_else(|| format!("missing dependency: {id}"))?;
            if !include_disabled && !env.is_mod_enabled(id) {
                return Err(format!("disabled dependency: {id}"));
            }
            if !item.info().target.supports_process(server) {
                return Err(format!("{id}: wrong process target"));
            }
            for dependency in &item.info().dependencies {
                if dependency.id == crate::SHROUDFORGE_RELEASE_DEPENDENCY {
                    match release {
                        Some(release) if dependency.version.matches(release) => {}
                        Some(release) => {
                            return Err(format!(
                                "{id}: incompatible ShroudForge {release}, requires {}",
                                dependency.version
                            ));
                        }
                        None => {
                            return Err(format!(
                                "{id}: incompatible ShroudForge release (unknown), requires {}",
                                dependency.version
                            ));
                        }
                    }
                    continue;
                }
                if dependency.id == "shroudforge-api" {
                    if !dependency.version.matches(version) {
                        return Err(format!("{id}: incompatible API dependency"));
                    }
                    continue;
                }
                let candidate = env.mod_registry().get(&dependency.id);
                if dependency.optional.unwrap_or(false)
                    && (candidate.is_none()
                        || (!include_disabled && !env.is_mod_enabled(&dependency.id)))
                {
                    continue;
                }
                let candidate =
                    candidate.ok_or_else(|| format!("{id}: missing {}", dependency.id))?;
                if !dependency.version.matches(&candidate.info().version) {
                    return Err(format!("{id}: incompatible {}", dependency.id));
                }
                visit(
                    env,
                    blocked,
                    &dependency.id,
                    server,
                    include_disabled,
                    version,
                    release,
                    visiting,
                    done,
                    order,
                )?;
            }
            visiting.remove(id);
            done.insert(id.into());
            order.push(item);
            Ok(())
        }
        let version = semver::Version::parse(api_version).expect("API version is semver");
        let release = crate::installed_release(self.game_dir().as_std_path());
        let mut ids: Vec<_> = if include_disabled {
            self.mod_registry()
                .values()
                .map(|item| item.info().id.clone())
                .collect()
        } else {
            self.enabled_mods()
                .map(|item| item.info().id.clone())
                .collect()
        };
        ids.sort();
        let mut done = HashSet::new();
        let mut order = Vec::new();
        let mut errors = Vec::new();
        for id in ids {
            // A package for the other process is installed correctly; it simply
            // has no work in this process. Keep target mismatches as errors when
            // reached through a dependency of an applicable root mod.
            if self
                .mod_registry()
                .get(&id)
                .is_some_and(|item| !item.info().target.supports_process(is_server))
            {
                continue;
            }
            if let Err(error) = visit(
                self,
                &blocked,
                &id,
                is_server,
                include_disabled,
                &version,
                release.as_ref(),
                &mut HashSet::new(),
                &mut done,
                &mut order,
            ) {
                errors.push(ModPlanIssue::new(&id, error));
            }
        }
        (order, errors)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn a_mod_requires_a_shroudforge_release() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("shroudforge-release-plan-{suffix}"));
        fs::create_dir_all(shroudforge_loader_config::paths::config_dir(&root)).unwrap();
        fs::write(
            shroudforge_loader_config::paths::config_dir(&root).join("modloader-config.json"),
            br#"{"schemaVersion":1,"logging":{"minimumLevel":"INFO"},"modules":{}}"#,
        )
        .unwrap();
        fs::write(
            shroudforge_loader_config::paths::version_file(&root),
            br#"{"version":"1.8.1"}"#,
        )
        .unwrap();
        for (id, requirement) in [("mod.current", ">=1.8.1"), ("mod.future", ">=1.9.0")] {
            let package = shroudforge_loader_config::paths::mods_dir(&root).join(id);
            fs::create_dir_all(package.join("src")).unwrap();
            fs::write(
                package.join("mod.json"),
                serde_json::to_vec(&serde_json::json!({
                    "id": id,
                    "name": id,
                    "version": "1.0.0",
                    "dependencies": [{"id": "shroudforge", "version": requirement}],
                }))
                .unwrap(),
            )
            .unwrap();
            fs::write(
                package.join("extended.mod.json"),
                br#"{"schemaVersion":1,"enabled":true}"#,
            )
            .unwrap();
            fs::write(package.join("src/mod.lua"), "return {}\n").unwrap();
        }

        let environment = ModEnvironment::load(root.to_str().unwrap()).unwrap();
        let (plan, issues) = environment.plan_report_detailed(false, "1.0.0");
        assert!(plan.iter().any(|item| item.info().id == "mod.current"));
        assert!(!plan.iter().any(|item| item.info().id == "mod.future"));
        let issue = issues.iter().find(|issue| issue.mod_id == "mod.future").unwrap();
        assert_eq!(issue.code, "dependency-version");
        assert!(
            issue
                .detail
                .contains("incompatible ShroudForge 1.8.1, requires >=1.9.0"),
            "{}",
            issue.detail
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn disabled_mods_remain_installed_but_are_not_enabled() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("shroudforge-enabled-mods-{suffix}"));
        let package = shroudforge_loader_config::paths::mods_dir(&root).join("example");
        fs::create_dir_all(&package).unwrap();
        fs::create_dir_all(shroudforge_loader_config::paths::config_dir(&root)).unwrap();
        fs::write(
            package.join("mod.json"),
            serde_json::to_vec(&serde_json::json!({
                "id": "mod.example",
                "name": "Example",
                "version": "1.0.0",
                "dependencies": [],
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            package.join("extended.mod.json"),
            br#"{"schemaVersion":1,"enabled":false}"#,
        )
        .unwrap();
        fs::create_dir_all(package.join("src")).unwrap();
        fs::write(package.join("src/mod.lua"), "return {}\n").unwrap();
        fs::write(
            shroudforge_loader_config::paths::config_dir(&root).join("modloader-config.json"),
            br#"{"schemaVersion":1,"logging":{"minimumLevel":"INFO"},"modules":{}}"#,
        )
        .unwrap();

        let environment = ModEnvironment::load(root.to_str().unwrap()).unwrap();
        assert!(environment.mod_registry().contains_key("mod.example"));
        assert!(!environment.is_mod_enabled("mod.example"));
        assert_eq!(environment.enabled_mods().count(), 0);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn client_only_root_mod_is_skipped_without_a_server_plan_error() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("shroudforge-target-plan-{suffix}"));
        let package = shroudforge_loader_config::paths::mods_dir(&root).join("client-only");
        fs::create_dir_all(package.join("src")).unwrap();
        fs::create_dir_all(shroudforge_loader_config::paths::config_dir(&root)).unwrap();
        fs::write(
            package.join("mod.json"),
            br#"{"id":"client-only","name":"Client only","version":"1.0.0","dependencies":[],"capabilities":["runtime"]}"#,
        )
        .unwrap();
        fs::write(
            package.join("extended.mod.json"),
            br#"{"schemaVersion":1,"enabled":true,"targets":["client"]}"#,
        )
        .unwrap();
        fs::write(package.join("src/mod.lua"), "return {}\n").unwrap();
        fs::write(
            shroudforge_loader_config::paths::config_dir(&root).join("modloader-config.json"),
            br#"{"schemaVersion":1,"logging":{"minimumLevel":"INFO"},"modules":{}}"#,
        )
        .unwrap();

        let environment = ModEnvironment::load(root.to_str().unwrap()).unwrap();
        let (plan, issues) = environment.runtime_plan_report_detailed(true, "1.0.0");
        assert!(plan.is_empty());
        assert!(issues.is_empty());

        fs::remove_dir_all(root).unwrap();
    }
}
