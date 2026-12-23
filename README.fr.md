# Turing Screen Design

[English](README.md) · **Français** · [Deutsch](README.de.md) · [Español](README.es.md)

Turing Screen Design est un éditeur autonome pour Linux destiné à la création de thèmes pour [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Écrit en Rust avec GTK4, il permet de composer des fonds, des libellés et des mesures système dans une interface à ruban, de simuler différents scénarios d’aperçu, de vérifier la validité de l’export et de rouvrir les thèmes exportés sans perdre leur édition complète.

## Fonctionnalités

- Les 11 tailles d’écran prises en charge par Turing Smart Screen Python 3.10.0, en portrait et en paysage, avec un aperçu circulaire pour les écrans ronds.
- 23 mesures du CPU, du GPU (dont la VRAM utilisée), de la mémoire, du disque, du réseau, de l’horloge et de la durée de fonctionnement, avec des styles compatibles en valeur, barre, jauge circulaire ou courbe historique.
- Interface à ruban repliable avec insertion par clic ou glisser-déposer, positionnement précis, alignement, répartition, **Calques** hiérarchiques repliables avec renommage en ligne, groupement et annulation.
- Panneau **Réglages du bloc** : texte du libellé en ligne, style, liste filtrable de 38 polices intégrées, taille automatique ou fixe (1–128 px), ancrage sur 9 positions, sélecteur de couleur RVB et visibilité du fond ou du libellé du bloc.
- Mode **Aperçu** avec les scénarios **Repos**, **En charge** et **Valeurs maximales**, option **Pourtours** en édition et **Vérification du thème** en direct (incluant la zone visible des écrans ronds et 9,2″).
- Sauvegarde automatique dans des fichiers `.turing-project`, renommage du projet, ouverture directe depuis le terminal ou le gestionnaire de fichiers et exports rééditables incluant `theme.turing-project`.

## Lancer sous Linux

Installe Rust 1.92 ou ultérieur, `pkg-config` et les fichiers de développement GTK4 (GTK 4.6 ou ultérieur). Depuis la racine du dépôt, lance la commande suivante.

```sh
cargo run --locked
```

Tu peux aussi passer un fichier `.turing-project`, un fichier `theme.yaml` ou un dossier de thème en argument (ou l’ouvrir directement depuis ton gestionnaire de fichiers).

## Créer et exporter un thème

1. Choisis la taille et l’orientation de l’écran dans **Affichage → Écran**, puis dépose un fond PNG ou JPEG sur le canevas (ou clique sur **Fond** dans **Accueil** ou **Essentiels**).
2. Insère des blocs **Texte** et de mesure depuis **Essentiels** ou les onglets de catégories en cliquant (centré) ou en glissant sur le canevas. Personnalise-les dans **Réglages du bloc** à droite, ou déplie **Glisser les styles et couleurs** pour déposer directement un style ou une pastille sur un bloc.
3. Organise les éléments via **Organiser** (ou **Accueil → Disposition**), **Géométrie (px)** et les **Calques**. Utilise **Ctrl + molette** pour zoomer, **Espace + glisser** pour déplacer la vue et les commandes de zoom (**−**, pourcentage, **+**, **Ajuster**) dans **Accueil** ou **Affichage**.
4. Active **Pourtours** dans **Affichage** si besoin pendant l’édition, puis clique sur **Aperçu** dans la barre d’accès rapide du ruban, **Accueil** ou **Affichage** pour vérifier les scénarios **Repos**, **En charge** et **Valeurs maximales**. Corrige les éventuelles alertes affichées par **Vérification du thème** dans la barre de titre.
5. Si tu le souhaites, utilise **Renommer** dans **Fichier** ou **Accueil** pour nommer le projet, puis clique sur **Exporter** ou dépose un dossier sur ce bouton. Un projet nommé est exporté dans un sous-dossier portant son nom (avec `-2`, `-3`, … si le dossier existe déjà) ; un projet sans nom utilise `turing-design-…`. Le dossier contient `theme.yaml`, `background.png` et une copie `theme.turing-project` vérifiée par empreinte. Pour installer le thème, choisis le dossier `res/themes` de Turing Smart Screen Python comme destination.

Pour reprendre un export non modifié ou partir d’un thème existant, ouvre son fichier `theme.yaml`, son `theme.turing-project` ou dépose son dossier sur le canevas. Un export Turing Screen Design intact se rouvre comme une copie éditable fidèle ; un thème externe ou modifié est importé depuis le YAML avec un bilan des éléments ignorés.

## Paramètres et mises à jour

L’onglet **Fichier** regroupe le menu rapide **Couleurs** (**Argile**, **Sauge**, **Ardoise**) et **Paramètres**, où tu peux choisir la langue, le thème de couleurs ainsi que la taille et l’orientation par défaut des nouveaux projets. L’interface suit la langue du système et prend en charge le français, l’anglais, l’allemand et l’espagnol (anglais par défaut pour les autres langues). Le choix manuel d’une langue prend effet au redémarrage.

Clique sur **À propos** en haut à droite de la barre d’accès rapide pour afficher la version installée, la compatibilité cible (`Turing Smart Screen Python 3.10.0`) et le lien vers le dépôt. L’éditeur vérifie automatiquement GitHub au démarrage et affiche un point indicateur ainsi qu’un bandeau masquable avec le lien **Voir la version** lorsqu’une mise à jour est disponible.
