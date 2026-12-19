# Premiers pas et utilisation du canevas

[Accueil](Home) · [English](Guide-EN) · **Français** · [Deutsch](Guide-DE) · [Español](Guide-ES)

## Lancer sous Linux

Installe Rust 1.92 ou ultérieur, `pkg-config` et les fichiers de développement GTK4 (GTK 4.6 ou ultérieur). Lance cette commande depuis la racine du dépôt de l’application.

```sh
cargo run --locked
```

## Créer une première composition

1. Choisis la [taille et l’orientation de l’écran](Screens-FR) dans les deux listes en haut de la fenêtre.
2. Dépose un PNG ou un JPEG sur le canevas, ou passe par **Fond** dans la palette inférieure pour ouvrir une image.
3. Glisse un bloc **CPU** sur le canevas. Le menu de catégories donne accès à la fréquence du CPU, aux températures, aux vitesses des ventilateurs, à la mémoire, au disque, au réseau, à la date, à l’heure et à la durée de fonctionnement.
4. Depuis **Apparence**, glisse une couleur ou un style compatible **Valeur**, **Barre**, **Cercle** ou **Courbe** sur un bloc. L’aperçu utilise des valeurs simulées.
5. Glisse un bloc **Libellé** pour placer du texte, ou dépose un fichier `.txt` encodé en UTF-8 pour créer un libellé personnalisé. Dépose le fichier sur un libellé existant pour remplacer son texte.

## Positionner et grouper les éléments

- Glisse un élément pour le déplacer. Utilise sa poignée bleue pour le redimensionner, ou renseigne **X**, **Y**, **Largeur** et **Hauteur** dans **Géométrie (px)**. Valide les valeurs avec **Entrée**. Le cadenas lie la largeur et la hauteur pour conserver les proportions.
- Utilise **Ctrl + clic** pour sélectionner plusieurs éléments. **Aligner** et **Même taille** prennent le dernier élément sélectionné comme référence. **Répartir** égalise les écarts entre au moins trois éléments sur l’axe choisi.
- Choisis **Groupe → Grouper** pour réunir les éléments sélectionnés. Glisse un membre pour déplacer le groupe et utilise la poignée du cadre pour le redimensionner. Le projet conserve les groupes et l’état de leur cadenas.
- Glisse les lignes dans **Calques** pour les réordonner, ou vers la zone de suppression pour les retirer.

## Raccourcis du canevas

| Action | Raccourci |
| --- | --- |
| Déplacer la sélection de 1 px | Flèches |
| Déplacer la sélection de 10 px | Maj + flèches |
| Dupliquer les blocs ou groupes sélectionnés | Ctrl + D |
| Supprimer la sélection | Suppr |
| Annuler | Ctrl + Z |
| Zoomer autour du pointeur | Ctrl + molette |
| Déplacer la vue agrandie | Maintenir Espace et glisser |

Le niveau de zoom et le bouton **Ajuster** se trouvent sous le canevas. Consulte ensuite [Projets, import et export](Themes-FR).
