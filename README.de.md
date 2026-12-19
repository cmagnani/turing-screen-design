# Turing Screen Design

[English](README.md) · [Français](README.fr.md) · **Deutsch** · [Español](README.es.md)

Turing Screen Design ist ein eigenständiger Linux-Editor zum Erstellen von Designs für [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Der Editor ist in Rust mit GTK4 geschrieben. Hintergründe, Beschriftungen und Systemmesswerte lassen sich per Drag-and-drop auf der Arbeitsfläche anordnen.

## Funktionen

- Alle 11 von Turing Smart Screen Python 3.10.0 unterstützten Bildschirmgrößen im Hoch- und Querformat, mit einer kreisförmigen Vorschau für runde Displays.
- Messwerte für CPU, GPU, Arbeitsspeicher, Laufwerke und Netzwerk. Je nach Messwert stehen Wertanzeige, Balken, Kreisanzeige und Verlaufsdiagramm zur Verfügung. Die Vorschau verwendet simulierte Messwerte.
- Präzises Positionieren und Skalieren, Ausrichten, gleichmäßiges Verteilen, Gruppieren und Rückgängigmachen von Änderungen.
- Automatisches Speichern in `.turing-project`-Dateien, die sich durch Ziehen auf die Arbeitsfläche wieder öffnen lassen.

## Unter Linux starten

Installieren Sie Rust 1.92 oder neuer, `pkg-config` und die GTK4-Entwicklungsdateien (GTK 4.6 oder neuer). Führen Sie im Hauptverzeichnis des Repositorys den folgenden Befehl aus.

```sh
cargo run --locked
```

## Design erstellen und exportieren

1. Wählen Sie die Bildschirmgröße und -ausrichtung und ziehen Sie ein PNG- oder JPEG-Hintergrundbild sowie Messwertblöcke auf die Arbeitsfläche.
2. Ordnen Sie die Elemente an. Mit **Strg + Mausrad** zoomen Sie, mit **Leertaste + Ziehen** verschieben Sie die Ansicht, und **Einpassen** zeigt das gesamte Design.
3. Klicken Sie auf **Exportieren** oder ziehen Sie einen Zielordner auf diese Schaltfläche. Der Editor erstellt darin einen Ordner `turing-design-…` mit `theme.yaml` und `background.png`. Wählen Sie zur Installation des Designs den Ordner `res/themes` von Turing Smart Screen Python als Ziel.

Um ein vorhandenes Design zu bearbeiten, öffnen Sie dessen `theme.yaml` oder ziehen Sie den Designordner auf die Arbeitsfläche. Der Editor meldet, wenn Elemente beim Import übersprungen werden.

## Einstellungen

Über das Zahnradsymbol öffnen Sie die **Einstellungen** für Sprache, Farbschema sowie Standardgröße und -ausrichtung neuer Projekte. Die Oberfläche folgt der Systemsprache und unterstützt Deutsch, Englisch, Französisch und Spanisch. Bei anderen Systemsprachen verwendet der Editor Englisch. Eine manuell gewählte Sprache wird nach einem Neustart wirksam.
