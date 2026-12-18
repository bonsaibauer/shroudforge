# ShroudForge und Kiln unter einem Dach

**Architekturentscheidung · 17. Dezember 2026 · Entwurf für Windows x64, Client und Dedicated Server**

> **Empfehlung**
>
> ShroudForge verwaltet die Installation und startet das Spiel. Im gemischten Betrieb stellt Kiln seinen nativen Kern, die Spieldienste und den vollständigen .NET-Host bereit. Lua und EML bleiben in der originalen ShroudForge-Laufzeit. Ein gemeinsamer Engine-Kern verbindet ShroudForges direkte Weltsicht mit Kilns Signaturauflösung und Simulationsereignissen. Pro Methode entscheidet er, welche Wege einzeln oder zusammen nötig sind. Für bestehende Mods bleiben die jeweiligen Formate, Schnittstellen und Ausführungszeiten maßgeblich.

**Die Gesamtarchitektur** findet sich in Abschnitt 4. Die konkrete Startfolge steht in Abschnitt 9, die Kompatibilitätsprüfung in Abschnitt 11. Die Abbildungen 1 bis 2a zeigen den Bestand. Die Abbildungen 3 bis 9 sind Entwürfe. Keiner der vorgeschlagenen neuen Verträge ist im untersuchten Stand bereits als gemeinsame Lösung vorhanden.

| Architekturfrage | Empfehlung |
|---|---|
| Was wird gemeinsam gepflegt? | Ein Build- und Symbolkatalog mit getrennten Belegen für Profil und Signatur. Abschnitt 6 enthält den Datenvergleich. |
| Wie verbinden sich die Zugriffe auf das Spiel? | Gemeinsame Weltidentität, ein Besitzer je Eingriff und Methoden, die direkte Sicht und Simulationszeitpunkt kombinieren können. Siehe Abbildungen 2a und 3a. |
| Was sehen Mod-Autoren? | Bestehende APIs und wahlweise ein zusätzliches, aus einer Quelle erzeugtes SDK für Lua, C++ oder C#. Abschnitte 7 und 8 zeigen dieselbe Methode in allen drei Sprachen. |
| Was sehen Spieler? | Eine Modliste und eine nachvollziehbare Entscheidung, ob die aktuelle Kombination laufen kann. Abschnitt 10 behandelt Konflikte, Netz und Updates. |

## 1. Was mit Kompatibilität gemeint ist

Ein Spieler installiert eine bisherige Lua-Mod und eine kompilierte Kiln-Mod, sieht beide in einer Liste und kann dieselbe Welt erneut öffnen. Die Lua-Mod darf ihren Zustand aufräumen. Die C#-Mod erhält die erwarteten Welt- und Tick-Ereignisse. Ein Mod-Autor muss dafür weder seine Mod neu veröffentlichen noch ein gemeinsames Manifest pflegen.

| Zusage für das Zielsystem | Nachweis, der vor Freigabe nötig ist |
|---|---|
| Bestehende Pakete bleiben verwendbar | Dieselben unveränderten Paketbytes wie in den jeweiligen Einzelinstallationen laden. Konfiguration und Benutzerdaten getrennt vergleichen. |
| Bestehende APIs behalten ihre Bedeutung | Rückgabewerte, Fehler, Zeitpunkte, Abhängigkeiten und beobachtete Spielwirkung gegen den jeweiligen Referenzlauf prüfen. |
| Beide Systeme behalten ihren Einzelbetrieb | ShroudForge ohne Kiln und .NET starten. Für den Kiln-Einzelbetrieb eine eigenständige Kiln-Installation mit ihrem Originalstart verwenden. Nie zwei aktive Startmechanismen im selben Spielverzeichnis voraussetzen. |
| Gleichzeitiger Betrieb ist belastbar | Abhängigkeiten und gemeinsame Zugriffe vor der Freigabe prüfen. Bei unvereinbaren Änderungen beide Anspruchsteller und die konkrete Wirkung benennen. |
| Ein Rückweg bleibt erhalten | Installationsänderungen rückgängig machen, Konfigurationen und Mod-Dateien erhalten. Modabhängige Spielstände nur mit passendem Profil oder aus einem geprüften Backup öffnen. |

**Grenze der Zusage.** Zwei Mods können jeweils korrekt laufen und zugleich widersprüchliche Ergebnisse verlangen. Keine Architektur kann für denselben Gegenstand gleichzeitig zwei exklusive Werte garantieren. Kompatibilität bedeutet hier auch, solche Kombinationen früh zu erkennen. Fremde DLLs mit direkten Spielzugriffen können jede kooperative Verwaltung umgehen. Für sie lässt sich nur eine konkret geprüfte Kombination freigeben.

**Untersuchungsgrundlage.** Lokaler ShroudForge-Arbeitsbaum auf `e11c0ecb` mit vorhandenen Änderungen, daneben ein lokal entpacktes Kiln-Archiv. Kilns `VERSION` nennt `0.2.0-dev`. In `managed/Kiln.Api/Mods.cs` steht für die Laufzeit-API `0.2.64`. Das sind verschiedene Versionsangaben. Das Archiv liefert keine belastbare Commit-ID. Das in `.gitmodules` benannte ShroudForge-Fork war unter `third_party/shroudforge` nicht mit Quellcode befüllt. Aussagen über dessen Funktionen beruhen auf Kilns Adapter und Vertragsdateien. Der Bericht untersucht gezielt Quellpfade, keine laufende Installation und keinen vollständigen Repository-Audit.

## 2. Vorher · ShroudForge

### Abbildung 1 · Ein Einstieg, zwei Ausführungsphasen

```mermaid
flowchart TD
    EXE["Enshrouded · Client oder Server"] --> B["dbghelp.dll · Start sperren"]
    B --> W["ShroudForge-Worker"]
    W --> P["Paketplan · mod.json und extended.mod.json"]
    P --> L["Lua beim Start · Patch und Export"]
    L --> F["KFC-Dateisatz · Staging und Wiederherstellung"]
    F --> D["DLL-Manager · DirectInput · nativer Provider"]
    D --> R["Spieleinstieg freigeben"]
    R --> T["Worker · KfcRuntimeTick und Lua-Update"]
    T --> A["Lua-Umgebung je Mod · Lifecycle und Overrides"]
    A --> G["Rust-Bridge und C++ · ECS, Dienste, Welt"]
    U["Modloader, Editor und Diagnose"] -.-> P
    U -.-> A
    classDef sf fill:#dcf4ee,stroke:#167765,color:#103b34
    class B,P,F,A,G sf
```

Der reguläre Start hält den Hauptthread am Spieleinstieg an. Ein Worker prüft den Startmodus, startet die Hilfsprogramme, bereitet die Assets vor, richtet die DirectInput-Kette ein und initialisiert den nativen Provider. Erst dann geht der Spieleinstieg weiter. Im Modus ohne Mods wird stattdessen der Originalzustand geprüft und wiederhergestellt. Der Worker wartet im laufenden Betrieb jeweils 16 ms und übergibt die tatsächlich vergangene Zeit. Das ist keine Garantie für einen festen Simulationstakt. [S1]

| Besonders wertvoll | Wo die Grenze im Mischbetrieb liegt |
|---|---|
| `mod.json` bleibt EML-kompatibel. Die Erweiterung hält Bedienung, Zielprozesse, Schalter und Einstellungen. | Ein Kiln-Manifest kennt weitere Regeln. Der Downloadpfad sucht heute explizit nach `mod.json`. Eine umbenannte Datei wäre semantisch falsch. [S2] |
| Der Lua-Runner trennt Mod-Umgebungen, prüft die Phase und aktiviert geschützte Funktionen über deklarierte Rechte. | Eine gemeinsame .NET-Assembly oder native DLL erhält dadurch keine Lua-Isolation. [S3] |
| Änderungen an typisierten Assets laufen über den Parser und die veröffentlichte Dateimenge lässt sich nach einem Abbruch wiederherstellen. Der Index kommt zuletzt. | Die Dateitransaktion deckt weder Kilns Prozesszustand noch bereits ausgeführte DLLs ab. [S4] |
| Der Laufzeitplan prüft vorbereitete Inhalte. Beim Entladen räumt ShroudForge Overrides und Eingaben auf, eine fehlgeschlagene Bereinigung kann erneut laufen. | Die exklusiven Ansprüche sind heute lokal. Ein anderer Host sieht sie nicht automatisch. [S5] |
| Spielprofile, native Prüfungen, Diagnose, World Editor und Serververwaltung sind bereits integriert. | Mehrere Verbraucher suchen ausdrücklich `dbghelp.dll`. Ein Wechsel des Providers betrifft mehr als den Loader. [S6] |

Ein wichtiger Sonderfall steckt in `shroudforge_prepare_startup`. Nach einem Fehler kann die Wiederherstellung erfolgreich sein. Dann kann die Funktion insgesamt Erfolg melden, obwohl der gewünschte Patch fehlt. Außerdem startet sie Wartung und den DLL-Plan mit. Ein gemeinsamer Host braucht getrennte Ergebnisse für **sicherer Dateizustand**, **gewünschte Änderungen vorhanden** und **native Komponenten bereit**. [S1, S4]

## 3. Vorher · Kiln

### Abbildung 2 · Der Core verbindet Laufzeiten und Dienste

```mermaid
flowchart TD
    P["dinput8.dll · Start auf dem Hauptthread"] --> K["kiln-core.dll · Profil, Build und Richtlinien"]
    K --> E["Kette, frühe native Mods und frühe Plugins"]
    E --> S["sigdb, Hooks und Tick"]
    S --> V["Paketdateien, Dienste und Plugins"]
    V --> N["Native Boot-Mods und Weltregistrierung"]
    N --> H["hostfxr · .NET 10 · Kiln.Host"]
    H --> C["Registry und OnBoot · falls angefordert"]
    C --> G["Freigabe · späte DLLs und Spielstart"]
    G --> R["Menü und Welt-Ticks · OnLoad und Ereignisse"]
    R --> M["Kiln.Api und C#-Dienste"]
    M --> A["KilnApi · native Dienste und Gate"]
    E -.-> X["Optionaler SF-Pfad · gehostet oder Interpreter"]
    classDef kiln fill:#ffecd5,stroke:#b86320,color:#663005
    class K,S,H,C,M,A kiln
```

Das Diagramm zeigt die erfolgreiche Reihenfolge im Normalfall. Die Vorbereitung von Paketdateien kann .NET schon vor den Plugins laden. Die Initialisierung von `Kiln.Host` mit Modcode folgt später. Ohne angeforderte Boot-Generation entfällt deren Veröffentlichung. Der Kern kann auch bei eingeschränkter Funktion erfolgreich zurückkehren. [K1, K2]

- **Entwicklung.** `Kiln.Sdk` baut Projekte, generiert oder prüft Manifeste, bindet ausgewählte Dienste ein und erzeugt Pakete. Templates, Analyzer, typisierte Spiel-IDs und TestKit erleichtern die Entwicklung. `Kiln.Api` und gemeinsam genutzte Dienstbibliotheken liefert der Host. [K3]
- **Ausführung.** Der Host prüft Größe und Version der nativen Tabelle, verwaltet eigene Ladekontexte pro Mod, gemeinsame Assemblies, exportierte Abhängigkeiten und Widerruf von Ressourcen. Bei fehlendem Tick können Mods ungeladen bleiben. [K2]
- **Spielzugriff.** Kiln bietet fachliche APIs und registriert native Dienste. Das Gate unterscheidet Definitionen, Instanzen, kurzlebige Zustände und Ereignisse. Änderungen können in Reihenfolge verrechnet werden. Mehrere Schreiber im selben Durchlauf sind nicht generell verboten. [K4]
- **Profile.** Clientprofile, einmalige Starts und zusätzliche Mod-Ordner beeinflussen die Auswahl. Der Dedicated Server nutzt laut Profilvertrag das klassische Layout. Ein gehosteter Server im Client ist ein eigener Fall. [K5]

