# Kiln-Übernahme

Quelle ist `A:/Github/kiln`, Commit `3b8a67aa5ec36f494fa5f624596da20c1c855072`. Die ursprünglichen MIT-Hinweise bleiben erhalten. Die vollständigen Lizenztexte und Autoren sind in der [CREDITS.md](../../CREDITS.md) verzeichnet.

Übernommen wurden die verwendeten Editoransichten unter `launcher/src/editor/kiln`, ihre Binärformate unter `shared`, die Tabellen unter `data` und die verwendeten Daten- und Validierungsfunktionen aus `src`. Die Spielstandansichten stammen aus `SavesPage.tsx`, `SaveArchives.tsx`, `SaveBackups.tsx` und `SaveTransfer.tsx`. Der begrenzte, ausschließlich lesende Weltgrößenscanner stammt aus `crates/kiln-manage/src/saves/voxel_envelope.rs`.

ShroudForge verwendet seine vorhandenen Komponenten und Designvariablen für den Rahmen und behält die visuellen Inventar-, Ausrüstungs- und Fähigkeitenansichten bei. Die Texte stehen im gemeinsamen Übersetzungskatalog. Für Sprachen ohne entsprechende Kiln-Übersetzung sind englische Ausgangstexte hinterlegt.

Die Anbindung ersetzt Kilns Tauri-Befehle durch den vorhandenen ShroudForge-Befehlsweg. Native Dateidialoge, Befehlsantworten, Toasts und Aktivitätsmeldungen verwenden die bestehenden Anwendungsdienste. Die lokale Grafikaufbereitung übernimmt Kilns `gameart`-Implementierungen für Editor, Porträts, Frisuren, Stimmen, Geometrie, Materialien, Texturen, Grundposen und Kameras. Archiv- und Reflection-Zugriff laufen durch den vorhandenen KFC-Parser. Der vorhandene Eigentümer der Originaldateien liefert die geprüften unveränderten Spieldaten. Die Ergebnisse liegen unter dem konfigurierten Cache in `save-editor/<Cachekennung>/{editor,character}`. Ein Dateischloss schützt jede Aufbereitung auch zwischen Prozessen. Es werden keine Spielgrafiken mitgeliefert oder aus dem Internet geladen.

Fehlende Inventar- und Talentgrafiken werden auch bei laufendem Spiel automatisch vorbereitet. Die Aufbereitung liest die Spielressourcen und schreibt ausschließlich in den Grafikcache. Solange die Grafiken fehlen, zeigt der Editor den Vorbereitungsstatus an. Noch nicht geladene Bilder erzeugen keine leeren Browser-Bildrahmen. Die Schreibsperre für Spielstände bei laufendem Spiel bleibt bestehen.

Die Oberfläche verwendet die gemeinsamen Karten, Auswahlfelder, Unterreiter, Dialoge und Designvariablen. Inventar und Aussehen wachsen mit ihrem Inhalt und verwenden den vorhandenen Seiten-Scrollbalken. Die Wissensliste zeigt alle gefilterten Einträge. Punkte und Attribute liegen außerhalb des Talentbaums. Der gemeinsame Übersetzer löst Kilns Pluralformen auf. Die ursprünglichen Binärformate und Bearbeitungsregeln bleiben in den übernommenen Editor-Dateien.

`loader-config` bleibt Eigentümer der Clientprofil-Auswahl und des Profilwechsels. Das erste Profil heißt „Profil 1“. Vorhandene gemeinsam genutzte Spielstände werden bei der ersten Profilverwaltung für bestehende Profile übernommen. Neue Profile beginnen mit leeren Spielständen. Kopieren übernimmt die auf dem Datenträger gespeicherten Spielstände des aktiven Profils. Umbenennen verändert keine Spielstanddaten. Entfernen verwendet weiterhin die vorhandene Papierkorbsicherung des Profils.

Die Profil-Spielstände liegen unter `shroudforge/client-profiles/<id>/saves`. Backups und Archive verwenden denselben geprüften Dateisatz unter dem vorhandenen Backup-Verzeichnis. Das atomare Schreiben bleibt bei `loader-config::config::write_bytes`. Ein vorübergehendes Journal sichert den Wechsel der aktiven Dateien mit dem bestehenden Konfigurationswechsel ab. Getrennte Kiln-Profile, ein zweiter Konfigurationsschreiber und Kilns Laufzeit werden nicht eingebaut.

Das Übertragungsformat `shroudforge-save-transfer.json` in einem ZIP enthält die ausgewählten Spielstände und bei vollständigem Export auch die gemeinsamen Spieleinstellungen. Es ersetzt die Kiln-spezifische Übertragung von Laufzeitdaten. Kiln-spezifische Lager- und Aussehensschichten benötigen weiterhin die dazugehörigen Moddaten und Laufzeit.

Die Datei [ui/editor/UPSTREAM.md](ui/editor/UPSTREAM.md) dokumentiert unverändert die vorgelagerte Anpassung des Enshrouded Save Editors durch Kiln.
