# How ShroudForge is organized

This guide is for people exploring or changing the ShroudForge source code. For an illustrated introduction, see [what ShroudForge does](https://bonsaibauer.github.io/shroudforge/en/#workings) and [how the Lua and KFC runtimes work](https://bonsaibauer.github.io/shroudforge/en/#runtime). For installing mods or getting started as a player, use the [website quickstart](https://bonsaibauer.github.io/shroudforge/en/#play).

## The short version

ShroudForge is a Windows loader for Enshrouded. It finds mod folders, checks their information, prepares changes that need to happen before the game starts, and runs other mod features at the right time. The Modloader, Debug Console, updater, commands, diagnostics, and native runtime are parts of the same product.

### A few useful words

- **Mod package:** the installed folder containing one mod.
- **Manifest:** the mod's information file, **mod.json**.
- **Capability:** a permission a mod must list before it can use certain features.
- **Runtime:** work performed while the game is running.
- **Profile:** reviewed information about one game build, used by supported native operations.
- **ABI:** the agreed set of low-level calls used when two compiled parts talk to each other.

## Where the code lives

~~~text
modules/                       # Product modules and application entrypoints
  entrypoints/                # Loader application and Windows DLL entrypoints
  modloader/                  # Find, read, check and configure mods
    ui/                       # Modloader window and its views
  blueprints/                 # Local SFBP library, validation, Lua API bridge and library view
  player-name/                # Resolve the Modloader name from the published native runtime cache
  updater/                    # Check, download and install updates
    ui/                       # Its update views
  loader-config/              # Read and save loader settings and state
  window-management/          # Shared native window sizing and geometry persistence
  hotkeys/                    # SDL scancode bindings, keyboard observation, and shortcut field
  logging/                    # Write logs and display activity
  notifications/              # News, saved events, read state and toasts
  runtime-diagnostics/        # Selectable, time-limited runtime diagnostic jobs
    diagnostics-jobs/         # Categorized *.job.json definitions and scripts
      runtime/                # Runtime collector job definitions
      world-editor/           # Lua job definitions and scripts
      game_inspection/        # Python job definitions, programs and shared imports
    tests/                    # Rust and Python checks with private Lua fixtures
  debug-console/              # Separate log window
  world-editor/               # Separate editor window
  save-editor/                # Offline save editor, inventories, save archives and transfers
  commands/                   # Existing command mode
  transport/                  # Steam messages and network health
  ui-resources/               # Shared display elements and translations
  wiki/                       # Offline help articles, banners and article reader
    articles/                 # One folder per article with locale Markdown and illustration
    ui/                       # Article discovery, Wiki page and contextual help
  mod-runtime/                # Mod sessions, startup actions, callbacks and Lua bindings
    session/                  # Own session state, assets and Lua registrations
    startup/                  # Prepare and commit game-file mod changes
    ingame/                   # Start, update, reload and stop running mods
  game-files/                 # Original game files, restoration and asset transactions
    originals/                # Check, capture and restore immutable original files
    ui/                       # Game-file backup view
  game-runtime/               # Native game access, ABI, Rust bridge and shipped profiles
    bridge/                   # Rust adapters grouped by native operation
    native/                   # C++ owners, ECS, resources, hooks and game-thread queue
    profiles/                 # Complete approved profiles for individual game builds
  game-profile-discovery/     # Optional native beta-profile preparation from exact cached images
kfc-parser/                   # Direct parser Git submodule
mods/                         # Player install guide copied into the release ZIP
dev/
  build/                      # Product, runtime, website, and complete dev/release build actions
  parser/                     # Prepare the pinned parser submodule integration
  tests/                      # Workspace test action
  profiles/
    cli/                      # Native kfc-runtime-dev command implementation
    capture/                  # Collect executable and live-process evidence
    inspect/                  # Read executable, reflection, and KFC resources
    verify/                   # Check profile and runtime evidence
    checks/                   # Explicit native checks and corpus-test action
    catalogs/                 # Maintained build catalogs and indexes
    schemas/                  # Profile and catalog data contracts
    captures/                 # Ignored local originals and capture results
docs/
  pages/                       # Bilingual Markdown pages published on the website
  website/                     # Website shell, shared code, page integrations, and build tools
  development/                 # Current code ownership and developer workflows
  modding/                     # Mod package and multiplayer guides
  runtime/                     # Runtime API, profiles, and update guides
  examples/                    # Starter mod and reference examples
  evidence/                    # Dated investigations and archived material
build/                         # Generated build and publication output
~~~

The KFC parser is directly mounted at **kfc-parser/**. Cargo consumers use its local crates. Format helpers, schema projection and snapshot export live inside that submodule. Game asset file transactions live under **modules/game-files/**. See [parser integration](integrate-kfc-parser.en.md) for the selected parser revision and integration details.

## What happens when a mod loads?

Installed mods are unpacked folders. A download archive is extracted by the installer. Its **mod.json** tells the loader its name, version, dependencies, and declared permissions. An optional **extended.mod.json** holds ShroudForge settings and extra details. Optional **locales/<locale>.json** files translate mod-authored text for the selected Modloader language.

~~~mermaid
flowchart TD
    A[Find an installed mod folder] --> B[Read mod.json]
    B --> C[Read optional extended.mod.json]
    C --> D[Check files, permissions, target, and dependencies]
    D --> E[Choose when each part can run]
    E --> F{What does the mod do?}
    F -->|Prepare game files| G[Make changes before the game starts]
    F -->|Use exported files| H[Use the allowed export folder]
    F -->|Work while playing| I[Check runtime and game support]
    I --> J[Start src/mod.lua in a separate Lua environment]
    J --> K[Run load, update, and unload callbacks]
    G --> L[Show the result and any problem]
    H --> L
    K --> L
~~~

The manifest access declarations are **patch**, **export**, **runtime**, and **runtime-register-dll**. A mod lists the access it needs in **mod.json**. ShroudForge's in-game runtime APIs use **runtime**. **runtime-register-dll** schedules an EML mod that registers a package-local native DLL. The registration API retains its existing phase, activation and package checks without adding a new capability check. A `native-plugin.ini` declaration or an approved DLL Manager selection uses the common native load plan without requiring a Lua stub or a Lua registration capability. The DLL Manager switch, per-folder activation, process target and exclusions apply to every ShroudForge load route.

Runtime mods have separate Lua environments. The loader selects a matching profile automatically or uses the player's selected profile. When the detected build differs, it reports a warning and enables operations that resolve against the live executable. When a mod stops, the loader asks it to clean up and releases its runtime handles.

Native DLL handles are process-owned. `modules/modloader/dll_manager.rs` detects installed native components and resolves INI declarations, local selections, compatibility profiles and `dinput8-chain.ini` into one ordered plan. Chain entries must resolve inside a direct installed mod package. `mod_profiles.rs` reads data-only mod adapters independently of installed files. Manifest overlays preserve existing capabilities and add profile capabilities without duplicates. `modules/mod-runtime/native_dlls.rs` owns loading, canonical path deduplication, DirectInput provider registration and status. Ordinary DLLs own their internal startup. A DLL that belongs to a mod may also export `ShroudforgeModNativeInit` (`modules/mod-runtime/native_bridge/shroudforge_mod_native.h`): the loader calls it once after the load and the DLL registers functions that only the same mod's Lua code reaches through `shroudforge.native`. Mod bridge ABI 3 appends optional lifecycle-factory registration to the same host table and stores its accepted factory in that DLL's process record. The runtime validates its callback table later on the activation owner thread. No second plugin export is queried. Registration grants no game access. Activation-scoped host services retain their existing package, thread and generation checks. The bootstrap prepares this plan before releasing the game entrypoint. DLLs stay loaded until process exit, so changed native selections require a game restart. Reading the inventory never executes DLLs or rewrites mod files.

Managed native callbacks participate in `modules/mod-runtime/ingame/`'s existing
package lifecycle. The common dependency plan controls activation. Lua `on_load`
runs before native initialization. One traversal schedules due Lua updates and
per-tick native updates. A failure in either uses the same retryable package
cleanup. Lua unload and automatic override restoration precede native teardown,
and the active scope remains until both finish. Native-only packages with
registered callbacks need no empty Lua script. Lua and native map/overlay
consumers share this activation generation and the same service owner.

Mod bridge ABI4 retains only a reserved unpublished-draft tail which returns
unsupported. Packages cannot register Stage/Prepare callbacks or query hook
approval services. Profile-bound framework preparation is internal to the
existing bootstrap. Lifecycle and Services INI keys are not interpreted.
Map/overlay preparation comes from the resolved package capability plan.
Lua functions under runtime.world.map/environment/hud and runtime.overlay use
the same native store/renderer as SDK adapters. Their canonical declarations
generate the editor and website API documentation. No second loader, scheduler,
input registry, notification feed or game-profile catalog is introduced.

## The two mod information files

- **mod.json** follows the EML format. It contains the mod's identity, version, dependencies, and permissions.
- **extended.mod.json** is an optional ShroudForge file. It contains the enabled state, setting values, groups, actions, setting presets, links, short update notes, and optional `launcher` provenance (`EML` or `SF`). `validate_setting_presets.rs` checks presets when the manifest is read. `ui/apply-setting-presets.ts` applies a chosen preset, or selects its custom value, when a setting changes in the Modloader.

Locale catalogs live at **locales/<locale>.json** inside the same mod folder. `read_mod_locale_catalogs.rs` validates them with `manifest/mod-locale.schema.json`. `resolve_mod_locale.rs` applies them to the Modloader manifest and resolves Lua strings. Lua reads the selected Modloader code through `shroudforge.locale()`.

The UI treats a package without **extended.mod.json** as EML; ShroudForge mods always include the extension. If ShroudForge adds an extension to an EML package, it writes `launcher: "EML"` so the package keeps its original identity. When an extension exists, only that explicit marker is shown as EML; a missing or non-EML marker is shown as SF. The loader checks the extension against its schema before accepting the package.

Player changes are saved into the package's **extended.mod.json**. Updating the package can replace those choices. Setting migration is not supported. See the [mod package guide](../modding/create-mod-package.en.md) for examples and the exact schemas.

An EML package may not have **extended.mod.json**. `ensure_eml_extension.rs` creates that compatibility file when the player first changes the package in ShroudForge. `update_mod_configuration.rs` owns the shared revision check, validation, and write used by settings and enabled-state actions. It reads an existing ShroudForge extension directly and uses the EML compatibility action only when an EML package has no extension yet. Keep this action distinct from downloading or installing a mod package.

## Lua functions and compatibility

Lua declarations and mod execution belong to **modules/mod-runtime/lua/**. EML v1 and ShroudForge v1 keep their versioned contracts. Runtime calls use the standalone **modules/game-runtime/bridge/** crate. The transport module owns its own Lua transport binding. These boundaries keep the same public mod API.

**modules/blueprints/** owns SFBP validation, local library file operations, catalog-import metadata, legacy library migration, the library view and the Lua API bridge implementation. The Modloader host supplies UI requests and the updater supplies verified catalog bytes. **modules/mod-runtime/lua/** registers the module-owned bridge in the public ShroudForge API. The World Editor Lua package calls that API and does not access library files itself. The module enabled setting is stored with the other module preferences in **modules/loader-config/**.

The [API reference](https://bonsaibauer.github.io/shroudforge/en/#api) is generated from the current function definitions. EML v1 keeps its established names and behavior. A breaking change to the ShroudForge API requires affected mods to be updated.

Shortcuts use SDL3 scancodes and mouse button numbers in one setting string,
such as `Ctrl+SDL:29|Mouse:4`. The shortcut editor has separate keyboard and mouse
columns. Each device has at most one chord, with the keyboard first in storage.
`modules/hotkeys/` owns parsing, SDL key names, observation, key capture and
the shared 250 ms debounce gate for configured native UI window toggles. The
Modloader, Debug Console and World Editor use the gate independently. Lua mod
keybind queries continue to use raw press revisions.
Its official SDL3 source submodule is `modules/hotkeys/SDL`, pinned to
`release-3.4.18`. Cargo builds SDL statically through `modules/hotkeys/build.rs`
and compiles `sdl_keyboard.c` against the upstream event types. The existing
release package includes SDL's license and needs no separate SDL DLL.
In-game Lua uses a hidden ShroudForge process for SDL keyboard observation and
receives its states and labels over a pipe. It does not register Raw Input in
Enshrouded's process. Dedicated servers do not start keyboard observation.
`control: "keybind"` settings remain in each mod's `extended.mod.json`, while
native window shortcuts remain in the existing loader configuration. The
Modloader owns declared-binding discovery and conflict validation. Lua mods
use `shroudforge.input.is_keybind_down(settingKey)`,
`shroudforge.input.was_keybind_pressed(settingKey)` and
`shroudforge.input.keybind_label(settingKey)`. The former
`is_key_down("F1")` through `is_key_down("F8")` API was removed in 1.7.6.
Calling it logs a migration error directing mod authors to declare a `keybind`
setting and assign it in Compatibility → Hotkeys.

## Offline help and UI events

`modules/game-runtime/native/main-menu/` owns the native Enshrouded **ShroudForge** entry. It resolves the menu builder and entry renderer from the loaded executable's string references and decoded call graph, independently of ECS profiles. Managed clients use `modules/entrypoints/loader/desktop_hotkeys.rs` to consume the open event and publish the existing `general.showNativeModMenu` setting through the visibility event. `modules/loader-config/desktop.rs` activates the single native desktop instance, including Wine-to-host requests. `modules/entrypoints/desktop/activation.rs` validates and routes those requests. Legacy standalone windows retain `modules/modloader/ui/host/native_menu_toggle.rs`. Native lifecycle and diagnostics distinguish installed hooks, visibility and actual drawing.

`modules/loader-config/client_profiles.rs` owns named client mod setups in the existing loader configuration. These are distinct from game-build compatibility profiles. It switches the canonical mods path and profile-owned settings in one atomic configuration write. `client_profile_lease.rs` pins that selection during a game session or mod operation. The existing sidebar picker composes `modules/modloader/ui/client-profiles.tsx`. Package consumers continue using `paths::mods_dir`, and queued mod operations bind the selected profile ID and revision.

`modules/updater/client_profiles.rs` joins this lifecycle to the existing catalog registry and verified recycle-bin backups. Catalog receipts are partitioned by profile in the same state section. Recycled mods retain their original profile identity. Native Unix process checks and configured storage paths share `loader-config/resolve_installation_paths.rs::host_game_path` for Wine path mapping.

`modules/updater/system-updates/queue_installation.rs::resume_client_installation` continues desktop installation through the existing system-update queue and transaction. The Windows NSIS hook invokes the installed desktop's `--finish-installation` entrypoint and waits for completion. Desktop startup resumes pending client installations on all native desktop platforms. There is no separate migration action or file-copy engine.

`modules/game-profile-discovery/` owns optional native `beta_*` profile preparation, exact baseline executable caching, original-image address and layout comparison, proof output, and its inline settings view on the game-profile card. It is linked statically into the existing KFC runtime. The shared runtime catalog reader owns configuration/path inputs and normal-profile precedence. Discovery defaults to enabled and preserves an explicit disabled preference, uses the existing cache and profile catalog, and generates no profile when code/data/layout evidence is unresolved. Developer capture and full-copy review remain under `runtime-diagnostics/diagnostics-jobs/game_inspection/`.

`modules/wiki/` owns offline help. Articles live at `articles/<article-id>/<locale>.md`, with a shared `illustration.svg` beside the translations. The first H1 supplies the title and the first paragraph supplies the banner summary. `ui/read-wiki-articles.ts` discovers articles and illustrations automatically during the frontend build and selects the available translation. The Wiki page and contextual help use the same reader and article content, without a second route list. The public Wiki is the documentation home. The old GitHub Pages text and renderer have been deleted. The legacy-link screen at `https://bonsaibauer.github.io/shroudforge/` is maintained and published exclusively from the separate `bonsaibauer/bonsaibauer.github.io` repository.

`modules/logging/ui/log-ui-event.ts` sends bounded Wiki and Compatibility UI events through the existing host command transport. `modules/modloader/ui/host/record_ui_log.rs` validates the source, level and text and writes each event through `write_activity_at_level`, retaining the configured log filter. Explicit warning and error notifications use the existing command-result toast path. UI events do not repeat native DLL execution results.

## Find a change by its action

A file contains the implementation of the action named by that file. Related helpers stay beside that action. Each module owns its UI. The Modloader window supplies inputs and displays results.

| What you want to change | Open this file |
| --- | --- |
| Find installed mods | `modules/modloader/find_installed_mods.rs` |
| Provide the selected character name to Lua and the Modloader | `modules/game-runtime/native/main-menu/resolve_character_selection.cpp` derives the original selected-entry/name contract from the existing menu builder. `manage_native_main_menu.cpp` observes changes during its existing UI callback and owns copied name bytes. The optional ABI, Rust bridge and `runtime.player.name()` read that cache. The existing runtime status publication carries the same value to `modules/player-name/lib.rs`, which applies the Modloader manual/default-name policy without process access or a reader thread. |
| Read a mod's information and locale catalogs | `modules/modloader/read_mod_manifest.rs`, `modules/modloader/read_mod_locale_catalogs.rs`, `modules/modloader/resolve_mod_locale.rs` |
| Manage the local SFBP library, validate files, migrate legacy exports or change its Lua API bridge | `modules/blueprints/` |
| Save mod settings | `modules/modloader/save_mod_settings.rs` |
| Parse SDL scancode shortcuts, observe keyboard input, or edit the shared shortcut field | `modules/hotkeys/` |
| Check declared module and mod shortcut conflicts | `modules/modloader/check_hotkey_conflicts.rs` |
| Check a mod's requirement on the installed ShroudForge release | `modules/modloader/require_shroudforge_release.rs` |
| Change a mod's enabled state | `modules/modloader/set_mod_enabled.rs` |
| Create a missing EML compatibility extension | `modules/modloader/ensure_eml_extension.rs` |
| Check the revision, validate, and write changed mod configuration | `modules/modloader/update_mod_configuration.rs` |
| Check conflicting mods | `modules/modloader/check_mod_conflicts.rs` |
| Select the mod load order | `modules/modloader/plan_mod_load_order.rs` |
| Detect native components and resolve the DLL load plan | `modules/modloader/dll_manager.rs` |
| Read compatibility adapters and match automatic or manual selections | `modules/modloader/mod_profiles.rs`, `modules/modloader/mod-profiles/README.md` |
| Build the shared client and dedicated-server compatibility status | `modules/modloader/compatibility_status.rs` |
| Load native DLLs once per process | `modules/mod-runtime/native_dlls.rs` |
| Initialize a mod DLL's native bridge and keep its registered functions | `modules/mod-runtime/native_bridge/register_mod_functions.rs`, C contract in `shroudforge_mod_native.h` |
| Give a mod's DLL the local camera while the mod has runtime access | `modules/mod-runtime/native_bridge/read_local_camera.rs`, `track_game_access.rs` (granted from `modules/mod-runtime/session/record_runtime_state.rs`), reader `KfcRuntimeReadLocalCamera` |
| Call a mod's own native functions from its Lua code | `modules/mod-runtime/native_bridge/call_mod_function.rs`, Lua table in `modules/mod-runtime/lua/shroudforge/v1/call_mod_native_functions.rs` |
| Read or save loader settings | `modules/loader-config/read_loader_settings.rs`, `save_loader_settings.rs` |
| Migrate saved per-module Server visibility into the target UI matrix | `modules/loader-config/migrate_module_target_visibility.rs`, queued by `modules/updater/maintenance_jobs.rs` |
| Fit, resize, position, save, and reset native Modloader, Updater, and Debug Console window geometry | `modules/window-management/window_geometry.rs`, `reset_window_geometry.rs` |
| Write a log entry | `modules/logging/append_log.rs` |
| Log a Wiki or Compatibility UI event | `modules/logging/ui/log-ui-event.ts`, `modules/modloader/ui/host/record_ui_log.rs` |
| Discover and display offline help articles and contextual banners | `modules/wiki/ui/read-wiki-articles.ts`, `show-wiki.tsx`, `show-wiki-help.tsx`, `show-wiki-article.tsx` |
| Mark news as read | `modules/notifications/mark_news_read.rs` |
| Display a short result message | `modules/notifications/ui/show-toasts.tsx` |
| Run update requests and versioned maintenance jobs | `modules/updater/lib.rs` (`run_request`), `modules/updater/maintenance_jobs.rs`, and the feature implementations under `modules/updater/` |
| Start in-game mod execution | `modules/mod-runtime/ingame/start_ingame_runtime.rs` |
| Run update callbacks | `modules/mod-runtime/ingame/update_mod_callbacks.rs` |
| Encode a pregame pass's block-compressed textures on several threads | `modules/mod-runtime/lua/bindings/image/encode_in_strips.rs`, thread count owned by each `AppState` and resolved in `modules/mod-runtime/session/create_mod_session.rs` |
| Read original game-file backup status | `modules/game-files/originals/read_original_backups.rs` |
| Capture original game files | `modules/game-files/originals/capture_original_game_files.rs` |
| Restore verified original game files | `modules/game-files/originals/restore_original_game_files.rs` |
| Publish or recover a changed game-file set | `modules/game-files/game_file_transaction.rs` |
| Apply game-file mods before startup | `modules/entrypoints/loader/asset_preparation/prepare_startup_assets.rs` |
| Record a startup asset pass and decide whether the next start reuses it | `modules/game-files/record_prepared_game_files.rs` captures `preparedFiles` for the existing APPLIED document, written once by `asset_preparation/apply_asset_mods.rs` (export paths noted in `modules/mod-runtime/lua/bindings/io/manage_exports.rs`), checked in `modules/entrypoints/loader/asset_preparation/check_asset_preparation.rs` |
| Select and run a runtime diagnostics job, export its results, or execute Lua, Python, Rust and mod actions | `modules/runtime-diagnostics/diagnostics-jobs/**/*.job.json` defines all built-in jobs using `catalog/diagnostic-job.schema.json` and the shared parser. The module owns `session/`, `catalog/`, `collectors/` and `execution/`. `execution/write_job_exports.rs` owns `JobExports` under the configured exports folder at `diagnostics/<job-id>/`. Messages use the shared Debug Log. Lua jobs live under `world-editor/`, Python jobs and imports under `game_inspection/`, compiled Rust job actions live alongside their definitions under `game_inspection/`, and tests and fixtures remain under `modules/runtime-diagnostics/tests/`. `modules/mod-runtime/ingame/run_diagnostic_job.rs` hosts the active mod sandbox, Rust actions and canonical mod-action call. |
| Spawn and destroy props on a background thread for `runtime.world.entity.start_spawn` and `start_destroy` | `modules/mod-runtime/lua/ingame/world/change_entities_in_background.rs` |
| Measure runtime operations | `modules/runtime-diagnostics/collectors/operation_timings.rs` |
| Report connection health | `modules/transport/report_network_health.rs` |
| Split logical network messages larger than one Steam packet into fragments | `modules/transport/split_network_message.rs` |
| Reassemble logical network message fragments by peer and channel | `modules/transport/reassemble_network_message.rs` |
| Queue and pace reliable messages for each peer and channel | `modules/transport/pace_network_sends.rs` |
| Keep and show a player the Dedicated Server's version check of them | `modules/transport/record_server_versions.rs` |
| Read the joined game's host, the hosted game's players and their permissions from the game's session log | `modules/transport/read_session_peers.rs` |

### Updater migration timing

Updater migrations have two execution points. A `before-update` job runs in the updater that is already installed, before the update queue replaces program files. An `after-install` job needs code from the new updater, so it runs after the system installer has written a successful install receipt. Where the queue worker supports the handoff, it starts the newly installed updater for this phase. The Modloader UI, standalone Updater window, and game bootstrap also ask the installed updater to finish pending after-install jobs, which covers the first release that introduces the handoff. The install receipt and `lastAfterInstall` marker make completed work idempotent. A failed required migration keeps its queue item in error and stops the current updater request so a later start or request can retry it.

Job definitions are embedded in `modules/updater/maintenance_jobs.rs` and copied to the configured updater-jobs folder only when a definition is absent. Existing files are not silently overwritten. When a release changes an existing job's phase or revision, add an explicit upgrade for that persisted definition, as `upgrade_legacy_event_job_phase` does. Add each required migration to `REQUIRED_MIGRATIONS`, register its action in the job parser and executor, include its JSON file in `DEFAULT_JOBS`, and give each distinct migration a new ID or revision. The catalog is not filtered by application version, so keep migration definitions and their actions in later releases that users may install directly until those installations can complete the job. Keep the old data readable until an after-install migration succeeds. A manual ZIP replacement does not write the system install receipt, so it does not trigger after-install jobs.

The module guide is [modules/README.md](../../modules/README.md). Public entry points assemble these actions. A UI command does not carry its own second implementation of mod validation, saving or update installation.

## The native runtime and game profiles

The native C++ runtime is built and shipped with the loader. It is not a separate player download. The Windows bridge checks the runtime interface version before using it.

A **profile** is reviewed information for a particular Enshrouded build and target, such as the client. It tells supported native operations which game structures to use. Approved profiles are under **modules/game-runtime/profiles/** and are shipped as JSON files in the configured **runtime/profiles/** directory. Both native readers use this external catalog, without embedded profile copies.

`native/engine-hooks/publish_engine_hook.*` owns executable relay publication
and guarded reverse restoration for both generic world hooks and map capture.
Their existing runtime owners keep separate receipt batches and control locks
because activation and retirement differ. The common publisher owns allocation,
read/execute protection, relative branches and the checked executable writer.
Publication never grants game-build approval or held-entry qualification.
Restoration refuses foreign replacement bytes and retains the affected receipt.
Published relay allocations remain mapped until process exit.

`modules/game-runtime/native/engine-hooks/owned_span_proof.*` owns the single
process publication store for native executable-span evidence. Camera
publication through `owned_executable_span.*`, direct shared-call publication,
the C observation service and activation proof leases use that same store.
`owned_executable_span.*` retains the bounded main-image reader and its C-facing
classification adapter. The package validation registry owns registrations,
leases and revoke/drain, without keeping a second publication collection.
Neither API grants a mod authority to install an engine hook.

`modules/game-runtime/native/impact/` owns typed adapters for separately admitted original Impact operations and resolves their callbacks by registered name. `native/ecs/resolve_entity_command_queue.*` validates the original queue and its ownership for those adapters. `native/building/remove_building_prop.cpp` connects entity destruction to the existing ABI and confirms completion through the session-bound entity reader. Queue submission and confirmed world effects are distinct results. The Lua availability policy lives in `modules/mod-runtime/lua/ingame/check_ingame_access.rs`.

`native/code-inventory/resolve_original_call_graph.*` decodes bounded original control flow with Zydis and follows direct calls from registered names. It owns code selection evidence and the shared exact-byte evidence checks used by spawn and voxel writes, not permission to invoke arbitrary functions. `native/impact/submit_building_prop_spawn.*` validates and submits the original building helper with owned command arguments. `native/building/spawn_building_prop.cpp` confirms the exact allocated entity ID and required building components before returning its handle. `native/voxels/write_registered_voxel_grid.*` owns the admitted exact-cell Store writer, aligned chunk preservation, readback, rollback and session fencing. `read_registered_voxel_grid.*` owns the canonical `PinnedRegion` reader used by public reads and writer snapshots/readback. The existing public voxel entrypoint owns bounded retries only for rejection before dispatch.

The Lua World Editor package is maintained separately in the `shroudforge-mods` repository. Within `world-editor/src/`, `operations.lua` owns blueprint planning and waits for temporary native readiness before placement. `history.lua` restores recorded cells and removes placed props by their handles, independently of the game's bounded undo history. `mod.lua` refreshes readiness and `preview.lua` publishes it through the existing editor-state export.

The dedicated-server coordinators in `operations.lua` and `history.lua` pass the authenticated peer's validated anchor and undo transaction into those same placement and restoration actions. They do not duplicate native feature requirements, grid validation or availability sampling. `p2p.lua` owns framing, transfer integrity, authorization callbacks and result delivery. The editor callback interval is 100 ms. Additional client readiness observations run at most once per two accumulated callback seconds and pause during active work.

The online capture action sends the selection through `p2p.lua`, runs the canonical capture on the server and returns V8 content for client validation and `library.lua::save_capture`. Local and remote captures share unique naming and file writes. `p2p.lua` validates V8 content before client upload and before server dispatch, then owns the bounded FIFO request queue, separate peer upload buffers and peer/request receipts. `operations.lua` keeps each peer's latest native undo journal and only activates one journal during a serialized operation. `history.lua` restores and releases only the matching peer's journal. A confirmed journal does not block another paste action. Partial recovery does. These journals remain session-bound and in memory.

See [Lua and native runtime](../runtime/native-runtime-and-game-profiles.en.md) for the runtime, interface, and profile workflow.

## Files in a player installation

The release ZIP contains these main program files:

| Installed file | What it is for |
| --- | --- |
| **dinput8.dll** | Single Windows proxy and ShroudForge bootstrap entry. It forwards system DirectInput exports, retains the embedded DbgHelp ABI and hosts the DirectInput chain dispatcher. |
| **shroudforge/shroudforge.exe** | Main program: launcher, command-line tools, and linked ShroudForge modules. |
| **shroudforge/shroudforge-updater.exe** | Owns update checks and actions, queued work, versioned migration jobs, and recycle-bin operations. The Modloader UI sends actions to its request mode. |
| **shroudforge/version.json** | Release version and list of files managed by system updates. |
| **shroudforge/config/modloader-config.json** | Loader and module settings, including custom storage locations. |
| **mods/README.md** | Install guide for mod packages. |

ShroudForge also creates or updates these working files as you use it:

| Installed path | What it is for |
| --- | --- |
| **shroudforge/state.json** | Saved loader, mod, update, and diagnostic status. |
| **shroudforge/logs/shroudforge-client.log** / **shroudforge/logs/shroudforge-server.log** | Current client or dedicated-server ShroudForge log; each process writes to its role-specific file and rotated logs use timestamped names in this folder. |
| **shroudforge/ui/** | Mod downloads, queued actions, and removed-mod storage. |
| **shroudforge/updates/** | Update downloads, queued work, and backups. |
| **shroudforge/runtime/** | Runtime status and requests shared with the running game. |
| **shroudforge/runtime/profiles/mod-profiles/** | Update-managed JSON compatibility adapters for mods. These are separate from game-build profiles. |
| **shroudforge/runtime/diagnostics/jobs/** | User-defined diagnostic job manifests. This folder follows a custom Runtime storage path when configured. |
| **shroudforge/cache/** | Saved parser and Lua type information, plus temporary bundled diagnostic sources under **diagnostics/**. |
| **shroudforge/exports/** | Mod exports and diagnostic result files under **diagnostics/&lt;job-id&gt;/**. |

The Settings → Storage locations page can redirect the mods, status, logs, cache, exports, updates, UI-data, and runtime-data folders. Those paths resolve through `modules/loader-config/resolve_installation_paths.rs`; modules should use that resolver instead of constructing paths themselves. The game install root, configuration file, and injected DLL locations stay fixed because the Windows bootstrap needs them before the configurable storage paths can be read. Selecting a folder changes where new files are written; it does not copy existing files. A custom mods folder outside the game directory may not be discovered by EML.

System releases manage the program files and the **mods/README.md** install guide. They do not replace **modloader-config.json**, the selected status file, the write lock, or the mod-update check lock. Separately installed mod packages stay under the configured Mods folder and use the mod-package installation workflow for updates.

## Build and development actions

Run commands from the repository root. Each PowerShell file performs the action named by its filename and contains its actual build or package steps.

Initialize the Git submodules before building. The pinned parser revision includes the recorded integration, checked with `./dev/parser/prepare_parser.ps1`. The script can also prepare the legacy revision from its recorded patch. Local development and release entrypoints share the full build, tests, and packaging sequence. A version-branch push publishes a prerelease. Manually running the release workflow publishes a regular release and marks it latest. Both entrypoints prepare the parser themselves.

Both GitHub workflows use separate Windows runners for native compilation, the proxy static library, the Rust workspace, the merged native entrypoint and diagnostics. `build_kfc_runtime.ps1 -ExportBuildInputs` compiles concurrently with Rust and exports CMake's native objects, embedded license resource and static dependencies as an artifact of the same run. `build_windows_bootstrap.ps1 -NativeInputDirectory` imports those objects and links the proxy, Rust Modloader and KFC runtime into `dinput8.dll`, then CI runs the bootstrap gate checks. Local builds still compile through the same CMake target. The main Rust job calls the selected entrypoint with `-RustOnly -SkipProxies -SkipDiagnostics`, building the frontend and Rust programs and running the main test group. Diagnostics run through `run_workspace_tests.ps1 -RustOnly -TestGroup Diagnostics`. Runtime packaging waits for these jobs, but not desktop platforms, and combines their outputs through `package_release.ps1`. Its artifact also carries the pinned SDL license. Platform packages remain in their original artifacts, avoiding another combined upload. Trivy, VirusTotal and publication consume the packages. Publication still requires all platform builds to succeed.

`.github/actions/build-platform/action.yml` owns the shared platform setup, checks, caches, compilation and artifact transfer. `platform-packages.yml` runs platform checks concurrently with packaging for Windows x64, Linux x64/ARM64 and macOS universal. Both macOS builds share one host test job. All checks still gate publication. Native Windows ARM64 is paused in the matrix and receiver inventory. `package_platform.ps1 -MacTarget` builds one architecture using Tauri's `build --no-bundle`, then transfers CLI and desktop binaries in a tar archive preserving executable permissions. The macOS packaging job waits only for those two architectures. `-BundleOnly` merges and verifies both binaries with `lipo`, then invokes Tauri `bundle` once. The existing universal DMG/CLI filenames are unchanged. Compiler inputs and bundle configuration remain in the same packaging script.

The shared composite action at `.github/actions/restore-build-caches/action.yml` caches npm downloads and external Rust dependencies. Main, diagnostics and each desktop/CLI platform phase have separate immutable dependency-cache scopes, shared across dev and release workflows. Main and platform jobs set up Node/npm. Main/diagnostics dependency keys cover the compiler, runner image, SDK/toolset, Cargo configuration and workspace manifests. Platform jobs provide their runner OS/architecture/image and build-configuration fingerprint through `toolchain-key`, avoiding the x64 MSVC-specific fingerprint on Linux and macOS. Rust-cache adds compiler, manifest and lockfile hashes. Node/npm versions do not invalidate the external Rust dependency cache. Own Rust workspace crates, generated frontends, native runtime outputs and release packages are not cached. Cargo compilation still runs with `--locked` after dependency restore.

`dev/build/get_component_cache_context.ps1` owns the component fingerprints. The proxy static-library cache hashes repository working sources, Git index (including uninitialized submodule revisions), parser sources and local Cargo path dependencies. The proxy wrapper checks the manifest, lengths and SHA-256 hashes before using the library. An outdated supplied context or invalid artifact triggers source compilation. SDL uses a separate exact cache key covering its sources, build recipe, Cargo contract, CMake and toolchain. The hotkey build script independently checks SDL source/recipe hashes, target, CRT, profile and flags, then imports the verified SDL library and private configuration header into its own Cargo output directory. The small keyboard adapter is always built normally. Invalid SDL artifacts trigger the normal pinned-source build. Component caches have no prefix fallback. External file or environment inputs introduced by future custom build scripts must be represented in their fingerprint contracts.

The main Rust test invocation excludes `shroudforge-runtime-diagnostics`, whose test-only `mlua/serialize` feature therefore does not expand the product test graph. Local full builds run both groups by default in the same Cargo target directory. On Windows, both test groups use the same static CRT Cargo flags and `SHROUDFORGE_STATIC_CRT` value as `build_modloader.ps1`, allowing matching dependency and SDL outputs to be reused in the following product build. The test wrapper restores the previous environment value even after failure. `-SkipProxies` and `-SkipDiagnostics` are valid only with `-RustOnly`; local full packaging cannot accidentally reuse old proxy outputs through these switches. Native runtime compilation accepts `-ParallelJobs` (default 2), capped to the available processor count. SDL uses up to two MSVC compiler processes. Cargo builds and test groups emit `--timings` HTML reports, uploaded independently for main, proxy and diagnostics jobs even when an earlier step fails and reports are available.

VirusTotal uses one scanner for local directories and early CI scanning. With `--receive-artifacts`, `receive_release_artifacts.py` discovers completed final artifacts from the same run and commit, verifies GitHub's Actions artifact digest and exact filenames, and exposes each complete artifact to the scanner. Compilation intermediates never enter the scan. Replacement artifacts, malformed archives, missing packages and failed producer jobs cannot produce a clean result. Uploads and polling overlap with remaining platform builds. All VirusTotal requests share the existing 16-second minimum interval. Dev and release jobs share one repository concurrency group with `queue: max` so their API requests do not compete. Each analysis retains a 20-minute deadline. CI allows up to 60 minutes to receive packages and another 25 minutes after the last artifact arrives, within a 90-minute job limit. Local directory scans retain the 25-minute total budget. These are failure limits, not fixed waits.

The scanner atomically checkpoints received packages, pending/error states, analysis IDs and completed Analysis API responses. An incomplete expected inventory keeps the report in error even if all files received so far are clean. Full response JSON is passed through stdin instead of command arguments. Cancellation, missing evidence and quota exhaustion remain errors and block publication. HTTP 429 stops further requests. Before publishing, the same artifact helper's `--verify-report` compares the complete downloaded package inventory and bytes against the completed VirusTotal report. The scanner and publisher use the same per-platform policy. Four malicious detections across files for one OS/architecture block the complete stable release. Only the development workflow opts into partial publication at both scan and publish time. It withholds the affected platform, including its CLI. The client and server runtime ZIPs belong to Windows x64. One to three malicious detections per platform and suspicious verdicts remain visible for review. Only verified eligible packages enter the empty staging directory. A fully blocked release, incomplete scan or integrity failure stops publication. The security report covers all scanned files. Since 1.9.0, Dev and Stable releases omit the standalone ZIP and its checksum. Version 1.8.6 is the last release for the standalone updater. Website downloads and security evidence use the packages published for each release. No combined upload archive or cached clean verdict replaces a new analysis.

The shared release feed checks client and registered desktop packages against the same GitHub response and the configured prerelease preference. A package needs its exact asset and a valid SHA-256 digest in the release metadata. One queue item covers both updates when they match. If builds differ the client goes first and the next check can offer the desktop update. App-only results cannot supply a repair archive. Desktop installation checks the exact queued tag again. Dedicated servers, standalone packages and package-manager installations retain their existing mechanisms.

The dependency-cache action writes its hit status to the job summary. Cargo timing artifacts cover platform jobs as well as main/proxy/diagnostics builds. `write_build_timing_summary.py` adds an actual-duration snapshot to the existing security-report job, including elapsed time and unweighted runner minutes before publication. Compare a cold and warm GitHub run after workflow changes. Parallel build speedups and additional runner minutes must be measured, not inferred from local checks.

| Action | File | What it does |
| --- | --- | --- |
| Build the Modloader and its UI | `./dev/build/build_modloader.ps1` | Builds the Rust workspace and copies the Modloader binaries and static runtime library. |
| Build only the Modloader UI | `./dev/build/build_modloader_frontend.ps1` | Builds the Modloader frontend. |
| Build the native runtime | `./dev/build/build_kfc_runtime.ps1` | Compiles the KFC native objects that are linked into `dinput8.dll`. |
| Build the Windows bootstrap | `./dev/build/build_windows_bootstrap.ps1` | Links the Rust proxy, Rust Modloader, native KFC runtime and bootstrap into `dinput8.dll`. |
| Build Windows proxies | `./dev/build/build_windows_proxies.ps1` | Builds the Rust proxy static library used by the final `dinput8.dll` link. |
| Fingerprint component build inputs | `./dev/build/get_component_cache_context.ps1` | Computes source/toolchain keys for proxy, SDL and external Rust dependency caches. |
| Scan release packages with the VirusTotal API | `./dev/build/scan_release_with_virustotal.sh` | Submits each run's runtime, desktop and CLI packages, polls their concurrent analyses with one request throttle, and checkpoints results in the existing JSON report. |
| Receive and verify final release artifacts | `./dev/build/receive_release_artifacts.py` | Validates same-run package artifacts for early scanning and binds publication to the scanned package hashes. |
| Summarize measured build timings | `./dev/build/write_build_timing_summary.py` | Writes job durations and runner-minute totals from Actions metadata into the existing job summary. |
| Write per-scanner and unified release security reports | `./dev/build/write_release_security_report.py` | Normalizes scanner output and writes scanner findings, job outcomes, unified JSON and a Markdown VirusTotal table with one result/link/checksum per package. |
| Package release security reports | `./dev/build/package_release_security_report.py` | Bundles the displayed report and all available scanner files into one release ZIP. Its SHA-256 is passed through the existing GitHub job output for verification before publication. |
| Locate Visual Studio | `./dev/build/find_visual_studio.ps1` | Finds the installed x64 C++ toolchain for native builds. |
| Prepare the parser submodule | `./dev/parser/prepare_parser.ps1` | Accepts the pinned parser integration or applies the recorded patch to the legacy revision. |
| Package existing build outputs | `./dev/build/package_release.ps1` | Stages product files, writes the version manifest, and creates the ZIP without checksum sidecars. |
| Run workspace tests | `./dev/tests/run_workspace_tests.ps1` | Runs the bootstrap checks and Rust workspace tests. |
| Build for the automatic dev prerelease | `./dev/build/dev_build.ps1` | Runs the same full build, tests, and packaging as the release entry point. |
| Build for a manual release | `./dev/build/release_build.ps1` | Runs the same full build, tests, and packaging as the dev entry point. |
| Build and validate the website | `./dev/build/check_website.ps1` | Runs the website build and validation command. |

`dev/build/find_visual_studio.ps1` is a shared helper called by the native object and merged Windows entrypoint build actions. It locates the installed C++ toolchain and is not a separate product build.

Both build entry points call the same concrete build actions. The default local full build compiles the frontend and proxy static library in parallel, builds the Rust workspace, then compiles the native objects while linking the single `dinput8.dll`. Tests are an explicit action, `dev/tests/run_workspace_tests.ps1`, whose `-RustOnly` switch leaves bootstrap checks to the native CI job. Nothing in these instructions creates a second game installation.

For executable inspection, captures and profile preparation, start with [dev/profiles/README.md](../../dev/profiles/README.md). Sources, capture inputs and generated outputs have separate owners. Approved runtime profiles remain in **modules/game-runtime/profiles/**. Local captures remain in **dev/profiles/captures/**. Generated release and website files belong in **build/**.

The **shroudforge/** folder in a player installation is generated product data. It is not a source-code component of this repository. Its installed storage locations are described above and remain configurable through the loader settings.