**Stichprobe aus dem lokalen Archiv.** Unter `mods/samples` liegen 119 Dateien namens `kiln.mod.json`. Davon enthalten 109 eine Einstiegsassembly, zehn kommen ohne aus. 48 nennen `server`, 35 `both` und 12 `client`. Bei 24 fehlt die Angabe. Ausgezählt wurden Dateien einschließlich Varianten, keine eindeutigen Mods. 118 ließen sich als striktes JSON lesen. `TransformScale` enthält einen Kommentar und wurde zusätzlich einzeln geprüft. Aus Projektdateien erst beim Build generierte Manifeste fehlen in der Zählung. Das ist ein Befund über die Beispiele, keine Marktstatistik.

### Was Kiln für ShroudForge heute schon tut

Kilns Adapter erkennt einen aktiven SF-Bootstrap über `ShroudforgeStop` und tritt dann zurück. Der alternative Hosting-Pfad sucht zwei getrennte DLLs, prüft die SF-Versionen 1.7.8 bis 1.8.2 und die KFC-ABI 12. Dein Build vereint die Teile in `dbghelp.dll`. Auch bei gleicher KFC-ABI passen die Ladewege deshalb nicht unmittelbar zusammen. Der vorhandene SF-Interpreter in Kiln besitzt eigene Freigabegrenzen. Seine Dokumentation nennt die API 1.7.9 und der Startvertrag enthält ein Veto für bestimmte 1.8-Anforderungen. [S1, K6]

Aus dem Fork-Adapter sind drei Ideen wertvoll. Er kann die Hook-Verwaltung delegieren, einen Voxel-Schreibweg bereitstellen und eigene Codeänderungen mit einer Generation kennzeichnen. Im untersuchten ShroudForge-Stand fand sich dafür kein entsprechender `KfcRuntimeSetHost`-Export. Den Vertrag als Entwurfsvorlage zu nutzen ist sinnvoll. Seine Verfügbarkeit vorauszusetzen wäre ein Fehler. [K6, S6]

### Abbildung 2a · Wie beide Systeme heute zur Welt gelangen

```mermaid
flowchart TD
    subgraph SF["ShroudForge"]
        direction TB
        A["SF-Spielprofil"] --> B["Client-Besitzer oder registrierte Serverszene"]
        B --> C["Ausführungskontext, Registry und Entity-Manager"]
        C --> D["Geprüfte Entity und Komponentenablage"]
        E["Dispatcher bei passendem Ausführungsprofil"] --> D
    end
    subgraph K["Kiln"]
        direction TB
        F["sigdb · Simulation und Layoutkonstanten"] --> G["SimStep · Welt und Zeitfenster"]
        H["SF-abgeleitetes Engineprofil"] --> I["kiln.engine · direkte ECS-Sicht"]
        I --> J["kiln.world · Abgleich der Identität"]
        G --> J
        F --> J
        J --> L["Verifizierte Komponentenkopie"]
    end
    classDef sf fill:#dcf4ee,stroke:#167765,color:#103b34
    classDef kiln fill:#ffecd5,stroke:#b86320,color:#663005
    class A,B,C,D,E sf
    class F,G,H,I,J,L kiln
```

**ShroudForge kann die Welt direkt über ihre Besitzer erreichen.** Im Client folgt `resolve_engine_owners.cpp` den geprüften Verbindungen zwischen Client, Controller, Hauptbesitzer und aktiver Szene. Auf dem Dedicated Server führt der Weg über die registrierte Szene. `resolve_ecs` prüft Ausführungsbesitzer, Entity-Manager, Registry und Tabelle und liest die Identität erneut. Das schützt vor einem Wechsel während der Abfrage. `resolve_component_storage.cpp` prüft das Vorhandensein einer Komponente und ihre Schrittweite. `bind_world_entities.cpp` kennt zusätzlich den Dispatcher und verwendet den direkten Weg, wenn Manager oder Bereitschaft des Dispatchers fehlen. Ein lesbarer Manager ist noch keine Schreibfreigabe. [S9]

**Kiln gewinnt zusätzlich den zeitlichen Bezug zur Simulation.** `sigdb` löst Namen und Layoutkonstanten auf. Erst der jeweilige Verbraucher entscheidet, ob er das Ergebnis zum Lesen, für einen Aufruf oder zur Registrierung eines Hooks nutzt. `tick.cpp` bindet die Simulation an `SimStep`, unterscheidet Welten und prüft, ob die Jobs für den Server-Post-Schritt abgeschlossen werden können. Eine gefundene Signatur ist für sich noch kein Eingriff in Spielcode. [K8, K11]

**Beide Wege treffen sich schon im Bestand.** `kiln.engine` nutzt von ShroudForge abgeleitete Profile und Zugriffsprüfungen. `ecs_prod_ready` verlangt für den untersuchten Kiln-ECS-Leser ein exaktes Profil und vergleicht unabhängig bestimmte Layoutdaten. `disagreement` prüft elf Zuordnungen sowie die Lage der Komponentenbits. `Reader::context` verlangt außerdem, dass der direkte Ausführungsbesitzer dieselbe Welt bezeichnet, die Kiln beobachtet. Bei einer Abweichung gibt es keine Freigabe. Der untersuchte Leser hat keine solche Sicht für die Vorhersagewelt. [K11]

**Folge für das Gesamtsystem.** Beim Zusammenlegen sollte die doppelte Pflege verschwinden, die zweite Messung aber erhalten bleiben. Eine Profilangabe und ein aus derselben Angabe generierter Vergleichswert wären kein unabhängiger Nachweis. Die drei Aufgaben lassen sich präzise trennen. Der Katalog beschreibt, was ein Feld bedeutet. Die direkte Weltauflösung prüft, welches Objekt jetzt gültig ist. Der Simulationsdienst meldet, wann eine bestimmte Aktion stattfinden darf. Manche Methoden brauchen einen dieser Wege, andere brauchen beide gleichzeitig.

## 4. Nachher · Ein Start, zwei originale Mod-Laufzeiten

### Abbildung 3 · Wer entscheidet und wer führt aus

```mermaid
flowchart TD
    UI["ShroudForge Desktop, CLI und Serververwaltung"] --> PLAN["Gemeinsame Auswahl · Versionen und Konflikte"]
    DATA["Ein Katalog · Profile und Signaturen"] --> PLAN
    PLAN --> SF["SF-Plan · EML, Lua und native Pakete"]
    PLAN --> KP["Kiln-Plan · C#, Daten und native Pakete"]
    SF --> BOOT["Ein Startverantwortlicher · dbghelp.dll"]
    KP --> BOOT
    BOOT --> FS["SF · KFC-Dateien und geprüfte Ausgangsdaten"]
    FS --> KC["Kiln-Core im Hostmodus · Hooks, Tick und OnBoot"]
    KC --> OK["Freigabe nach Prüfung beider Ergebnisse"]
    OK --> LUA["SF-Worker und Lua-API"]
    OK --> CS["Kiln.Host, Kiln.Api und Dienste"]
    LUA --> BR["SF-Bridge · Profile und Berechtigungen"]
    CS --> KG["Kiln Gate · Owner und Registry"]
    SDK["Neue SDKs · Lua, C++ und C#"] --> OP["Methodenvertrag und Auswahl der Zugriffswege"]
    OP --> RULE["Gemeinsame Zugriffsregeln für geteilte Ziele"]
    BR --> RULE
    KG --> RULE
    RULE --> GAME["Weltidentität und Zeitfenster prüfen"]
    GAME --> EXEC["Ein verantwortlicher Schreiber je Ziel"]
    classDef sf fill:#dcf4ee,stroke:#167765,color:#103b34
    classDef kiln fill:#ffecd5,stroke:#b86320,color:#663005
    classDef shared fill:#e7edff,stroke:#3859a6,color:#182e64
    class SF,BOOT,FS,LUA,BR sf
    class KP,KC,CS,KG kiln
    class PLAN,OK,RULE,GAME,DATA,SDK,OP,EXEC shared
```

Grün steht für ShroudForge, Orange für Kiln und Blau für die gemeinsame Koordination. Die Abbildung zeigt Zuständigkeiten. Ein Lua-Lesezugriff benötigt weder .NET noch eine zusätzliche Kopie aller Spieldaten. Die gemeinsame Prüfung greift dort, wo sich beide Seiten eine Ressource oder einen Prozesszustand teilen.

**Die zentrale Entscheidung ist asymmetrisch.** ShroudForge bleibt das Produkt und der einzige Bootstrap im gemischten Profil. Kiln bleibt die Autorität für seine Mod-API, seine Dienste und das Timing der Simulation. Gemeinsam sind Installationsauswahl, Freigabe und Diagnose. Die zwei Laufzeiten bleiben unabhängig aktualisierbare Bausteine, die für einen konkreten Start in einer geprüften Kombination festgelegt werden.

| Entscheidung | Verantwortlich im Mischbetrieb | Was daran neu ist |
|---|---|---|
| Installation, Versionswechsel, Reparatur | SF-Updater mit abgegrenztem Kiln-Komponentenpaket | Ein Installationsschreiber, ein Rücksetzpunkt für den kompletten Versionssatz |
| Auswahl, Konflikte, UI, Serveransicht | SF-Modloader, je ein Adapter zu den Originalregeln | Gemeinsames Lesemodell mit expliziter Herkunft und getrennten Versionsräumen |
| Start, Vanilla, Abbruch, DirectInput | SF-Bootstrap | Übergabe auf dem Hauptthread, nur ein Kettenplan und ein Freigabepunkt |
| KFC-Originale und persistente Spieldateien | SF-Spieldateimodul mit KFC-Parser | Kiln erhält eine geprüfte Sicht auf das tatsächlich veröffentlichte Ergebnis |
| Kiln-Definitionen, Registry, Datenpakete, OnBoot | Kiln-Core, Host und originale Dienste | Ausgangsdaten an den SF-Dateistand binden. Keine zweite EML-Ausführung |
| Simulation, gemeinsame Hooks und deren Reihenfolge | Kiln-Core im Mischbetrieb | SF registriert betroffene Hooks über den gemeinsamen Weg. Im Einzelbetrieb bleibt der SF-Weg erhalten. |
| Lua-Callbacks, Overrides, Editor | SF-Modlaufzeit und vorhandene Module | Gemeinsame Reservierung für kollidierende Ziele und Zuordnung zur Welt |
| C#-Callbacks, Bibliotheken, Reload, Kiln-UI | Kiln.Host und Dienste | Zustände und zulässige Aktionen in der SF-Oberfläche spiegeln |
| Status und Diagnose | Jeder Host meldet seine Ergebnisse, SF fasst sie zusammen | Eine Start-ID verbindet Ereignisse, Fehler und Messungen. Statusdateien bleiben Ausgaben. |

