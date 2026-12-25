# Bildschirme und Einstellungen

[Startseite](Home) · [Erste Schritte](Guide-DE) · [Messwerte und Optionen](Metrics-DE) · [Projekte und Designs](Themes-DE) · [English](Screens-EN) · [Français](Screens-FR) · **Deutsch** · [Español](Screens-ES)

## Bildschirmprofile

Wählen Sie unter **Ansicht → Bildschirm** im Menüband die Bildschirmgröße und schalten Sie für das geöffnete Projekt zwischen **Hochformat** und **Querformat** um. Die Kopfleiste zeigt die aktive Auflösung in Pixeln. Ändert sich die Größe der Arbeitsfläche, passt der Editor Positionen und Größen der Elemente an. Das Seitenverhältnis des Hintergrunds bleibt erhalten. Die Tabelle zeigt die Exportauflösung in Pixeln. [Bildschirmgrößen in Turing Smart Screen Python 3.10.0](https://raw.githubusercontent.com/mathoudebine/turing-smart-screen-python/3.10.0/library/display.py)

| Bildschirm | Hochformat | Querformat |
| --- | ---: | ---: |
| 0,96″ (WeAct) | 80 × 160 | 160 × 80 |
| 2,1″ (rund) | 480 × 480 | 480 × 480 |
| 2,8″ (rund) | 480 × 480 | 480 × 480 |
| 3,5″ | 320 × 480 | 480 × 320 |
| 4,6″ | 320 × 960 | 960 × 320 |
| 5″ | 480 × 800 | 800 × 480 |
| 5,2″ | 720 × 1280 | 1280 × 720 |
| 8″ | 800 × 1280 | 1280 × 800 |
| 8,8″ | 480 × 1920 | 1920 × 480 |
| 9,2″ | 480 × 1920 | 1920 × 480 |
| 12,3″ | 720 × 1920 | 1920 × 720 |

- **Runde Displays**. Die Vorschau blendet die Ecken aus, und die **Theme-Prüfung** meldet Elemente außerhalb des sichtbaren runden Bereichs. Exportiert wird das vollständige Bild mit 480 × 480 px.
- **9,2″-Display**. Die Vorschau zeigt im Querformat den sichtbaren Bereich von 1920 × 462 px, und die **Theme-Prüfung** meldet Elemente außerhalb dieses Bereichs. Das Design wird mit 1920 × 480 px exportiert und von Turing Smart Screen Python zugeschnitten. [Versionshinweise zu Turing Smart Screen Python 3.10.0](https://github.com/mathoudebine/turing-smart-screen-python/releases/tag/3.10.0)

## Einstellungen und Vorgaben

Über das Register **Datei** wechseln Sie das Farbschema schnell im Menü **Farben** (**Ton**, **Salbei**, **Schiefer**) oder öffnen die **Einstellungen**. Dort legen Sie fest:

- **Farbschema** (**Ton**, **Salbei**, **Schiefer**) und **Sprache** (Deutsch, Englisch, Französisch, Spanisch oder **Systemsprache** mit Englisch als Rückfallsprache). Eine manuelle Sprachwahl wirkt nach dem Neustart.
- **Bildschirmgröße** und **Ausrichtung** für neue Projekte (Standard: **3,5″** und **Hochformat**). Bereits angelegte Projekte behalten ihr Profil.
- **Standardschriftart** (mit Live-**Beispiel**-Vorschau), **Standard-Schriftgröße** (1–128 px; Standard **16 px**) und **Standardfarbe** für neu hinzugefügte Elemente und Formen.
- **Turing Smart Screen Python-Ordner** (für **Datei → Installieren & Testen**, um nach `res/themes` zu exportieren, `config.yaml` zu aktualisieren und den Dienst neu zu starten oder `theme-editor.py` zu öffnen).

Die Einstellungen werden in `$XDG_CONFIG_HOME/turing-screen-design/settings.ini` (`~/.config/turing-screen-design/settings.ini` unter Linux) gespeichert, zusammen mit den **Raster**-Optionen (`GridVisible`, `GridSnap`, `GridStep`) und der Liste **Zuletzt verwendete Projekte** (`[Recent]`, bis zu 8 Einträge).

## Über und Updates

Klicken Sie rechts in der Schnellzugriffsleiste des Menübands auf **Über**, um die installierte Version, die aktuelle GitHub-Version, den Repository-Link und das Kompatibilitätsziel (`Turing Smart Screen Python 3.10.0`) einzusehen. Mit **Erneut prüfen** aktualisieren Sie die Abfrage manuell.

Der Editor prüft beim Start automatisch GitHub. Ist eine neuere Version verfügbar, erscheint ein Hinweispunkt auf der Schaltfläche **Über** sowie ein ausblendbares Banner mit dem Link **Release ansehen**.
