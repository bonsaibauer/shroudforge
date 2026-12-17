# Umstiegsplan von 1.8.5 auf 1.9.0

## Ziel und Ablauf

1.8.6 bleibt vollständig auf der bisherigen Spielordner-Architektur. Das Update verschiebt keine Dateien und ersetzt den vorhandenen Updater nicht. In der Updates-Seite gibt es eine Aktion für den Desktop-Installer. Sie prüft zuerst den gewählten Spielordner und dessen `version.json`-Manifest. Ist die Installation geeignet, schreibt 1.8.6 den absoluten Spielordner in eine kleine Handoff-Datei und öffnet anschließend die Release-Übersicht. Das funktioniert unter Windows, Linux und macOS. Der Nutzer lädt dort den 1.9.0-Desktop-Installer herunter und installiert ihn.

Der Handoff liegt im lokalen Anwendungsdatenordner der Desktop-App. Unter Windows ist das `%LOCALAPPDATA%/com.shroudforge.modloader/migration-handoff.json`, unter Linux `$XDG_DATA_HOME/com.shroudforge.modloader/migration-handoff.json` oder `~/.local/share/com.shroudforge.modloader/migration-handoff.json`, unter macOS `~/Library/Application Support/com.shroudforge.modloader/migration-handoff.json`. Die Datei enthält ein Schema und höchstens 32 Spielordner. Sie enthält keine Mods, Einstellungen oder Spielstände.

Der 1.9.0-Installer installiert die Desktop-App in ihrem eigenen Anwendungsordner. Beim ersten Start übernimmt die App gültige Handoff-Einträge in `installations.json`. Zusätzlich entdeckt sie Steam-Installationen. Ein nicht automatisch gefundener Spielordner lässt sich über die Ordnerauswahl hinzufügen. Nach der Auswahl startet der Nutzer die Legacy-Migration über die Updates-Seite.

Die Migration lädt das passende Client- oder Serverpaket, prüft Release-Manifest und SHA-256 und installiert die Dateien über die vorhandene transaktionale Update-Pipeline. Die Migration endet mit dem 1.9.0-Manifest im Spielordner. Die Desktop-App bleibt separat installiert.

## Konflikte und Schutzmaßnahmen

| Bereich | Möglicher Konflikt | Behandlung |
| --- | --- | --- |
| Installationspfad | Der alte Installer kennt benutzerdefinierte Steam- oder Spielordner nicht zuverlässig. | 1.8.6 übergibt den ausgewählten Ordner. Der 1.9.0-Installer entdeckt Steam-Pfade und bietet eine Ordnerauswahl für weitere Installationen. |
| Alte Programmdateien | Alte Launcher, Updater und Proxy-DLLs liegen im Spielordner. | Die neue Transaktion ersetzt nur Dateien aus dem geprüften Releasepaket. Veraltete Dateien werden nur entfernt, wenn das installierte `managedPaths`-Manifest ihren Besitz durch ShroudForge belegt. |
| Client- und Serverpaket | Ein Server könnte versehentlich das Clientpaket oder umgekehrt erhalten. | Die Rolle wird aus `enshrouded.exe` beziehungsweise `enshrouded_server.exe` bestimmt. Das Release-Manifest muss dieselbe Rolle enthalten. |
| Vorhandene Dateien ohne Eigentumsnachweis | Ein fremdes oder benutzerverwaltetes Spieldatei könnte denselben Zielpfad verwenden. | Existiert eine Zieldatei, die nicht im alten Eigentumsmanifest steht, muss ihr Inhalt bereits exakt dem geprüften Release entsprechen. Andernfalls bricht die Migration vor dem Schreiben ab. |
| Benutzerdateien | Mods, Einstellungen, Profile, Backups oder Spielstände könnten versehentlich entfernt werden. | Diese Daten liegen außerhalb der ausgewiesenen Programmdateien. Unbekannte Dateien werden nicht als veraltet behandelt. Die Migration führt keine Bereinigung von Benutzerordnern aus. |
| Alter Client-Launcher | `shroudforge/shroudforge.exe` hat im Managed-Client weiterhin dieselbe Position, dort liegt dann der Client-Helfer. | Beim Client wird die Datei durch den geprüften Helfer ersetzt. Beim Server darf sie nur entfernt werden, wenn das alte Manifest sie als ShroudForge-Datei ausweist. |
| Alter Updater | `shroudforge/shroudforge-updater.exe` gehört nicht mehr zum Managed-Paket. | Die Datei wird nur entfernt, wenn das alte Manifest sie als verwaltet ausweist. Die neue Desktop-App führt Updates aus. |
| Abbruch oder Schreibfehler | Ein Prozess endet nach einem Teil der Dateiersetzungen. | Die Installation läuft über dieselbe Transaktion mit Rollback-Sicherung. Das Versionsmanifest wird zuletzt geschrieben. Ein Fehler lässt den alten Installationszustand wiederherstellen. |
| Laufendes Spiel | Enshrouded sperrt Dateien während des Betriebs. | Der Queue-Worker wartet auf das Ende des Spiels. Bis dahin bleiben die geprüften Dateien gestaged und werden nicht ersetzt. |
| Handoff beschädigt oder veraltet | Die Handoff-Datei ist ungültig oder der Spielordner wurde verschoben. | Ungültige Einträge werden nicht importiert und die Handoff-Datei wird nicht gelöscht. Steam-Erkennung und manuelle Ordnerauswahl bleiben verfügbar. |

## Ältere Installationen

Direkt migriert werden Installationen, deren `version.json` eine gültige Version, `managedPaths` und mindestens eine vorhandene ShroudForge-Programmdatei belegt. Die 1.8.x-Releases und 1.7.9 enthalten dieses Eigentumsmanifest.

Bei älteren Installationen ohne ausreichendes Eigentumsmanifest darf 1.9.0 keine unbekannten Dateien entfernen oder überschreiben. Die Desktop-App erkennt diese Fälle und erklärt, dass zuerst der installierte Legacy-Updater das Bridge-Release 1.8.6 installieren muss. Das Bridge-Release schreibt das vollständige `managedPaths`-Manifest. Danach kann die Desktop-App die Managed-Migration erneut ausführen. Der Installer verwendet dieselbe Client- oder Serverauswahl und dieselbe Transaktion.

## Release- und Review-Reihenfolge

1. 1.8.6 zuerst mit dem Komplett-ZIP und seiner Prüfsumme veröffentlichen. Updater ab 1.6.3 finden darüber das Brückenrelease.
2. 1.9.0 Dev und Stable mit Desktop-Installern, CLI und den verwalteten Client- und Serverpaketen samt Prüfsummen veröffentlichen. Das Komplett-ZIP `shroudforge-1.9.0-<Buildnummer>.zip` und seine Prüfsumme entfallen, damit die alten Updater 1.8.6 als passendes Update auswählen. 1.9.0 Stable bleibt auf GitHub als „Latest“ markiert.
3. Windows testen: 1.8.5-Spielordner wählen, Bridge-Aktion öffnen, 1.9.0-Desktop-Installer ausführen, Handoff importieren, Client und Server migrieren.
4. Linux und macOS testen: 1.8.6-Handoff prüfen sowie Steam-Installationen erkennen oder benutzerdefinierte Spielordner hinzufügen. Danach dieselbe Managed-Migration ausführen.
5. Für jede Plattform Abbruch während Download, Validierung und Dateiersetzung sowie einen erneuten Start nach Rollback prüfen.
