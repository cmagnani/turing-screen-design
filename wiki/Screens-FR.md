# Écrans et paramètres

[Accueil](Home) · [Premiers pas](Guide-FR) · [Mesures et options](Metrics-FR) · [Projets et thèmes](Themes-FR) · [English](Screens-EN) · **Français** · [Deutsch](Screens-DE) · [Español](Screens-ES)

## Profils d’écran

Ouvre **Affichage → Écran** dans le ruban pour choisir la taille de l’écran et basculer entre **Portrait** et **Paysage** pour le projet ouvert. La barre de titre affiche la résolution active en pixels. Si les dimensions du canevas changent, l’éditeur adapte la position et la taille des objets et conserve les proportions du fond. Le tableau indique les dimensions d’export du thème en pixels. [Tailles d’écran dans Turing Smart Screen Python 3.10.0](https://raw.githubusercontent.com/mathoudebine/turing-smart-screen-python/3.10.0/library/display.py)

| Écran | Portrait | Paysage |
| --- | ---: | ---: |
| 0,96″ (WeAct) | 80 × 160 | 160 × 80 |
| 2,1″ (rond) | 480 × 480 | 480 × 480 |
| 2,8″ (rond) | 480 × 480 | 480 × 480 |
| 3,5″ | 320 × 480 | 480 × 320 |
| 4,6″ | 320 × 960 | 960 × 320 |
| 5″ | 480 × 800 | 800 × 480 |
| 5,2″ | 720 × 1280 | 1280 × 720 |
| 8″ | 800 × 1280 | 1280 × 800 |
| 8,8″ | 480 × 1920 | 1920 × 480 |
| 9,2″ | 480 × 1920 | 1920 × 480 |
| 12,3″ | 720 × 1920 | 1920 × 720 |

- **Écrans ronds**. L’aperçu masque les coins, et **Vérification du thème** signale les éléments placés hors de la zone circulaire visible. L’export conserve l’image complète de 480 × 480 px.
- **Écran 9,2″**. En paysage, l’aperçu montre la zone visible de 1920 × 462 px, et **Vérification du thème** signale les éléments qui en sortent. Le thème est exporté à 1920 × 480 px, puis recadré par Turing Smart Screen Python. [Notes de version de Turing Smart Screen Python 3.10.0](https://github.com/mathoudebine/turing-smart-screen-python/releases/tag/3.10.0)

## Paramètres et valeurs par défaut

Ouvre l’onglet **Fichier** pour changer rapidement de palette avec **Couleurs** (**Argile**, **Sauge**, **Ardoise**) ou ouvrir **Paramètres**. Tu peux y configurer :

- Le **thème de couleurs** (**Argile**, **Sauge**, **Ardoise**) et la **langue** (français, anglais, allemand, espagnol ou **Langue du système**, avec repli vers l’anglais). Le choix manuel d’une langue s’applique au redémarrage.
- La **taille d’écran** et l’**orientation** des nouveaux projets (valeurs initiales : **3,5″** et **Portrait**). Les projets existants conservent leur profil propre.
- La **Police par défaut** (avec aperçu **Exemple** en direct), la **taille de police par défaut** (1 à 128 px ; **16 px** initialement) et la **couleur par défaut** appliquées aux nouveaux blocs et formes.
- Le **Dossier Turing Smart Screen Python** (utilisé par **Fichier → Installer & Tester** pour exporter dans `res/themes`, mettre à jour `config.yaml` et redémarrer le service ou lancer `theme-editor.py`).

Les paramètres sont enregistrés dans `$XDG_CONFIG_HOME/turing-screen-design/settings.ini` (`~/.config/turing-screen-design/settings.ini` par défaut sous Linux), qui mémorise également les réglages de **Grille** (`GridVisible`, `GridSnap`, `GridStep`) et la liste des **projets récents** (`[Recent]`, jusqu’à 8 entrées).

## À propos et mises à jour

Clique sur **À propos** en haut à droite de la barre d’accès rapide du ruban pour consulter la version installée, la dernière version sur GitHub, le lien vers le dépôt et la compatibilité cible (`Turing Smart Screen Python 3.10.0`). Utilise **Vérifier à nouveau** pour relancer la vérification manuellement.

L’éditeur vérifie GitHub automatiquement au démarrage. Lorsqu’une nouvelle version est disponible, un point indicateur s’affiche sur le bouton **À propos** et un bandeau masquable propose le lien **Voir la version**.
