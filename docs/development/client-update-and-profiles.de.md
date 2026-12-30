# Client-Update, Menüfreigabe und Mod-Profile

## Menü beim Steam-Start

Der verwaltete Client verwendet ShroudForge Desktop als Fensterhost. Die Runtime setzt selbst das Ereignis `ShroudForge.ModMenu.Enabled.<PID>` aus den vorhandenen Einstellungen. Das Öffnen erfolgt über `shroudforge://open` und die einzelne Tauri-Instanz. Unter Wine wird die Anfrage über `winebrowser.exe` an die native Desktop-App übergeben. `shroudforge/desktop.json` hält dafür ausschließlich den vom nativen Desktop registrierten Installationspfad.

Die bisherige Fensterimplementierung bleibt für alte Standalone-Installationen zuständig. Der verwaltete Client startet sie nicht zusätzlich. Die bisherige Prüfung auf eine separate Updater-EXE entfällt bei Client-Paketen.

Im normalen Bootstrap-Log stehen nun die Menüfreigabe und getrennt davon die tatsächliche erste Zeichnung und Klicks. `state=installed` allein ist kein Nachweis eines sichtbaren Eintrags.

## Desktop und Runtime aktualisieren

Der Windows-Installer ruft nach dem Kopieren der Desktop-Dateien `--finish-installation` auf. Dieser Einstieg entdeckt bestehende Client-Installationen und liest die vorhandene Übergabe der Bridge-Version. Er reiht das zum Desktop-Build gehörende Client-Paket in die vorhandene Update-Warteschlange ein und wartet auf deren Ergebnis. Ein Fehler oder eine ausstehende Installation verhindert die Erfolgsseite des Installers.

Der Worker verwendet unverändert die Paketprüfung, Sicherung, Dateitransaktion und Rücknahme des System-Updaters. Ein laufendes Spiel wird über dessen bestehende Prozessprüfung behandelt. Die Übergabe bleibt erhalten, solange der Client nicht bestätigt wurde. Ein bereits neuerer Client wird nicht zurückgestuft.

Linux und macOS setzen ausstehende Client-Installationen beim ersten Start des installierten Desktop-Programms fort. Das Betriebssystem verwaltet die Installation des Programms selbst. Reguläre Updates aus ShroudForge behalten die bestehende Reihenfolge aus Client-Transaktion und anschließendem Desktop-Update. Bei Linux-Paketen aus der Paketverwaltung bleibt diese für das Desktop-Paket zuständig.

Der separate Migrationsknopf und sein bisheriger Prozess wurden entfernt. Installation und Reparatur verwenden weiterhin denselben Updater. Das Schema erlaubt nun das bereits vom Update-Check geschriebene Feld `desktopUpdate`.

Auch eine vorhandene 1.8.6-Installation erhält ihren Übergang in der normalen Updates-Liste. Der Desktop-Update-Check wählt bei einem gültigen Legacy-Eigentumsmanifest das Client- oder Serverpaket des ausgewählten Spielordners. Das installierte Paket bleibt bis zum erfolgreichen Abschluss als Legacy erkannt. Beim Einreihen und Fortsetzen eines bereits vorbereiteten Updates wird die erforderliche Migrationsfreigabe an dieselbe Dateitransaktion übergeben. Ein Standalone-Updater bleibt beim Legacy-Feed. Server werden über ihre eigene Updates-Liste aktualisiert, unabhängig von der automatischen Client-Fortsetzung des Desktop-Installers.

## Client-Profile im vorhandenen Dropdown

Die Auswahl steht unter Client/Server an derselben Stelle wie die Serverauswahl. Sie enthält zunächst `Default`. Über „Profile verwalten“ lassen sich leere Profile anlegen, das aktive Profil kopieren sowie Profile umbenennen und inaktive Profile löschen. Der Default-Eintrag lässt sich umbenennen, seine interne ID bleibt `default`.

