# Umstiegsplan von 1.8.5 auf 1.9.0

## Ziel und Ablauf

1.8.6 bleibt vollständig auf der bisherigen Spielordner-Architektur. Der Übergang erscheint als normaler Eintrag „ShroudForge Desktop“ in der Updates-Liste. Der separate Migrationsknopf und der Befehl `prepare-desktop-migration` wurden mit Commit `8160975d` entfernt. Der Nutzer wählt den Updateeintrag und startet ihn über die vorhandene Installationswarteschlange.

Der Windows-Updater lädt den ausgewählten Plattform-Installer herunter und prüft dessen SHA-256. Beim direkten Start übergibt er den gewählten Spielordner in `%LOCALAPPDATA%/com.shroudforge.modloader/migration-handoff.json`. Die Datei enthält ein Schema und höchstens 32 absolute Spielordner. Sie enthält keine Mods, Einstellungen oder Spielstände. Installer anderer Plattformen können heruntergeladen werden, werden vom Windows-Updater jedoch nicht direkt gestartet.

Der 1.9.0-Installer installiert die Desktop-App in ihrem eigenen Anwendungsordner. Der Windows-Installer ruft anschließend `--finish-installation` auf und setzt bestehende Client-Installationen über dieselbe Update-Transaktion fort. Diese automatische Client-Fortsetzung stammt aus Commit `64e55d60` im 1.9.0-Branch. Sie benötigt das zum Desktop-Build gehörende veröffentlichte Client-Paket. Die Desktop-App übernimmt gültige Handoff-Einträge in `installations.json` und entdeckt zusätzlich Steam-Installationen. Weitere Spielordner lassen sich über die Ordnerauswahl hinzufügen.

Client und Server können ihren Übergang über die normale Updates-Liste des jeweils ausgewählten Spielordners ausführen. Dafür muss der 1.9.0-Update-Check bei einem gültigen Legacy-Manifest das verwaltete Client- beziehungsweise Serverpaket auswählen. Die Auswahl des weiterhin installierten Legacy-Pakets würde den Übergang blockieren, weil ab 1.9.0 keine Legacy-ZIP mehr veröffentlicht wird. Der Server wird unabhängig vom Client aktualisiert. Ein zusätzlicher Migrationsknopf ist für keinen dieser Abläufe vorgesehen.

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

1. Den 1.8.6-Bridge-PR in den Branch `1.8.6` übernehmen und veröffentlichen. Bestehende automatische Legacy-Updates bringen ältere Installationen auf den Bridge-Stand.
2. Den 1.9.0-Updatepfad prüfen und neue Pakete veröffentlichen. Der Release stellt Managed-Client- und Managed-Serverpakete sowie die Plattform-Installer bereit. Eine Legacy-ZIP wird für 1.9.0 nicht mehr veröffentlicht.
3. Windows prüfen: Den normalen 1.8.6-Updateeintrag auswählen, den 1.9.0-Desktop-Installer ausführen und die automatische Client-Fortsetzung prüfen. Den Server anschließend separat über seine Updates-Liste aktualisieren.
4. Linux und macOS prüfen: Steam-Installationen erkennen oder benutzerdefinierte Spielordner hinzufügen. Den Übergang für den ausgewählten Spielordner über die normale Updates-Liste ausführen.
5. Für jede Plattform Abbruch während Download, Validierung und Dateiersetzung sowie einen erneuten Start nach Rollback prüfen.

## Codeabgleich mit dem 1.9.0-Branch

Der Vergleich mit `A:/Github/shroudforge` hat eine Lücke nach der Entfernung der separaten Migrationsaktion gezeigt. Der normale 1.9.0-Update-Check verwendete für eine vorhandene 1.8.6-Installation weiterhin `Package::Legacy`. Damit suchte er nach der ab 1.9.0 nicht mehr veröffentlichten Legacy-ZIP. Die Korrektur wählt das verwaltete Paket des ausgewählten Spielordners und übergibt die Migrationsfreigabe beim Einreihen und Fortsetzen der vorhandenen Warteschlange.

Vollständig für diese Korrektur gelesen wurden in 1.9.0 `modules/updater/system-updates/fetch_system_release.rs`, `headless_check.rs`, `queue_installation.rs` und `requests.rs`. Gezielte Abgleiche betrafen die Desktop-Einstiege, Paketvalidierung, Release-Veröffentlichung und Git-Historie. In 1.8.6 wurden die Übergabe und die Updateoberfläche mit `show-updates.tsx`, `show-system-installation-actions.tsx` und `list-available-updates.ts` geprüft.