### Abbildung 3a · Zusammenspiel im gemeinsamen Engine-Kern

```mermaid
flowchart TD
    D["Gemeinsamer Build- und Symbolkatalog"] --> P["SF-Layout und geprüfte Besitzerkette"]
    D --> S["Kiln-Resolver und unabhängige Messung"]
    P --> W["Direkte Sicht · Szene und Entity-Manager"]
    S --> T["Simulation · Welt, Tick und Ereignisse"]
    S --> M["Abgleich der Layouts"]
    P --> M
    W --> X["Gemeinsame Weltidentität und Generation"]
    T --> X
    X --> V{"Anforderungen der Methode erfüllt?"}
    M --> V
    V --> R["Geprüft lesen"]
    V --> A["Im erlaubten Zeitfenster ausführen"]
    V --> H["Ereignis beobachten oder beantworten"]
    V --> N["Warten oder gezielt ablehnen"]
    classDef sf fill:#dcf4ee,stroke:#167765,color:#103b34
    classDef kiln fill:#ffecd5,stroke:#b86320,color:#663005
    classDef shared fill:#e7edff,stroke:#3859a6,color:#182e64
    class P,W sf
    class S,T kiln
    class D,M,X,V shared
```

**Der gemeinsame Kern ist eine Modulgrenze innerhalb des Prozesses.** Die Module tauschen geprüfte Werte, zeitlich begrenzte Zugriffsrechte und Ereignisse aus. Sie sollen keine dauerhaften Zeiger an Mods verteilen. Das Diagramm zeigt die möglichen Abhängigkeiten. Nur die von der konkreten Methode verlangten Voraussetzungen gelten. Ein SF-Leser, der seine Welt selbst nachweislich bestimmen kann, darf im Einzelbetrieb auch ohne Kiln funktionieren.

| Art der Methode | Kombination im Zielsystem | Warum |
|---|---|---|
| Zustand abfragen | Direkte SF-Sicht oder gleichwertige geprüfte Kiln-Kopie | Eine Momentaufnahme braucht bei nachweislich sicherer Kopie keinen zusätzlichen Tick-Hook. |
| Zustandsänderung beobachten | Kiln meldet den Zeitpunkt. Die direkte Sicht liefert bei Bedarf die zugehörigen Daten. | Eine Zeitreihe durch wiederholtes Lesen kann kurze Ereignisse verpassen. |
| Feld einer Komponente ändern | Welt und Generation prüfen, Anspruch reservieren, exakt einen freigegebenen Schreibweg benutzen, Wirkung prüfen | Ein freies Zeitfenster ersetzt weder die Berechtigung noch das Änderungsprotokoll der Engine. |
| Spielaktion auslösen | Die passende Originaloperation oder Befehlswarteschlange verwenden. Bei Bedarf an Kilns Weltphase binden. Ergebnis über eine frische Sicht bestätigen. | Ein geänderter Feldwert ersetzt keine Spielaktion mit Nebenwirkungen. |
| Synchron auf eine Spielentscheidung reagieren | Geprüfter Callback am vorgesehenen Zeitpunkt mit enger Laufzeitgrenze | Ein späteres Lesen kann eine schon abgeschlossene Entscheidung nicht ändern. |
| Dauerhafte Spieldaten vorbereiten | SF-Transaktion für Dateien und Kiln-Definitionen auf dem bestätigten Stand | Die Änderung muss vor dem ersten Verbraucher der Daten sichtbar sein. |

**Beispiel für das Zusammenspiel beider Wege.** Eine Mod möchte beim Eintritt in eine gehostete Welt bestimmte Entities beobachten. Kiln meldet den Beginn der Serverwelt. SF löst die zugehörige Szene und den Manager auf. Der gemeinsame Kern verbindet die beiden Sichten erst nach einem Identitätsabgleich. Er braucht dafür eine Zuordnung von Prozess, Weltart, aktivem Besitzer und Generation. Die numerischen Sitzungs-IDs der beiden Systeme dürfen nicht einfach gleichgesetzt werden. Solange die Szene noch lädt, bleibt die Mod wartend. Nach erfolgreicher Bindung kann sie über den direkten Weg eine Momentaufnahme erhalten. Ein späterer Änderungsauftrag läuft nur in einem dafür zugelassenen Kontext. Beim Weltende werden alte Handles und Aufträge verworfen, auch wenn eine neue Welt dieselbe Entity-ID vergibt.

**Wie man doppelte Implementierungen abbaut.** Zuerst beide bestehenden Leser unter gleichen Bedingungen nur beobachtend vergleichen. Anschließend die nachweislich identischen Teile für Besitzerauflösung, Registry-Prüfung und stabile Kopien als gemeinsame native Bibliothek extrahieren. Die Bibliothek liefert Daten und Fehlergründe. Kiln behält seine Regeln für Weltphasen, SF seine Regeln für den direkten Zugang. Ein Prozess besitzt genau eine aktive Verwaltung der Szene-Schreibsperren. Kilns interne Engine-Tabelle ist keine öffentliche Plugin-API. Ihre Nutzung erfordert eine explizite Integration auf Core- oder Dienstebene. Falls diese nicht verfügbar ist, bleiben überlappende Schreibpfade getrennt gesperrt. [S9, K11]

### Warum dieser Zuschnitt

| Variante | Bestehende Mods | Folgekosten und Risiko | Urteil |
|---|---|---|---|
| Zwei unbearbeitete Installationen nebeneinander | Beide Original-APIs vorhanden | Zwei Startmechanismen, parallele Dateischreiber möglich, keine gemeinsame Konfliktentscheidung | Als Vergleichslauf nützlich, keine Zielarchitektur |
| Kiln startet alles und hostet SF | Gute Basis für die von Kiln unterstützten SF-Builds | Aktuelles SF-Paket, Provider-Suche, Updater, Editor und Hilfsprozesse müssten entkoppelt werden | Gute Alternative, wenn künftig Kiln das Hauptprodukt sein soll |
| SF startet einen integrierten Kiln-Core | Beide Original-APIs und heutige SF-Installation bleiben die Grundlage | Kilns private Startlogik muss explizit unterstützt und bei Updates geprüft werden | **Empfohlen für dieses Repository** |
| Kiln vollständig über SF nachbilden oder beide APIs durch eine neue ersetzen | Erfordert Nachweis der Binär- und Verhaltenskompatibilität für jede Funktion | Dauerhafte Parallelentwicklung von Host, Tick, Diensten, Registry und Netz | Zu viel dauerhafte Doppelarbeit |

**Was die Entscheidung ändern würde.** Falls der Kiln-Core nur über einen dauerhaft stark abweichenden Fork nutzbar ist, würde ich den Start umkehren. Dann übernimmt Kilns Originalproxy die Prozessführung. ShroudForge erhält ein eigenständiges, aus denselben Quellen gebautes Host-Artefakt ohne eigenen Startmechanismus, mit explizit übergebenem Provider. Die Paket-, Konflikt- und SDK-Verträge unten bleiben identisch. Diese Alternative zuerst an denselben drei Referenzmods messen, bevor sie den eigenen Bootstrap ersetzt.

## 5. Paket- und Profilmodell

### Abbildung 4 · Vom Originalpaket zum gemeinsamen Plan

```mermaid
flowchart TD
    subgraph INPUT["Originale"]
        A["SF und EML"]
        B["Kiln-Ordner und .kiln"]
        C["Native Deklarationen"]
    end
    subgraph CHECK["Originalregeln"]
        D["SF-Parser und Plan"]
        E["Kiln-Resolver"]
        F["Native Phasen und ABI"]
    end
    A --> D
    B --> E
    C --> F
    D --> I["Herkunft, ID, Version und Inhalt"]
    E --> I
    F --> I
    I --> J["Auswahl, Konflikte und Reihenfolge"]
    J --> K["Freigegebener Startplan"]
    J --> L["Blockiert mit Ursache"]
    classDef shared fill:#e7edff,stroke:#3859a6,color:#182e64
    class I,J,K shared
```

Die Benutzeroberfläche braucht eine gemeinsame Antwort auf die Frage, was installiert ist und laufen kann. Die Originaldaten bleiben in ihrem Format. Für Kiln empfiehlt sich eine schmale Offline-Schnittstelle zum Originalparser und Resolver. Eine schnelle Voransicht in Rust darf keine endgültige Freigabe erteilen. Laufzeitabhängige Voraussetzungen werden beim Start nachgeprüft. [S2, K2, K5]

| Paket oder Vertrag | Behandlung |
|---|---|
| EML und SF mit `mod.json` | Bestehender SF-Leser, optionale Erweiterung, Lua-Definitionen und Zielprüfung. EML und SF teilen sich den heutigen ID-Raum. EML nur einmal ausführen. |
| SF mit `native-plugin.ini`, DLL-Profil oder `register_dll` | Vorhandene Aktivierung, Ausschlüsse und Mod-Zuordnung respektieren. Native Ladung zentral deduplizieren. Den optionalen Export `ShroudforgeModNativeInit` nur im SF-Vertrag aufrufen. |
| Kiln-Ordner oder `.kiln` | `kiln.mod.json` an der Wurzel nach Kiln-Regeln lesen, einschließlich erlaubter Kommentare. Archiv unverändert lassen. Paketansichten, Assemblies, Exporte und Caches über Kiln verwalten. |
| Download-ZIP oder `.kilnpack` | Äußere ZIP mit einer `.kiln` von einem Modpack unterscheiden. Ein Modpack erhält eine Vorschau seiner Bestandteile. Mehrdeutige Wurzeln vor der Installation klären. |
| Kiln-Datenmod ohne `entryAssembly` | Als vollwertige Kiln-Mod mit Abhängigkeiten und möglichem Boot-Inhalt behandeln. `blocks` und `content` durch die zuständigen Kiln-Dienste auswerten. |
| Kiln `native.json` und Plugins | Phasen `dllmain`, `early`, `boot` und `world`, Init-Export und Abhängigkeiten erhalten. Plugins mit `kiln_plugin_main` separat behandeln. Eine DLL-Dateiendung bestimmt keinen Mod-Typ. [K7] |
| Unbekannte oder gemischte Verpackung | Verzeichnis und Herkunft anzeigen. Bei widersprüchlichen Einstiegspunkten keine automatische Ausführung. Ein Paket mit Lua plus zugehöriger DLL bleibt eine Einheit. |

**Interne Identität.** Für die Anzeige genügt etwa `sf:weather` oder `kiln:weather`. Für die tatsächliche Instanz kommen Paketart, ausgewählte Quelle, Inhaltshash und Laufzeitgeneration hinzu. Bestehende IDs in Manifesten, Netzprotokollen und Speicherpfaden bleiben erhalten. Die internen Präfixe dürfen niemals automatisch Namen in der Kiln-Gate-Tabelle ersetzen. Ein Adapter ordnet jeder Instanz den tatsächlich vergebenen Owner zu.

**Planbildung in fünf Schritten**

