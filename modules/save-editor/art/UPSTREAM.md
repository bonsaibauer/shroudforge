# Lokale Grafikaufbereitung

Übernommen aus `A:/Github/kiln/crates/kiln-manage/src/gameart`, Commit `3b8a67aa5ec36f494fa5f624596da20c1c855072`, MIT-Lizenz. Die vollständige Lizenz liegt in [Kiln-LICENSE.txt](../../../assets/licenses/Kiln-LICENSE.txt).

`editor.rs`, `looks.rs`, `image.rs`, `work.rs`, `res.rs`, `blob.rs` und `character/` bewahren Kilns Auswahl-, Bild-, Modell-, Material-, Animations- und Ausgabeformate. Die Quellpfade wurden an das eigenständige ShroudForge-Modul angepasst. Nicht benötigte Karten- und Kiln-Mod-Verwaltung werden hier nicht eingebaut.

`kfc.rs` und `refl.rs` bilden Kilns Leseverträge auf den vorhandenen KFC-Parser ab. Der Eigentümer `game-files::originals` prüft und wählt unveränderte Originaldateien. `texture.rs` verwendet den gemeinsamen Bilddecoder und schneidet dessen vollständige Randblöcke auf die tatsächlichen Bildmaße zu. `names.rs` liest die vom Editor benötigten Gegenstands-, Talent- und Wissensnamen aus denselben reflektierten Spielressourcen.

`support.rs` bindet das atomare Schreiben an `loader-config` an. Die Steuerung, Fortschrittsabfrage, Abbruchanforderung und Dateiausgabe liegen in `read_editor_art.rs`. Die Dateien werden im konfigurierten Cache erzeugt. Die Spieldateien bleiben Lesequellen.
