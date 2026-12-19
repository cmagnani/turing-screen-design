# Turing Screen Design

[English](README.md) · **Français** · [Deutsch](README.de.md) · [Español](README.es.md)

Turing Screen Design est un éditeur autonome pour Linux destiné à la création de thèmes pour [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Écrit en Rust avec GTK4, il permet de disposer des fonds, des libellés et des mesures système sur un canevas par glisser-déposer.

## Fonctionnalités

- Les 11 tailles d’écran prises en charge par Turing Smart Screen Python 3.10.0, en portrait et en paysage, avec un aperçu circulaire pour les écrans ronds.
- Mesures du CPU, du GPU, de la mémoire, du disque et du réseau, avec des styles compatibles en valeur, barre, jauge circulaire ou courbe historique. L’aperçu utilise des relevés simulés.
- Positionnement et redimensionnement précis, alignement, répartition à intervalles réguliers, groupement et annulation.
- Sauvegarde automatique dans des fichiers `.turing-project` que tu peux rouvrir en les déposant sur le canevas.

## Lancer sous Linux

Installe Rust 1.92 ou ultérieur, `pkg-config` et les fichiers de développement GTK4 (GTK 4.6 ou ultérieur). Depuis la racine du dépôt, lance la commande suivante.

```sh
cargo run --locked
```

## Créer et exporter un thème

1. Choisis la taille et l’orientation de l’écran, puis glisse un fond PNG ou JPEG et des blocs de mesure sur le canevas.
2. Dispose les éléments. Utilise **Ctrl + molette** pour zoomer, **Espace + glisser** pour déplacer la vue et **Ajuster** pour voir le thème entier.
3. Clique sur **Exporter** ou dépose un dossier sur ce bouton. L’éditeur y crée un dossier `turing-design-…` contenant `theme.yaml` et `background.png`. Pour installer le thème, choisis le dossier `res/themes` de Turing Smart Screen Python comme destination.

Pour partir d’un thème existant, ouvre son fichier `theme.yaml` ou dépose son dossier sur le canevas. L’éditeur signale les éléments ignorés lors de l’import.

## Paramètres

Le bouton en forme d’engrenage ouvre les **Paramètres**. Tu peux y choisir la langue, le thème de couleurs et la taille et l’orientation par défaut des nouveaux projets. L’interface suit la langue du système et prend en charge le français, l’anglais, l’allemand et l’espagnol. Elle utilise l’anglais pour les autres langues. Le choix manuel d’une langue prend effet au redémarrage.
