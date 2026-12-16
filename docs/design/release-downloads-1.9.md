# Plattform-Downloads ab ShroudForge 1.9.0

Auf shroudforge.net bleiben die vorhandenen Karten **Latest stable** und **Latest development** der Einstieg. Sobald ein Release zusätzliche Paketdateien hat, öffnet der bisherige Download-Button die Auswahl **Choose download** direkt in seiner Karte. Im Archiv steht dieselbe Auswahl am jeweiligen Build. Releases mit einem einzelnen ZIP haben weiterhin ihren direkten Download-Button. Bei der Recherche zeigte die Produktionsseite 1.8.4. Die GitHub-API lieferte 1.8.5 als jüngsten stabilen Release. [ShroudForge Downloads](https://shroudforge.net/) · [GitHub Releases](https://github.com/bonsaibauer/shroudforge/releases)

## Auswahl und Dateiformate

| Gruppe | Dateien pro Release |
| --- | --- |
| Windows | Installer als `.exe` für x64 und ARM64 |
| Linux | AppImage und DEB, jeweils für x64 und ARM64 |
| macOS | Eine universelle `.dmg` für Intel und Apple Silicon |
| Server, CLI & ZIPs | `shroudforgectl` für alle fünf Architekturziele, eigenständiges ZIP und ZIPs für verwaltete Clients und dedizierte Server |

Die Auswahl verwendet die Paketnamen aus den Buildskripten. Jede Zeile benennt das Paket oder die Architektur, zeigt die Dateigröße und verlinkt auf die konkrete GitHub-Datei des ausgewählten Builds. Daneben steht die zugehörige SHA-256-Datei, sobald GitHub sie für dieses Paket führt. Ein fehlendes Paket erzeugt keine Downloadzeile. Das gilt auch für fehlende Plattformen in einzelnen Entwicklungs-Builds. [Plattformpakete](../../dev/build/package_platform.ps1) · [Verwaltete ZIPs](../../dev/build/package_managed.ps1) · [GitHub-Asset-Dokumentation](https://docs.github.com/en/rest/releases/assets)

Die Prüfsumme pro Paket und der bestehende Security-Bericht haben unterschiedliche Bezugsgrößen. Der VirusTotal-Link in der Release-Karte nennt deshalb ausdrücklich das eigenständige ZIP. Für die manuelle Installation gilt weiterhin die Anleitung zum Standalone-ZIP. Die Linux- und macOS-Downloads enthalten die Desktop-App. Die Launch-Pfade für das Spiel verwenden laut 1.9.0-Changelog Proton unter Linux beziehungsweise CrossOver unter macOS. [Changelog 1.9.0](../../changelog/1.9.0.md)

## Gestaltung und README

Die Auswahl übernimmt die dunklen Flächen und Button-Stile der Website. Jede Gruppe erhält eine dezente Akzentlinie, ein sichtbares Plattformlabel und ein Plattformzeichen auf einer hellen Fläche. Die Zeilen bleiben schmal genug für die bestehenden Release-Karten und können bei wenig Platz umbrechen. Der Button öffnet die Auswahl auch per Tastatur, da er das native HTML-Element `details` verwendet. Als Referenz für die sichtbaren Paketformate und Architekturen diente Blenders Downloadseite. [Blender Downloads](https://www.blender.org/download/)

In der GitHub-README stehen vier eigenständige SVG-Kacheln in einer zentrierten Zeile. Jede Kachel ist 200 × 148 Pixel groß und belegt 22 Prozent der verfügbaren Breite. Ihre Links führen zur Plattformgruppe der Downloadseite, sobald eine passende Datei dort veröffentlicht ist. Der vorhandene Security-Banner bleibt mit der GitHub-Sicherheitsübersicht verlinkt.

| Kachel für GitHub | Symbol für die Website | Bildquelle |
| --- | --- | --- |
| [Windows](../../assets/downloads/tile-windows.svg) | [Windows-SVG](../../assets/downloads/icon-windows.svg) | Blaues Windows-Zeichen von Microsoft. [SVG-Quelle](https://commons.wikimedia.org/wiki/File:Windows_logo_-_2021.svg) |
| [Linux](../../assets/downloads/tile-linux.svg) | [Linux-SVG](../../assets/downloads/icon-linux.svg) | Original-Tux von Larry Ewing (lewing@isc.tamu.edu) und The GIMP. Das Original-PNG ist direkt in die SVGs eingebettet. [Originaldatei](https://commons.wikimedia.org/wiki/File:Tux.png) |
| [macOS](../../assets/downloads/tile-macos.svg) | [Apple-SVG](../../assets/downloads/icon-macos.svg) | Schwarzes Apple-Logo von Apple Inc. [SVG-Quelle](https://commons.wikimedia.org/wiki/File:Apple_logo_black.svg) |
| [CLI & ZIP](../../assets/downloads/tile-tools.svg) | [Terminal-SVG](../../assets/downloads/icon-tools.svg) | Neutrales Terminalsymbol für ShroudForge |

Die Markenrichtlinien bleiben für die öffentliche Nutzung der Zeichen maßgeblich. Microsoft beschreibt in seinen Windows-Richtlinien Einschränkungen für die Kennzeichnung von Drittsoftware. Apple nennt für die Nutzung des Apple-Logos auf Websites eine ausdrückliche Markenlizenz. [Microsoft Windows-Richtlinien](https://cdn-dynmedia-1.microsoft.com/is/content/microsoftcorp/microsoft/mscle/documents/presentations/Windows_trademark_guidelines_2025.pdf#page=4) · [Apple-Markenrichtlinien](https://www.apple.com/legal/intellectual-property/guidelinesfor3rdparties.html)
