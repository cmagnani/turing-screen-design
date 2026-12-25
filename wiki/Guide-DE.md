# Erste Schritte und Arbeitsfläche

[Startseite](Home) · [English](Guide-EN) · [Français](Guide-FR) · **Deutsch** · [Español](Guide-ES) · [Messwerte und Optionen](Metrics-DE)

## Unter Linux starten

Installieren Sie Rust 1.92 oder neuer, `pkg-config` und die GTK4-Entwicklungsdateien (GTK 4.6 oder neuer). Führen Sie den folgenden Befehl im Hauptverzeichnis des Anwendungsrepositorys aus.

```sh
cargo run --locked
```

Sie können auch eine `.turing-project`-Datei, eine `theme.yaml`-Datei oder einen Designordner als Argument übergeben oder direkt aus dem Dateimanager öffnen.

## Das erste Design gestalten

Die Werkzeugleiste ist als einklappbares Menüband mit 10 Registern aufgebaut (**Datei**, **Start**, **Ansicht**, **Anordnen**, **Grundlagen**, **CPU und GPU**, **Speicher und Laufwerk**, **Netzwerk**, **Datum und Uhrzeit** und **Zeichnen**). Mit dem Pfeilsymbol oben rechts klappen Sie es ein oder aus. In der Schnellzugriffsleiste daneben bleiben **Speichern**, **Rückgängig**, **Wiederholen**, **Vorschauszenario** (im Vorschaumodus), **Vorschau** und **Über** jederzeit erreichbar. Die Kopfleiste zeigt den Projektnamen sowie bei ungespeicherten Änderungen den Hinweis **(Geändert)**.

![Turing Screen Design Arbeitsbereich mit dem Menüband Grundlagen, Arbeitsfläche und Ebenen](images/guide-workspace.png)

### Schnell mit einer Vorlage starten

Öffnen Sie **Datei → Vorlagen …**, um eine von 5 fertigen Vorlagen zu laden (alle bestehen die Exportprüfung ohne Hinweise):

- **Kompakt Modern (3,5″ Hochformat)**: Verlaufshintergrund mit abgerundeten Karten und Uhr.
- **Dunkler Schreibtisch (3,5″ Querformat)**: zwei 270°-Anzeigen für CPU/GPU mit RAM/Laufwerk-Balken.
- **Vollständiges Dashboard (5″ Querformat)**: Verlaufsdiagramme, Temperaturen, VRAM, Netzwerk und Uhr.
- **Rundes Zifferblatt (2,1″ / 2,8″ rund)**: zentrierte Ringanzeige für runde Bildschirme.
- **Panoramaleiste (9,2″ Querformat)**: breite Leiste innerhalb von 1920 × 462 px.

### Schritt für Schritt gestalten