| Daten | Ablage und Verhalten |
| --- | --- |
| Bestehende Mods | Default behält den bisherigen konfigurierten Mod-Ordner, normalerweise `<Spiel>/mods`. |
| Weitere Profile | `<Spiel>/shroudforge/client-profiles/<ID>/mods`. Diese Ordner liegen außerhalb des Default-Mod-Baums. |
| Auswahl und Namen | `clientProfiles` in der bestehenden `modloader-config.json`. |
| Mod-Einstellungen und Aktivierung | Die bestehenden Dateien im jeweiligen Mod-Paket, einschließlich `extended.mod.json`. Kopien haben eigene Dateien. |
| DLL-Auswahl, Mod-Erkennung und Spielmodus | Profilbezogene Einstellungen werden beim Wechsel gemeinsam mit `paths.mods` in derselben Konfigurationsdatei gespeichert. |
| Allgemeine Oberfläche, Sprache, Hotkeys, Updates und Logs | Bleiben installationsweit. Es entsteht keine zweite vollständige Loader-Konfiguration. |
| Katalog und Modpacks | Die bestehende Katalogregistrierung führt Installationsbelege getrennt nach Profil-ID. Beim Kopieren werden die Belege mitkopiert. |
| Gelöschte Profile | Der bestehende Papierkorb sichert und prüft den Profilordner einschließlich Konfigurations- und Katalogdaten vor dem Entfernen. Seine vorhandene Aufbewahrungsfrist gilt auch hier. Default und das aktive Profil sind nicht löschbar. Eine automatische Profilwiederherstellung wird nicht angeboten. |

Alle bisherigen Mod-Verbraucher verwenden weiter `paths::mods_dir`. Die aktiven Dateien werden beim Wechsel nicht verschoben. Ein Konfigurationsschreibvorgang schaltet Pfad und Einstellungen gemeinsam um. Kopien verwenden unabhängige Dateien und keine Hardlinks. Verknüpfungen innerhalb zu kopierender Profile werden abgewiesen.

Pfade innerhalb der Installation bleiben relativ. Die vorhandene Wine-Pfadübersetzung gehört nun zum gemeinsamen Pfadmodul und wird auch beim Lesen gespeicherter Verzeichnisse verwendet. Desktop und Runtime greifen damit auf dieselben Profilordner zu.

Eine gemeinsame Dateisperre hält das Profil während der Spielsitzung und während Mod-Operationen fest. Der Bootstrap nimmt sie vor dem Lesen des Spielmodus. Der Profilwechsel benötigt die exklusive Sperre und prüft zusätzlich Spielprozesse sowie die Update-Warteschlange. Native DLLs bleiben daher für die ganze Spielsitzung demselben Profil zugeordnet.

Mod- und Modpack-Aufgaben speichern Profil-ID und Wechselrevision. Nach einem Profilwechsel müssen alte Aufgaben neu eingereiht werden. Die Vorbereitung der Spielressourcen berücksichtigt dieselbe Identität und bereitet beim nächsten Start den gewählten Mod-Satz vor. Installation und Deinstallation dürfen Profilordner nicht als Programmdateien behandeln.

Die Konzeption übernimmt von Kiln die Trennung von Mod-Sätzen und die Sperre während des Spiels. Die Umsetzung verwendet die bestehenden ShroudForge-Pfade, Konfiguration und Update-Transaktion.

Mod- und Modpack-Sicherungen im Papierkorb lassen sich nur im ursprünglichen Profil wiederherstellen. Alte Sicherungen ohne Profilzuordnung gehören zu Default. Beim Wechsel werden die bisherigen Mod-Update-Ergebnisse verworfen und die Oberfläche an die neue Sitzung gebunden.

## Verifikationsgrenzen

Lokal geprüft mit Build `1.9.0-2026121801`:

