# Projekte, Import und Export

[Startseite](Home) · [Erste Schritte](Guide-DE) · [Messwerte und Optionen](Metrics-DE) · [English](Themes-EN) · [Français](Themes-FR) · **Deutsch** · [Español](Themes-ES)

## Speichern, Umbenennen, Vorlagen und zuletzt verwendete Projekte

Projekte werden manuell in einer bearbeitbaren `.turing-project`-Datei gespeichert, wenn Sie auf **Speichern** (unter **Datei**, **Start** oder in der Schnellzugriffsleiste) klicken oder **Strg + S** drücken. Über **Speichern unter …** (**Strg + Umschalt + S**) speichern Sie eine Kopie unter neuem Namen oder Pfad. Die Datei enthält Bildschirmprofil, Hintergrundstil und -effekte, Formen, Bildebenen, eigene Sensoren, Ebenen, eigene Namen, Sichtbarkeits- und Sperrstatus, Stile, Schriftarten, feste Schriftgrößen, 9-teilige Verankerungen, erweiterte Optionen, Gruppen und den eingebetteten Hintergrund.

- **Projektordner**: öffnet das Standardverzeichnis (`~/.local/share/turing-screen-design/projects` bzw. `$XDG_DATA_HOME/turing-screen-design/projects`).
- **Vorlagen …**: öffnet **Datei → Vorlagen …**, um aus 6 fertigen Vorlagen (3,5″ Hochformat, zwei 3,5″ Querformat, 5″ Querformat, 2,1″/2,8″ rund und 9,2″ Querformat) zu starten.
- **Zuletzt**: zeigt unter **Datei → Zuletzt** bis zu 8 zuletzt geöffnete Projekte.
- **Umbenennen**: benennt die aktuelle Projektdatei um (1–100 Zeichen; keine Pfadtrennzeichen, Steuerzeichen oder führenden Punkte; vorhandene Projekte werden nie überschrieben).
- **Rückgängig / Wiederholen**: **Strg + Z** und **Strg + Umschalt + Z** (oder **Strg + Y**) verwalten bis zu 50 Schritte der aktuellen Sitzung.

Kopfleiste und Fenstertitel zeigen den Projektnamen sowie den Hinweis **(Geändert)**, sobald ungespeicherte Änderungen vorliegen. Beim Schließen des Fensters, bei **Neues Projekt**, **Öffnen** oder beim Ablegen einer `.turing-project`-Datei bzw. eines Designs erscheint die Rückfrage **Ungespeicherte Änderungen** mit **Speichern**, **Ohne Speichern schließen** / **Ohne Speichern fortfahren** oder **Abbrechen**. Wurde ein geöffnetes Projekt an anderer Stelle geändert oder ist es nicht mehr beschreibbar, speichert der Editor eine Kopie im Projektordner.

## Ein vorhandenes Design importieren oder wieder öffnen

Wählen Sie über **Öffnen** die Datei `theme.yaml` oder `theme.turing-project` aus, ziehen Sie die Datei oder ihren Ordner auf die Arbeitsfläche oder übergeben Sie sie per Befehlszeile. Belassen Sie die referenzierten Bilder an ihren relativen Pfaden im Designordner.

- **Unveränderte Exporte von Turing Screen Design**: Stimmen die in `theme.yaml` gespeicherten SHA-256-Prüfsummen mit `background.png` und `theme.turing-project` überein, stellt der Editor das exakte bearbeitbare Projekt (Originalhintergrund, Effekte, Vektorformen, Bildebenen, eigene Sensoren, Gruppen, eigene Namen und erweiterte Optionen) als unabhängige Kopie wieder her, ohne den Exportordner zu verändern. Fehlt ein interner Projektname, wird der Name des übergeordneten Ordners übernommen.
- **Fremde oder geänderte Designs**: Beim Import entsteht ein neues Projekt aus `theme.yaml`, wobei der Projektname aus dem übergeordneten Ordner (oder dem `.yaml`-Dateinamen) abgeleitet wird. Statische Bilder (`STATIC_IMAGES`) werden importiert; unterstützte Text-, **eigene Sensoren (`CUSTOM`)** und Messwertblöcke (inkl. Schriftarten, fester Größen, 9-teiliger Verankerungen, aller 42 Messwerte sowie Kreis-, Verlaufs- und Balkenoptionen) bleiben bearbeitbar. Die Importmeldung nennt übersprungene Elemente.

