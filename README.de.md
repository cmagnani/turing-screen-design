# Turing Screen Design

[English](README.md) · [Français](README.fr.md) · **Deutsch** · [Español](README.es.md) · [Wiki](https://github.com/cmagnani/turing-screen-design/wiki)

Turing Screen Design ist ein eigenständiger Linux-Editor zum Erstellen von Designs für [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Der in Rust mit GTK4 entwickelte Editor bietet Vorlagen, ein Menüband mit 10 Registern, Vektorformen, Bildebenen, Verlaufshintergründe mit Effekten, 42 Messwerte plus eigene Sensoren, simulierte und Live-Linux-Vorschauen, verlustfrei wieder bearbeitbare Exporte sowie **Installieren & Testen** direkt in Turing Smart Screen Python.

## Funktionen

- Alle 11 von Turing Smart Screen Python 3.10.0 unterstützten Bildschirmgrößen im Hoch- und Querformat, mit kreisförmiger Vorschau und sichtbarem 9,2″-Bereich.
- **6 Startvorlagen** (**Datei → Vorlagen …**), die alle Exportprüfungen ohne Hinweise bestehen (3,5″ Hochformat, zwei 3,5″ Querformat, 5″ Querformat, 2,1″/2,8″ rund und 9,2″ Querformat).
- **42 integrierte Messwerte** für CPU (inkl. 1m-/5m-/15m-Last), GPU (VRAM belegt/gesamt/%, Takt, FPS), RAM, Swap, Laufwerk, Netzwerk (Raten, Gesamtwerte, Ping), Uhrzeit, Laufzeit und **Wetter** (Temperatur, gefühlt, Luftfeuchte, Wetterlage, Update) sowie **eigene Sensoren (`CUSTOM`)**.
- **Theme-Metadaten & erweiterte Widget-Optionen**: **Autor** und **RGB-LED** (`RGB_LED`) unter **Ansicht → Thema**, dazu **Min.-Breite** für Text, **Umgekehrte Richtung** für Balken sowie radiale **Segmente**, **Abstand**, **Abgerundete Enden**, **Textversatz** und **Zuschnitt**.
- **Register Zeichnen & Bildebenen**: Vektorformen (**Quadrat**, **Kreis**, **Linie**) mit Füllung, Stärke (1–64 px), Deckkraft, Eckenradius und 12 Farbfeldern sowie PNG-/JPEG-/SVG-Bildebenen (`STATIC_IMAGES`).
- **Hintergrundstil & -effekte**: einfarbig, linearer Verlauf (mit Winkel) oder radialer Verlauf, Abdunkeln (%) und Weichzeichnen (px).
- Einklappbares Menüband mit 10 Registern, Klick-/Drag-and-drop-Einfügung, Auswahlrahmen, **Raster** & **Einrasten** (4/8/10/16 px), Kopieren/Einfügen & Stil kopieren/einfügen, Ausrichten/Verteilen, einklappbare **Ebenen** mit Umbenennen sowie **Ausblenden/Sperren** und 50-stufiges **Rückgängig / Wiederholen**.
- Bereich **Blockeinstellungen**: Beschriftungstext, Stilauswahl, durchsuchbarer Katalog mit 38 integrierten Schriftarten samt Live-Vorschau, feste Schriftgröße (1–128 px) oder **Auto**, 9-teilige Textverankerung, RGB-Farbwahl, automatische **Hintergrundpalette** (5 dominante Farben), **Pipette** und ausklappbare **Erweiterte Optionen**.
- Modus **Vorschau** mit den Szenarien **Leerlauf**, **Unter Last**, **Maximalwerte** und **Live (Linux)**, einblendbare **Umrisse** beim Bearbeiten und laufende **Theme-Prüfung**.
- Manuelles Speichern (**Speichern** / **Strg + S**, **Speichern unter …** / **Strg + Umschalt + S**) mit **(Geändert)**-Anzeige und Rückfrage bei ungespeicherten Änderungen, **Zuletzt** verwendete Projekte (bis zu 8), Umbenennen, erneut bearbeitbare Exporte mit `theme.turing-project` sowie **Installieren & Testen**.

## Unter Linux starten

Installieren Sie Rust 1.92 oder neuer, `pkg-config` und die GTK4-Entwicklungsdateien (GTK 4.6 oder neuer). Führen Sie im Hauptverzeichnis des Repositorys den folgenden Befehl aus.

```sh
cargo run --locked
```

Sie können auch eine `.turing-project`-Datei, eine `theme.yaml`-Datei oder einen Designordner als Argument übergeben (oder direkt aus dem Dateimanager öffnen).

## Design erstellen, exportieren und testen

1. Starten Sie über **Datei → Vorlagen …** oder wählen Sie Bildschirmgröße und -ausrichtung unter **Ansicht → Bildschirm**, ziehen Sie ein PNG-/JPEG-Bild auf die Arbeitsfläche oder gestalten Sie den Hintergrund unter **Ansicht → Hintergrundstil**.
2. Fügen Sie **Text**, **Bild einfügen** (PNG, JPEG, SVG), Messwerte, **Eigener Sensor** oder **Zeichnen**-Formen per Klick oder Drag-and-drop hinzu. Passen Sie sie unter **Blockeinstellungen** (**Hintergrundpalette**, **Pipette**, **Erweiterte Optionen**) an.
3. Ordnen Sie die Elemente mit Auswahlrahmen, **Ansicht → Raster**, Zwischenablage unter **Start**, **Anordnen**, **Geometrie (px)** und **Ebenen** (ausblenden/sperren, gruppieren, umbenennen) an. Mit **Strg + Mausrad** zoomen Sie, mit **Leertaste + Ziehen** verschieben Sie die Ansicht, und mit **Rückgängig / Wiederholen** (`Strg + Z` / `Strg + Umschalt + Z`) kehren Sie Schritte um.
4. Aktivieren Sie bei Bedarf **Umrisse** unter **Ansicht** und öffnen Sie **Vorschau** für **Leerlauf**, **Unter Last**, **Maximalwerte** oder **Live (Linux)**. Beheben Sie Hinweise der **Theme-Prüfung**.
5. Klicken Sie auf **Exportieren**, um `theme.yaml`, `background.png` und `theme.turing-project` zu erzeugen (Formen werden in `background.png` eingebettet und bleiben in `theme.turing-project` bearbeitbar), oder nutzen Sie **Datei → Installieren & Testen**, nachdem Sie Ihren Turing Smart Screen Python-Ordner in den **Einstellungen** eingetragen haben.

Um einen unveränderten Export weiterzubearbeiten oder ein vorhandenes Design zu öffnen, wählen Sie dessen `theme.yaml`, `theme.turing-project` oder ziehen den Ordner auf die Arbeitsfläche. Der Editor leitet den Projektnamen aus dem Ordner (oder dem YAML-Dateinamen) ab und speichert erst beim Klick auf **Speichern** (**Strg + S**) oder **Speichern unter …** (**Strg + Umschalt + S**).

## Einstellungen und Updates

Das Register **Datei** enthält das Schnellmenü **Farben** (**Ton**, **Salbei**, **Schiefer**) und **Einstellungen** für Sprache, Farbschema, Standardgröße und -ausrichtung, **Standardschriftart** (mit Vorschau), Schriftgröße, Standardfarbe und **Turing Smart Screen Python-Ordner**. Die Oberfläche unterstützt Deutsch, Englisch, Französisch und Spanisch (Systemsprache, Englisch als Rückfallsprache). Eine manuell gewählte Sprache wird nach einem Neustart wirksam.

Über **Über** rechts in der Schnellzugriffsleiste sehen Sie die installierte Version, das Kompatibilitätsziel (`Turing Smart Screen Python 3.10.0`) und den Link zum Repository. Der Editor prüft beim Start automatisch GitHub und zeigt bei einer neueren Version einen Hinweis­punkt sowie ein ausblendbares Banner mit dem Link **Release ansehen**.

Die vollständige Dokumentation finden Sie im [mehrsprachigen Projekt-Wiki](https://github.com/cmagnani/turing-screen-design/wiki).