- Vollständiger Windows-x64-Build über `dev/build/dev_build.ps1`. Die kombinierte `dbghelp.dll` wurde erfolgreich gelinkt. Client-, Server- und Standalone-ZIP wurden erzeugt und auf Prüfsumme, Paketidentität und das Fehlen lokaler Nutzerdaten geprüft.
- Windows-x64-Desktop und NSIS-Installer über `dev/build/package_platform.ps1` mit eingebundener Abschlussaktion erfolgreich gebaut. Die Prüfsummen von Desktop-Installer und CLI stimmen mit ihren Begleitdateien überein.
- TypeScript-Prüfung, beide Frontend-Builds und Prüfung aller 14 Sprachdateien.
- Vorhandene Konfigurations- und Updater-Tests im Release-Build: 74 bestanden, einer ignoriert.
- Vorhandener Desktop-Übergabetest bestanden. Ein noch nicht aktualisierter Client und ein nicht erreichbarer Spielordner bleiben in der Übergabe erhalten. Der Pfadvergleich berücksichtigt die kanonische Windows-Schreibweise.
- Vorhandene Bootstrap-Prüfungen für erfolgreichen Start und Fehler bei der Vorbereitung.
- Temporäre Profilinstallation mit Anlegen, Kopieren, Umbenennen, Wechseln und Löschen. Unabhängige Dateien und Katalogversionen, Sitzungssperre, Pfad nach erneuter Initialisierung, Ablehnung alter Queue-Aufträge und Sicherung im vorhandenen Papierkorb wurden geprüft.
- Temporäre Bridge-Installation mit neuem Desktop und alter Runtime. Der Update-Eintrag bleibt ausstehend und wird nicht fälschlich abgeschlossen.
- Die tatsächliche Implementierung von `DesktopHotkeys` wurde mit einer temporären Installation ausgeführt. Die Menüfreigabe funktioniert ohne SDL-Helfer, folgt den Sichtbarkeitseinstellungen und wird beim Beenden zurückgesetzt.

Die zugehörigen lokalen Protokolle liegen unter `build/client-profile-*.log` und `build/native-menu-smoke.log`. Die Fixture-Prüfungen verändern keine Steam-Installation. Ein versuchter Linux-Cross-Check wurde durch den fehlenden C-Compiler `x86_64-linux-gnu-gcc` in der Abhängigkeit `psm` blockiert.

Die Änderung benötigt einen neuen Client-Build und ein neues Desktop-Paket. Eine Installation der bereits veröffentlichten unveränderten 1.9.0-Dateien enthält diese Korrekturen nicht. Die lokalen Pakete wurden nicht veröffentlicht. Der Installer benötigt das passende Client-Paket im Release-Kanal, damit er den automatischen Download ausführen kann. Die lokalen Spieldateien wurden bei der Entwicklung nicht ersetzt. Ein realer Steam-Spielstart und native Durchläufe unter Linux, macOS und Windows ARM64 müssen mit den neu gebauten Paketen geprüft werden.

## Spielstände pro Clientprofil

Das anfängliche Profil heißt „Profil 1“ und übernimmt die vorhandenen Charaktere und Welten. Die vorhandene Profilauswahl links wechselt Mods, Einstellungen und Spielstände gemeinsam. Neue Profile beginnen leer. Kopieren übernimmt auch die Spielstände des aktiven Profils. Bestehende Profile erhalten bei der ersten Verwaltung eine Kopie der bisher gemeinsamen Spielstände.

Der Profilwechsel verwendet die vorhandene Profilsperre und den zentralen Konfigurationsschreiber. Ein unterbrochener Wechsel wird vor dem nächsten Zugriff anhand der gespeicherten aktiven Profil-ID vervollständigt. Der vorherige Dateisatz und eine Wiederherstellungssicherung bleiben erhalten. Steam Cloud kann lokal umgeschaltete Dateien synchronisieren oder wiederherstellen. Die Spielstandansicht weist auf diese Besonderheit hin.

Das Modul `save-editor` stellt die übernommenen Editoransichten, Backups, Archive und Import/Export bereit. Es verwendet denselben geprüften Dateisatz und dieselben atomaren Dateizugriffe wie der Profilwechsel.