1. Wählen Sie unter **Ansicht → Bildschirm** die [Bildschirmgröße und Ausrichtung](Screens-DE). Die Kopfleiste zeigt die aktive Auflösung in Pixeln.
2. Ziehen Sie ein PNG- oder JPEG-Bild auf die Arbeitsfläche oder klicken Sie unter **Start** oder **Grundlagen** auf **Hintergrund**. Unter **Ansicht → Hintergrundstil** wählen Sie **Einfarbig**, **Linearer Verlauf** (mit Winkel) oder **Radialer Verlauf** und passen **Abdunkeln (%)** sowie **Weichzeichnen (px)** an.
3. Klicken Sie auf eine Kachel, um den Block mittig einzufügen, oder ziehen Sie ihn auf die Arbeitsfläche. **Grundlagen** enthält die wichtigsten Messwerte, **Text** und **Bild einfügen** (PNG-, JPEG- und SVG-Ebenen); über **CPU und GPU**, **Speicher und Laufwerk**, **Netzwerk** und **Datum und Uhrzeit** erreichen Sie alle **30 integrierten Messwerte** sowie **Eigener Sensor** (`CUSTOM`). Eine vollständige Übersicht bietet [Messwerte und Optionen](Metrics-DE).
4. Im Register **Zeichnen** fügen Sie vektorbasierte **Formen** (**Quadrat**, **Kreis**, **Linie**) mit **Gefüllt**, **Stärke (px)** (1–64 px), **Deckkraft (%)**, **Radius (px)**, 12 Farbfeldern oder eigener RGB-Farbe sowie **Bild einfügen**-Ebenen hinzu.
5. Wählen Sie einen Block (oder mehrere für die gleichzeitige Bearbeitung) aus, um ihn rechts unter **Blockeinstellungen** anzupassen:
   - **Beschriftungstext**: Text direkt bearbeiten und mit **Übernehmen** bestätigen (alternativ können Sie eine UTF-8-kodierte `.txt`-Datei ablegen, um eine Beschriftung zu erstellen oder zu ersetzen).
   - **Stil**: einen kompatiblen Stil (**Wert**, **Balken**, **Kreis** oder **Verlauf**) für Messwertblöcke wählen.
   - **Schriftart**: in 38 integrierten Schriftarten von Turing Smart Screen Python suchen (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC und Source Han Sans) inklusive **Beispiel**-Vorschau. Eigene Schriftarten aus importierten Designs bleiben erhalten.
   - **Größe (px)**: **Auto** passt die Schriftgröße automatisch an den Block an; deaktiviert können Sie **1 bis 128 px** fest vorgeben.
   - **Textverankerung**: **Horizontal** (**Links**, **Zentriert**, **Rechts**) und **Vertikal** (**Oben**, **Mitte**, **Unten**) für alle 9 Positionen einstellen.
   - **Farbe**, **Hintergrundpalette** und **Pipette**: eine beliebige RGB-Farbe wählen, eine der bis zu 5 automatisch aus dem Hintergrundbild erkannten Farben anklicken oder mit der Pipette direkt von der Arbeitsfläche aufnehmen (**Esc** bricht ab).
   - **Blockhintergrund anzeigen** und **Messwertbezeichnung anzeigen**: bei unterstützten Blöcken ein- oder ausblenden.
   - **Erweiterte Optionen**: Details wie Einheit, Intervall, Min.-/Max.-Werte, Balkenrahmen und Spurfarbe, Uhrformat, Kreiswinkel/-stärke/-richtung sowie Verlaufspunkte, Autoskalierung und Achsen (siehe [Messwerte und Optionen](Metrics-DE)).
6. Alternativ klappen Sie **Stile und Farben ziehen** unter **Blockeinstellungen** aus, um Stile oder Farbfelder direkt auf einen Block zu ziehen.

![Bereich Blockeinstellungen für einen ausgewählten Messwertblock](images/guide-block-settings.png)

## Positionieren, Raster, Zwischenablage und Ebenen

