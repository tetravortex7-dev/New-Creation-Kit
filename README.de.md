# New Creation Kit (NCK)

**Ein schnelleres Creation Kit in Rust für Modder und KI-gestützte Mod-Entwicklung.**

[English](README.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)

**[Fortschritt zur Windows-Alpha](tasks/ALPHA-ROADMAP.md): 19 von 40 Etappen abgenommen (47,5 %)**

`███████████████████░░░░░░░░░░░░░░░░░░░░░`

Der Balken zeigt abgenommene Etappen, nicht den gesamten Funktionsumfang des Creation Kit.

New Creation Kit ist eine unabhängige Open-Source-Neuimplementierung des Creation-Kit-Workflows, zunächst für Fallout 4. Modder sollen mehr Zeit mit dem Erstellen von Mods verbringen und weniger mit Ladezeiten, der Suche nach Datensätzen und wiederkehrenden Bearbeitungsschritten.

## Warum NCK?

- **Geschwindigkeit:** eine reaktionsschnelle Oberfläche, effizientes Laden und Parallelverarbeitung, wo Messungen ihren Nutzen belegen.
- **Speichereffizienz:** kompakte Datenstrukturen, vorhersehbare Ressourcenlimits und geringerer Speicherverbrauch.
- **Modding mit KI:** eine dokumentierte Befehls- und API-Schicht für die zukünftige GUI und KI-Werkzeuge. Ein geplanter Model Context Protocol (MCP)-Server soll Assistenten ermöglichen, Spieldatensätze zu untersuchen, Änderungen zu unterstützen, Ergebnisse zu prüfen und Routineaufgaben über klar begrenzte Operationen zu automatisieren.
- **Zuverlässigkeit:** Spieldaten und verifiziertes Originalverhalten erhalten, Änderungen rückgängig machen und gespeicherte Plugins prüfen.
- **Erweiterbarkeit:** modulare Rust-Komponenten, eine Perspektive für Linux und spielspezifische Profile für Skyrim und Starfield.

Der Editor soll auch ohne KI vollständig nutzbar sein. KI ist ein zusätzlicher Zugangsweg zu denselben Funktionen, keine Voraussetzung.

## Aktueller Stand

- Eigenständiger Rust-Loader und experimentelle CLI.
- Laden von Plugins, Auflösung von Masterdateien, indizierte Datensätze, Herkunft physischer Versionen, Diagnostik und Speicherlimits.
- Teilweise Inspektion und Vergleich von Datensätzen, begrenzte transaktionale Bearbeitung mit Undo/Redo und geprüftem SaveAs/Wiederöffnen sowie ausgewählte Archive und Stringtabellen.

Der Kern befindet sich in aktiver Entwicklung. Vollständige Funktionsgleichheit, beliebige Bearbeitung, Szeneneditor, produktive GUI und MCP sind **noch nicht implementiert**. Das visuelle Design steht noch nicht fest; dateibasierte Linux-Unterstützung ist noch nicht verifiziert. Die [Roadmap](ROADMAP.md) enthält die genaue Liste bestätigter Funktionen und Nachweise.

## Leistung

Ausgewählte kontrollierte A/B-Messungen des eigenständigen Loaders:

| Optimierung | Mittlere Laufzeit | Verbesserung |
|---|---:|---:|
| [Kompakte Schlüssel](rust-loader/ck-cli/OPT-01.md) | 20.446 → 16.751 s | −18.1% |
| [Parallele Stapelverarbeitung](rust-loader/ck-cli/OPT-03.md) | 14.783 → 13.145 s | −11.1% |
| [Speicher des Datenspeichers](rust-loader/ck-cli/OPT-09.md) | 9.034 → 7.122 s | −21.2% |

Dies sind getrennte Experimente mit dokumentierten Eingaben und Konfigurationen, keine kumulative Beschleunigung gegenüber Bethesdas Originaleditor oder der zukünftigen GUI. [Vollständige Messungen](ROADMAP.md#benchmarks-standalone-loader-not-native-creation-kit).

## Wohin die Reise geht

1. Fallout-4-Kern vervollständigen: Datenkompatibilität, zuverlässige Bearbeitung, Validierung und Ressourcen.
2. Den Kern über MCP für KI-gestützte Mod-Entwicklung zugänglich machen.
3. Einen schnellen grafischen Rust-Editor auf derselben Befehlsschicht entwickeln.
4. Spielspezifisches Verhalten in Profile auslagern, Skyrim und Starfield ergänzen und Windows/Linux-Unterschiede anhand der [Portabilitätsübersicht](PORTABILITY.md) bearbeiten.

## Mitmachen

Rust-Entwickler, Modder, Tester und Entwickler mit KI-Werkzeugen sind willkommen.

Die [Aufgabenliste](tasks/TASKS.md) ([tasks/](tasks/), [reports/](reports/)) unterscheidet Ready, In progress und Done. Lies die [Roadmap](ROADMAP.md), prüfe [Issues](https://github.com/tetravortex7-dev/New-Creation-Kit/issues) und [Pull Requests](https://github.com/tetravortex7-dev/New-Creation-Kit/pulls), bevor du eine freie Aufgabe übernimmst. Beachte [AGENTS.md](AGENTS.md) und reiche Änderungen per Fork und PR ein. Der Kern hat Vorrang; externe PRs werden nach dessen Fertigstellung zur Prüfung eingeplant. Merges erfordern unabhängige Reviews und bestandene Tests.

Beachte das [Verfahren zur Aufgabenvergabe](tasks/TASKS-BACKLOG.md#claim-and-ownership-confirmation): erst nach Bestätigung durch einen Maintainer beginnen; bereits vergebene Aufgaben nicht doppelt bearbeiten.

Verwende die einzelnen Cargo-Manifeste in [rust-loader/](rust-loader/). Siehe [CLI](rust-loader/ck-cli/README.md), Komponentenverträge, [API](API.md), [Fehlerreferenz](API_ERRORS.md) und [Reverse-Engineering-Nachweise](reverse.md). Verwende legal installierte Spieldateien nur lesend, speichere ausschließlich entbehrliche Kopien und überprüfe die Originale.

## Lizenz und Herkunft

NCK ist unabhängig von Bethesda und verbreitet keine proprietären Editor-Binärdateien, Spieldateien oder CKPE-C++-Quelltexte. Der Rust-Loader wurde aus dem ursprünglichen CKPE-Fork bei Commit `7c39fe07e354907b99bfa70cbf1da383e9427387` importiert. [HISTORY-MAP.tsv](HISTORY-MAP.tsv) ordnet die Historie zu; die [LGPL-3.0-Lizenz](LICENSE) bleibt erhalten.
