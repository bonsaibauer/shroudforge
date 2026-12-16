# ShroudForge

[![Made With Love](https://img.shields.io/badge/Made%20with%20%E2%9D%A4%EF%B8%8F-by%20bonsaibauer-green)](https://github.com/bonsaibauer)
[![Repository](https://img.shields.io/badge/Repository-shroudforge-blue?style=flat&logo=github)](https://github.com/bonsaibauer/shroudforge)
[![License](https://img.shields.io/badge/License-MIT-blue)](https://github.com/bonsaibauer/shroudforge/blob/main/LICENSE)
[![Visitors](https://visitor-badge.laobi.icu/badge?page_id=bonsaibauer.shroudforge)](https://github.com/bonsaibauer/shroudforge)
[![Downloads](https://img.shields.io/github/downloads/bonsaibauer/shroudforge/total)](https://github.com/bonsaibauer/shroudforge/releases)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat&logo=windows&logoColor=white)](https://github.com/bonsaibauer/shroudforge)


[![Report Bug](https://img.shields.io/badge/Report-Bug-critical?style=flat&logo=github)](https://github.com/bonsaibauer/shroudforge/issues/new?template=bug_report.yml)
[![Request Feature](https://img.shields.io/badge/Request-Feature-green?style=flat&logo=github)](https://github.com/bonsaibauer/shroudforge/issues/new?template=feature_request.yml)
[![Compatibility Problem](https://img.shields.io/badge/Report-Compatibility_Problem-important?style=flat&logo=github)](https://github.com/bonsaibauer/shroudforge/issues/new?template=version_mismatch.yml)

![GitHub Stars](https://img.shields.io/github/stars/bonsaibauer/shroudforge?style=social)
![GitHub Forks](https://img.shields.io/github/forks/bonsaibauer/shroudforge?style=social)

# Shroudedit x Shroudforge Network

<p align="center">
  <strong>🔨 <a href="https://shroudforge.net/">Check out the official download page →</a></strong>
  &nbsp;<a href="https://status.shroudforge.net/"><img src="https://incidents.betterstack.com/status-badges/v1/monitor/32xnl.svg" alt="ShroudForge website status"></a>
  &nbsp;&nbsp;&nbsp;·&nbsp;&nbsp;&nbsp;
  <strong>📖 <a href="https://wiki.shroudforge.net/">Visit the official Modloader Wiki →</a></strong>
  &nbsp;<a href="https://status.shroudforge.net/"><img src="https://incidents.betterstack.com/status-badges/v1/monitor/33ehg.svg" alt="ShroudForge Wiki status"></a>
</p>

## Welcome!

ShroudForge is the loader that finds, checks, and starts mods for **Enshrouded**. A mod is a separate add-on that changes or adds something in the game. You can use mods made by other players, or create your own. Read [how ShroudForge works](https://wiki.shroudforge.net/index.php/How_ShroudForge_works#from-mod-to-game) for a clear explanation of how the loader and mods fit together.

- [Quickstart: Install ShroudForge](https://wiki.shroudforge.net/index.php/Quickstart:_Shroudforge)
- [Quickstart: Install ShroudForge on a Server](https://wiki.shroudforge.net/index.php/Quickstart:_Multiplayer)

<p align="center">
  <a href="https://github.com/bonsaibauer/shroudforge/releases/latest"><img src="assets\shroudforge-banner-4-release-1.0.svg" width="100%" alt="ShroudForge 10 Support"></a>
</p>

<p align="center">
  <a href="https://github.com/bonsaibauer/shroudforge/releases/latest"><img src="assets\shroudforge-banner-2-github_v2.svg" width="100%" alt="ShroudForge Download Link"></a>
</p>

<p align="center">
  <a href="https://github.com/bonsaibauer/shroudforge?tab=security-ov-file"><img src="assets/shroudforge-banner-8-scanned-with.svg" width="100%" alt="Security Scan Banner"></a>
</p>

<p align="center">
  <a href="https://www.youtube.com/watch?v=V57iZcn-hfo"><img src="assets\shroudforge-banner-1-ohne-strich_v2.svg" width="100%" alt="ShroudForge on YouTube: watch the trailer"></a>
</p>

![ShroudForge Modloader in Enshrouded](assets/modloader-ui-2.png)

## Downloads by platform

Platform packages start with ShroudForge 1.9.0. Open the download page for the files published with each release.

<p align="center">
  <a href="https://shroudforge.net/#downloads-windows"><img src="assets/downloads/tile-windows.svg" width="22%" alt="Windows downloads for x64 and ARM64"></a>
  <a href="https://shroudforge.net/#downloads-linux"><img src="assets/downloads/tile-linux.svg" width="22%" alt="Linux AppImage and DEB downloads"></a>
  <a href="https://shroudforge.net/#downloads-macos"><img src="assets/downloads/tile-macos.svg" width="22%" alt="macOS Universal DMG download"></a>
  <a href="https://shroudforge.net/#downloads-tools"><img src="assets/downloads/tile-tools.svg" width="22%" alt="CLI, dedicated server and manual ZIP downloads"></a>
</p>

## Quickstart: use ShroudForge

1. Close Enshrouded.
2. Download the Latest release:
   
   [![Latest release](https://img.shields.io/github/v/release/bonsaibauer/shroudforge?label=Latest%20Release)](https://github.com/bonsaibauer/shroudforge/releases/latest) [![Downloads](https://img.shields.io/github/downloads/bonsaibauer/shroudforge/total)](https://github.com/bonsaibauer/shroudforge/releases)
   
3. Right-click the downloaded ZIP and choose **Extract All**.
4. Open the Enshrouded folder that contains **enshrouded.exe**.
5. Copy the files from the ZIP into that folder, beside **enshrouded.exe**.
   When updating manually from an older ShroudForge ZIP, remove its root `winmm.dll` and `dinput8.dll`, plus `shroudforge/shroudforge-runtime.dll` and `shroudforge/kfc-runtime.dll`. Keep proxy DLLs installed by other mods.
6. Start Enshrouded and press **F9** to open the Modloader.

A common Steam folder is:

~~~text
C:\Program Files (x86)\Steam\steamapps\common\Enshrouded
~~~

The Modloader is the ShroudForge window inside the game. It shows your mods and lets you switch them on or off. Press **F10** to read messages if something does not work.

### Add a mod

Follow the mod creator's instructions. Unpack the mod download, then copy the mod folder into **mods**, beside **enshrouded.exe**. Keep any folder structure and extra files the creator includes.

Open the game, press **F9**, find the mod, and switch it on. Some mods need a game restart. Mods that change game files must prepare those changes before the game starts.

## Multiplayer server quickstart

> [!NOTE]
> The extra environment setting below is only for the Proton Docker image. It is not needed for the Windows game or the Enshrouded Dedicated Server installed through Steam.

Install ShroudForge and the mod on your PC and on the server.

1. Stop the server and back up your world.
2. Download the [latest ShroudForge release](https://github.com/bonsaibauer/shroudforge/releases/latest).
3. Right-click the ZIP file and choose **Extract All**.
4. Open the server folder containing **enshrouded_server.exe**.
5. Copy the ShroudForge files from the ZIP into that folder, beside **enshrouded_server.exe**.
6. Unpack the mod you want to use, then copy its folder into the server's **mods** folder.
7. If you use the Proton Docker image [`mornedhels/enshrouded-server`](https://github.com/mornedhels/enshrouded-server), add the environment setting below. It lets Proton load ShroudForge's DLLs.

   For an existing `docker run` setup, add this option to its command:

   ```bash
   -e 'WINEDLLOVERRIDES=dbghelp=native,builtin' \
   ```

   For Docker Compose, add the setting under `environment`, as shown in this complete example:

   ```yaml
   services:
     enshrouded:
       image: mornedhels/enshrouded-server:dev-proton
       restart: unless-stopped
       ports:
         - "15637:15637/udp"
       volumes:
         - ./gamefiles:/opt/enshrouded
       environment:
         - "WINEDLLOVERRIDES=dbghelp=native,builtin"
   ```

   Keep your existing image, ports, volume, and other settings. After changing the environment, recreate the Docker container. The normal server port is **15637/udp**.

8. Start the server again.

See the [Server guide](https://wiki.shroudforge.net/index.php?title=Quickstart%3A_Multiplayer) for the full Docker steps, including how to find and inspect an existing container before recreating it.

## Make your first mod

Start with the [mod template](docs/modding/starter-mod/README.md). It gives you the files for a small mod and explains what to change.

The website's [first-mod lesson](https://wiki.shroudforge.net/index.php/Build_your_first_mod) walks through a complete example. When you are ready, try the [mod settings tool](https://shroudforge.net/tools/modding/mod-settings/): edit an example and see the Modloader-style preview. It also shows how `extended.mod.json` exposes a setting and how Lua reads it with `shroudforge.settings.get`.

To look up functions or Enshrouded game information, open the [searchable API reference](https://shroudforge.net/tools/modding/api-reference/).


## Contribute translations

Help bring ShroudForge to players worldwide by contributing translations in Fink. Submit your changes as a GitHub pull request. Read the [translation guide](https://wiki.shroudforge.net/index.php/Translate_the_Modloader) for the steps.

[![Help bring ShroudForge to players worldwide. Contribute translations in Fink and submit a pull request on GitHub.](assets/ShroudForge-Wiki-translations.svg)](https://fink.inlang.com/?repo=bonsaibauer/shroudforge&project=modules/ui-resources/project.inlang)

## Repository structure

Product code is grouped by responsibility under `modules/`. Each module owns its behavior and its UI where needed. The [module guide](modules/README.md) and [code ownership guide](docs/development/code-ownership.en.md) describe the current boundaries.

~~~text
modules/
  entrypoints/loader/       # Loader application and startup entrypoints
  modloader/                # Find, validate, configure, and order mods
  mod-runtime/              # Prepare and run mods, Lua APIs, callbacks, and reloads
  game-files/               # Game-file backups, status, and asset transactions
  game-runtime/             # Native game access, Rust bridge, compatibility, and profiles
  runtime-diagnostics/      # Runtime diagnostic jobs and measurements
  updater/                  # System updates and mod package updates
  transport/                # Steam networking
  world-editor/             # World editing features
  commands/                 # Command-line actions
  debug-console/            # In-game log and diagnostics window
  loader-config/            # Loader settings and game paths
  logging/                  # Log writing and display
  notifications/            # News events and notifications
  ui-resources/             # Shared UI resources and translations
.github/                    # GitHub workflows
dev/                        # Build actions, parser setup, tests, and profile tools
docs/                       # Guides, examples, evidence, and website source
website/                    # Static download website for shroudforge.net
mods/                       # Mod source included with the repository
kfc-parser/                 # Direct Git submodule for the KFC parser
assets/                     # Repository images and branding
build/                      # Generated build and website output
target/                     # Cargo build output
~~~

## License and support

> [!NOTE]
> ShroudForge is a community project for Enshrouded. Unofficial fan project. Not affiliated with or endorsed by Keen Games. Enshrouded and its content are the property of Keen Games GmbH.
> According to the [Enshrouded Fan-Project-Guidelines_v.2611](https://seafile.keengames.com/f/fb6dd5e1ca764daf9a99/)

ShroudForge is shared under the [MIT License](https://github.com/bonsaibauer/shroudforge/blob/main/LICENSE).

# Buy Me A Coffee

If this project has helped you in any way, do buy me a coffee so I can continue to build more of such projects in the future and share them with the community!

<a href="https://buymeacoffee.com/bonsaibauer" target="_blank"><img src="https://cdn.buymeacoffee.com/buttons/default-orange.png" alt="Buy Me A Coffee" height="41" width="174"></a>