- Ziehen Sie auf einer freien Fläche der Arbeitsfläche einen **Auswahlrahmen** um mehrere Elemente oder nutzen Sie **Strg + Klick**. Die Kopfleiste zeigt die Anzahl ausgewählter Blöcke an.
- Ziehen Sie Elemente an die gewünschte Stelle. Ändern Sie die Größe am blauen Anfasser oder geben Sie unter **Geometrie (px)** Werte für **X**, **Y**, **Breite** und **Höhe** ein. Bestätigen Sie mit **Eingabe** oder durch Verlassen des Feldes; **Esc** bricht ab. Das Schloss verknüpft Breite und Höhe, damit das Seitenverhältnis erhalten bleibt.
- Unter **Ansicht → Raster** schalten Sie **Raster anzeigen** und **Einrasten** um und wählen den **Rasterabstand** (**4**, **8**, **10** oder **16 px**).
- Unter **Start** stehen **Kopieren**, **Einfügen**, **Stil kopieren** und **Stil einfügen** bereit.
- Unter **Anordnen** (oder **Start → Anordnung**) verwenden **Ausrichten** und **Gleiche Größe** das zuletzt ausgewählte Element als Referenz; **Verteilen** gleicht die Abstände zwischen mindestens drei Elementen entlang der gewählten Achse an.
- Fassen Sie die Auswahl über **Gruppieren** zusammen (**Gruppierung aufheben** trennt sie wieder). Ziehen Sie ein Mitglied, um die ganze Gruppe zu verschieben, und nutzen Sie den Anfasser am Gruppenrahmen zum Skalieren. Gruppierung und Seitenverhältnissperre werden im Projekt gespeichert.
- In **Ebenen** werden Gruppen als auf- und zuklappbare Zweige angezeigt. Jede Zeile besitzt Schaltflächen für **Ebene ausblenden / einblenden** (Auge) und **Ebene sperren / entsperren** (Schloss). Doppelklicken Sie auf einen Ebenen- oder Gruppennamen, um ihn direkt umzubenennen (1–80 druckbare Zeichen; **Eingabe** bestätigt, **Esc** bricht ab). Ziehen Sie Zeilen zum Umsortieren, legen Sie ein Element auf einem anderen ab, um eine Gruppe zu bilden oder beizutreten, ziehen Sie es in eine Gruppe, auf **Außerhalb der Gruppe ablegen** zum Herauslösen oder in den Löschbereich, um eine Ebene oder ganze Gruppe zu entfernen.

![Register Anordnen mit ausgewählter Gruppe auf der Arbeitsfläche und in Ebenen](images/guide-arrange-layers.png)

## Vorschau und Prüfung der Arbeitsfläche

- Schalten Sie **Umrisse** unter **Ansicht** um, um gestrichelte Umrisse nicht ausgewählter Objekte beim Bearbeiten anzuzeigen oder auszublenden.
- Klicken Sie auf **Vorschau** in der Schnellzugriffsleiste, **Start** oder **Ansicht**, um Bearbeitungshilfen und Inspektor auszublenden. Wechseln Sie **Vorschauszenario** zwischen **Leerlauf**, **Unter Last**, **Maximalwerte** und **Live (Linux)** (liest reale CPU-, Takt-, Temperatur-, RAM-, Swap-, Laufwerks-, Netzwerk-, Laufzeit- und Uhrzeitdaten unter Linux). Mit **Zurück zur Bearbeitung** kehren Sie zum Editor zurück.
- Die **Theme-Prüfung** in der Kopfleiste meldet laufend den Status (**Theme bereit**, **Leeres Theme**, **1 Problem** oder Anzahl der Probleme). Ein Klick auf einen Eintrag wählt die betroffenen Elemente auf der Arbeitsfläche aus und zentriert sie.

![Simulierter Vorschaumodus mit dem Szenario Unter Last ohne Bearbeitungshilfen](images/guide-preview.png)

## Tastenkürzel auf der Arbeitsfläche

| Aktion | Tastenkürzel |
| --- | --- |
| Auswahl um 1 px verschieben | Pfeiltasten |
| Auswahl um 10 px verschieben | Umschalt + Pfeiltasten |
| Auswahl kopieren / ausschneiden / einfügen | Strg + C / Strg + X / Strg + V |
| Blockstil kopieren / einfügen | Strg + Umschalt + C / Strg + Umschalt + V |
| Ausgewählte Blöcke oder Gruppen duplizieren | Strg + D |
| Auswahl löschen | Entf |
| Speichern / Speichern unter … | Strg + S / Strg + Umschalt + S |
| Rückgängig / Wiederholen | Strg + Z / Strg + Umschalt + Z (oder Strg + Y) |
| Um den Mauszeiger zoomen | Strg + Mausrad |
| Vergrößerte Ansicht verschieben | Leertaste gedrückt halten und ziehen |
| Pipette oder Feldbearbeitung abbrechen | Esc |

Die Zoomsteuerung (**−**, Prozent, **+** und **Einpassen**) steht unter **Start** und **Ansicht**. Weiter geht es mit [Projekte, Import und Export](Themes-DE).
