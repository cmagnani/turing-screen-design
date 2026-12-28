# Turing Screen Design

[English](README.md) · **Français** · [Deutsch](README.de.md) · [Español](README.es.md) · [Wiki](https://github.com/cmagnani/turing-screen-design/wiki)

Turing Screen Design est un éditeur autonome pour Linux destiné à la création de thèmes pour [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Écrit en Rust avec GTK4, il permet de partir de modèles prêts à l’emploi, de composer des fonds dégradés/floutés, des formes vectorielles, des calques d’images, des libellés et des mesures système dans un ruban à 10 onglets, de prévisualiser des scénarios simulés ou en temps réel sous Linux, de vérifier l’export, de rouvrir les thèmes exportés sans perte et d’installer/tester directement dans Turing Smart Screen Python.

## Fonctionnalités

- Les 11 tailles d’écran prises en charge par Turing Smart Screen Python 3.10.0, en portrait et en paysage, avec aperçu circulaire et zone visible du 9,2″.
- **6 modèles de départ** (**Fichier → Modèles…**) validés sans alerte d’export (3,5″ portrait, deux 3,5″ paysage, 5″ paysage, 2,1″/2,8″ rond et 9,2″ paysage).
- **42 mesures intégrées** couvrant CPU (dont charge 1m/5m/15m), GPU (VRAM utilisée/totale/%, fréquence, FPS), RAM, Swap, disque, réseau (débits, totaux, Ping), horloge, uptime et **Météo** (température, ressenti, humidité, état, mise à jour), ainsi que les **capteurs personnalisés (`CUSTOM`)**.
- **Métadonnées du thème et options avancées** : définition de l’**Auteur** et de la **LED RVB** (`RGB_LED`) dans **Affichage → Thème**, plus **Largeur min.** du texte, **Sens inversé** des barres, et pour les jauges radiales : **Segments**, **Séparation**, **Embouts arrondis**, **Décalage texte** et **Recadrage**.
- **Onglet Dessin et calques d’images** : formes vectorielles (**Carré**, **Rond**, **Ligne**) avec remplissage, épaisseur (1 à 64 px), opacité, coins arrondis et 12 pastilles, plus calques PNG/JPEG/SVG (`STATIC_IMAGES`).
- **Styles et effets de fond** : fond uni, dégradé linéaire (avec angle) ou radial, assombrissement (%) et flou (px).
- Ruban repliable de 10 onglets avec insertion par clic ou glisser-déposer, sélection par rectangle, **Grille** et **Aimantation** (4/8/10/16 px), copier/coller et copier/coller le style, alignement/répartition, **Calques** hiérarchiques avec renommage en ligne et **Masquer/Verrouiller**, et **Annuler / Rétablir** sur 50 niveaux.
- Panneau **Réglages du bloc** : libellé en ligne, style, catalogue filtrable de 38 polices intégrées avec aperçu en direct, taille **Auto** ou fixe (1–128 px), ancrage sur 9 positions, sélecteur RVB complet, **Palette du fond** automatique (5 couleurs dominantes), **Pipette** sur le canevas et **Options avancées** repliables.
- Mode **Aperçu** avec les scénarios **Repos**, **En charge**, **Valeurs maximales** et **Temps réel (Linux)**, option **Pourtours** en édition et **Vérification du thème** en direct.
- Sauvegarde manuelle (**Enregistrer** / **Ctrl + S**, **Enregistrer sous…** / **Ctrl + Maj + S**) avec indicateur **(Modifié)** et confirmation avant fermeture, projets **Récents** (jusqu’à 8), renommage, exports rééditables incluant `theme.turing-project` et bouton **Installer & Tester** vers Turing Smart Screen Python.

## Lancer sous Linux

Installe Rust 1.92 ou ultérieur, `pkg-config` et les fichiers de développement GTK4 (GTK 4.6 ou ultérieur). Depuis la racine du dépôt, lance la commande suivante.

```sh
cargo run --locked
```

Tu peux aussi passer un fichier `.turing-project`, un fichier `theme.yaml` ou un dossier de thème en argument (ou l’ouvrir directement depuis ton gestionnaire de fichiers).

## Créer, exporter et tester un thème

1. Pars d’un modèle (**Fichier → Modèles…**) ou choisis la taille et l’orientation dans **Affichage → Écran**, puis dépose un fond PNG/JPEG ou règle le style du fond dans **Affichage → Style du fond**.
2. Insère des blocs **Texte**, **Ajouter image** (PNG, JPEG, SVG), des mesures, un **Capteur personnalisé** ou des formes (**Dessin**) en cliquant ou en glissant sur le canevas. Personnalise-les dans **Réglages du bloc** (**Palette du fond**, **Pipette**, **Options avancées**).
3. Organise les éléments avec la sélection par rectangle, **Affichage → Grille**, le presse-papiers dans **Accueil**, **Organiser**, **Géométrie (px)** et les **Calques** (masquer/verrouiller, grouper, renommer). Utilise **Ctrl + molette** pour zoomer, **Espace + glisser** pour déplacer la vue et **Annuler / Rétablir** (`Ctrl + Z` / `Ctrl + Maj + Z`).
4. Active **Pourtours** dans **Affichage** si besoin pendant l’édition, puis clique sur **Aperçu** pour vérifier **Repos**, **En charge**, **Valeurs maximales** ou **Temps réel (Linux)**. Corrige les éventuelles alertes dans **Vérification du thème**.
5. Clique sur **Exporter** pour générer `theme.yaml`, `background.png` et `theme.turing-project` vérifié par empreinte (les formes sont intégrées à `background.png` tout en restant modifiables dans `theme.turing-project`), ou clique sur **Fichier → Installer & Tester** après avoir défini ton dossier Turing Smart Screen Python dans **Paramètres**.

Pour reprendre un export non modifié ou partir d’un thème existant, ouvre son `theme.yaml`, son `theme.turing-project` ou dépose son dossier sur le canevas. L’éditeur déduit le nom du projet à partir du dossier (ou du nom de fichier YAML) et ne crée pas de fichier `.turing-project` tant que tu ne cliques pas sur **Enregistrer** (**Ctrl + S**) ou **Enregistrer sous…** (**Ctrl + Maj + S**).

## Paramètres et mises à jour

L’onglet **Fichier** regroupe le menu rapide **Couleurs** (**Argile**, **Sauge**, **Ardoise**) et **Paramètres**, où tu peux régler la langue, le thème de couleurs, la taille et l’orientation par défaut, la **Police par défaut** (avec aperçu), la taille de police, la couleur par défaut et le **Dossier Turing Smart Screen Python**. L’interface prend en charge le français, l’anglais, l’allemand et l’espagnol (suivant la langue système, repli vers l’anglais). Le choix manuel d’une langue prend effet au redémarrage.

Clique sur **À propos** en haut à droite de la barre d’accès rapide pour afficher la version installée, la compatibilité cible (`Turing Smart Screen Python 3.10.0`) et le lien vers le dépôt. L’éditeur vérifie automatiquement GitHub au démarrage et affiche un point indicateur ainsi qu’un bandeau masquable avec le lien **Voir la version** lorsqu’une mise à jour est disponible.

Pour la documentation complète, consulte le [Wiki multilingue du projet](https://github.com/cmagnani/turing-screen-design/wiki).
