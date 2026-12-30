# ShroudForge Downloadwebsite

`website/` enthält die statische Downloadwebsite für `https://shroudforge.net` und die öffentliche Devseite `https://dev.shroudforge.net`. Die alte GitHub-Pages-Dokumentation wurde entfernt. Die Hinweisseite für die bisherigen URLs unter `https://bonsaibauer.github.io/shroudforge/` wird ausschließlich im separaten Repository [`bonsaibauer/bonsaibauer.github.io`](https://github.com/bonsaibauer/bonsaibauer.github.io) gepflegt und veröffentlicht. Die Downloadwebsite wird nach `build/download-website/` erzeugt und mit Cloudflare Workers Static Assets ausgeliefert. Ein eigener Worker-Entrypoint und ein Anwendungsserver sind nicht erforderlich.

Der API-Katalog und die Spieldaten für die Hauptwebsite werden aus `modules/mod-runtime/lua/` und `website/data/` unter `build/website-data/` erzeugt. Verwende `npm run website:api-check`, um diese Daten zu erstellen und zu prüfen.

## Releasequelle und lokaler Build

Die GitHub Releases von `bonsaibauer/shroudforge` sind die Datenquelle. Der Build übernimmt die veröffentlichten Releaseinformationen und verlinkt Downloads direkt auf die GitHub-Assets. Ein Browserbesuch löst keinen GitHub-API-Aufruf aus. Tokens gelangen nicht in die veröffentlichten Dateien.

Node.js 24 verwenden. Aus dem Repositoryverzeichnis wird die Website einschließlich Ausgabeprüfung so erzeugt:

```powershell
npm ci
npm ci --prefix modules/modloader/ui
$env:WEBSITE_ORIGIN = 'https://shroudforge.net'
$env:GH_TOKEN = gh auth token
npm run downloads:check
```

`GH_TOKEN` ist bei öffentlichen Releases optional, erhöht aber das verfügbare API-Kontingent. Den Token ausschließlich als Umgebungsvariable oder GitHub-Actions-Secret verwenden. Für einen reinen Build ohne anschließende Ausgabeprüfung steht `npm run downloads:build` zur Verfügung. Die Releasequelle und die übrige Websitekonfiguration stehen in `website/config.mjs`.

`npm ci` installiert die Websiteabhängigkeiten. Der zweite Installationsschritt lädt die festgeschriebenen Modloader-UI-Abhängigkeiten, aus denen der aktuelle React-Preview-Build erzeugt wird. `fflate` wird ausschließlich beim Websitebuild zum Lesen der veröffentlichten ZIP-Berichte verwendet. Auf Cloudflare werden anschließend nur die erzeugten statischen Dateien veröffentlicht.

Die fertige Ausgabe kann anschließend ohne weitere Installation lokal geöffnet werden:

```powershell
npm run downloads:preview
```

Die Vorschau läuft standardmäßig unter `http://127.0.0.1:4173`. Mit `Strg+C` wird der Server beendet.

Die Website startet standardmäßig mit weißem Seitenhintergrund. Der Schalter **Light background** im Footer wechselt zwischen weißem und dunklem Seitenhintergrund. Downloadkarten, Versionsleiste, Releasearchiv, Filter und Sicherheitsanzeigen behalten in beiden Varianten ihre dunklen Originalfarben mit deckender Grundfläche. Schrift, Links und Trennlinien direkt auf dem weißen Hintergrund werden für die Lesbarkeit angepasst. Eine gespeicherte Auswahl wird bei späteren Besuchen übernommen und vor dem Laden der Darstellung angewendet. Bei gesperrtem Browserspeicher funktioniert der Schalter für den aktuellen Besuch weiterhin.

Die Webvarianten von Hammer und Favicon unter `public/assets/` sind aus `assets/shroudedit-hammer.png` abgeleitet. Der Hammer wird als 256-Pixel-PNG und das Favicon in 16, 32 und 48 Pixeln ausgeliefert. Die lokale variable Inter-Schrift stammt aus [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1), ihre Lizenz liegt unter `public/licenses/Inter-OFL.txt`.

## Beispielpaket für die API-Beispiele

`website/examples/survival/` enthält eine eingecheckte Kopie des aktuellen Pakets aus `bonsaibauer/shroudforge-mods`, Ordner `survival`. Der Websiteworkflow checkt nur `bonsaibauer/shroudforge` aus. Deshalb liest der Build die Mod-ID und Setting-Schlüssel aus dieser Kopie, statt einen früheren Modpfad oder ein zweites Repository vorauszusetzen. Der Build gleicht diese Schlüssel mit dem Live-Capture und den Auswahloptionen im API-Playground ab. Wenn sich die Survival-Settings ändern, müssen Kopie, Capture und API-Beispiel gemeinsam aktualisiert werden.

## Versionierte SDK-Schemas

Die aktuellen Modloader-Schemas liegen unter `modules/modloader/manifest/`. Für jede veröffentlichte Modloader-Version wird eine unveränderliche Kopie unter `schema-snapshots/<VERSION>/` eingecheckt. Der Website-Build veröffentlicht diese Dateien unter `/schemas/<VERSION>/` und setzt im veröffentlichten JSON `$id` auf die jeweilige feste Website-URL. Die eingecheckten Schema-Inhalte bleiben dabei unverändert.

Für die aktuelle Repository-Version prüft der Build, dass der Snapshot mit dem kanonischen Schema übereinstimmt, abgesehen von `$id`. Bei einer neuen Modloader-Version werden die drei aktuellen Schema-Dateien in ein neues Versionsverzeichnis kopiert. Bereits veröffentlichte Versionsverzeichnisse bleiben erhalten. Die Seite `/schemas/` listet alle Snapshots und verlinkt außerdem auf den dokumentierten DInput8-Chain-Standard im Modding-Wiki.

Das `.sfbp`-Format wird unabhängig vom Modloader versioniert. Das aktuelle Format-8-Schema, Beispiel und die Formatspezifikation liegen unter `modules/blueprints/schemas/8/` und erscheinen unter `/schemas/sfbp/8/`. Die weiterhin dokumentierte V7-Legacy-Spezifikation und der archivierte Decoder liegen unter `modules/blueprints/schemas/7/` und bleiben unter `/schemas/sfbp/v7.txt` und `/schemas/sfbp/v7.lua` verfügbar. Gültige V7-Dateien können lokal zur Umwandlung in Format 8 importiert werden. Katalogdownloads und Multiplayertransfers nehmen V7 nicht an.

Das Modpackformat `.sfpack` liegt mit den anderen Modloader-Schemas unter `modules/modloader/manifest/`. Sein `modpack.json`-Schema gehört zur Modloader-Version 1.8.2 und wird mit Archivvertrag und Beispiel unter `/schemas/1.8.2/` veröffentlicht. `modpack.json` enthält die Pack-ID als ShroudEdit-Slug sowie mitgelieferte, externe und auf ShroudEdit veröffentlichte Mods. ShroudEdit verwendet einen eingecheckten, identischen Schema-Snapshot zur Uploadprüfung und prüft zusätzlich Archivinhalt, Katalogversionen und Abhängigkeiten.

## Veröffentlichung im bestehenden Releaseablauf

Der vorhandene Workflow `.github/workflows/build.yml` wird weiterhin manuell auf einem Versions-Branch wie `1.0.0` gestartet. Nach dem vollständig erfolgreichen Job `publish` ruft der zusätzliche Job `website` den wiederverwendbaren Workflow `website-deploy.yml` auf. Build-, Scan-, Paket- und Releasefreigaben bleiben Bestandteil des bisherigen Ablaufs.

Der Websiteworkflow checkt den veröffentlichten Release-Tag aus und prüft dessen Commit gegen den Commit des aufrufenden Releaseworkflows. Er liest die aktuellen GitHub-Releasedaten, erzeugt und validiert die statische Ausgabe und deployt sie auf Cloudflare. Jeder Kanal hat eine eigene Warteschlange. Eine zweite Prüfung unmittelbar vor dem Deploy verwirft einen inzwischen überholten Stand.

| Auslöser nach erfolgreichem `publish` | Quelle | Ziel | Worker |
| --- | --- | --- | --- |
| Manueller Stable-Release in `build.yml` | `v<VERSION>-build.<RUN_ID>` | `shroudforge.net` | `shroudforge-net` |
| Dev-Prerelease nach Versions-Branch-Push in `dev_build.yml` | `v<VERSION>-dev.<RUN_ID>` | `dev.shroudforge.net` | `shroudforge-net-development` |

Stable verwendet das auf GitHub als neuestes Stable-Release markierte Release. Development wählt aus den vollständig veröffentlichten Dev-Prereleases die höchste semantische Version und anschließend die höchste Buildnummer. Ein bereits überholter Aufruf überschreibt die aktuellere Website nicht. Die Zielkonfiguration wird vor dem Build geprüft, damit ein Dev-Aufruf niemals auf den Produktionsworker zurückfällt.

Der direkte Aufruf nach `publish` ist beabsichtigt. Ein durch den normalen `GITHUB_TOKEN` erzeugtes Release startet üblicherweise keinen weiteren `release`-Workflow. Die Verknüpfung über `needs: publish` benötigt weder ein zusätzliches persönliches GitHub-Token noch ein GitHub-Webhook.

Die bisherigen Build-, Scan- und Publishfreigaben von `dev_build.yml` bleiben erhalten. Nur ein erfolgreich veröffentlichter Dev-Prerelease startet das Dev-Deployment. Pull Requests und fehlgeschlagene Builds veröffentlichen keine Website. Neue Dev-Releases erscheinen sofort auf der Devseite und beim nächsten Stable-Deploy oder manuellen Stable-Rebuild auch im Produktionsarchiv. Websitecode aus einem Dev-Release wird ausschließlich auf der Devdomain veröffentlicht.

## Sicherheitsberichte auf der Downloadseite

Der Websitebuild liest die bereits veröffentlichten Assets `security-report-<VERSION>-<BUILD>.zip` und dessen `digest` aus der GitHub-Release-API. Vor dem Lesen des ZIP-Inhalts wird die SHA-256-Prüfsumme des Archivs mit dem GitHub-Digest verglichen. Die Website zeigt die überlieferten Ergebnisse im statischen HTML an, sie startet keine neuen Scans und lädt keine Dateien zu VirusTotal oder anderen Scannern hoch.

Die Grafik unterscheidet die drei aktuell ausgeführten Prüfbereiche: Trivy für Quellcode und Abhängigkeiten, Trivy für das Releasepaket und VirusTotal. Microsoft Defender und ClamAV sind in den Releaseworkflows vorübergehend deaktiviert. Ältere Releaseberichte mit diesen Ergebnissen werden weiterhin angezeigt. Die jeweiligen Berichtseinträge erscheinen bei neuen Releases wieder, sobald die Prüfjobs aktiviert werden. Die Darstellung benennt den Status und bietet vorhandene VirusTotal-Detailverweise sowie den vollständigen Bericht zum Nachlesen an.

Bei VirusTotal werden schädliche und verdächtige Erkennungen von nicht abgeschlossenen oder nicht unterstützten Prüfungen getrennt ausgewiesen. Zeitüberschreitungen und Fehler zählen damit nicht als unauffällige Scannergebnisse. Die Anzahl fehlender Abschlüsse bleibt neben den Erkennungszahlen sichtbar.

VirusTotal-Ergebnisse werden je veröffentlichtem Paket zugeordnet. Die vorhandene Paketliste aus `github-releases.mjs` ist die gemeinsame Grundlage für Downloadauswahl, Sicherheitsbericht und Ausgabeprüfung. Windows x64/ARM64, Linux x64/ARM64, macOS Universal, die jeweiligen CLI-Dateien sowie Client-, Server- und Standalone-ZIP behalten eigene Ergebnisse und Links. Mehrere Formate einer Plattform, beispielsweise AppImage und DEB, sind getrennte Dateien mit eigenen Prüfsummen.

Der Websitebuild übernimmt für jedes Paket den SHA-256-Digest aus derselben GitHub-Antwort wie dessen Download-URL. Ein fertiges Scan-Ergebnis muss zum Dateinamen, zur Prüfsumme und gegebenenfalls zur Dateigröße der Rohantwort passen. Doppelte Einträge, fremde Pakete, widersprüchliche Summen oder abweichende VirusTotal-Links machen den Bericht ungültig. Fehlende Analysen bleiben ausdrücklich unbekannt oder fehlerhaft. Ein fehlender oder ungültiger Plattform-Digest unterdrückt Ergebnis und Link dieses Pakets, während verifizierte Ergebnisse anderer Pakete sichtbar bleiben. Die vorhandene Gesamtfreigabe bleibt bei unvollständigen Ergebnissen unvollständig.

In **Choose download** steht der passende VirusTotal-Verweis direkt neben jedem Download. Ein **report** verweist auf eine abgeschlossene, verifizierte Analyse. Ein **lookup** sucht lediglich nach einer verifizierten Prüfsumme und behauptet keinen abgeschlossenen Scan. Die bestehende **Security overview** enthält kompakte aufklappbare Zeilen pro Paket mit den vorhandenen Erkennungsdiagrammen. Es gibt keine zusätzliche Plattformauswahl und keinen einzelnen VirusTotal-Link, der stellvertretend für alle Plattformen steht. Alte Ein-Datei-Berichte werden über dieselbe Paketliste verarbeitet.

Der bestehende Release-Bericht enthält zusätzlich die Tabelle **VirusTotal package results** mit Dateiname, Ergebnis, schädlichen und verdächtigen Erkennungen, passendem Link und SHA-256. Die JSON-Struktur `scanners[].files[]` und das bestehende Berichts-ZIP bleiben erhalten. Für die größeren Berichte gelten getrennte Grenzen von 10 MiB Downloadgröße, 16 MiB entpacktem vereinheitlichtem JSON und 64 MiB gesamter angekündigter entpackter ZIP-Größe. Nur das vereinheitlichte JSON wird für die Website entpackt.

Ältere Releases ohne veröffentlichten Bericht bleiben als Downloads sichtbar und werden ausdrücklich als ohne verfügbaren Sicherheitsbericht gekennzeichnet. Ein fehlender oder nicht auswertbarer Bericht wird nicht als bestanden dargestellt. Die vorhandenen Scan-, Security- und Veröffentlichungsregeln des Modloader-Releaseworkflows bleiben unverändert.

## SEO und Suchmaschinen

Die Website liefert Überschrift, Releasearchiv und echte Downloadlinks als fertiges HTML aus. JavaScript ergänzt nur die Filter. Titel und Beschreibung benennen ShroudForge, Enshrouded und die Downloads. Eine Canonical-URL legt die Hauptadresse fest. Open-Graph- und Twitter-Metadaten enthalten Titel, Beschreibung und Hammerbild für Linkvorschauen. Die Hammericons und Inter werden lokal ausgeliefert.

Der Build erzeugt `robots.txt` und `sitemap.xml`. JSON-LD beschreibt den Websitenamen als `WebSite` und den kostenlosen Modloader als `SoftwareApplication`, einschließlich der aktuellen stabilen Version. Es werden keine Bewertungen oder Bewertungssterne erfunden. Die Ausgabeprüfung kontrolliert diese Metadaten und die Downloadlinks.

Nur die konfigurierte Produktionsadresse wird zur Indexierung freigegeben. Bei einer abweichenden `WEBSITE_ORIGIN` erhält die Seite `noindex, nofollow`. Die 404-Seite trägt ebenfalls `noindex`. Öffentliche Worker- und Vorschauadressen sind in Wrangler deaktiviert.

Der Development-Build setzt `WEBSITE_ORIGIN=https://dev.shroudforge.net` und ist damit nicht zur Indexierung freigegeben. `robots.txt` erlaubt dort weiterhin den Abruf, damit Suchmaschinen die `noindex`-Kennzeichnung lesen können. Die Devseite ist öffentlich erreichbar, `noindex` ist kein Zugriffsschutz.

Nach dem ersten Live-Deployment die Domain in Google Search Console und Bing Webmaster Tools verifizieren und `https://shroudforge.net/sitemap.xml` einreichen. Dort lassen sich Erreichbarkeit, Indexierung und Suchanfragen prüfen. Die Verifikation erfolgt im jeweiligen Konto und ist kein Bestandteil des Releasebuilds. Bei Bedarf lässt sich `www.shroudforge.net` mit einer dauerhaften Cloudflare-Weiterleitung auf die Hauptdomain vereinheitlichen.

Die Metadaten schaffen die technische Grundlage. Ob und wie Google oder andere Suchmaschinen die Website anzeigen, entscheiden deren Systeme. Für Google-Software-Rich-Results wären zusätzlich echte, öffentlich sichtbare Bewertungen erforderlich.

Referenzen: [Google zum Websitenamen](https://developers.google.com/search/docs/appearance/site-names), [Software-Strukturdaten](https://developers.google.com/search/docs/appearance/structured-data/software-app) und [Sitemaps](https://developers.google.com/search/docs/crawling-indexing/sitemaps/overview).

## Einmalige Cloudflare- und GitHub-Einrichtung

1. `shroudforge.net` als aktive Zone im vorgesehenen Cloudflare-Account einrichten. Die Domain muss diesem Account gehören. Einen bereits vorhandenen Dienst auf dieser Domain vor dem ersten Deploy bewusst ablösen. Ein kollidierender CNAME muss vor dem Anlegen der Custom Domain aufgelöst werden.
2. Im Cloudflare-Dashboard unter den API-Tokens ein Token mit der Vorlage **Edit Cloudflare Workers** anlegen und auf den vorgesehenen Account sowie die Zone `shroudforge.net` begrenzen. Die Vorlage muss das Veröffentlichen des Workers und Verwalten seiner Domainzuordnung erlauben. Die Account-ID aus der Accountübersicht übernehmen.
3. In `bonsaibauer/shroudforge` unter **Settings → Secrets and variables → Actions → Repository secrets** die Secrets `CF_API_TOKEN` und `CF_ACCOUNT_ID` anlegen. Der Workflow verwendet den vorhandenen `GITHUB_TOKEN` mit `contents: read` für den Releaseabruf.
4. Die Websiteänderungen einschließlich der Workflowdateien in den Versions-Branch aufnehmen. Für die manuelle Startschaltfläche muss `website-deploy.yml` zusätzlich im Default-Branch vorhanden sein. Ein Dev-Prerelease mit diesen Änderungen veröffentlicht zuerst die Devseite. Der erste manuelle Stable-Build mit diesen Änderungen veröffentlicht die Hauptdomain.
5. Nach erfolgreichem `publish` erzeugt Wrangler den zum Kanal gehörenden Worker und dessen Custom Domain aus `website/wrangler.jsonc`. Cloudflare verwaltet die DNS-Zuordnung und das Zertifikat. Beide Hostnamen gehören zur Zone `shroudforge.net`. Ein gewünschter Redirect von `www.shroudforge.net` auf die Hauptdomain kann separat als Cloudflare-Redirectregel eingerichtet werden.

Alternativ lassen sich die beiden Repository-Secrets mit der GitHub CLI interaktiv setzen. Die Befehle fragen die Werte ab, ohne sie als Kommandozeilenargument zu speichern:

```powershell
gh secret set CF_API_TOKEN --repo bonsaibauer/shroudforge
gh secret set CF_ACCOUNT_ID --repo bonsaibauer/shroudforge
```

Ein zusätzliches Cloudflare-Git-Deployment ist nicht erforderlich. Das Deployment übernimmt GitHub Actions mit der eingecheckten Wrangler-Konfiguration.

Konkrete Dashboard-Einstellungen gegen Bots und übermäßige Anfragen stehen in der [Cloudflare-Schutzanleitung](cloudflare-protection.de.md). Diese Konto- und Zonenregeln werden durch Wrangler nicht automatisch eingeschaltet.

## Releasedaten manuell aktualisieren

Nach dem ersten Release mit Websitecode unter **Actions → Deploy ShroudForge download website → Run workflow** starten und den Kanal `stable` oder `development` wählen. Die Auswahl eines Branches für den Workflow ersetzt nicht die Quellfreigabe. Der Workflow verwendet den aktuellen veröffentlichten Release-Tag dieses Kanals als Websitequelle und liest die Releasedaten neu ein. Damit lassen sich neue Dev-Releases und Änderungen an Releasebeschreibungen anzeigen, ohne einen weiteren Modloader-Build auszulösen.

Auch per GitHub CLI kann der Default-Branch-Workflow gestartet werden:

```powershell
gh workflow run website-deploy.yml --repo bonsaibauer/shroudforge -f channel=stable
gh workflow run website-deploy.yml --repo bonsaibauer/shroudforge -f channel=development
```

Vor dem ersten Release mit passendem Websitecode und passender Zielkonfiguration bricht der Rebuild mit einem Hinweis ab. Stable-Websiteänderungen werden durch einen neuen manuell gestarteten Stable-Build freigegeben, Dev-Websiteänderungen durch einen veröffentlichten Dev-Prerelease. Es gibt für diese Website keine zusätzlichen `dev`- oder `prod`-Branches und keine aus ShroudEdit übernommene PR-Freigabekette.

## Lokale Cloudflare-Vorschau und bewusster Direktdeploy

Nach einem erfolgreichen lokalen Websitebuild lässt sich die statische Ausgabe über Wrangler ansehen:

```powershell
npx --yes wrangler@4.115.0 dev --config website/wrangler.jsonc --env=""
```

Für einen Development-Build vor dem Build `WEBSITE_ORIGIN=https://dev.shroudforge.net` setzen. Wrangler wird für dieses Ziel mit `--env development` aufgerufen. `--env=""` wählt ausdrücklich die Produktionskonfiguration.

Der reguläre Veröffentlichungsweg ist der Releaseworkflow. Für einen ausdrücklich gewünschten Direktdeploy eines geprüften lokalen Standes dienen die folgenden Befehle. `wrangler deploy` verändert die Livewebsite und ihre Domainzuordnung:

```powershell
npx --yes wrangler@4.115.0 login
npx --yes wrangler@4.115.0 deploy --config website/wrangler.jsonc --env=""
```

Referenzen: [Workers Static Assets](https://developers.cloudflare.com/workers/static-assets/get-started/), [Custom Domains](https://developers.cloudflare.com/workers/configuration/routing/custom-domains/) und [Cloudflare-Deployment über GitHub Actions](https://developers.cloudflare.com/workers/ci-cd/external-cicd/github-actions/).
