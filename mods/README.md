# Install a Mod

Find a mod for Enshrouded, put its package in the right Mods folder, then turn it on in ShroudForge.

## Find a mod

Browse the [Enshrouded mods on Nexus Mods](https://www.nexusmods.com/enshrouded/mods/). Read the mod page before downloading. Check that it supports ShroudForge or EML, your game version, and the place where you want to use it. Not every Enshrouded mod uses ShroudForge.

ShroudEdit is coming soon at [shroudedit.com](https://shroudedit.com). It is planned as another place to discover Enshrouded mods and modpacks.

## Copy the mod into the Mods folder

In the Modloader, open **Settings → Storage locations** and find the **Mods** path. This is the folder where ShroudForge looks for mod packages. By default, it is the `mods` folder next to `enshrouded.exe`. If you changed the Mods location, use the path shown in Settings instead.

Download the mod's release archive and extract it. Do not put the ZIP file itself in the Mods folder. Open the extracted files and find the mod folder that contains `mod.json`. Copy that folder directly into the Mods folder.

The result should look like this:

```text
Enshrouded/
├─ enshrouded.exe
└─ mods/
   └─ example-mod/
      └─ mod.json
```

Some mods also include files such as `extended.mod.json`, Lua scripts, or DLLs. Keep the package's folder structure intact and follow the author's instructions, especially for DLL or server setup. If the archive has an extra folder around the package, open it and copy the inner folder that contains `mod.json`. Do not leave an extra folder between `mods` and the mod package.

## Turn on the mod

Start Enshrouded and press F9 to open the ShroudForge window. Open **Installed**, find the mod, and switch it on. Some mods need a game restart. Follow the mod author's instructions if they describe a different setup.

If the mod does not appear, check that you copied the folder containing `mod.json` directly into the Mods folder and that Settings shows the same location.

## Install on a PC or Dedicated Server

Your PC and a Dedicated Server have separate Mods folders. Install the mod on the PC, the server, or both as the mod author recommends. See [the multiplayer quickstart](https://wiki.shroudforge.net/index.php/Quickstart:_Multiplayer "Quickstart: Multiplayer") for server setup.

## Source

This guide is based on the [ShroudForge Wiki quickstart: Install a Mod](https://wiki.shroudforge.net/index.php/Quickstart:_Install_a_Mod).
