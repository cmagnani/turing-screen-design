# Turing Screen Design

[English](README.md) · [Français](README.fr.md) · **Deutsch** · [Español](README.es.md)

Turing Screen Design ist ein eigenständiger Linux-Editor zum Erstellen von Designs für [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Der in Rust mit GTK4 entwickelte Editor bietet ein Menüband mit Registern, simulierte Vorschauszenarien, Live-Exportprüfungen und erneut bearbeitbare Exporte.

## Funktionen

- Alle 11 von Turing Smart Screen Python 3.10.0 unterstützten Bildschirmgrößen im Hoch- und Querformat, mit einer kreisförmigen Vorschau für runde Displays.
- 23 Messwerte für CPU, GPU (einschließlich VRAM belegt), Arbeitsspeicher, Laufwerke, Netzwerk, Uhrzeit und Laufzeit mit passenden Wert-, Balken-, Kreis- und Verlaufsdarstellungen.
- Einklappbares Menüband mit Blockeinfügung per Klick oder Ziehen, präziser Geometrie, Ausrichten, gleichmäßigem Verteilen, einklappbaren **Ebenen** mit direktem Umbenennen, Gruppieren und Rückgängigmachen.
- Bereich **Blockeinstellungen**: Beschriftungstext, Stilauswahl, durchsuchbarer Katalog mit 38 integrierten Schriftarten, automatische oder feste Schriftgröße (1–128 px), 9-teilige Textverankerung, RGB-Farbwahl sowie Optionen für Blockhintergrund und Messwertbezeichnung.
- Modus **Vorschau** mit den Szenarien **Leerlauf**, **Unter Last** und **Maximalwerte**, einblendbare **Umrisse** beim Bearbeiten und laufende **Theme-Prüfung** (inkl. Prüfung des sichtbaren Bereichs für runde Displays und 9,2″).
- Automatisches Speichern in `.turing-project`-Dateien, Projekt-Umbenennung, direktes Öffnen über die Befehlszeile oder den Dateimanager sowie erneut bearbeitbare Exporte mit `theme.turing-project`.

## Unter Linux starten

Installieren Sie Rust 1.92 oder neuer, `pkg-config` und die GTK4-Entwicklungsdateien (GTK 4.6 oder neuer). Führen Sie im Hauptverzeichnis des Repositorys den folgenden Befehl aus.

```sh
cargo run --locked
```

Sie können auch eine `.turing-project`-Datei, eine `theme.yaml`-Datei oder einen Designordner als Argument übergeben (oder direkt aus dem Dateimanager öffnen).

## Design erstellen und exportieren

1. Wählen Sie Bildschirmgröße und -ausrichtung unter **Ansicht → Bildschirm** und ziehen Sie ein PNG- oder JPEG-Hintergrundbild auf die Arbeitsfläche (oder klicken Sie unter **Start** oder **Grundlagen** auf **Hintergrund**).
2. Fügen Sie **Text**- und Messwertblöcke aus **Grundlagen** oder den Kategorieregistern per Klick (zentriert) oder per Drag-and-drop hinzu. Passen Sie sie rechts unter **Blockeinstellungen** an oder klappen Sie **Stile und Farben ziehen** aus, um Stile und Farbfelder direkt auf einen Block zu ziehen.
3. Ordnen Sie die Elemente über **Anordnen** (oder **Start → Anordnung**), **Geometrie (px)** und **Ebenen** an. Mit **Strg + Mausrad** zoomen Sie, mit **Leertaste + Ziehen** verschieben Sie die Ansicht; die Zoomsteuerung (**−**, Prozent, **+**, **Einpassen**) finden Sie unter **Start** und **Ansicht**.
4. Aktivieren Sie bei Bedarf **Umrisse** unter **Ansicht** und öffnen Sie **Vorschau** über die Schnellzugriffsleiste im Menüband, **Start** oder **Ansicht**, um **Leerlauf**, **Unter Last** und **Maximalwerte** zu prüfen. Beheben Sie Meldungen der **Theme-Prüfung** in der Kopfleiste.
5. Vergeben Sie optional über **Umbenennen** unter **Datei** oder **Start** einen Projektnamen und klicken Sie auf **Exportieren** oder ziehen Sie einen Zielordner auf diese Schaltfläche. Benannte Projekte werden in einen Unterordner mit ihrem Namen exportiert (mit `-2`, `-3`, … bei Namenskonflikten), unbenannte in `turing-design-…`. Der Ordner enthält `theme.yaml`, `background.png` und einen per Prüfsumme gesicherten `theme.turing-project`-Stand. Wählen Sie zur Installation den Ordner `res/themes` von Turing Smart Screen Python als Ziel.

Um einen unveränderten Export weiterzubearbeiten oder ein vorhandenes Design zu öffnen, wählen Sie dessen `theme.yaml`, `theme.turing-project` oder ziehen den Ordner auf die Arbeitsfläche. Unveränderte Exporte von Turing Screen Design werden exakt als unabhängige Kopie geöffnet; fremde oder geänderte Designs werden aus YAML importiert, wobei übersprungene Elemente gemeldet werden.

## Einstellungen und Updates

Das Register **Datei** enthält das Schnellmenü **Farben** (**Ton**, **Salbei**, **Schiefer**) und **Einstellungen** für Sprache, Farbschema sowie Standardgröße und -ausrichtung neuer Projekte. Die Oberfläche folgt der Systemsprache und unterstützt Deutsch, Englisch, Französisch und Spanisch (Englisch als Rückfallsprache). Eine manuell gewählte Sprache wird nach einem Neustart wirksam.

Über **Über** rechts in der Schnellzugriffsleiste sehen Sie die installierte Version, das Kompatibilitätsziel (`Turing Smart Screen Python 3.10.0`) und den Link zum Repository. Der Editor prüft beim Start automatisch GitHub und zeigt bei einer neueren Version einen Hinweis­punkt sowie ein ausblendbares Banner mit dem Link **Release ansehen**.