1. Pakete nur lesen. Den eingestellten SF-Modpfad und Kilns Profilquellen einschließlich zusätzlicher Ordner berücksichtigen. Kopien, Verweise und bereits geladene DLLs über kanonischen Pfad und Dateiidentität zuordnen. Gleiche Bytes allein beweisen keine identische Mod.
2. Beide Originalresolver rechnen Abhängigkeiten, Versionsbereiche, implizite Voraussetzungen und Reihenfolge in ihrem Bereich aus. Ein fehlendes `side` folgt Kilns Standard. Ein gleichnamiges SF-Paket erfüllt keine Kiln-Abhängigkeit.
3. Der Koordinator ergänzt ausschließlich ausdrücklich erklärte Verbindungen zwischen den Bereichen, gemeinsame Ressourcen und Phasengrenzen. Harte Kreise und Abhängigkeiten auf spätere Phasen sperren die betroffene Gruppe. Optionale Abhängigkeiten bleiben optional. Bereits gültige Reihenfolgen innerhalb eines Hosts bleiben stabil.
4. Eine neue Sperre erneut durch beide Abhängigkeitspläne laufen lassen, bis keine weiteren Pflichtabhängigkeiten ausfallen. Unabhängige Mods bleiben ausführbar, soweit kein notwendiger Startinhalt fehlt. Für eine verbindliche Weltkonfiguration gilt deren gesamte Pflichtmenge.
5. Auswahl und Eingaben zusammen mit Spielhash, Rolle, Profilrevision, Hostversionen und Start-ID festhalten. Beim Start mit den echten Ergebnissen vergleichen. Ein zwischenzeitlich ausgetauschtes Paket macht den Plan ungültig. Live-Änderungen verwenden eine neue Revision, ohne den Boot-Inhalt rückwirkend umzuschreiben.

**Konfiguration.** SF schreibt weiter mit Installationssperre und Revisionsvergleich in `extended.mod.json`. Kiln behält Profil, Modkonfiguration, Weltkonfiguration und Datenordner. Der SF-Dialog ruft je nach Herkunft den zuständigen Schreiber auf. Der aktuelle Schalter, die Auswahl für den nächsten Start und der tatsächlich laufende Zustand sind getrennte Werte. Für den gemischten Client liefert das Profil die Auswahl, die SF-Erweiterung bleibt eine lokale Freigabe. Bei Widerspruch bleibt die Mod aus, bis eine bewusste Änderung erfolgt. Ein eigenständiges Kiln-Profil außerhalb der Integration wird nicht überschrieben. Auf dem Dedicated Server verwendet der Adapter das unterstützte Serverlayout. [S2, K5]

Ein Benutzerprofil ist eine Modauswahl. Ein SF-Spielprofil beschreibt Datenstrukturen einer Spielversion. Ein SF-Modprofil passt ein bestimmtes Paket an. Kilns `sigdb` beschreibt Symbole und ihre Verfügbarkeit. Diese vier Dinge erhalten getrennte Typen, Dateien und Versionsprüfungen.

## 6. Eine Signaturdatenbank mit mehreren Ansichten

**Einmal pflegen, für beide Laufzeiten ausgeben.** Ein gemeinsamer Katalog beschreibt die Identität eines Builds, die Bedeutung eines Symbols, die Belege und dessen Verwendung. Die beiden bisherigen Dateiformate bleiben lesbar. Für bereits vereinheitlichte Felder entstehen sie aus derselben Quelle. Der Katalog ist ein Satz versionierter Dateien mit einem erzeugten Index. Im laufenden Spiel genügt eine unveränderliche Sicht im Speicher. Eine zusätzliche Datenbank mit eigenem Server ist dafür nicht erforderlich.

### Der Vergleich der echten Build-Daten

Ich habe die 22 SF-Buildprofile und 13 Kiln-Buildrecords im lokalen Bestand nach Prozessrolle und vollständigem EXE-SHA-256 verglichen. Alle sieben Client- und sechs Serverrecords von Kiln finden genau den zugehörigen SF-Build in diesem Bestand. Fünf weitere Client- und vier weitere Serverprofile existieren nur auf SF-Seite. Diese neun bleiben erhalten. Ein allein vorhandenes SF-Profil qualifiziert keine Kiln-Funktion.

| Rolle | Gemeinsame Steam-Builds |
|---|---|
| Client | 26404966, 26430625, 27054636, 27063612, 27093864, 27234833, 27410447 |
| Server | 26404334, 26430253, 27054986, 27094742, 27235125, 27410843 |

**Der stärkste Beleg für eine gemeinsame Datenbasis** liegt sogar neben der eigentlichen Signaturdatenbank. Ich habe alle elf JSON-Dateien unter Kilns `sigdb/engine/{client,server}` mit den gleichnamigen SF-Profilen als geparste JSON-Objekte verglichen. Sechs sind vollständig gleich. Bei fünf unterscheidet sich nur `provenance`. Außerhalb dieser Herkunftsinformationen gibt es bei keinem Paar einen Unterschied. Nur eine Datei ist auch byteweise identisch. Für die Migration daher Inhalt und Herkunft getrennt vergleichen und vorhandene Dateihashes erhalten. Kiln beschreibt seine Übernahme und Portierung selbst in `sigdb/engine/README.md`.

| Bestand | Client | Server | Bedeutung |
|---|---:|---:|---|
| SF-Spielprofile | 12 | 10 | Ausgangsbasis für die genaue Welt- und Strukturauflösung |
| Kiln-Buildrecords | 7 | 6 | Ergebnisse und Freigaben der Signaturauflösung |
| Kiln-Engineprofile | 6 | 5 | SF-kompatible Strukturen für den direkten Zugriff |

Für die Kiln-Buildrecords 26404966 und 26404334 liegt im geprüften Archiv kein gleichnamiges Kiln-Engineprofil vor. Ein positiver Signaturstatus allein sagt darum nichts über die Verfügbarkeit des exakten ECS-Lesers aus. Das ist ein praktischer Grund, im Modloader die Bereitschaft pro Methode anzuzeigen.

Für acht fachlich plausible Paare habe ich SF-Zahlen mit den numerisch gelesenen Kiln-Konstanten und relativen Funktionspositionen verglichen. Die Auswahl ist gezielt und nicht repräsentativ für alle Felder. [S7, K8]

| ShroudForge-Profil | Kiln-Name | Gleiche Werte | Fehlende Paare |
|---|---|---:|---:|
| `ecsReadLayout.executionEntityManagerOffset` | `world.storage` | 13 | 0 |
| `ecsReadLayout.componentStrides` | `world/layout.strides` | 13 | 0 |
| `serviceLayout.mapCountOffset` | `world/registry.singletons.count` | 13 | 0 |
| `serviceLayout.mapKeysOffset` | `world/registry.singletons.keys` | 13 | 0 |
| `serviceLayout.mapValuesOffset` | `world/registry.singletons.values` | 13 | 0 |
| `ecsWriteLayout.changeTrackerRva` | `events/MarkRecordWritten` | 12 | 1 |
| `resourceLayout.resourceServiceHandleCallbackRva` | `assets/ResourceData` | 12 | 1 |
| `resourceLayout.resourceServiceIdCallbackRva` | `assets/ResourceByKey` | 12 | 1 |

**Ergebnis der Stichprobe** sind 101 gleiche Zahlen bei 104 möglichen Paaren. Die drei fehlenden Namen betreffen den Kiln-Serverrecord für 26404334. Kein vorhandenes Paar dieser Auswahl weicht numerisch ab. Eine Kontrollprobe zeigt die Grenze. `maximumSceneEntries` und `chat/max_text` stimmen ebenfalls in allen 13 Builds numerisch überein. Szeneneinträge und Textlängen gehören trotzdem in verschiedene Datensätze. Vor einer Zusammenführung müssen Bezugsobjekt, Einheit, Feldbreite, Vorzeichen, Funktionstyp und beobachtetes Verhalten übereinstimmen. Diese Prüfung ist durch den Zahlenvergleich allein nicht erbracht.

### Abbildung 5 · Heute zwei Kataloge, künftig eine Pflegequelle

```mermaid
flowchart TD
    A["SF · Profile, Layouts und Prüfregeln"] --> C["Einmaliger Abgleich nach Rolle und EXE-Hash"]
    B["Kiln · sigdb, Buildrecords und Freigaben"] --> C
    C --> D["Geprüfte Zuordnung mit Quellen und Bedeutung"]
    D --> E["Katalog · Builds, Symbole, Layouts und Belege"]
    E --> F["Erzeugte SF-Profilansicht"]
    E --> G["Erzeugte Kiln-sigdb-Ansicht"]
    E --> H["Abhängigkeiten der Methoden"]
    F --> I["Aufgelöste Fähigkeiten pro Prozess"]
    G --> I
    H --> I
    I --> J["Methodenwahl mit Live-Prüfung"]
    classDef shared fill:#e7edff,stroke:#3859a6,color:#182e64
    class D,E,H,I,J shared
```

### Wie der gemeinsame Katalog aussehen sollte

| Bereich | Inhalt und Schlüssel | Änderung bei Spielupdate |
|---|---|---|
| Build | Spiel, Prozessrolle, EXE-SHA-256, KFC-Format und Datenstand, ergänzend Steam-Build und CodeView | Neuer unveränderlicher Eintrag. Gleiche Versionsnummer allein reicht nicht. |
| Symbol und Layout | Stabile fachliche ID, Art, Bezugsstruktur, Datentyp, Einheit, Aufrufvertrag, versionierte Aliase beider Projekte | Namen weiterführen, wenn die Bedeutung erhalten bleibt. Bei geänderter Bedeutung neue Revision. |
| Auflösung | Geprüfte buildbezogene Werte aus SF, Kiln-Strategien und deren Abhängigkeiten, Übereinstimmungsregeln, Herkunft | Neue Kandidaten separat prüfen. Widersprüche als Konflikt speichern. Niemals den zuletzt importierten Wert bevorzugen. |
| Nachweise | Pro Build, Anbieter und Operation getrennte Nachweise für Lesen, Schreiben, Rücknahme, Multiplayer und Timing | Sperren und deren Gründe mitführen. Ein gelöstes Symbol allein schaltet keinen Schreibzugriff frei. |
| Laufzeitsicht | Aufgelöste Handles, Gültigkeitsgeneration, aktive Sperren, zuständiger Dienst | Nur pro Prozess erzeugen. Sitzungsdaten und Live-Adressen nie in den dauerhaften Katalog schreiben. |

**Entscheidung über die Quelle.** Für gemeinsam genutzte Suchstrategien Kilns Resolver und seine Regeln für unabhängige Bestätigungen weiterverwenden. Für typisierte Strukturen, KFC-Zugriffe und SF-spezifische Prüfbedingungen die bestehenden SF-Beschreibungen übernehmen. Für jede gemeinsame Eigenschaft gibt es genau einen fachlichen Besitzer. Importierte Originaldaten sind Belege. Die Übersetzungstabelle speichert Namen, Typen und Begründung, keine dritte handgepflegte Kopie des Zahlenwerts.

**Übergang.** Zuerst über beide vorhandenen Bestände einen nur lesenden Vergleich erzeugen. Dann einzelne bestätigte Felder in die gemeinsame Pflege überführen. Historische SF-Profile und veröffentlichte Kiln-Buildrecords bleiben unverändert. Neue Ausgaben zunächst im Build-Verzeichnis erzeugen und semantisch mit den bisherigen Lesern vergleichen. Erst danach die zweite Pflege des jeweiligen Feldes beenden. Im Mischbetrieb das Ergebnis einmal pro Prozess auflösen und über eine versionierte Tabelle bereitstellen. SF-Einzelbetrieb und Kiln-Einzelbetrieb können ihre bisherigen Ansichten weiter lesen.

