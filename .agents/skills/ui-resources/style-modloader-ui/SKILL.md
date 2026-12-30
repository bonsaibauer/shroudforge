---
name: style-modloader-ui
description: Style Modloader pages, controls and dialogs through shared semantic design tokens, and maintain selectable theme presets such as Embervale. Use when adding or changing launcher UI elements while keeping functionality independent of the selected design.
---

# Style Modloader UI and Theme Presets

Read `.agents/skills/repository/repository-working-rules.md` and the affected components. Paths here are relative to the repository root.

## Canonical owners

- `modules/modloader/ui/launcher-design.css` owns shared launcher layout, navigation and Playing presentation. Components consume semantic CSS variables here.
- `modules/modloader/ui/themes/embervale.css` supplies the Embervale preset values and its selection-card preview. Read its current values instead of maintaining another token table.
- `modules/ui-resources/tokens.css` owns shared colours, type and interaction tokens used beyond this template.
- `modules/modloader/ui/show-play.tsx` owns the Playing page for **every** theme. `show-top-bar.tsx` and `app.tsx` own the existing navigation and actions.
- `modules/modloader/ui/themes/show-themes.tsx` and `theme-types.ts` own theme discovery, selection and resolution.
- `assets/themes/embervale-ruins.png` is the approved scenic background. Its provenance and generation prompt are in `assets/themes/embervale-ruins.md`.
- Use the reference-sampled matte texture in `assets/themes/embervale-menu-patina.png` at its natural scale on the navigation and settings surfaces.
- The ruins PNG is the scenic master. CSS uses its same-size quality-95 JPEG. The small lossless menu tile is bundled directly. Embedded data URLs in CSS custom properties must stay below Chromium's 2 MiB variable limit, including substitutions. Check the built HTML, not only source paths. An invalid material variable can erase the inner surface and expose a frame's backing colour.

## Visual intent

The separation of functionality from design applies throughout the Modloader, including mod pages, catalogues, server management, saves, the editor, settings and dialogs. Read a feature's existing stylesheet and shared controls before adding selectors. Extend semantic tokens rather than inventing a feature-specific palette or branching functional code by theme. Preserve semantic status colours and the domain colours of item artwork, maps and 3D scenes.

Embervale combines saturated dark petrol-green metal, muted ivory text, antique gold edges and misty forest ruins. Its brand uses the existing blue ShroudForge hammer at `assets/shroudedit-hammer.png`, matching the cool blue-green haze in the artwork. The wordmark is large ivory serif capitals over a small, widely tracked MODLOADER caption with fine gold lines at both sides. Keep it as live text in the UI. The standalone export is `assets/themes/embervale-brand.svg`. Use serif display typography for page headings, with readable sans-serif controls and body copy. Reserve semantic red, orange and green for meaningful states. Navigation icons share one quiet colour family.

The brand column has the same width as the sidebar. The navigation starts at the content gutter to its right. All top-level entries and right-side utilities stay in one row. The navigation is one fine-edged surface. Gold indicates hover and selection, with a small diamond at the active item. The Server item reuses the existing gold orbit animation. Language, runtime status and the unboxed settings cog share a baseline and remain secondary.

“Bereit für Embervale” and the prominent ruins panorama belong to **Spielen**, with Playing selected in the top navigation. On Playing, Discover shows the reference selection plate as the suggested catalogue entry. Only the current route gets aria-current. A different active sidebar route takes over the plate. Show actual installed mods and their existing icons, never decorative invented mod entries. Other functional pages retain readable, restrained surfaces.

The reference covers the full page composition, not only its palette. It shows a wide illustrated game-start card with a gold frame and filled gold play tile, followed by two narrower action cards for mod management and updates. Align all three cards at the same top and height at the reference width. Preserve their cut-corner outlines, icon placement, titles, secondary text and spacing. A divider and the recommended-mods area follow below. Use actual catalogue data for recommendations. Compare these structures explicitly and report unfinished differences instead of calling a palette-only implementation complete.

Frame corners have small inset curved shoulders, not large straight chamfers. Draw their fine contour with a nine-slice SVG border so corner size and line weight remain constant as a card grows. The active navigation diamond has a dark centre and a gold outline. The side navigation uses a compass, layers, a checked shield and circular update arrows. Installed sidebar entries use compact, single-line names alongside their real artwork. Keep version details on mod pages. Render interactive launcher symbols as native SVG paths at every size.

Do not override the shared `--sf-radius-*` tokens to impose ornament on ordinary controls. Preserve the existing geometry of checkboxes, switches, radio buttons, text fields, selects and segmented controls. Restrict the ornamental frame to the navigation rail and the explicitly designed cards. A build passing does not prove visual correctness. Inspect the running built UI before claiming that it matches the reference.

## Separate function and presentation

- Keep routes, visibility rules, loading, game launch, profiles, mod operations and update actions independent of the selected theme. Do not scatter `theme === 'embervale'` branches through functional components.
- Put reusable component styling in the shared launcher sheet. Consume semantic tokens such as `--sf-text`, `--sf-font-display`, `--sf-panel-background`, `--sf-sidebar-width`, `--sf-nav-frame`, `--sf-surface-radius` and `--sf-play-background`. A preset overrides only the values it needs. Do not hard-code Embervale colours into another feature's component.
- Keep the scenic image separate from UI text and controls. Reuse its bundled asset for the page, launch card and preview. Do not embed screenshots of an interface as a background.
- Fit new elements into the existing spacing, fine contours and restrained interaction hierarchy. Reuse `Icon`, `ModIcon`, existing controls and host commands.
- Keep the template selectable through the existing Client/Server theme preferences. Preserve other selections and defaults. Embervale is static artwork, not a particle theme. Respect both reduced-motion settings for the existing animations.

## Change and check

When adding a theme option, align `theme-types.ts`, selection cards, `modules/loader-config/loader.schema.json` and `modules/modloader/ui/host/save_loader_setting.rs`. Use the existing atomic configuration writer and save-setting command. Do not create another theme store, stylesheet injection service or settings file.

Add visible copy to every maintained locale through the shared translation workflow. Check the actual functional callers, inspect the full affected diff, run the existing locale validation and frontend build, and report any unverified visual behaviour. Review narrow windows, long translated labels, open dropdowns and keyboard focus when a UI inspection is authorized and available. Follow the repository's rules for tests and desktop builds.
