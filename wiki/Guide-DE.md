# Erste Schritte und Arbeitsfläche

[Startseite](Home) · [English](Guide-EN) · [Français](Guide-FR) · **Deutsch** · [Español](Guide-ES)

## Unter Linux starten

Installieren Sie Rust 1.92 oder neuer, `pkg-config` und die GTK4-Entwicklungsdateien (GTK 4.6 oder neuer). Führen Sie den folgenden Befehl im Hauptverzeichnis des Anwendungsrepositorys aus.

```sh
cargo run --locked
```

Sie können auch eine `.turing-project`-Datei, eine `theme.yaml`-Datei oder einen Designordner als Argument übergeben oder direkt aus dem Dateimanager öffnen.

## Das erste Design gestalten

Die Werkzeugleiste ist als einklappbares Menüband mit Registern aufgebaut (**Datei**, **Start**, **Ansicht**, **Anordnen**, **Grundlagen**, **CPU und GPU**, **Speicher und Laufwerk**, **Netzwerk** und **Datum und Uhrzeit**). Mit dem Pfeilsymbol oben rechts klappen Sie es ein oder aus. In der Schnellzugriffsleiste daneben bleiben **Rückgängig**, **Vorschauszenario** (im Vorschaumodus), **Vorschau** und **Über** jederzeit erreichbar.

1. Wählen Sie unter **Ansicht → Bildschirm** die [Bildschirmgröße und Ausrichtung](Screens-DE). Die Kopfleiste zeigt die aktive Auflösung in Pixeln.
2. Ziehen Sie ein PNG- oder JPEG-Bild auf die Arbeitsfläche oder klicken Sie unter **Start** oder **Grundlagen** auf **Hintergrund**.
3. Klicken Sie auf eine Kachel, um den Block mittig einzufügen, oder ziehen Sie ihn auf die Arbeitsfläche. **Grundlagen** enthält die wichtigsten Messwerte und **Text**; über **CPU und GPU**, **Speicher und Laufwerk**, **Netzwerk** und **Datum und Uhrzeit** erreichen Sie alle 23 Messwerte (inklusive **VRAM belegt** unter **Grafikkarte**).
4. Wählen Sie einen Block aus, um ihn rechts unter **Blockeinstellungen** anzupassen:
   - **Beschriftungstext**: Text direkt bearbeiten und mit **Übernehmen** bestätigen (alternativ können Sie eine UTF-8-kodierte `.txt`-Datei ablegen, um eine Beschriftung zu erstellen oder zu ersetzen).
   - **Stil**: einen kompatiblen Stil (**Wert**, **Balken**, **Kreis** oder **Verlauf**) für Messwertblöcke wählen.
   - **Schriftart**: in 38 integrierten Schriftarten von Turing Smart Screen Python suchen (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC und Source Han Sans). Eigene Schriftarten aus importierten Designs bleiben erhalten.
   - **Größe (px)**: **Auto** passt die Schriftgröße automatisch an den Block an; deaktiviert können Sie **1 bis 128 px** fest vorgeben.
   - **Textverankerung**: **Horizontal** (**Links**, **Zentriert**, **Rechts**) und **Vertikal** (**Oben**, **Mitte**, **Unten**) für alle 9 Positionen einstellen.
   - **Farbe**: eine beliebige RGB-Farbe wählen.
   - **Blockhintergrund anzeigen** und **Messwertbezeichnung anzeigen**: bei unterstützten Blöcken ein- oder ausblenden.
5. Alternativ klappen Sie **Stile und Farben ziehen** unter **Blockeinstellungen** aus, um Stile oder eines der 5 Farbfelder direkt auf einen Block zu ziehen.

## Elemente positionieren, gruppieren und Ebenen verwalten

- Ziehen Sie Elemente an die gewünschte Stelle. Ändern Sie die Größe am blauen Anfasser oder geben Sie unter **Geometrie (px)** Werte für **X**, **Y**, **Breite** und **Höhe** ein. Bestätigen Sie mit **Eingabe** oder durch Verlassen des Feldes; **Esc** bricht ab. Das Schloss verknüpft Breite und Höhe, damit das Seitenverhältnis erhalten bleibt.
- Wählen Sie mehrere Elemente mit **Strg + Klick** aus. Unter **Anordnen** (oder **Start → Anordnung**) verwenden **Ausrichten** und **Gleiche Größe** das zuletzt ausgewählte Element als Referenz; **Verteilen** gleicht die Abstände zwischen mindestens drei Elementen entlang der gewählten Achse an.
- Fassen Sie die Auswahl über **Gruppieren** zusammen (**Gruppierung aufheben** trennt sie wieder). Ziehen Sie ein Mitglied, um die ganze Gruppe zu verschieben, und nutzen Sie den Anfasser am Gruppenrahmen zum Skalieren. Gruppierung und Seitenverhältnissperre werden im Projekt gespeichert.
- In **Ebenen** werden Gruppen als auf- und zuklappbare Zweige angezeigt. Doppelklicken Sie auf einen Ebenen- oder Gruppennamen, um ihn direkt umzubenennen (1–80 druckbare Zeichen; **Eingabe** bestätigt, **Esc** bricht ab). Ziehen Sie Zeilen zum Umsortieren, legen Sie ein Element auf einem anderen ab, um eine Gruppe zu bilden oder beizutreten, ziehen Sie es in eine Gruppe, auf **Außerhalb der Gruppe ablegen** zum Herauslösen oder in den Löschbereich, um eine Ebene oder ganze Gruppe zu entfernen.

## Vorschau und Prüfung der Arbeitsfläche

- Schalten Sie **Umrisse** unter **Ansicht** um, um gestrichelte Umrisse nicht ausgewählter Objekte beim Bearbeiten anzuzeigen oder auszublenden.
- Klicken Sie auf **Vorschau** in der Schnellzugriffsleiste, **Start** oder **Ansicht**, um Bearbeitungshilfen und Inspektor auszublenden. Wechseln Sie **Vorschauszenario** zwischen **Leerlauf**, **Unter Last** und **Maximalwerte**. Mit **Zurück zur Bearbeitung** kehren Sie zum Editor zurück.
- Die **Theme-Prüfung** in der Kopfleiste meldet laufend den Status (**Theme bereit**, **Leeres Theme**, **1 Problem** oder Anzahl der Probleme). Ein Klick auf einen Eintrag wählt die betroffenen Elemente auf der Arbeitsfläche aus und zentriert sie.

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

Die Zoomsteuerung (**−**, Prozent, **+** und **Einpassen**) steht unter **Start** und **Ansicht**. Weiter geht es mit [Projekte, Import und Export](Themes-DE).