**Erweiterungen.** Mod-eigene Kiln-Signaturfragmente bleiben im Namensraum der Mod. Sie dürfen Kernsymbole referenzieren und keine zentrale Freigabe überschreiben. Ein neues SDK erhält typisierte Operationen. Die intern verwendeten Signaturen und Speicherorte werden nicht zur öffentlichen SDK-API. Kilns bestehende erweiterte Schnittstellen behalten ihren eigenen Vertrag.

## 7. Die Methode entscheidet über den Ausführungsweg

**Das ist der gemeinsame Kern des Zielsystems.** Jede fachliche Methode bekommt einen versionierten Vertrag und eine eigene, kleine Auswahlregel. Ein gemeinsamer Aufrufer setzt die Regeln durch, die für alle Methoden gelten. Ein Anbieter implementiert den konkreten Zugriff. Ein Sprachadapter übersetzt Argumente und Ergebnisse. Diese drei Dinge dürfen unabhängig voneinander wachsen.

### Abbildung 6 · Eine Operation mit mehreren Wegen

```mermaid
flowchart TD
    L["Lua"] --> M["world.voxel.read · v1"]
    C["C++"] --> M
    N["C#"] --> M
    M --> V["Gemeinsame Prüfung · Aufrufer, Rechte, Argumente"]
    V --> D{"Zulässig?"}
    D -->|Nein| X["Fehler mit Grund"]
    D -->|Ja| R["Regel der Methode · Rolle, Welt, Thread, Zusagen"]
    R --> S["SF · sitzungsgebundener Leser"]
    R --> K["Kiln · Build-Dienst im Welt-Tick"]
    R --> U["Kein zulässiger Weg"]
    S --> O["Einheitliches Ergebnis und Herkunft"]
    K --> O
    U --> O
    O --> P["Rückgabe in der Sprache des Aufrufers"]
    classDef shared fill:#e7edff,stroke:#3859a6,color:#182e64
    class M,V,R,O shared
```

**Zwei getrennte Entscheidungen.** Ein Autor wählt in der Dokumentation und im Projektassistenten Lua, C++ oder C#. Derselbe Aufruf kann darunter einen SF- oder einen Kiln-Dienst verwenden. Die gewählte Sprache ist kein Grund, den Anbieter festzulegen. Für ein bestehendes Kiln-Binary bleibt der Einstieg `Kiln.Api`. Eine fertige Assembly wird durch die Wahl von Lua nicht in Lua umgewandelt.

### Ein konkreter Methodenvertrag

Der folgende Entwurf beschreibt die neue, sprachübergreifende Variante. Die Feldnamen sind Vorschläge. Der Vertrag macht den Aufruf bewusst eng genug, dass sich Gleichwertigkeit überprüfen lässt.

```yaml
id: world.voxel.read
version: 1
request:
  origin: int32[3]
  size: uint32[3]
result:
  type: uint16[]
  order: x-fastest
  completeness: all-or-error
  cells: [1, 65536]
context: [owner, world, session, phase, thread, grants]
requires: [world.voxel.read]
effect: read-only
completion: immediate-attempt
routes:
  - provider: kiln.build.read
    when: server-world-tick
    requires: [kiln.build, verified-grid-mapping]
  - provider: sf.voxel.read-for-session
    when: sf-compatible-worker
    requires: [sf.session-reader, verified-grid-mapping]
errors: [denied, invalid, unavailable, wrong-thread, pending,
         stale-session, incomplete, provider-fault]
```

Die Ausgabe enthält 16-Bit-Zellen in festgelegter Achsenfolge. Das Produkt der drei Dimensionen wird vor Speicherreservierung auf Überlauf und Grenzen geprüft. Die 65.536 Zellen stammen aus dem SF-Lua-Vertrag und gelten für diesen neuen gemeinsamen Aufruf. Ein vorhandener Kiln-Aufruf behält seine eigenen Grenzen. `pending` bedeutet hier, dass der Versuch noch keine vollständige Antwort liefert. Ein späterer Versuch muss zulässig sein. Es gibt keinen versteckten blockierenden Threadwechsel.

| Konkreter Unterschied im Quellcode | Konsequenz für die Methode |
|---|---|
| SF `runtime.world.voxel.read` nimmt sechs Werte. Erfolg liefert eine Lua-Tabelle, sonst unter anderem `nil, reason`. Die Bridge prüft die Sitzung vor und nach dem Aufruf sowie die exakte Anzahl. [S8] | Die gemeinsame Methode liefert ausschließlich vollständige Daten derselben Sitzung. Lua behält Indexierung ab 1 und seine gewohnten Fehler. |
| Kiln `Build.Read(CellBox)` läuft im Tick und kann eine Exception werfen. `TryRead` kann `false` und einen teilweise befüllten Puffer liefern und fordert fehlende Kacheln an. [K9] | Der gemeinsame Aufruf verwirft Teildaten als Ergebnis. Der alte Aufruf `TryRead` behält seinen Puffer und sein Ladeverhalten. Er bleibt auf dem Originalweg, solange dieser Unterschied nicht vollständig abgebildet ist. |
| Kilns `grid_for_session` liefert Metadaten über das Raster. Der native Aufruf `read` liest Zellen. [K9] | Ein ähnlicher Name genügt nicht. Für die Kiln-Route muss die Sitzungsidentität gesondert gesichert werden. Fehlt der Nachweis, wird diese Route nicht registriert. |
| Ein Client kann eine Serverwelt hosten oder nur beigetreten sein. | Der aktuelle Weltkontext entscheidet. Ein Serverzugriff darf nicht auf die lokale Clientwelt umgelenkt werden. |

**Beispiel für die Laufzeitwahl.** Ein C++-Aufruf aus einem freigegebenen Worker und ein Lua-Aufruf vom SF-Worker können beide zum SF-Leser führen. Ein C++-Aufruf im Server-Tick kann dieselbe Kiln-Route wie C# nehmen. Eine C#-Mod auf einem Hintergrundthread erbt kein Tick-Recht. Ohne passenden Weg erhält sie einen klaren Fehler oder nutzt eine gesonderte asynchrone Methode. Alle Varianten brauchen einen vom Host gebundenen gültigen Kontext.

### Verbindliche Regeln für alle Methoden

1. **Der Host bestimmt die Identität.** Aufrufer, Rechte, Welt, Generation und Ausführungsphase kommen aus dem aktiven Kontext. Ein Mod-Argument kann sie nicht ersetzen. Eine verweigerte Berechtigung beendet die Entscheidung für alle Wege.
2. **Die Methode bestimmt die zulässigen Varianten.** Der Vertrag benennt Garantien, erforderliche Fähigkeiten und die Reihenfolge gleichwertiger Wege. Ein Anbieter darf keine zusätzlichen Rechte vergeben. Ein alter Aufruf darf einen Anbieter fest vorgeben, wenn nur er das alte Verhalten garantiert.
3. **Die Laufzeit prüft die aktuelle Situation.** Bei der Registrierung bereits unmögliche Wege entfernen. Pro Aufruf nur noch aktive Sitzung, Thread, Sperren, Eigentümer und nötige Live-Prüfungen prüfen. Gleichrangige, unvereinbare Anbieter ergeben einen eindeutigen Planfehler. Keine Auswahl nach zufälliger Ladereihenfolge.
4. **Eine Ausführung hat genau einen Verantwortlichen.** Eine nicht verfügbare Route darf vor Beginn übersprungen werden. Nach Beginn nur bei ausdrücklich seiteneffektfreien Operationen und bewiesener Gleichwertigkeit wiederholen. Selbst ein Leseaufruf kann das Nachladen von Spielinhalten auslösen. `pending` löst keinen zweiten parallelen Versuch aus.
5. **Für Schreiben gelten strengere Zusagen.** Zwischen abgelehnt, angenommen, angewandt, verifiziert, zurückgenommen und unklarem Ausgang unterscheiden. Nach Übergabe an einen Ausführer niemals auf Verdacht denselben Befehl über den anderen senden. Bei Unsicherheit Auftrag abgleichen und Ziel bis zur Klärung sperren.
6. **Zeit gehört zum Vertrag.** Direkter Aufruf, Auftrag mit späterem Ergebnis, abonnierbares Ereignis und sofort nötige Hook-Antwort sind verschiedene Methodenformen. Eine Methode mit sofortiger Antwort darf keinen Tick blockieren, der ihre eigene Antwort erst erzeugen müsste.
7. **Messbarkeit gehört dazu.** Pro Entscheidung Methoden-ID, Vertragsversion, Besitzer, Route, Ablehnungsgrund und Laufzeit erfassen. Häufige Aufrufe als Zähler und Zeitverteilung bündeln. Keine JSON-Serialisierung und keine dynamische Symbolsuche pro Zelle oder Frame.

**Wo der Code liegt.** Der gemeinsame Aufrufer kennt Identität, Prüfung, Auswahl und Fehlerklassen. Die Regel für `world.voxel.read` liegt neben ihrem Vertrag im Bereich Welt. Komplexe Regeln dürfen geprüfter, typisierter Code sein. Die Katalogdatei referenziert dann eine feste Regel-ID. Kein frei ausführbares Skript aus einem Mod-Manifest und keine zentrale Fallunterscheidung mit allen Methoden des Spiels.

## 8. Mehrere SDKs aus einem Methodenvertrag

### Abbildung 7 · Eine Quelle für Bindings, Dokumentation und Prüfungen

```mermaid
flowchart TD
    O["Versionierter Methodenvertrag und Typen"] --> GEN["Generator beim Build"]
    GEN --> L["Lua-Bindings, C++-Header und C#-Bibliothek"]
    GEN --> DOC["API-Seite mit Sprachwahl"]
    GEN --> T["Gemeinsame Prüffälle"]
    L --> D["Methodenwahl zur Laufzeit"]
    D --> P["Registrierte Ausführer"]
    OL["Bestands-APIs · SF und Kiln"] --> A["Verträglichkeit je Methode prüfen"]
    A -->|Gleichwertig| D
    A -->|Sonderverhalten| ORIG["Originalweg mit gemeinsamer Konfliktprüfung"]
    classDef shared fill:#e7edff,stroke:#3859a6,color:#182e64
    class O,GEN,D,T shared
```

**So sollte sich die Dokumentation anfühlen.** Eine Seite zu `world.voxel.read` erklärt Zweck, Weltbezug, Grenzen und Fehler einmal. Direkt darüber stehen die Reiter **Lua**, **C++** und **C#**. Die Auswahl wechselt Signatur, Codebeispiel, Ergebnisbehandlung und benötigtes Paket. Ein separater Abschnitt zeigt die zulässigen Provider und die tatsächlich gewählte Route der letzten Sitzung. Für Altprojekte führen Links zu den bestehenden Originalmethoden und ihren Abweichungen.

### Drei Schreibweisen, dieselbe Anfrage

Die folgenden Beispiele sind vorgeschlagene SDK-Syntax. Die drei Ausschnitte lesen denselben Quader mit acht Zellen. `world` ist jeweils der vom Host bereitgestellte Kontext. Alle drei Varianten verwenden die Operation `world.voxel.read@1`. Die Beispiele sind keine heute aufrufbaren Funktionen.

**Lua**

```lua
local cells, err = world.voxel.read(10, 4, 20, 2, 2, 2)
if cells then
    print(cells[1])
else
    print(err.code)
end
```

