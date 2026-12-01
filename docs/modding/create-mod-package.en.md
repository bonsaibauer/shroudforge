# Mod packages and settings

This page explains the files inside a mod folder. If you are building your first mod, follow the [step-by-step lesson](https://bonsaibauer.github.io/shroudforge/en/#first). The [interactive settings example](https://bonsaibauer.github.io/shroudforge/en/#manifests) lets you change an example and see how it may look in the Modloader.

## The two information files

Every mod has **mod.json**. Think of it as the mod's information card: its name, ID, version, author, dependencies, and permissions.

A mod can also have **extended.mod.json**. This optional file holds its ShroudForge on/off state, player settings, groups, buttons, links, and short update notes. Its optional `launcher` field records the mod's origin: `EML` preserves the EML badge; `SF` or an omitted value means ShroudForge.

| File | What it contains |
| --- | --- |
| **mod.json** | Mod information in the EML format. |
| **extended.mod.json** | ShroudForge state and optional extra details for one mod. |
| **shroudforge/config/modloader-config.json** | Settings for the ShroudForge loader, built-in features, and storage locations. |
| **shroudforge/version.json** | Release version and build details. |
| **shroudforge/state.json** | Default status file created by the loader, such as mod and update information. The location is configurable in Settings. |

The placeholder **<id>** means the folder name of a mod, such as **world-editor**.

## Example: a small mod

The folder structure looks like this:

~~~text
my-first-mod/
├── mod.json
├── extended.mod.json
├── native-plugin.ini    # optional; declares a DLL to load
└── src/
    └── mod.lua
~~~

Mods can declare a package-local DLL in **native-plugin.ini**:

~~~ini
[Plugin]
Enabled=1
Dll=bin/example.dll
~~~

When enabled, ShroudForge loads the DLL with the Windows loader. Its `DllMain`
initialization runs as part of that load. No plugin-specific exports are
required. The DLL path must stay inside the package. This is the same
package-local DLL registration behavior exposed by EML's
`loader.runtime.register_dll(path)` API.

A DLL that should talk to the same mod's Lua code may also export
`ShroudforgeModNativeInit` from `modules/mod-runtime/native_bridge/shroudforge_mod_native.h`.
ShroudForge calls it once after the load. The DLL registers named functions,
and the mod's Lua code calls them with `shroudforge.native.call`. See the
`api-native` guide.

The mod's **mod.json** contains its basic information:

~~~json
{
  "id": "yourname.my-first-mod",
  "name": "My First Mod",
  "version": "1.0.0",
  "authors": ["Your Name"],
  "description": "My first ShroudForge mod.",
  "dependencies": [],
  "capabilities": ["runtime"]
}
~~~

- **id** is a unique name for the mod. Use letters, numbers, dots, underscores, or hyphens.
- **name** is the name players see.
- **version** is the mod's version, written as three numbers such as **1.0.0**.
- **authors** lists the people who made it.
- **dependencies** lists other mods that must be installed first. Use an empty list when there are none.
- **capabilities** lists the mod's declared access needs: **patch**, **export**, **runtime**, or **runtime-register-dll**. The last one schedules an EML mod that uses package-local native DLL registration for the runtime. The registration API checks the current phase and package path; it does not check this specific capability.

Each dependency has a mod **id** and a SemVer **version** requirement. Set
**optional** to `true` when the mod may run without that dependency; the default
is `false`. An installed dependency must still match its version requirement.
For example:

~~~json
"dependencies": [
  { "id": "helper-mod", "version": "^1.2.0" },
  { "id": "extra-integration", "version": ">=2.0.0, <3.0.0", "optional": true }
]
~~~

The loader orders dependencies before their consumers and reports missing,
disabled, incompatible, conflicting, or cyclic dependencies per mod. A blocked
mod is skipped while the game can continue to start. Runtime mods also require
their mandatory dependencies to be active before lifecycle callbacks run. The
special id `shroudforge-api` checks the installed ShroudForge Lua API version.
The special id `shroudforge` checks the installed ShroudForge release, for
example `{ "id": "shroudforge", "version": ">=1.8.1" }` for a mod that uses
functions first published in 1.8.1. A mod whose requirement does not match is
blocked, and its Dependencies tab shows the installed release. The built-in
ids `shroudforge-api` and `shroudforge` take precedence over mod packages with
those IDs, so do not use them as package IDs.
Dependencies express planning and availability requirements; they do not
automatically export functions or create shared globals. Cross-mod module
loading uses the existing `require("mods.<id>.<module>")` support separately.
`capabilities` describes the loader features a mod uses.

The current [manifest schema](https://shroudforge.net/schemas/1.8.2/manifest.schema.json) defines every accepted field.

## Add a switch or slider

The optional **extended.mod.json** file can add settings to the Modloader. For example:

~~~json
{
  "$schema": "https://shroudforge.net/schemas/1.8.0/extended.mod.schema.json",
  "schemaVersion": 1,
  "targets": ["client"],
  "enabled": true,
  "launcher": "SF",
  "settings": {
    "allowDescent": {
      "value": false,
      "label": "Allow downward movement",
      "description": "Let the character move down during flight."
    },
    "flightSpeed": {
      "value": 1.0,
      "label": "Flight speed",
      "control": "slider",
      "min": 0.2,
      "max": 3.0,
      "step": 0.1
    }
  },
  "groups": [
    {
      "label": "Flight",
      "settings": ["allowDescent", "flightSpeed"]
    }
  ]
}
~~~

Here, **allowDescent** starts switched off. **flightSpeed** starts at **1.0** and can be changed between **0.2** and **3.0**. The group puts both settings under the heading **Flight**.

The default control follows the value: a boolean shows a switch, a string shows a text field, and a number shows a number field. In this example, `control: "slider"` makes `flightSpeed` a slider with the given limits. Adding `options` makes a single value a dropdown; an array needs `options` and becomes a multi-select. You can choose one of the 12 controls explicitly with `control`. Choice controls need `options`; use the option keys as values and their strings as the names shown to players. `min`, `max`, and `step` apply to numbers. `minLength` and `maxLength` apply to text.

A group listing a key in `groups[].settings` controls where it appears. An ungrouped setting appears in the default Settings group. The Lua code reads that same key with `shroudforge.settings.get(key, fallback)`. The [extension schema](../../modules/modloader/manifest/extended.mod.schema.json) lists every accepted field; the package reader also checks that setting defaults, choices, and group references make sense together.

## Connect a Modloader setting to Lua

A setting has a definition in `extended.mod.json` and a read in `src/mod.lua`. Use the same setting key in both files. The label is only the text players see; Lua looks up the key.

This valid example creates a text field and places it under the **Greeting** heading:

```json
{
  "$schema": "https://shroudforge.net/schemas/1.8.0/extended.mod.schema.json",
  "schemaVersion": 1,
  "enabled": false,
  "settings": {
    "greeting": {
      "value": "Hello from my mod!",
      "label": "Greeting",
      "description": "Message shown by the mod.",
      "control": "text",
      "maxLength": 120
    }
  },
  "groups": [
    { "label": "Messages", "settings": ["greeting"] }
  ]
}
```

- `greeting` is the key your Lua code reads.
- `value` is the default and must match the kind of value: `true`/`false`, text, a number, or a list.
- `label` and `description` are shown to the player. They do not change the value Lua receives.
- `control` chooses the visible input. The supported controls are `toggle`, `checkbox`, `text`, `textarea`, `number`, `slider`, `select`, `radio`, `segmented`, `multiselect`, `keybind`, and `color`.
- `min`, `max`, and `step` set number limits. `minLength` and `maxLength` set text limits.
- `options` gives choices to `select`, `radio`, `segmented`, and `multiselect`. List values need `options`. A scalar value with `options` defaults to a select; a list defaults to a multi-select.
- An option's label can also be an object `{ "label": "Twigs", "group": "Materials" }`. A multi-select whose options carry a `group` shows one tab per group plus **All** above its list. A multi-select with more than 12 options also gets a search field and an "only switched on" filter; the search covers every group.
- `enabledWhen` disables and dims a setting until another setting has the selected value. For example, `{ "setting": "timeMode", "equals": "fixed" }` keeps a duration slider visible but unavailable while the player chooses original recipe times.
- `applyAt` labels when the setting takes effect: `live` or `restart`. `restartRequired` must agree with that value. `assetPreparation: true` adds an asset preparation label, so a live setting can show that it also affects the next startup asset pass.
- A group must list a setting key in `settings` for that setting to appear under the group in the Modloader. Each setting can appear in one group.
- The optional top-level `presets` object turns a string setting into a preset controller, like a game's Quality choice. Choosing a preset sets each listed setting to that preset's value. Editing one of those settings by hand selects the controller's `custom` value. For example, `"presets": { "quality": { "settings": ["viewRange"], "values": { "low": { "viewRange": 64 }, "high": { "viewRange": 256 } } } }` needs a `quality` setting with the options `low`, `high`, and `custom`.
- `tab: true` shows a group as its own tab on the mod page, next to a **Settings** tab that holds the other groups. Use it for long or specialised settings, such as a big choice list. Without tab groups the mod page has no tab bar.

Read the value in Lua with the ShroudForge API:

```lua
local greeting = shroudforge.settings.get("greeting", "Hello from my mod!")
shroudforge.log.info(greeting)
```

The first argument is the exact key from `extended.mod.json`. The second is a fallback used if that key has no value. Keep its type the same as the setting's `value`. The `runtime` permission belongs in `mod.json` for a mod using the ShroudForge runtime API.

When a player changes the text, the Modloader saves it at `settings.greeting.value` in the same `extended.mod.json`. The loader passes the saved value to the running runtime mod. Read it inside a lifecycle or action callback each time the mod needs the current value; a local variable created once at module load will keep the old value. The [starter mod](https://github.com/bonsaibauer/shroudforge/tree/HEAD/docs/examples/starter-mod) shows this pattern with `shroudforge.settings.get`, `shroudforge.ui.on_action`, and a matching action ID.

The [extension schema](../../modules/modloader/manifest/extended.mod.schema.json) defines the JSON fields. The loader also checks relationships such as group references and whether a default value matches its choices.

## What happens to player choices?

When someone changes a setting, the Modloader writes that choice into the mod's own **extended.mod.json**. Updating a mod replaces its package and may reset those choices. Settings migration is not supported.

Packages without **extended.mod.json** are treated as EML; ShroudForge mods always include the extension. For packages with an extension, only an explicit `"launcher": "EML"` preserves the EML badge. The loader writes that marker when it first adds an extension to an EML package; the original **mod.json** stays untouched. `launcher: "SF"` can be written explicitly, but is optional because missing or other values in an existing extension are treated as SF.

The search controls do not change saved setting values. Existing string option labels and groups without `tab` remain valid, so existing mod packages need no migration. A package that uses grouped option objects, `tab: true`, or `optionGroups` in its locale files needs a ShroudForge build that supports those fields because older builds reject them.

## Groups, buttons, and links

Groups put related settings under one heading. A group may also contain buttons that ask the mod's Lua code to perform an action. Links open the creator's project pages. Short update notes can explain what changed in a new version.

These are ways to present a mod in the Modloader; they do not grant access. The mod must still declare its needs in **mod.json**: **patch**, **export**, **runtime**, or **runtime-register-dll** to schedule EML DLL registration during runtime.