Die 13 vorhandenen Legacy-Prüfungen des Windows-Updaters bestehen einschließlich der erweiterten Client- und Serverpaketauswahl. Ein direkter Aufruf der 1.8.6-Updateberechnung bestätigt den normalen Übergangseintrag und den Updatezähler. Die Suche in den UI-Aufrufern bestätigt, dass der separate Migrationsknopf bereits entfernt ist. `git diff --check` ist in beiden Arbeitsständen erfolgreich. Ein Installerdurchlauf mit neu veröffentlichten Paketen steht aus.


## SHA-256 aus GitHub-Metadaten

Der Update-Check lädt die Release-Liste als JSON. Die erwartete Prüfsumme kommt aus `assets[].digest` des ausgewählten Pakets, im Format `sha256:<64 Hexzeichen>`. Neue Updater laden keine `.sha256`-Datei mehr herunter und verwenden keinen getrennten Prüfsummencache. Bei jeder tatsächlichen Prüfung gilt der aktuelle Digest aus der Antwort. Version, URL und Prüfsumme werden wie bisher gemeinsam unter `modules.updates.system.latestRelease` gespeichert. Sperre, Prüfabstand und Zeitstempel koordinieren automatische und manuelle Prüfungen weiterhin pro Installation.

Der Download erfolgt über den vorhandenen Warteschlangenablauf. Dabei wird der SHA-256 über die empfangenen Bytes berechnet und mit der gespeicherten Prüfsumme verglichen. Eine Abweichung verhindert die Installation. Die vorhandenen Einstellungen für automatisches Einreihen und Herunterladen gelten weiter. Ein Prüfvorgang allein lädt kein Releasepaket zur Versionsbestimmung herunter.

Im Arbeitsstand `A:/17 Cloud/OneDrive/Desktop/1.8.6/shroudforge` übernimmt auch die bestehende Desktop-Installerauswahl den GitHub-Digest. Der ausgewählte Installer wird mit seiner Prüfsumme in `desktop-installers.json` gespeichert und beim Einreihen vollständig in den vorhandenen Queue-Eintrag übernommen. Der Download liest diesen festgelegten Hash. Alte Installerauswahlen ohne gültigen Hash erfordern eine erneute Update-Prüfung.

Die Paketnamen bestimmen weiterhin die Kompatibilität. 1.8.5 hat keine Versionsobergrenze und sucht das allgemeine `shroudforge-<Version>-<Build>.zip`. Ab 1.9.0 gibt es dieses Paket nicht. Die Umstellung des Hash-Verfahrens erweitert diese Paketauswahl nicht. Der besondere Installerablauf in 1.8.6 bleibt vom normalen Legacy-Paketpfad getrennt.

Builds und Scans erzeugen keine zusätzlichen Prüfsummendateien. Der Streaming-Scanner prüft den GitHub-Digest des empfangenen Actions-Artefakts, bevor er dessen Pakete extrahiert. Vor der Veröffentlichung vergleicht die bestehende Freigabe den aktuellen Paketinhalt direkt mit dem Hash im abgeschlossenen Scanbericht. Das Security-Report-ZIP wird über einen Hash im GitHub-Joboutput geprüft. Die Website übernimmt Paket- und Report-Digests aus der Release-API und prüft das geladene Report-ZIP damit.

Eine Kompatibilitätsausgabe ist ausschließlich für das öffentliche 1.8.6-Komplett-ZIP nötig. Die unveränderte 1.8.5 erwartet dessen `.sha256` zwingend. Der 1.8.6-Veröffentlichungsschritt erzeugt diese Datei erst aus dem GitHub-Digest des bereits hochgeladenen ZIPs. Sie wird nicht durch Build- oder Scan-Artefakte transportiert. 1.9.0 veröffentlicht keine solchen Zusatzdateien.

| Auslöser | Bisher | Jetzt |
| --- | --- | --- |
| Normaler Systemcheck mit neuem Paket | Eine Release-Liste und eine SHA-Datei | Eine Release-Liste einschließlich Digest |
| Wiederholter Systemcheck desselben Pakets | Eine Release-Liste, gegebenenfalls alter gespeicherter Hash | Eine Release-Liste mit aktuellem Digest |
| Check im Prüfabstand oder bei belegter Sperre | Keine neue Anfrage | Keine neue Anfrage |
| 1.8.6-Installerauswahl | Metadaten, SHA-Datei erst beim Installerdownload | Digest bereits in den Metadaten |
| Gewählter 1.8.6-Installerdownload | SHA-Datei und Installer | Nur Installer |
| Reparatur oder fest gewählter Build in 1.9.0 | Tag-Anfragen, gegebenenfalls Listensuche und SHA-Datei | Dieselben Metadatenanfragen einschließlich Digest |
| Website mit Security-Report | SHA-Dateien und Report-ZIP | Nur Report-ZIP zusätzlich zu den Release-Metadaten |