**C++**

```cpp
auto result = world.voxel.read({10, 4, 20}, {2, 2, 2});
if (result.ok()) log(result.cells()[0]);
else log(result.error().code());
```

**C#**

```csharp
var result = world.Voxel.Read(new(10, 4, 20), new(2, 2, 2));
if (result.IsSuccess) Log.Info(result.Cells[0].ToString());
else Log.Warn(result.Error.Code.ToString());
```

### Wie die SDKs technisch zusammenpassen

| Ebene | Wiederverwendung | Ergänzung |
|---|---|---|
| Lua | SF-Runner, `mlua`, Capability- und Phasenprüfung, bestehende EML/SF-Definitionen | Zusätzlicher Namensraum für den neuen Vertrag. Generierte Registrierungen und LuaLS-Typen. `runtime.*` und `game.*` behalten ihre heutige Bedeutung. |
| C++ | SF-Mod-Bridge ABI 2, Kiln-Plugin- und Diensttabellen bleiben erreichbar | Neue gemeinsame, nach Größe und Version geprüfte C-Tabelle plus C++-Wrapper mit Lebensdauerverwaltung. Keine C++-Standardbibliothek oder Exception über die DLL-Grenze. |
| C# | Kiln.Sdk, Kiln.Host, Analyzer, TestKit, bestehende Dienstbibliotheken | Optionales gemeinsames SDK-Paket. Vom Host bereitgestellte Bindings, typisierte Ergebnisse und Analyzer für Thread- und Phasenfehler. Vorhandene `Kiln.*`-Assemblies behalten Identität und Signaturen. |
| Spätere Sprache | Dieselben Typen, Methoden, Beispiele und Fehler | Generator für diese Sprache und eine sichere Anbindung ihrer Laufzeit ergänzen. Ein weiterer nativer Aufrufer kann die C-Tabelle nutzen. |
| Neuer Ausführer | Bereits veröffentlichte Verträge und SDKs | Eine Implementierung mit Fähigkeiten, Versionsbereich, Kontextbedingungen und Gleichwertigkeitsnachweis registrieren. Die SDKs bleiben unverändert, sofern sich der Vertrag nicht ändert. |

**Die ABI bleibt klein.** Beim Laden eine versionierte Diensttabelle und gebundene Besitzer-Handles beziehen. Methoden einmal auflösen und danach typisierte Funktionszeiger verwenden. Fest definierte Integerbreiten, explizite Längen, UTF-8, Strukturen mit Größenfeld, undurchsichtige Handles und klare Freigaberegeln vermeiden sprachabhängige Annahmen. Für große Daten wie Voxel einen vom Aufrufer bereitgestellten Puffer und eine bestätigte Anzahl verwenden. Kein geliehener Lua- oder .NET-Puffer darf nach Rückkehr für einen späteren Auftrag gespeichert werden. Asynchrone Aufträge besitzen ihre Kopie oder ein ausdrücklich gehaltenes Handle.

**Zwei verschiedene Arten von Erweiterung.** Wenn ein Anbieter nur schneller liest, genügt eine neue Implementierung mit denselben Zusagen und einem Vergleichslauf. Falls eine Mod Teildaten, größere Mengen oder Streaming braucht, entsteht eine zusätzliche Methode wie `world.voxel.read_chunks` mit eigenen Garantien. Bestehende Aufrufe ändern sich dadurch nicht.

**So wächst das System ohne Kopien.** Für eine neue Methode legt der Fachbereich Typen, Effekte, Regel und Referenzfälle fest. Ein Ausführer reicht für die erste Veröffentlichung. Der Generator erzeugt die drei SDK-Ansichten und den Dokumentationsabschnitt. Die Prüfschritte vergleichen Beispielwerte und Fehler pro Sprache. Ein zweiter Ausführer wird erst nach demselben Vergleich für dieselbe Methode zugelassen. Kein Aufruf darf vom Provider über die öffentliche Methode wieder zu sich selbst zurücklaufen.

### Welche API-Familien zuerst zusammenpassen

| Fachbereich | Ein gemeinsamer Vertrag ist sinnvoll für | Bewusst getrennt halten |
|---|---|---|
| Welt | Rastergeometrie und vollständige Voxelregion einer festgelegten Welt | Teilantworten, Streaming, Persistenzregeln und Autorität beim Schreiben |
| ECS | Typisierte Momentaufnahme einer konkreten Komponente mit Generation | Direkte Ansichten mit geliehener Lebensdauer und zeitkritische Simulationseingriffe |
| Items und Rezepte | Nachschlagen per stabiler ID mit Herkunft und Datenstand | Startpatch, Registry-Schicht und Änderung einer einzelnen Gegenstandsinstanz |
| Spieler | Abfrage eines ausdrücklich benannten Spielers | Lokaler Name im Hauptmenü, authentifizierter Peer und serverseitige Figuren-ID |
| Ereignisse | Welt geöffnet, Welt beendet und Statusänderungen als Beobachtungen | Sofortige Abbruchentscheidung im Hook und verzögerte Lua-Benachrichtigung |
| Netzwerk | Gemeinsame Anzeige von Verfügbarkeit, Besitzer und Zustellstatus | Kiln-Handshake, SF-P2P und Drahtformate vorhandener Mods |
| Konfiguration | Eingabetyp, Validierung, Änderung mit erwarteter Revision | Speicherort, Weltbezug und Zeitpunkt der Anwendung |

## 9. Gemeinsamer Start und Lebenszyklus

### Abbildung 8 · Der vorgeschlagene Startvertrag

```mermaid
sequenceDiagram
    participant B as SF-Bootstrap
    participant W as SF-Worker
    participant K as Kiln-Core
    participant H as Kiln.Host
    participant G as Spiel
    B->>W: Auswahl und Eingaben prüfen
    W-->>B: Plan und Abhängigkeiten
    B->>K: Hostmodus und Build vorprüfen
    K-->>B: Erlaubte Phasen und Sperren
    B->>W: SF-Startinhalte vorbereiten
    W-->>B: Dateistand und tatsächliches Ergebnis
    B->>K: Gemeinsame Startfolge fortsetzen
    K->>K: Native Phasen, Hooks und Dienste
    K->>H: Paketansicht, Registry und OnBoot
    H-->>K: Ergebnis der Boot-Generation
    K-->>B: Bereitschaft und Fehler
    alt Alle Pflichtbedingungen erfüllt
        B->>W: Laufzeit für Start freigeben
        B->>G: Spieleinstieg einmal freigeben
        G-->>K: Welt- und Simulationstakte
        K-->>H: Originale Tick-Ereignisse
    else Pflichtinhalt fehlt
        B->>W: Wiederherstellung veranlassen
        B-->>B: Abbruch vor dem Laden einer Welt
    end
```

Diese Sequenz zeigt die **benötigte neue Schnittstelle**. Heute gibt es keinen getrennten Kiln-Aufruf für Vorprüfung und Fortsetzung mit diesen Zusagen. `kiln_boot_with_chain` gehört zum privaten Proxy-Vertrag. Ein einfacher Aufruf von `kiln_boot` auf dem SF-DLL-Worker würde weder die Hauptthread-Anforderung noch den vollständigen Proxyvertrag abbilden. Bei einem Fehler kann Kiln zudem seine Kette nachträglich starten. [K1]

**Umsetzung des Hostmodus.** Die gemeinsame Folge soll dieselben Kiln-Funktionen wie der Originalstart nutzen. Ein schmaler, versionsgebundener Einstieg ergänzt Prüfpunkte und Rückmeldungen. Wo möglich diese Änderung gemeinsam mit dem Kiln-Projekt pflegen. Die Vorprüfung darf keine Mods aktivieren. Vor Freigabe müssen Spielidentität, Rollen, Pfade, unterstützte Tabellen, Dateistand und Pflichtdienste feststehen. Es gibt keinen zweiten aktiven Proxy. Die Arbeit am Hauptthread liegt außerhalb des Windows-Loader-Locks. Der SF-Worker wartet niemals auf einen Auftrag, dessen Ausführung wiederum auf diesen Worker wartet.

| Reihenfolge | Erforderliche Detailentscheidung |
|---|---|
| 1. Installation vor dem Prozessstart | Einmalige Starts, profilabhängige Pfade, Serverupdates, Versionswechsel und Rücknahmen koordinieren. Ein bestehender fremder Root-Proxy wird erkannt und bleibt unangetastet. Unklare Doppelinstallation blockiert die Aktivierung des Mischprofils. |
| 2. Planung vor Modcode | Originalregeln und Buildfreigaben beider Hosts auswerten. Eingeschränkten Betrieb, gesperrte Funktionen, explizite Vanilla-Auswahl und Pflichtpakete unterscheiden. Bei fehlendem Pflichtinhalt nicht still ohne Mods starten. |
| 3. Gemeinsame Dateibasis | Frühere Schreibvorgänge nach ihrem jeweiligen Journal bereinigen. Für diesen Start nur SF als persistenten KFC-Schreiber zulassen. Einen bereits von einer anderen Komponente veränderten Stand niemals als sauberes Original übernehmen. |
| 4. Native Phasen | SF-Startvorbereitung von DLL-Ausführung trennen. Die bisherige Reihenfolge innerhalb jedes Hosts erhalten. Kilns Kette, `early` und frühe Plugins bleiben vor dessen regulären Diensten. Erfordert ein Plugin dieselben Archive schon vor dem SF-Pass, muss es gesondert geprüft werden. Keine automatische Phasenverschiebung. |
| 5. Dienste und Definitionen | SF-Provider im Mischbetrieb an die gemeinsame Hook-Verwaltung binden. Kilns Paketvorbereitung, Plugin-Schritte, native Boot-Phase, Registry und `OnBoot` in ihrer relativen Reihenfolge ausführen. `world` nur vormerken, späte DLLs nach der Boot-Prüfung. |
| 6. Freigabe | Tatsächliche Patchbereitschaft, erforderliche Dienste und veröffentlichte Generation prüfen. Erst dann das Spiel freigeben. Mods, die erst im Menü oder in einer Welt starten, vorher als wartend anzeigen. |
| 7. Beenden | Neue Aufträge sperren, laufende Callbacks abschließen, abhängige Mods zuerst entladen, Reservierungen und Abonnements freigeben. Hook- und Providerressourcen erst danach beenden. Native Mod-DLLs bleiben prozessgebunden. |

**Einmalige Dateiveröffentlichung und Kilns Boot-Generation sind zwei verschiedene Vorgänge.** SF veröffentlicht den geprüften KFC-Dateisatz und liefert dessen Fingerabdruck. Kiln muss bei betroffenen Boot-Lesezugriffen exakt diese Sicht verwenden. `boot_archive_eml.h` zeigt dafür bereits ein Muster mit gebundener Archividentität im Kiln-Interpretermodus. Für den hier vorgeschlagenen SF-Pfad fehlt der Anschluss. Stimmen Datenstand oder unterstützte Abfragen nicht überein, bleibt der betroffene Boot-Inhalt gesperrt. Die Runtime darf keine veralteten Daten aus einem früheren Snapshot unterschieben. [S4, K10]

