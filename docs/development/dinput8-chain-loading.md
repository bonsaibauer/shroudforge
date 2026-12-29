# ShroudForge and Kiln through dinput8-chain.ini

References, in order:

1. [Original EMF shared specification](https://github.com/matenm/emf-enshrouded/blob/main/docs/modding/dinput8-chain.md).
2. [ShroudForge standard and implementation notes](https://wiki.shroudforge.net/index.php?title=DInput8_chain_loading_standard).
3. [Kiln's existing chain contract, section 5.3](https://github.com/Kiln-Team/kiln/blob/main/docs/kiln/launcher/contracts.md#53-chainini-chainonceini-dinput8-chainini).

This applies to the upcoming ShroudForge 1.8.6 and 1.9.0. Published 1.8.5 binaries are unchanged.
Both loaders need the corresponding chain-loading changes. Renaming an older DLL alone is insufficient.

## ShroudForge owns the root proxy

Place these files next to `enshrouded.exe` or `enshrouded_server.exe`:

```text
dinput8.dll                  ShroudForge's single merged DLL
kiln-loader.dll              Kiln's proxy DLL, renamed from its dinput8.dll
dinput8-chain.ini
shroudforge/                 ShroudForge's existing files
kiln/                       Kiln's unchanged companion files
```

```ini
[Chain]
kiln-loader.dll
```

## Kiln owns the root proxy

```text
dinput8.dll                  Kiln's proxy DLL
shroudforge-loader.dll       ShroudForge's same merged DLL
dinput8-chain.ini
shroudforge/
kiln/
```

```ini
[Chain]
shroudforge-loader.dll
```

These shared-section examples work for either host. Kiln's installer records a displaced modern
ShroudForge DLL in its own `[Kiln]` section of the same file. ShroudForge's updater recognizes that placement,
updates the alias and preserves Kiln's root proxy. Installing ShroudForge into an existing Kiln installation
also selects the alias and adds its shared entry. Its normal backup and rollback include the INI edit.
Do not extract a release ZIP over another loader's `dinput8.dll` manually. Use the existing installer/updater,
or put the renamed artifact at the path above while the game is closed.

Each product still has one production bootstrap DLL. Root DirectInput exports forward to System32.
Chained loaders initialize through their existing startup gates, which run before game code and outside the
Windows loader lock. The shared list accepts root-relative DLLs, shared and own sections in file order,
quoted names, comments and supported encodings. Self copies, duplicates and invalid paths are skipped.
A failed DLL load is reported without making other chain entries fail.

`ShroudforgeChainInfo` ABI 1 identifies the merged ShroudForge bootstrap with this initialization contract.
Kiln continues to reject old ShroudForge helpers as chain entries. Its existing ShroudForge/SFI process
checks stand aside when the standalone ShroudForge bootstrap is loaded.

Uninstall removes only root DLLs matching ShroudForge's recorded release digest. Kiln's uninstall verifies
and restores an updated ShroudForge alias against its current release manifest. An unknown DLL is preserved.
The existing legacy cleanup job and queue remain the only DLL cleanup implementation.

Kiln's server start-time staged runtime update still targets the root proxy. A chained Kiln proxy keeps that
update staged instead of replacing ShroudForge. Apply it through Kiln's existing installer with the game closed,
which can make Kiln the root host and chain ShroudForge. Remote 1.9.0 deployments require the shared alias entry
when Kiln owns the root. Game and native-mod hook compatibility still needs live client/server validation.
