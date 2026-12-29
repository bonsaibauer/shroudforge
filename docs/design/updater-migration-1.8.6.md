# Umsetzungsplan: 1.8.6-zu-1.9.0-Übergang in der App

## Ziel

Der einmalige Übergang von 1.8.6 auf 1.9.0 wird in der App selbst wie ein normales verfügbares Update dargestellt. In der Updates-Seite steht sichtbar **„Update auf 1.9.0 bereit“** oder **„Update auf 1.9.0 noch nicht bereit“**. Wenn es bereit ist, wählt der Nutzer einen konkreten Build und lädt den dazu passenden Plattform-Installer herunter oder startet ihn nach der Prüfsummenprüfung direkt.

Der einzelne Migrationsknopf oben rechts entfällt. Der ausgewählte Spielordner wird an den 1.9.0-Installer übergeben. Die 1.9.0-App führt anschließend die vorhandene Client- oder Servermigration aus.

## Warum die Liste derzeit leer ist

1.8.6 prüft Systemupdates mit `Package::Legacy`. Das 1.9.0-Release enthält keinen Legacy-Komplett-ZIP `shroudforge-1.9.0-<Buildnummer>.zip`. Deshalb findet der normale Systemupdate-Feed kein passendes Paket, auch wenn Vorabversionen aktiviert sind.

Die bisherige Aktion prüft den Spielordner, schreibt ihn in `migration-handoff.json` und öffnet die allgemeine Release-Seite. Sie zeigt weder Verfügbarkeit noch Versionsauswahl und lädt oder startet keinen Installer.

## Anzeige und Bereitschaft

- Ein spezieller Eintrag für **1.8.6 → 1.9.0** erscheint direkt in der normalen Updates-Liste.
- Wenn noch kein passender Release-Build samt Installer und gültigem GitHub-SHA-256-Digest vorliegt, steht dort **„Update auf 1.9.0 noch nicht bereit“**. Die App nennt den konkreten Grund, etwa einen noch fehlenden Windows-Installer.
- **„Update auf 1.9.0 bereit“** erscheint erst, wenn ein veröffentlichter Build den passenden Installer und dessen gültige Prüfsumme enthält.
- Der Eintrag gilt nur für die unterstützte 1.8.6-Legacy-Installation. Nach erfolgreicher Migration verschwindet er für diesen Installationsordner.
- Release-Metadaten werden bei einer manuellen Prüfung einmal geladen. Vorabversionen folgen der bereits gespeicherten Einstellung.

## Build-Auswahl und Installerablauf

1. Die Liste zeigt für jeden passenden Build Version, Buildnummer, Kanal und Release-Notizen.
2. Der Nutzer wählt den gewünschten Build. Der Installer wird nach Betriebssystem und Architektur der App ausgewählt.
3. Die App bietet **Installer herunterladen** und **Herunterladen und starten** an.
4. Vor dem Installerstart schreibt 1.8.6 den ausgewählten Spielordner atomar in die vorhandene Handoff-Datei.
5. Der Installer wird in einem kontrollierten temporären Pfad gespeichert. 1.8.6 prüft die heruntergeladene Datei anhand des GitHub-Digests des ausgewählten Assets.
6. Nur nach erfolgreicher Prüfung und ausdrücklicher Nutzeraktion wird der ausgewählte Installer gestartet. Build, Download-URL und Prüfsumme bleiben an genau diesen Vorgang gebunden.
7. Wenn das Betriebssystem keinen unterstützten direkten Start bietet, lädt die App den geprüften Installer herunter und bietet **Datei öffnen** an.
8. Die installierte 1.9.0-App importiert den Handoff und zeigt den ausgewählten Spielordner. Sie bestimmt Client oder Server aus der Installation oder lässt den Nutzer die erkannte Rolle bestätigen.
9. Die 1.9.0-App migriert den Ordner über die bestehende transaktionale Update-Warteschlange mit dem passenden verwalteten Client- oder Serverpaket.

Die Spielordnerdateien werden nicht vom 1.8.6-Updater verändert. Mods, Einstellungen und Spielstände bleiben außerhalb des Installerdownloads. Die Migration behält ihre vorhandene Manifestprüfung, Sicherung und Rollback-Behandlung.

## Updates-Zähler links im Menü

Der Menüpunkt **Updates** zeigt einen Zähler wie **Installed**. Er zählt verfügbare, ausführbare und noch nicht eingereihte Update-Einträge für die aktuell ausgewählte Installation:

- Systemupdate oder einmaliger 1.8.6-zu-1.9.0-Übergang
- Mod-Updates
- Schema-Updates
- Modpack-Updates

Blockierte, inkompatible, bereits eingereihte oder abgeschlossene Einträge zählen nicht. Liste und Menüpunkt verwenden dieselbe zentrale Berechnung. Bei null Updates wird kein Zähler angezeigt.

## Betroffene Codebereiche

- `modules/updater/ui/show-updates.tsx`: Übergangseintrag in der normalen Updates-Seite darstellen und den einzelnen Migrationsknopf aus dem Seitenkopf entfernen.
- `modules/updater/ui/show-update-queue.tsx`: konkrete Builds, Auswahlzustand, Downloadstatus und Fehler wie bei anderen Updateeinträgen anzeigen.
- `modules/updater/ui/update-types.ts`: verfügbare Installer-Builds und den fest ausgewählten Build zwischen Host und Oberfläche transportieren.
- `modules/updater/release-feed/lib.rs`: verfügbare Releases nach Version, Kanal, Plattformpaket und GitHub-SHA-256-Digest filtern.
- `modules/updater/prepare_desktop_migration.rs`: vorhandene Manifestprüfung und Handoff nutzen. Den allgemeinen Release-Seitenaufruf durch geprüften Download und bestätigten Installerstart ersetzen.
- `modules/modloader/ui/app.tsx`: Updates-Menüzähler aus derselben gefilterten Update-Menge wie die Updates-Seite anzeigen.
- `modules/ui-resources/locales/`: Status, Auswahl, Installeraktionen und Fehlerzustände in allen unterstützten Sprachen ergänzen.

## Abnahmekriterien

- Eine unterstützte 1.8.6-Installation sieht den Übergang in der normalen Updates-Liste.
- Die Oberfläche zeigt stets **bereit** oder **noch nicht bereit**, samt Grund.
- Mit aktivierten Vorabversionen kann ein konkreter passender Entwicklungs-Build gewählt werden.
- Es werden nur Installer für die laufende Plattform und Architektur angeboten.
- Falsche oder fehlende Prüfsummen verhindern den Start.
- Der gestartete Installer übernimmt den richtigen Spielordner aus dem Handoff.
- Die 1.9.0-App setzt die Migration mit dem passenden Client- oder Serverpaket fort.
- Der linke Updates-Zähler entspricht exakt den verfügbaren Updatezeilen.
- Nach erfolgreicher Migration erscheint der einmalige Übergang für diesen Spielordner nicht erneut.