**Fehlerfenster.** Nach einer Dateiveröffentlichung kann der Prozess abbrechen, bevor Kiln seine Generation bestätigt. Deshalb vor dem ersten Schreiben die Start-ID, den letzten bekannten vollständigen Stand und die vorgesehenen Eingaben dauerhaft festhalten. Nach Dateiveröffentlichung und nach Boot-Freigabe jeweils den erreichten Zustand protokollieren. Beim nächsten Start erst den Dateizustand anhand der Originaljournale abgleichen. Bereits aktive native Komponenten werden durch einen sauberen Prozessneustart zurückgesetzt. Eine gemeinsame atomare Transaktion über Dateisystem, .NET und Spielspeicher gibt es nicht.

**Zwei Takte bleiben notwendig.** SF führt `on_update` im Worker mit Modintervall aus. Standard sind 50 ms, zulässig sind 8 bis 1.000 ms. Verpasste Intervalle werden übersprungen. Kilns `Pre` und `Post` gehören zur jeweiligen Simulation. Beobachtungen dürfen als unveränderliche Kopien zum Worker gelangen. Befehle in Gegenrichtung erhalten ein Ticket mit Sitzung und Besitzer. Eine synchron erforderliche Antwort verbleibt auf dem dafür geeigneten Thread. [S5, K2]

**Reload.** SF baut beim untersuchten Paket-Reload den Laufzeitzustand umfassend neu auf. Kiln verwaltet entladbare Kontexte und abhängige Mods. Vor einem Reload deshalb die tatsächliche Reichweite beider Hosts ermitteln. Neue Anfragen der betroffenen Besitzer stoppen, offene Ergebnisse abschließen oder verwerfen, bestehende Rücknahmen bestätigen und erst dann eine neue Generation zulassen. Bei fehlgeschlagener Bereinigung bleibt die Reservierung erhalten. Startinhalte, native DLLs und nicht erneut ausführbare Registry-Phasen verlangen einen Neustart.

## 10. Gemeinsame Regeln für Konflikte, UI, Netzwerk und Betrieb

### Zwei Arten von Schreibzugriffen

SF kann die zugrunde liegende Komponente, Ressource oder einen Dienst exklusiv reservieren. Kiln kann Änderungen verschiedener Besitzer in einer definierten Reihenfolge verrechnen. In Kiln sind die Generationen der Gate-Regeln dabei relevant. Eine ältere Mod und eine für das neue Gate gebaute Mod können relative Änderungen unterschiedlich auswerten. Ein externer Besitzer über `bind_foreign` bekommt die alte Generation. Dieser Mechanismus allein erfüllt keine SF-Exklusivität. [S5, K4]

| Situation | Entscheidung im gemeinsamen Kern |
|---|---|
| Zwei reine Leser | Beide zulassen, wenn Sitzung, Zeitpunkt und Zugriff stimmen. Eine geprüfte Kopie darf nur mit gleicher Aktualitätszusage wiederverwendet werden. |
| Zwei kompatible Kiln-Änderungen | Im Original-Gate in der bisherigen Reihenfolge verrechnen. Keine zusätzliche SF-Sortierung. |
| SF reserviert eine ganze Komponente, Kiln will ein Feld darin ändern | Überlappung auf der größeren geschützten Einheit erkennen. Zweiten Anspruch zurückweisen, solange der erste besteht. Bestehende Kiln-Schichten vor Vergabe einer SF-Reservierung ebenfalls berücksichtigen. |
| Zwei Begriffe benennen dieselbe Ressource | Vor der Entscheidung auf die physische Zielidentität abbilden. Bei unsicherer Zuordnung keine gleichzeitige Schreibfreigabe. |
| Ein bisher unbekannter nativer Eingriff verändert ein geschütztes Ziel | Originalprüfung respektieren. Betroffene Funktion als ungeprüft oder blockiert melden. Keine Gleichwertigkeit durch eine globale Ausnahme vortäuschen. |
| Mod wird deaktiviert | Nur ihren eigenen Beitrag entfernen. Bei geschichteten Werten neu berechnen. Bei exklusiven Änderungen nur nach Versions- und Wertprüfung zurücksetzen. |

**Die Kontrolle muss beim tatsächlichen Schreiber sitzen.** Neue SDKs passieren den gemeinsamen Aufrufer. Bestehende Mods rufen weiterhin ihre Original-APIs auf. Deshalb müssen auch SF-Writer, Kiln-Gate und betroffene direkte Dienstpfade dieselbe Reservierung prüfen. Nur die UI oder die neue API zu ändern ließe Altmods an der Regel vorbei laufen. Reservierungen gegen bereits gestartete Aufträge absichern. Keine Prozesssperre über Mod-Callbacks oder wartende Threadwechsel halten.

Die Zielidentität enthält abhängig von der Art die Sitzung, Entity-Generation und Komponente, die Ressourcen-ID, den Dienst oder den betroffenen räumlichen Bereich. Eine geladene Ressource kann einen Weltwechsel überleben. Ein pauschales Löschen aller Reservierungen bei Weltende wäre falsch. Bei Voxeln muss die intern vergrößerte Schreibregion berücksichtigt werden. [S5, K9]

### Oberfläche, Editor und Eingabe

Eine Modliste zeigt je Paket Herkunft, Ziel, Version, tatsächlichen Zustand, Neustartbedarf und den ersten konkreten Blockierungsgrund. Detailansichten zeigen die verwendeten Dienste und bei Bedarf den Weg einer Methode. Für Spieler genügt etwa „Wartet auf Serverwelt“. Für Entwickler sind zusätzlich Build, Besitzer, Generation und der abgelehnte Weg sichtbar.

Die SF-Oberfläche bleibt für Installation, Profile, Serveransicht und World Editor zuständig. Kilns eigene Ingame-Oberflächen und Custom-Widgets laufen im originalen UI-Dienst. Ein gemeinsamer Einstellungsdialog kann Standardfelder abbilden. Spezialoberflächen bleiben erreichbar. Ein tatsächlicher Konflikt aus den Beispielen ist F9. SF verwendet standardmäßig `SDL:66` für den Modloader. Kilns `NetSample` registriert F9 für einen Ping. Die gemeinsame Belegungsliste muss beides samt Fokus und Kontext anzeigen. Keine stille Neubelegung und keine doppelte Erfassung desselben Tastendrucks. [S10, K12]

### Multiplayer und Berechtigungen

- Das Spiel bleibt für seine Steam-Callbacks zuständig. SF setzt auf Steam Networking Messages. Laut aktuellem Rust-Code nutzen Mods 0 bis 65533, die entfernte Oberfläche 65534 und der Gesundheitstest 65535. Die abweichende Angabe im Mod-Runtime-README sollte nicht zum neuen Vertrag werden. [S10]
- Kilns reguläre Modkanäle benutzen den eigenen Join-Handshake im Spiel. Zusätzlich gibt es direkte Steam-Nachrichten mit reservierten Kanälen und eigener Zulassung. Ein gemeinsamer Dienst koordiniert Belegungen und die Annahme der Steam-Sitzungen. Kilns heutige Beschränkung auf zugelassene Besitzer erfordert dafür eine ausdrückliche Core-Anbindung. [K12]
- Originale Paketformate und Verbindungsregeln bleiben gültig. Eine SF-Mod braucht keinen Kiln-Handshake, nur weil Kiln mitläuft. Ein Client ohne Kiln erfüllt umgekehrt keine Kiln-Pflicht. Für eine neue sprachübergreifende Modverbindung müssen beide Endpunkte Protokoll und Version vereinbaren.
- Eine lokale Lua-Berechtigung, eine authentifizierte Steam-ID und die Autorität zum Ändern der Serverwelt sind verschiedene Nachweise. Der Server prüft jede Änderung selbst. Beim Wechsel zwischen Hauptmenü, eigener und fremder Welt werden Berechtigungen und Sitzung neu ermittelt.

### Updates und Rückkehr zum Einzelbetrieb

Das bestehende SF-Release prüft zulässige Pfade eng. Es behandelt ältere getrennte Laufzeit-DLLs und alte Proxy-Aliase als entbehrlich, wenn die Besitzdaten dazu passen. Kiln-Dateien können deshalb nicht einfach in das heutige Release kopiert werden. Der neue optionale Bestandteil braucht einen eigenen begrenzten Dateikatalog mit Hashes, Zielrolle und kompatiblem Versionssatz. Mod- und Profildaten gehören nicht zum austauschbaren Laufzeitpaket. [S11]

Der geprüfte Satz umfasst SF-Build, Kiln-Core, Diensttabellen, .NET-Laufzeit, Host, Mod-API, Katalogrevision und die beiden Rollen. Der Updater stellt einen vollständigen Satz bereit und aktiviert ihn erst nach Prüfung bei beendetem Spiel. Scheitert ein Update, wird der vorige Satz wieder ausgewählt. Änderungen an Spielständen sind davon unabhängig. Die SF-App darf eine fremde Kiln-Installation nur über einen ausdrücklichen Import übernehmen. Den vorhandenen Launcher als zweiten schreibenden Verwalter desselben Mischprofils auszuschließen ist eine technische Voraussetzung für reproduzierbare Starts.

## 11. Empfohlene Modulstruktur und Reihenfolge

### Abbildung 9 · Zuständigkeiten im Quellbaum

```text
ShroudForge
├── modules/entrypoints/windows-bootstrap/    einziger Spieleinstieg im Mischbetrieb
├── modules/modloader/                        Inventar, Originaladapter und Startplan
├── modules/updater/                          Installation, Besitznachweis und Rücknahme
├── modules/game-files/                       KFC-Transaktion und bestätigte Archivsicht
├── modules/game-runtime/
│   ├── profiles/                             unveränderte historische SF-Profile
│   ├── compatibility/                        Methoden, Typen und Verfügbarkeitsregeln
│   ├── bridge/                               gebundene Aufrufe und Ergebnisübersetzung
│   └── native/                               Weltidentität, Zugriff, Zeitfenster und Claims
├── modules/mod-runtime/                      Lua, EML, bestehende Mod-Bridge
├── modules/kiln-host/                        NEU · Hostvertrag und Versionsabgleich
├── modules/transport/                        SF-Protokoll und gemeinsame Steam-Belegung
├── dev/profiles/                             Katalogvergleich, Import und Projektionen
├── dev/sdk/                                  NEU · Generator und Vertragsprüfung
└── build/                                    erzeugte SDKs, Kataloge und Dokumentation

Kiln als festgelegte externe Komponente
├── native/core/                              Simulation, Hooks und Dienste
├── native/services/                          Fachoperationen, Registry und Gate
├── managed/Kiln.Host/                        .NET-Ausführung und Abhängigkeiten
├── managed/Kiln.Api/ und managed/services/    unveränderte öffentliche C#-Verträge
└── managed/Kiln.Sdk/                         bestehender Entwicklungsweg
```

Die Darstellung benennt Zuständigkeiten, keine bereits angelegten Ordner. Der neue Hostadapter begrenzt die Abhängigkeit von Kilns internem Startvertrag. Die Fachdienste bleiben bei ihren bisherigen Implementierungen. Der bestehende SF-Kompatibilitätsbereich eignet sich als Ausgangspunkt für die Methodenbeschreibung. Die C-kompatiblen Tabellen müssen auch ohne Rust- oder C#-Typen nutzbar sein. Die Katalogquellen für neu gemeinsam gepflegte Daten würde ich unter `modules/game-runtime/profiles/` in einem eigenen, von den bisherigen SF-Profilscannern getrennten Bereich führen. Nur die ausgegebenen Ansichten werden in die jeweiligen Laufzeitpfade installiert.

