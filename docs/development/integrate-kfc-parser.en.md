# Integrate the KFC parser

`kfc-parser/` is the Git submodule itself. Rust consumers use its crates through local Cargo paths. There is no additional parser wrapper.

Format access and resource resolution live in `crates/kfc-base`. Existing codecs live in `crates/kfc-content` and `crates/kfc-resource`. `crates/kfc/src/schema.rs` and `snapshot.rs` contain schema projection and snapshot export. The submodule pin `0d3ec42b48849807bd20ca14f7dab6fc1760ee92` uses parser workspace version `0.3.0` and fixes variant-field preservation and Windows DAT filename alias reservation on top of `68d823ce`. It retains generated asset output, the schema and snapshot APIs, the Windows loader bridge, and DirectInput proxy routing.

After a fresh checkout, run `dev/parser/prepare_parser.ps1`. Both `dev/build/dev_build.ps1` and `dev/build/release_build.ps1` perform this preparation step too. The current `0d3ec42b` pin receives the small, idempotent `dev/parser/shroudforge-startup-routing.patch`. It makes `dbghelp-proxy/embedded-bootstrap` enable `mod-loader-bridge/shroudforge-default`: a missing configuration selects the combined ShroudForge bootstrap, which initializes defaults during startup outside the loader lock. Standalone EML builds still default to EML, and an explicit `modloader: "eml"` setting remains effective in either build. `dev/build/build_windows_proxies.ps1` also prepares this source before checking its component cache.

The previous integrated revisions `68d823ce`, `d9341220`, `db1580a9`, `2cf45e36`, and `742b1cb7` retain their recorded integration without this overlay. For the legacy revision `34a156f6`, preparation retains support for `dev/parser/parser-integration.patch` and detects changes that have already been applied.

Game-file selection belongs to `modules/entrypoints/loader/game_files.rs`. Original files, parser state, and the persistent file transaction belong to `modules/game-files/`. The selected mod configuration fingerprint is calculated in `modules/modloader/calculate_preparation_fingerprint.rs`. Live game access and the native ABI belong to `modules/game-runtime/`.

The workspace is defined in `Cargo.toml` and the release composition is in `dev/build/release_build.ps1`. This integration does not introduce new parser or mod formats.
