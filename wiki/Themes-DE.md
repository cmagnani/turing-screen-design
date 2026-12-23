# Projekte, Import und Export

[Startseite](Home) · [Erste Schritte](Guide-DE) · [English](Themes-EN) · [Français](Themes-FR) · **Deutsch** · [Español](Themes-ES)

## Projekte speichern, umbenennen und wieder öffnen

Änderungen werden automatisch in einer bearbeitbaren `.turing-project`-Datei gespeichert. Sie enthält das Bildschirmprofil, Ebenen, eigene Ebenen- und Gruppennamen, Stile, Schriftarten, feste Schriftgrößen, 9-teilige Textverankerungen, Gruppen und den eingebetteten Hintergrund. Über **Projektordner** unter **Datei** finden Sie die Datei. Standardmäßig liegt sie unter `~/.local/share/turing-screen-design/projects` oder bei einem benutzerdefinierten Datenverzeichnis unter `$XDG_DATA_HOME/turing-screen-design/projects`.

Über **Umbenennen** unter **Datei** oder **Start** benennen Sie die aktuelle Projektdatei um (1–100 Zeichen; keine Pfadtrennzeichen, Steuerzeichen oder führenden Punkte; vorhandene Projekte werden nie überschrieben).

Ziehen Sie die Projektdatei auf die Arbeitsfläche, wählen Sie sie über **Öffnen** aus oder übergeben Sie sie über die Befehlszeile bzw. den Dateimanager. Wurde ein geöffnetes Projekt an anderer Stelle geändert oder ist die Datei nicht mehr beschreibbar, speichert der Editor Ihre Änderungen als Kopie im Projektordner. Mit **Strg + Z** können Sie bis zu 50 Änderungen der aktuellen Sitzung rückgängig machen.

## Ein vorhandenes Design importieren oder wieder öffnen

Wählen Sie über **Öffnen** die Datei `theme.yaml` oder `theme.turing-project` aus, ziehen Sie die Datei oder ihren Ordner auf die Arbeitsfläche oder übergeben Sie sie per Befehlszeile. Belassen Sie die referenzierten Bilder an ihren relativen Pfaden im Designordner.

- **Unveränderte Exporte von Turing Screen Design**: Stimmen die in `theme.yaml` gespeicherten SHA-256-Prüfsummen mit `background.png` und `theme.turing-project` überein, stellt der Editor das exakte bearbeitbare Projekt (Originalhintergrund, Gruppen, eigene Namen und Einstellungen) als unabhängige Kopie wieder her, ohne den Exportordner zu verändern.
- **Fremde oder geänderte Designs**: Beim Import entsteht ein neues Projekt aus `theme.yaml`. Statische Bilder werden zu einem Hintergrund zusammengefügt; unterstützte Text- und Messwertblöcke (inkl. Schriftarten, fester Größen, 9-teiliger Verankerungen, **VRAM belegt** sowie Kreis- und Verlaufsoptionen) bleiben bearbeitbar. Die Importmeldung nennt übersprungene Elemente, etwa nicht unterstützte Sensoren oder fehlende Bilder.

## Exportieren, installieren und in der Vorschau ansehen

1. Prüfen Sie unter **Theme-Prüfung** in der Kopfleiste, ob das Design exportbereit ist.
2. Klicken Sie unter **Datei** oder **Start** auf **Exportieren** und wählen Sie einen lokalen Ordner. Alternativ ziehen Sie den Ordner auf die Schaltfläche.
3. Der Editor erstellt einen Unterordner mit dem Projektnamen (mit `-2`, `-3`, … bei Namenskonflikten) oder `turing-design-…` bei unbenannten Projekten. Der Ordner enthält `theme.yaml`, `background.png` und einen per Prüfsumme gesicherten `theme.turing-project`-Stand für verlustfreies Wiederöffnen. Zur Installation wählen Sie den Ordner `res/themes` von Turing Smart Screen Python als Ziel oder kopieren den erzeugten Unterordner dorthin.
4. Wählen Sie das Design in Turing Smart Screen Python aus. Für eine Vorschau führen Sie den folgenden Befehl im Verzeichnis des Python-Projekts aus und ersetzen `mein-design` durch den tatsächlichen Ordnernamen. [Design-Anleitung für Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py mein-design
```

## Wenn der Export fehlschlägt

Öffnen Sie **Theme-Prüfung** in der Kopfleiste, um alle aktuellen Hinweise gesammelt zu sehen. Betroffene Elemente werden beim Bearbeiten hervorgehoben; ein Klick auf einen Eintrag wählt sie aus und zentriert sie in der Ansicht.

- **Überlappende Elemente**. Trennen Sie die markierten Text- oder Messwertbereiche. Beim Aktualisieren verwendet der Monitor für jedes Element einen eigenen Bereich.
- **Doppelte Messwerte**. Pro Kombination aus Messwert und Stil kann ein Block exportiert werden. Wählen Sie für die Kopie einen anderen kompatiblen Stil oder entfernen Sie sie.
- **Elemente außerhalb des sichtbaren Bereichs**. Verschieben Sie das markierte Element in den sichtbaren Bereich (besonders wichtig auf runden 2,1″/2,8″-Displays und im 1920 × 462 px-Bereich des 9,2″-Displays im Querformat).
- **Leere Arbeitsfläche**. Fügen Sie vor dem Export ein Hintergrundbild oder ein Element hinzu.

Die Zielauflösung finden Sie unter [Bildschirme und Einstellungen](Screens-DE).