### Reihenfolge mit überprüfbaren Ergebnissen

| Phase | Ergebnis und Freigabekriterium | Aufwand als Planungsgröße |
|---|---|---|
| 0 · Referenz | Unveränderte Einzelstarts, gleiche Spielversion, dieselben Beispielpakete, Messung von Ladefolge, Wirkungen und Rückkehr zum Menü | 3–5 Personentage |
| 1 · Daten | Gemeinsamer Build-Index, Vergleich der elf Profilpaare, unabhängige Layoutprüfung. Absichtlich abweichende Daten sperren nur abhängige Operationen. | 1–2 Personenwochen |
| 2 · Start | Ein SF-Einstieg mit einer festgelegten Kiln-Version, unveränderte Lua-Mod und `Hello` in derselben Serverwelt. Vorher und nachher müssen Einzelstarts funktionieren. | 2–5 Personenwochen |
| 3 · Engine und SDK | Weltbindung, beobachtender Vergleich der Leser, eine gemeinsame Methode über Lua, C++ und C# samt generierter Dokumentation. Keine zweite Mutation für Vergleichszwecke. | 2–4 Personenwochen |
| 4 · Konflikte und Boot | Gemeinsame Reservierungen, ein reversibler Schreibfall, KFC-Sicht für Kiln und überprüfte Abbruch- und Wiederanlaufwege | 4–8 Personenwochen |
| 5 · Produktintegration | Paketimport, Profile, Client, Server, Netz, Eingabe, Diagnose, Updates und Rückkehr zum Einzelbetrieb für den geprüften Umfang | 4–8 Personenwochen |

**Größenordnung** für eine erste integrierte Version mit begrenzter Freigabeliste sind damit rund 14 bis 28 Personenwochen. Das ist eine Schätzung für erfahrene Entwickler mit Zugang zu passenden Spielständen und reproduzierbaren Builds. Die ersten beiden Risiken sind die Anpassbarkeit des privaten Kiln-Starts und die sichere gemeinsame Freigabe von Schreibzugriffen. Eine Garantie für alle Fremdmods, ein vollständiger Nachbau der Kiln-Dienste oder die Portierung auf weitere Plattformen ist darin nicht enthalten. Nach Phase 2 neu schätzen. Einen gemeinsamen Katalog und die SDK-Verträge kann man selbst dann weiterverwenden, wenn sich der bevorzugte Startweg ändert.

### Was vor einer Kompatibilitätszusage nachgewiesen werden muss

| Prüffall | Erwartung im Mischbetrieb |
|---|---|
| SF-Starter und reine EML-Mod | Gleiche Schalter und Einstellungen, Startup genau einmal, Lua-Rechte unverändert |
| Kiln `Hello` und SF-Lifecycle | `OnLoad`, Scheduler, GameLog und Tick-Reihenfolge wie im Referenzlauf. Lua-Intervall unabhängig. |
| `RoomyBases` ohne DLL plus SF-Patch | `blocks/bases.json` wirkt vor Weltstart. Gleiche Basisdaten für beide Seiten. Kein zweiter Archivschreiber. |
| `RegistryEdits` und Reload | `GameStart`, `WorldLoad` und `HotReload` nur in ihren vorgesehenen Phasen. Neustartpflicht bleibt sichtbar. |
| `NetSample` und SF-Serveransicht | Ping und Antwort, berechtigte Serveransicht, F9-Konflikt sichtbar. Keine verlorenen Steam-Nachrichten durch konkurrierende Empfänger. |
| Drei SDKs lesen dieselbe Region | Für unveränderte Daten identische acht Zellen einschließlich Achsenfolge, gleiche Fehlerklassen bei fehlender Sitzung und ungültiger Größe |
| Neue Welt während eines Auftrags | Alte Antwort wird verworfen. Dieselbe numerische Entity-ID gibt keinen Zugriff auf die neue Entity. |
| SF-Override gegen Kiln-Schicht | Konflikt vor dem zweiten Schreiben, frühere Schicht bleibt erhalten, kein Rücksetzen auf falsche Basis |
| Native DLL doppelt referenziert | Eine Initialisierung, korrekter Vertrag, keine Wiederholung beim Reload einer Lua-Mod |
| Profil gültig, Signatur fehlt und umgekehrt | Nur nachgewiesene Wege nutzbar. Differenz der Weltidentität blockiert kombinierte Operationen. |
| Fehler nach KFC-Veröffentlichung oder fehlendes Pflicht-OnBoot | Keine betroffene Welt laden. Nächster Start erkennt den Zwischenstand und stellt einen überprüfbaren Zustand her. |
| Update, Vanilla und Deinstallation | Vorherige Version und eigener Dateibesitz überprüfbar. Fremde Dateien und Nutzerdaten erhalten. |

Jeweils gegen SF allein, Kiln allein und Mischbetrieb prüfen. Client im Menü, Einzelspieler mit gehosteter Serverwelt, beigetretener Client und Dedicated Server sind getrennte Fälle. Für die spätere Freigabe gehören Startzeit, Tick-Dauer im 95. und 99. Perzentil, Wartezeiten, Speicherverbrauch, abgelehnte Aufträge, Rücksetzfehler und liegengebliebene Besitzer in den Vergleich. Messgrenzen nach den Einzelmessungen festlegen. Diese Matrix ist ein Prüfplan, keine Liste bestandener Tests.

## 12. Quellen und Reichweite der Prüfung

Alle Pfade beziehen sich auf die zwei lokalen Bestände aus Abschnitt 1. Die Nummern führen zu den entscheidenden Stellen. Angaben mit Zeilennummern beziehen sich auf den untersuchten Arbeitsstand.

| Kürzel | ShroudForge |
|---|---|
| S1 | `modules/entrypoints/windows-bootstrap/startup_gate.h`, `runtime_lifecycle.cpp` ab 51, `CMakeLists.txt` ab 47, `modules/entrypoints/loader/embedded.rs` ab 330 und 377 |
| S2 | `modules/modloader/read_mod_manifest.rs`, `update_mod_configuration.rs`, `modules/updater/mod-installation/download_mod_package.rs` ab 387 |
| S3 | `modules/mod-runtime/lua/mod_runner.rs`, `modules/mod-runtime/native_dlls.rs` ab 44 und 351, `modules/mod-runtime/native_bridge/shroudforge_mod_native.h` |
| S4 | `modules/mod-runtime/startup/run_startup_mods.rs`, `commit_asset_changes.rs`, `modules/game-files/game_file_transaction.rs` ab 65 |
| S5 | `modules/mod-runtime/ingame/` mit `plan_runtime_mods.rs`, `load_runtime_callbacks.rs`, `update_mod_callbacks.rs`, `unload_runtime_mod.rs` und `reload_runtime_packages.rs`. Außerdem `modules/mod-runtime/lua/ingame/overrides/claim_runtime_storage.rs` |
| S6 | `modules/game-runtime/bridge/windows/provider/load_native_provider.rs` ab 23, `modules/game-runtime/bridge/building_input.rs`, `modules/transport/lib.rs` ab 574, `modules/game-runtime/native/abi/runtime_api.h` |
| S7 | `modules/game-runtime/profiles/enshrouded/`, `modules/game-runtime/native/profiles/select_game_profile.cpp`, `modules/game-runtime/compatibility/lib.rs` |
| S8 | `modules/mod-runtime/lua/ingame/world/read_write_voxels.rs` ab 40, `modules/game-runtime/bridge/windows/voxels/read_voxels.rs`, `modules/game-runtime/native/abi/runtime_api.h` ab 322 |
| S9 | `modules/game-runtime/native/engine-context/resolve_engine_owners.cpp` ab 86, `lock_scene_access.cpp`, `modules/game-runtime/native/ecs/bind_world_entities.cpp` ab 170, `resolve_component_storage.cpp` |
| S10 | `modules/transport/lua/network.rs` ab 51, `modules/transport/README.md`, `modules/loader-config/loader.default.json` ab 342, `modules/hotkeys/reserve_game_input.rs` |
| S11 | `modules/updater/system-updates/read_managed_release_files.rs` ab 42, `modules/loader-config/resolve_installation_paths.rs`, `docs/development/code-ownership.en.md` |

| Kürzel | Kiln |
|---|---|
| K1 | `native/proxy/dinput8.cpp` ab 1308, `native/core/src/boot_with_chain.h`, `boot.cpp` ab 196, 996 und 1161, `early_plugins.h` |
| K2 | `native/core/src/clr.cpp`, `native/core/abi/kiln_api.h` ab 157, `managed/Kiln.Host/Entry.cs` ab 342, `Mods.cs` ab 84, `Resolver.cs` ab 106 |
| K3 | `managed/Kiln.Sdk/Sdk/Sdk.props`, `Sdk.targets`, `Kiln.Mod.targets`, `managed/Kiln.Api/Mods.cs` ab 131, `docs/kiln/modding/mdk.md` |
| K4 | `native/core/abi/services/kiln_gate.h` ab 18, `native/core/src/services/gate_service.cpp` ab 118, `docs/kiln/services/hooks.md` |
| K5 | `docs/kiln/profiles.md`, `docs/kiln/modding/manifest.md`, `packages.md`, `managed/Kiln.Host/Resolver.cs` |
| K6 | `native/plugins/shroudforge/src/plugin.cpp` ab 250, 1135 und 1250, `contract.h`, `kfc_host.h`, `native/core/abi/services/kiln_launch.h` |
| K7 | `docs/kiln/native-mods.md` ab 45, `native/core/abi/kiln_api.h`, `native/core/src/boot.cpp` |
| K8 | `sigdb/builds/README.md`, `sigdb/engine/README.md`, `sigdb/symbols/`, `native/core/src/sigdb.h`, `docs/kiln/sigport.md` |
| K9 | `managed/services/Kiln.Build/Build.cs` ab 292, `native/core/abi/services/kiln_build.h` ab 519 und 569 |
| K10 | `native/core/src/services/boot_archive_eml.h`, `boot_archive_eml.cpp`, `docs/kiln/services/boot.md`, `native/core/src/boot.cpp` ab 1069 |
| K11 | `native/core/src/tick.cpp` ab 897, `native/services/engine/gate.cpp`, `native/services/world/ecs_prod.cpp` ab 159, `ecs_engine.cpp` ab 109 und 151, `ecs_reads.cpp`, `ecs_writes.cpp` |
| K12 | `docs/kiln/network.md`, `docs/kiln/services/net-steam-messages.md`, `mods/samples/Hello/HelloMod.cs`, `mods/samples/NetSample/NetSampleMod.cs`, `mods/samples/RoomyBases/`, `mods/samples/RegistryEdits/` |

**Prüfumfang.** Vollständig gelesen wurden unter anderem der SF-Lua-Runner, der SF-Startdurchlauf für Assets, die sitzungsgebundene Voxel-Bridge, der Kiln-CLR-Lader und die SDK-Einstiegsdateien. Große Host-, Engine-, Updater- und Adapterdateien wurden gezielt untersucht. Die Zahlen zu Builds und Layouts stammen aus einem maschinellen Vergleich der lokalen JSON-Dateien. Der Vergleich prüft weder laufenden Spielcode noch die Gleichwertigkeit einer vollständigen API. Es wurden keine Mods installiert, keine Spielstände geöffnet und keine Spiel- oder Laufzeittests durchgeführt.
