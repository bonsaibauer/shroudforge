# Embervale ruins artwork

Generated with the built-in Imagegen tool on 2026-12-30 from the user-approved ShroudForge design proposal. The PNG remains the source master. The UI bundles a same-size, quality-95 JPEG copy, with text and controls rendered separately. No external runtime image request is required. The smaller encoding keeps the embedded CSS variable below Chromium's 2 MiB limit.

Final generation prompt:

> Create a clean standalone scenic BACKGROUND ART asset by extracting and extending the misty ruined forest world from the provided approved ShroudForge UI design reference. The reference is a composition and art direction reference. Output ONLY the scenery, remove EVERY UI element, text, logo, icon, line, border, button, card, menu and sidebar. The result is a single continuous high quality panoramic fantasy landscape approximately 2048x1024. Recreate faithfully the beautiful background from that design: enormous ancient weathered stone aqueduct arches and a ruined tower on a forested rocky ridge toward the RIGHT half, ragged small faded ochre cloth banners hanging from the arches, moss and ferns, layered conifer forest and blue-green misty ravines stretching into the distance. The LEFT third is darker, quiet deep petrol forest and atmospheric fog with no prominent focal structures, usable as negative space behind readable UI text later. Upper right softly illuminated pale teal fog, lower area naturally falls into very dark forest teal shadows. Sophisticated cinematic matte painting with detailed stone and botanical textures, Enshrouded-inspired enchanted medieval wilderness mood. Muted charcoal-petrol and cool teal haze, hints of antique gold vegetation and banners. No people, creatures, weapons or foreground items. No words or symbols. No interface. No watermark. No border. Edge-to-edge scenery. Preserve the reference's restrained atmosphere and ruins composition, not a completely different location.

## Launch card

`embervale-play-panorama.jpg` supplies the wide desktop header. Its crop follows the reference from the bottom of the navigation to the top of the action row. The three lines of type are rendered by the launcher. Narrower layouts use the taller scene above to accommodate stacked actions.

The launch card uses a separate panorama, `embervale-launch-ruins.jpg`. It was restored from the reference card with its lettering, frame and play tile removed. The landscape fills the card at every window size. The play tile, translated action label and mode description are rendered independently.

## Page scenery

The market, vault, forge, watchtower, library and hall JPEGs are individual crops of the six-panel ImageGen artwork made for the Embervale showcase. The theme assigns these as right-aligned backgrounds with dark overlays for readability. Each route keeps the same shared layout and controls.

The sidebar uses a portrait ImageGen companion to the original ruins illustration, with low-contrast distant arches and an open canopy in muted teal. The translucent overlay keeps the navigation legible above the scene. The start screen uses the existing wide ruins illustration and menu material.

## Brand export

The active template uses the existing blue hammer from assets/shroudedit-hammer.png. embervale-brand.svg combines that original image with editable ivory serif text and the tracked MODLOADER caption. The application renders its wordmark as live text through the shared Brand component.

## Menu material

`embervale-metal.png` was generated with Imagegen as a mottled material. The runtime uses embervale-menu-patina.png, a text-free 126 × 164 pixel sample at (246, 241) in the approved 2032 × 774 reference. Mirroring the sample on both axes makes its edges meet when tiled. Menu surfaces remain opaque, matching the approved design reference.

Final generation prompt:

> Create a seamless tileable premium fantasy game UI material texture, edge-to-edge flat square swatch with no objects or perspective. This will be the dark mottled green surface underneath the ShroudForge Embervale launcher's menus, sidebar and cards. Closely match the dark rich PETROL GREEN blackened metal from the approved Enshrouded-inspired UI: saturated deep forest green #0c211b, near-black green #071410, subtle cooler smoky green #16372d. Beautiful soft cloudy marbling and irregular fine patina, faint hand-forged metal grain, extremely fine worn mineral flecks. Restrained low contrast and matte finish, no strong scratches, no obvious repetitive pattern, no large decorative symbols. It should look carefully crafted and naturally mottled rather than a flat green fill or a smooth gradient. No vivid emerald or neon green. No blue patches. No gold lines. No border, no logo, no words, no icons, no interface, no light source, no edge lighting, no vignette. Consistent overall illumination so the texture repeats seamlessly in both directions. Surface pattern should remain legible as a subtle texture behind ivory UI text, never distract.
