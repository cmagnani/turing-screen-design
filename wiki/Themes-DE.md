# Projekte, Import und Export

[Startseite](Home) · [Erste Schritte](Guide-DE) · [English](Themes-EN) · [Français](Themes-FR) · **Deutsch** · [Español](Themes-ES)

## Projekte speichern und wieder öffnen

Änderungen werden automatisch in einer bearbeitbaren `.turing-project`-Datei gespeichert. Sie enthält das Bildschirmprofil, Ebenen, Stile, Gruppen und den eingebetteten Hintergrund. Über **Projektordner** finden Sie die Datei. Standardmäßig liegt sie unter `~/.local/share/turing-screen-design/projects` oder bei einem benutzerdefinierten Datenverzeichnis unter `$XDG_DATA_HOME/turing-screen-design/projects`.

Ziehen Sie die Projektdatei auf die Arbeitsfläche oder wählen Sie sie über **Öffnen** aus. Wurde ein geöffnetes Projekt an anderer Stelle geändert oder ist die Datei nicht mehr beschreibbar, speichert der Editor Ihre Änderungen als Kopie im Projektordner. Mit **Strg + Z** können Sie bis zu 50 Änderungen der aktuellen Sitzung rückgängig machen.

## Ein vorhandenes Design importieren

Wählen Sie über **Öffnen** die Datei `theme.yaml` aus oder ziehen Sie die Datei oder ihren Ordner auf die Arbeitsfläche. Belassen Sie die referenzierten Bilder an ihren relativen Pfaden im Designordner.

Beim Import entsteht ein neues Projekt. Statische Bilder werden zu einem Hintergrund zusammengefügt. Unterstützte Text- und Messwertblöcke bleiben bearbeitbar. Die Importmeldung nennt übersprungene Elemente, etwa nicht unterstützte Sensoren oder fehlende Bilder.

## Exportieren, installieren und in der Vorschau ansehen

1. Klicken Sie auf **Exportieren** und wählen Sie einen lokalen Ordner. Alternativ ziehen Sie den Ordner auf die Schaltfläche.
2. Der Editor erstellt einen Unterordner `turing-design-…` mit `theme.yaml` und `background.png`. Zur Installation wählen Sie den Ordner `res/themes` von Turing Smart Screen Python als Ziel oder kopieren den erzeugten Unterordner dorthin.
3. Wählen Sie das Design in Turing Smart Screen Python aus. Für eine Vorschau führen Sie den folgenden Befehl im Verzeichnis des Python-Projekts aus. Ersetzen Sie `turing-design-ABCD12` durch den tatsächlichen Ordnernamen. [Design-Anleitung für Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py turing-design-ABCD12
```

## Wenn der Export fehlschlägt

- **Überlappende Elemente**. Trennen Sie die markierten Text- oder Messwertbereiche. Beim Aktualisieren verwendet der Monitor für jedes Element einen eigenen Bereich.
- **Doppelte Messwerte**. Pro Kombination aus Messwert und Stil kann ein Block exportiert werden. Wählen Sie für die Kopie einen anderen kompatiblen Stil oder entfernen Sie sie.
- **Leere Arbeitsfläche**. Fügen Sie vor dem Export ein Hintergrundbild oder ein Element hinzu.

Die Zielauflösung finden Sie unter [Bildschirme und Einstellungen](Screens-DE).
