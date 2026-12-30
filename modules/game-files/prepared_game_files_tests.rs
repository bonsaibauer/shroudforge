use super::*;
use std::path::PathBuf;

struct Game {
    _temp: TempDir,
    root: PathBuf,
    exports: PathBuf,
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A game folder after a pass, with the export folder of a player's report: pregame exporters
/// wrote flat files at the export folder's top (XHL Area Harvest, Auto Loot Plus) and a folder
/// of their own (Unified EML Tweaks: `unified-tweaks/`); runtime mods write beside them while
/// the game runs (Unified Tweaks Live: `unified-tweaks-live/`, World Editor, a native DLL).
fn game() -> Game {
    let base = std::env::temp_dir().join(format!("sf-prepared-{}", uuid::Uuid::new_v4()));
    let root = base.join("steamapps/common/Enshrouded");
    fs::create_dir_all(&root).unwrap();
    fs::write(
        base.join("steamapps/appmanifest_1203620.acf"),
        "\"AppState\"\n{\n\t\"appid\"\t\t\"1203620\"\n\t\"buildid\"\t\t\"26430625\"\n}\n",
    )
    .unwrap();
    fs::write(root.join("enshrouded.kfc"), b"patched header").unwrap();
    fs::write(
        root.join("enshrouded.kfc_resources"),
        vec![7u8; 3 * EDGE as usize],
    )
    .unwrap();
    fs::write(root.join("enshrouded.kfc.bak"), b"original header").unwrap();
    fs::write(
        root.join("enshrouded.kfc_resources.bak"),
        b"original resources",
    )
    .unwrap();
    let exports = root.join("shroudforge/exports");
    fs::create_dir_all(exports.join("unified-tweaks")).unwrap();
    fs::create_dir_all(exports.join("unified-tweaks-live")).unwrap();
    fs::write(
        exports.join("xhl-area-harvest-family-manifest.tsv"),
        b"family\trows",
    )
    .unwrap();
    fs::write(
        exports.join("auto-loot-plus-report.txt"),
        b"boss:field\tlabel",
    )
    .unwrap();
    fs::write(exports.join("unified-tweaks/ut-reference.txt"), b"UTREF 1").unwrap();
    fs::write(
        exports.join("unified-tweaks/user-settings.json"),
        b"{\"a\":1}",
    )
    .unwrap();
    fs::write(exports.join("unified-tweaks-live/level-limit.txt"), b"25").unwrap();
    Game {
        _temp: TempDir(base),
        root,
        exports,
    }
}

/// What the pregame exporters did in that pass: wrote three files, read one, looked for one
/// that was not there, listed their own folder.
fn pass_touches() -> ExportTouches {
    let touches = ExportTouches::default();
    touches.path("xhl-area-harvest-family-manifest.tsv");
    touches.path("auto-loot-plus-report.txt");
    touches.path("unified-tweaks/ut-reference.txt");
    touches.path("unified-tweaks/user-settings.json");
    touches.path("unified-tweaks/settings-last-launch.json");
    touches.listing("unified-tweaks");
    touches
}

fn inputs<'a>(fingerprint: &'a str, exporters: Option<&'a Path>) -> PassInputs<'a> {
    PassInputs {
        fingerprint,
        exports_enabled: true,
        exporters,
    }
}

fn none() -> ExportTouches {
    ExportTouches::default()
}

/// Rewrites a file with the same length and puts its last-write time back: only the hash can
/// tell.
fn rewrite_keeping_time(path: &Path, bytes: &[u8]) {
    let time = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, bytes).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

fn later(path: &Path) {
    let time = fs::metadata(path).unwrap().modified().unwrap() + std::time::Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

/// What runtime mods write into the export folder while the game runs, none of it through the
/// pregame pass: new flat files at the top, files in their own folders (new and existing), a
/// native DLL's folder, World Editor's state, diagnostics.
fn play_a_session(g: &Game, session: u32) {
    let e = &g.exports;
    fs::write(
        e.join("unified-tweaks-live/level-limit.txt"),
        format!("{}", 25 + session),
    )
    .unwrap();
    fs::write(
        e.join("unified-tweaks-live/enemy-scale.txt"),
        format!("scale {session}"),
    )
    .unwrap();
    fs::create_dir_all(e.join("weapon_holster")).unwrap();
    fs::write(
        e.join("weapon_holster/start.txt"),
        format!("start {session}"),
    )
    .unwrap();
    fs::create_dir_all(e.join("world-editor/blueprints")).unwrap();
    fs::write(
        e.join("world-editor/editor-state.txt"),
        format!("state {session}"),
    )
    .unwrap();
    fs::write(e.join(format!("runtime-counter-{session}.txt")), b"x").unwrap();
    fs::create_dir_all(e.join("diagnostics")).unwrap();
    fs::write(e.join("diagnostics/capture.runtime"), format!("{session}")).unwrap();
}

#[test]
fn an_unchanged_game_folder_matches_the_record() {
    let g = game();
    let exports = g.exports.clone();
    record(
        &g.root,
        "enshrouded",
        &inputs("f1", Some(&exports)),
        &pass_touches(),
    )
    .unwrap();
    assert_eq!(
        current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
        Ok(())
    );
    let recorded = read_stamp(&g.root);
    assert_eq!(recorded["build"], "26430625");
    assert_eq!(recorded["scheme"], SCHEME);
}

#[test]
fn no_record_or_a_forgotten_record_means_apply() {
    let g = game();
    assert!(current(&g.root, "enshrouded", &inputs("f1", None)).is_err());
    record(&g.root, "enshrouded", &inputs("f1", None), &none()).unwrap();
    forget(&g.root, "enshrouded").unwrap();
    assert!(current(&g.root, "enshrouded", &inputs("f1", None)).is_err());
    forget(&g.root, "enshrouded").unwrap();
}

/// The player's case: runtime mods' writes into the export folder are no reason for a pass.
#[test]
fn runtime_writes_under_exports_by_other_mods_do_not_count() {
    let g = game();
    let exports = g.exports.clone();
    record(
        &g.root,
        "enshrouded",
        &inputs("f1", Some(&exports)),
        &pass_touches(),
    )
    .unwrap();
    play_a_session(&g, 1);
    // a runtime mod's folder that was there at the pass, its file touched again
    later(&g.exports.join("unified-tweaks-live/level-limit.txt"));
    assert_eq!(
        current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
        Ok(()),
        "runtime writes outside what the pregame pass used"
    );
}

/// Each start checks the record and, when it holds, leaves it as it is; sessions in between
/// write into the export folder. Three starts, one pass.
#[test]
fn the_record_stays_current_across_starts_with_sessions_between() {
    let g = game();
    let exports = g.exports.clone();
    record(
        &g.root,
        "enshrouded",
        &inputs("f1", Some(&exports)),
        &pass_touches(),
    )
    .unwrap();
    let written = read_stamp(&g.root);
    for session in 1..=3 {
        play_a_session(&g, session);
        assert_eq!(
            current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
            Ok(()),
            "start {} after session {session}",
            session + 1
        );
        assert!(
            read_stamp(&g.root) == written,
            "a check never rewrites the record"
        );
    }
}

/// What the pregame exporters wrote, read or looked for, changed or deleted, means a pass.
#[test]
fn an_exporters_own_output_changed_or_deleted_counts() {
    type Change = fn(&Game);
    let changes: [(&str, Change); 9] = [
        ("a flat output rewritten", |g| {
            fs::write(
                g.exports.join("xhl-area-harvest-family-manifest.tsv"),
                b"other rows",
            )
            .unwrap()
        }),
        ("a flat output deleted", |g| {
            fs::remove_file(g.exports.join("auto-loot-plus-report.txt")).unwrap()
        }),
        ("an output rewritten with the same length and time", |g| {
            rewrite_keeping_time(
                &g.exports.join("unified-tweaks/ut-reference.txt"),
                b"UTREF 2",
            )
        }),
        ("an output in the exporter's folder deleted", |g| {
            fs::remove_file(g.exports.join("unified-tweaks/ut-reference.txt")).unwrap()
        }),
        ("a file the pass read changed", |g| {
            fs::write(
                g.exports.join("unified-tweaks/user-settings.json"),
                b"{\"a\":2}",
            )
            .unwrap()
        }),
        (
            "a file the pass looked for and did not find appeared",
            |g| {
                fs::write(
                    g.exports.join("unified-tweaks/settings-last-launch.json"),
                    b"{}",
                )
                .unwrap()
            },
        ),
        ("a file added to a folder the pass listed", |g| {
            fs::write(g.exports.join("unified-tweaks/new.txt"), b"x").unwrap()
        }),
        ("an output replaced by a folder", |g| {
            fs::remove_file(g.exports.join("auto-loot-plus-report.txt")).unwrap();
            fs::create_dir(g.exports.join("auto-loot-plus-report.txt")).unwrap()
        }),
        ("the whole export folder deleted", |g| {
            fs::remove_dir_all(&g.exports).unwrap()
        }),
    ];
    for (what, change) in changes {
        let g = game();
        let exports = g.exports.clone();
        record(
            &g.root,
            "enshrouded",
            &inputs("f1", Some(&exports)),
            &pass_touches(),
        )
        .unwrap();
        play_a_session(&g, 1);
        assert_eq!(
            current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
            Ok(())
        );
        change(&g);
        let result = current(&g.root, "enshrouded", &inputs("f1", Some(&exports)));
        assert_eq!(
            result,
            Err("exports differs from the last pass".to_owned()),
            "{what}: must apply again"
        );
    }
}

#[test]
fn any_change_means_apply() {
    type Change = fn(&Game);
    let changes: [(&str, Change); 9] = [
        ("kfc rewritten, same length and time", |g| {
            rewrite_keeping_time(&g.root.join("enshrouded.kfc"), b"vanilla header")
        }),
        ("kfc touched", |g| later(&g.root.join("enshrouded.kfc"))),
        ("kfc removed", |g| {
            fs::remove_file(g.root.join("enshrouded.kfc")).unwrap()
        }),
        ("resources start rewritten", |g| {
            let path = g.root.join("enshrouded.kfc_resources");
            let mut bytes = fs::read(&path).unwrap();
            bytes[0] = 8;
            rewrite_keeping_time(&path, &bytes)
        }),
        ("resources replaced", |g| {
            fs::write(g.root.join("enshrouded.kfc_resources"), b"vanilla").unwrap()
        }),
        ("backup replaced", |g| {
            fs::write(g.root.join("enshrouded.kfc.bak"), b"a newer original").unwrap()
        }),
        ("resource backup moved aside", |g| {
            fs::remove_file(g.root.join("enshrouded.kfc_resources.bak")).unwrap()
        }),
        ("game build", |g| {
            let manifest = g.root.join("../../appmanifest_1203620.acf");
            let text = fs::read_to_string(&manifest)
                .unwrap()
                .replace("26430625", "26500000");
            fs::write(manifest, text).unwrap()
        }),
        ("record of another scheme", |g| {
            let mut value =
                crate::config::read_document(&g.root, crate::documents::APPLIED).unwrap();
            value["preparedFiles"]["scheme"] = json!("shroudforge-prepared 0");
            crate::config::write_document(&g.root, crate::documents::APPLIED, &value).unwrap()
        }),
    ];
    for (what, change) in changes {
        let g = game();
        let exports = g.exports.clone();
        record(
            &g.root,
            "enshrouded",
            &inputs("f1", Some(&exports)),
            &pass_touches(),
        )
        .unwrap();
        change(&g);
        assert!(
            current(&g.root, "enshrouded", &inputs("f1", Some(&exports))).is_err(),
            "{what}: must apply again"
        );
    }
}

#[test]
fn other_pass_inputs_mean_apply() {
    let g = game();
    let exports = g.exports.clone();
    record(&g.root, "enshrouded", &inputs("f1", None), &none()).unwrap();
    assert_eq!(current(&g.root, "enshrouded", &inputs("f1", None)), Ok(()));
    // another package plan or package file
    assert!(current(&g.root, "enshrouded", &inputs("f2", None)).is_err());
    // a pregame exporter now (the record has no export state)
    assert!(current(&g.root, "enshrouded", &inputs("f1", Some(&exports))).is_err());
    // exports switched off
    let off = PassInputs {
        fingerprint: "f1",
        exports_enabled: false,
        exporters: None,
    };
    assert!(current(&g.root, "enshrouded", &off).is_err());
    // the server's record is its own
    assert!(current(&g.root, "enshrouded_server", &inputs("f1", None)).is_err());
    // no pregame exporter any more (the record has an export state)
    record(
        &g.root,
        "enshrouded",
        &inputs("f1", Some(&exports)),
        &pass_touches(),
    )
    .unwrap();
    assert!(current(&g.root, "enshrouded", &inputs("f1", None)).is_err());
}

#[test]
fn exports_outside_a_pregame_exporter_pass_do_not_count() {
    let g = game();
    record(&g.root, "enshrouded", &inputs("f1", None), &none()).unwrap();
    fs::write(g.exports.join("world-editor-capture.sfbp"), b"x").unwrap();
    assert_eq!(current(&g.root, "enshrouded", &inputs("f1", None)), Ok(()));
}

/// An exporter that used nothing in the export folder records an empty state, which holds.
#[test]
fn an_exporter_pass_that_used_no_export_is_current() {
    let g = game();
    let exports = g.exports.clone();
    record(
        &g.root,
        "enshrouded",
        &inputs("f1", Some(&exports)),
        &none(),
    )
    .unwrap();
    play_a_session(&g, 1);
    fs::remove_file(g.exports.join("auto-loot-plus-report.txt")).unwrap();
    assert_eq!(
        current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
        Ok(())
    );
}

#[test]
fn touches_keep_relative_paths_inside_the_export_folder() {
    let touches = ExportTouches::default();
    touches.path("./a\\b//c.txt");
    touches.path("../outside.txt");
    touches.path("C:/outside.txt");
    touches.listing("");
    assert_eq!(
        touches.touched().into_iter().collect::<Vec<_>>(),
        vec![
            (Touch::Path, "a/b/c.txt".to_owned()),
            (Touch::Listing, String::new())
        ]
    );
}

/// A path the record cannot name (a part with `:`, such as an NTFS stream `file:stream`, which
/// ShroudForge's own path check lets through) leaves no record, so the next start runs the
/// pass: what the pass used is never left out of the record.
#[test]
fn a_path_the_record_cannot_name_leaves_no_record() {
    let g = game();
    let exports = g.exports.clone();
    let touches = pass_touches();
    touches.path("unified-tweaks/ut-reference.txt:stream");
    assert!(
        record(
            &g.root,
            "enshrouded",
            &inputs("f1", Some(&exports)),
            &touches
        )
        .is_err(),
        "a pass that used a path the record cannot name is not recorded"
    );
    assert!(current(&g.root, "enshrouded", &inputs("f1", Some(&exports))).is_err());
    // a copy of the note shares it
    let copy = touches.clone();
    let fresh = ExportTouches::default();
    fresh.path("a.txt");
    assert!(record(&g.root, "enshrouded", &inputs("f1", Some(&exports)), &copy).is_err());
    assert!(record(&g.root, "enshrouded", &inputs("f1", Some(&exports)), &fresh).is_ok());
}

/// The export API follows links (`io.read_export_to_string` and
/// `io.export_list` resolve them), so a link the pass used is known by what it leads to: a file
/// read through a link, a folder listed through a link, a listed folder's entry that is a link.
#[cfg(unix)]
#[test]
fn a_link_the_pass_used_is_known_by_what_it_leads_to() {
    use std::os::unix::fs::symlink;
    type Change = fn(&Game);
    let changes: [(&str, Change); 4] = [
        ("the file a link the pass read leads to changed", |g| {
            fs::write(
                g.exports.join("unified-tweaks/user-settings.json"),
                b"{\"a\":2}",
            )
            .unwrap()
        }),
        ("a file added to the folder a listed link leads to", |g| {
            fs::write(g.exports.join("unified-tweaks/new.txt"), b"x").unwrap()
        }),
        ("an entry of a listed folder links elsewhere", |g| {
            fs::remove_file(g.exports.join("linked/alias")).unwrap();
            symlink(
                "../xhl-area-harvest-family-manifest.tsv",
                g.exports.join("linked/alias"),
            )
            .unwrap()
        }),
        ("the link the pass read leads nowhere", |g| {
            fs::remove_file(g.exports.join("unified-tweaks/user-settings.json")).unwrap()
        }),
    ];
    for (what, change) in changes {
        let g = game();
        let exports = g.exports.clone();
        symlink(
            "unified-tweaks/user-settings.json",
            exports.join("settings-link.json"),
        )
        .unwrap();
        symlink("unified-tweaks", exports.join("tweaks-link")).unwrap();
        fs::create_dir_all(exports.join("linked")).unwrap();
        symlink("../auto-loot-plus-report.txt", exports.join("linked/alias")).unwrap();
        let touches = ExportTouches::default();
        touches.path("settings-link.json");
        touches.listing("tweaks-link");
        touches.listing("linked");
        record(
            &g.root,
            "enshrouded",
            &inputs("f1", Some(&exports)),
            &touches,
        )
        .unwrap();
        play_a_session(&g, 1);
        assert_eq!(
            current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
            Ok(()),
            "{what}: unchanged links hold"
        );
        change(&g);
        assert_eq!(
            current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
            Err("exports differs from the last pass".to_owned()),
            "{what}: must apply again"
        );
    }
}

/// An export folder that is a link (moved to another drive) and that
/// the pass listed: a file added at its top runs the pass.
#[cfg(unix)]
#[test]
fn a_linked_export_folder_that_the_pass_listed() {
    let g = game();
    let moved = g.root.join("../exports-elsewhere");
    fs::rename(&g.exports, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &g.exports).unwrap();
    let exports = g.exports.clone();
    let touches = ExportTouches::default();
    touches.listing("");
    touches.path("");
    record(
        &g.root,
        "enshrouded",
        &inputs("f1", Some(&exports)),
        &touches,
    )
    .unwrap();
    assert_eq!(
        current(&g.root, "enshrouded", &inputs("f1", Some(&exports))),
        Ok(())
    );
    fs::write(moved.join("new-at-the-top.txt"), b"x").unwrap();
    assert!(
        current(&g.root, "enshrouded", &inputs("f1", Some(&exports))).is_err(),
        "a file added to the listed export folder"
    );
}

/// An export file over 16 MiB is known by its size, time and the SHA-256 of its first and last
/// MiB: a change at either end or a new time runs the pass.
#[test]
fn a_large_export_is_known_by_its_size_time_and_ends() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 3] = [
        ("its first byte, same time", |path| {
            let mut bytes = fs::read(path).unwrap();
            bytes[0] = 2;
            rewrite_keeping_time(path, &bytes)
        }),
        ("its last byte, same time", |path| {
            let mut bytes = fs::read(path).unwrap();
            *bytes.last_mut().unwrap() = 2;
            rewrite_keeping_time(path, &bytes)
        }),
        ("a new time", |path| later(path)),
    ];
    for (what, change) in changes {
        let g = game();
        let exports = g.exports.clone();
        let big = exports.join("unified-tweaks/big.bin");
        fs::write(&big, vec![1u8; (WHOLE_EXPORT_HASH + 1) as usize]).unwrap();
        let touches = pass_touches();
        touches.path("unified-tweaks/big.bin");
        record(
            &g.root,
            "enshrouded",
            &inputs("f1", Some(&exports)),
            &touches,
        )
        .unwrap();
        let recorded = read_stamp(&g.root);
        let state = recorded["exports"]["touched"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry[1] == "unified-tweaks/big.bin")
            .unwrap()[2]
            .clone();
        assert!(state["modified"].is_string(), "{state}");
        assert_eq!(state["size"], WHOLE_EXPORT_HASH + 1);
        change(&big);
        assert!(
            current(&g.root, "enshrouded", &inputs("f1", Some(&exports))).is_err(),
            "{what}: must apply again"
        );
    }
}