Importierte Designs und wieder geöffnete Exporte starten als unverändert und werden erst durch **Speichern** (**Strg + S**) oder **Speichern unter …** (**Strg + Umschalt + S**) in den Projektordner geschrieben.

## Exportieren und in der Vorschau ansehen

1. Prüfen Sie unter **Theme-Prüfung** in der Kopfleiste, ob das Design exportbereit ist.
2. Klicken Sie unter **Datei** oder **Start** auf **Exportieren** und wählen Sie einen lokalen Ordner. Alternativ ziehen Sie den Ordner auf die Schaltfläche.
3. Der Editor erstellt einen Unterordner mit dem Projektnamen (mit `-2`, `-3`, … bei Namenskonflikten) oder `turing-design-…` bei unbenannten Projekten. Der Ordner enthält `theme.yaml`, `background.png` und einen per Prüfsumme gesicherten `theme.turing-project`-Stand:
   - **Vektorformen** aus **Zeichnen** werden in `background.png` eingebettet und nicht in `theme.yaml` geschrieben, bleiben aber beim Wiederöffnen von `theme.turing-project` bearbeitbar.
   - **Bildebenen** werden als `STATIC_IMAGES`, **eigene Sensoren** unter `STATS / CUSTOM` und **erweiterte Optionen** direkt in `theme.yaml` exportiert.
4. Zur manuellen Installation wählen Sie den Ordner `res/themes` von Turing Smart Screen Python als Ziel oder kopieren den erzeugten Unterordner dorthin. Für eine Vorschau ersetzen Sie `mein-design` durch den tatsächlichen Ordnernamen. [Design-Anleitung für Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py mein-design
```

## Direkt installieren & testen in Turing Smart Screen Python

Mit **Datei → Installieren & Testen** übertragen und starten Sie das Design mit einem Klick:

1. Geben Sie unter **Datei → Einstellungen** den **Turing Smart Screen Python-Ordner** an.
2. Klicken Sie unter **Datei** auf **Installieren & Testen**.
3. Das Design wird nach `res/themes/<name>` exportiert. Mit `.turing-screen-design-managed` markierte Ordner werden sicher aktualisiert; fremde Ordner gleichen Namens bleiben durch `-2`, `-3`, … erhalten.
4. Der Editor aktualisiert `THEME:` in `config.yaml` und startet den erkannten `systemd`-Dienst (System oder Benutzer) neu oder öffnet `theme-editor.py`. Administratorrechte via `pkexec` werden nur bei Bedarf angefordert.

## Wenn der Export fehlschlägt

Öffnen Sie **Theme-Prüfung** in der Kopfleiste, um alle aktuellen Hinweise gesammelt zu sehen. Betroffene Elemente werden beim Bearbeiten hervorgehoben; ein Klick auf einen Eintrag wählt sie aus und zentriert sie in der Ansicht.

- **Überlappende Elemente**. Trennen Sie die markierten Text- oder Messwertbereiche. Beim Aktualisieren verwendet der Monitor für jedes Element einen eigenen Bereich.
- **Doppelte Messwerte**. Pro Kombination aus Messwert und Stil kann ein Block exportiert werden. Wählen Sie für die Kopie einen anderen kompatiblen Stil oder entfernen Sie sie.
- **Elemente außerhalb des sichtbaren Bereichs**. Verschieben Sie das markierte Element in den sichtbaren Bereich (besonders wichtig auf runden 2,1″/2,8″-Displays und im 1920 × 462 px-Bereich des 9,2″-Displays im Querformat).
- **Leere Arbeitsfläche**. Fügen Sie vor dem Export ein Hintergrundbild oder ein Element hinzu.

Die Zielauflösung finden Sie unter [Bildschirme und Einstellungen](Screens-DE).
