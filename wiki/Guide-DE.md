# Erste Schritte und Arbeitsfläche

[Startseite](Home) · [English](Guide-EN) · [Français](Guide-FR) · **Deutsch** · [Español](Guide-ES)

## Unter Linux starten

Installieren Sie Rust 1.92 oder neuer, `pkg-config` und die GTK4-Entwicklungsdateien (GTK 4.6 oder neuer). Führen Sie den folgenden Befehl im Hauptverzeichnis des Anwendungsrepositorys aus.

```sh
cargo run --locked
```

## Das erste Design gestalten

1. Wählen Sie in den beiden Listen am oberen Fensterrand [Bildschirmgröße und Ausrichtung](Screens-DE).
2. Ziehen Sie ein PNG- oder JPEG-Bild auf die Arbeitsfläche. Sie können es auch über **Hintergrund** in der unteren Blockpalette öffnen.
3. Ziehen Sie einen **CPU**-Block auf die Arbeitsfläche. Über die Kategorien finden Sie CPU-Takt, Temperaturen, Lüfterdrehzahlen, Speicher, Laufwerke, Netzwerk, Datum, Uhrzeit und Laufzeit.
4. Ziehen Sie unter **Darstellung** eine Farbe oder einen passenden Stil auf einen Messwertblock. Verfügbar sind **Wert**, **Balken**, **Kreis** und **Verlauf**. Die Vorschau verwendet simulierte Messwerte.
5. Ziehen Sie einen Block **Beschriftung** auf die Arbeitsfläche oder legen Sie eine UTF-8-kodierte `.txt`-Datei ab, um eigenen Text einzufügen. Legen Sie die Datei auf einer vorhandenen Beschriftung ab, um ihren Text zu ersetzen.

## Elemente positionieren und gruppieren

- Ziehen Sie Elemente an die gewünschte Stelle. Ändern Sie die Größe am blauen Anfasser oder geben Sie unter **Geometrie (px)** Werte für **X**, **Y**, **Breite** und **Höhe** ein. Bestätigen Sie mit **Eingabe**. Das Schloss verknüpft Breite und Höhe, damit das Seitenverhältnis erhalten bleibt.
- Wählen Sie mehrere Elemente mit **Strg + Klick** aus. **Ausrichten** und **Gleiche Größe** verwenden das zuletzt ausgewählte Element als Referenz. **Verteilen** gleicht die Abstände zwischen mindestens drei Elementen entlang der gewählten Achse an.
- Fassen Sie die Auswahl über **Gruppe → Gruppieren** zusammen. Ziehen Sie ein Mitglied, um die ganze Gruppe zu verschieben. Mit dem Anfasser am Gruppenrahmen ändern Sie die Größe der Gruppe. Gruppierung und Seitenverhältnissperre werden im Projekt gespeichert.
- Ziehen Sie Zeilen in **Ebenen**, um sie neu anzuordnen. Zum Entfernen ziehen Sie die Zeile in den Löschbereich.

## Tastenkürzel auf der Arbeitsfläche

| Aktion | Tastenkürzel |
| --- | --- |
| Auswahl um 1 px verschieben | Pfeiltasten |
| Auswahl um 10 px verschieben | Umschalt + Pfeiltasten |
| Ausgewählte Blöcke oder Gruppen duplizieren | Strg + D |
| Auswahl löschen | Entf |
| Änderung rückgängig machen | Strg + Z |
| Um den Mauszeiger zoomen | Strg + Mausrad |
| Vergrößerte Ansicht verschieben | Leertaste gedrückt halten und ziehen |

Zoomstufe und Schaltfläche **Einpassen** stehen unter der Arbeitsfläche. Weiter geht es mit [Projekte, Import und Export](Themes-DE).