#[test]
fn a_missing_steam_manifest_is_no_build_on_both_sides() {
    let g = game();
    fs::remove_file(g.root.join("../../appmanifest_1203620.acf")).unwrap();
    record(&g.root, "enshrouded", &inputs("f1", None), &none()).unwrap();
    assert_eq!(current(&g.root, "enshrouded", &inputs("f1", None)), Ok(()));
}

fn read_stamp(root: &Path) -> Value {
    crate::config::read_document(root, crate::documents::APPLIED).unwrap()["preparedFiles"].clone()
}

#[test]
fn an_incomplete_pass_never_reuses_embedded_file_evidence() {
    let g = game();
    record(&g.root, "enshrouded", &inputs("f1", None), &none()).unwrap();
    let mut applied = crate::config::read_document(&g.root, crate::documents::APPLIED).unwrap();
    for status in ["preparing", "failed"] {
        applied["status"] = json!(status);
        applied["error"] = json!("fixture interrupted");
        crate::config::write_document(&g.root, crate::documents::APPLIED, &applied).unwrap();
        assert!(current(&g.root, "enshrouded", &inputs("f1", None)).is_err());
    }
}

fn record(
    root: &Path,
    file_name: &str,
    inputs: &PassInputs,
    touches: &ExportTouches,
) -> Result<(), String> {
    let stamp = super::record(root, file_name, inputs, touches)?;
    crate::config::write_document(
        root,
        crate::documents::APPLIED,
        &json!({
        "schemaVersion": 1, "status": "applied", "target": file_name, "preparedFiles": stamp,
        "phase": "prepare", "completedAt": 1, "mods": [], "fingerprint": "0".repeat(64)
        }),
    )
}

fn forget(root: &Path, file_name: &str) -> Result<(), String> {
    crate::config::write_document(
        root,
        crate::documents::APPLIED,
        &json!({
            "schemaVersion": 1, "status": "preparing", "target": file_name
        }),
    )
}
