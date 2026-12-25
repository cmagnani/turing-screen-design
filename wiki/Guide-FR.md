# Premiers pas et utilisation du canevas

[Accueil](Home) · [English](Guide-EN) · **Français** · [Deutsch](Guide-DE) · [Español](Guide-ES) · [Mesures et options](Metrics-FR)

## Lancer sous Linux

Installe Rust 1.92 ou ultérieur, `pkg-config` et les fichiers de développement GTK4 (GTK 4.6 ou ultérieur). Lance cette commande depuis la racine du dépôt de l’application.

```sh
cargo run --locked
```

Tu peux aussi passer un fichier `.turing-project`, un fichier `theme.yaml` ou un dossier de thème en argument, ou l’ouvrir directement depuis ton gestionnaire de fichiers.

## Créer une première composition

La barre supérieure s’organise en ruban repliable de 10 onglets (**Fichier**, **Accueil**, **Affichage**, **Organiser**, **Essentiels**, **CPU et GPU**, **Mémoire et disque**, **Réseau**, **Date et heure** et **Dessin**). Le chevron en haut à droite permet de le réduire ou de le développer. La barre d’accès rapide voisine garde toujours accessibles **Enregistrer**, **Annuler**, **Rétablir**, **Scénario d’aperçu** (en mode aperçu), **Aperçu** et **À propos**. La barre de titre affiche le nom du projet accompagné de l’indicateur **(Modifié)** dès qu’il y a des modifications non sauvegardées.

![Espace de travail Turing Screen Design avec le ruban Essentiels, le canevas et les Calques](images/guide-workspace.png)

### Démarrer rapidement à partir d’un modèle

Ouvre **Fichier → Modèles…** pour partir de l’un des 5 modèles prêts à l’emploi (tous validés sans alerte d’export) :

- **Compact Moderne (3,5″ portrait)** : fond dégradé, cartes arrondies et horloge.
- **Bureau Sombre (3,5″ paysage)** : jauges 270° CPU/GPU avec barres RAM/Disque.
- **Tableau de bord (5″ paysage)** : courbes historiques, températures, VRAM, réseau et horloge.
- **Cadran Circulaire (2,1″ / 2,8″ rond)** : jauge centrale adaptée aux écrans ronds.
- **Bandeau Panoramique (9,2″ paysage)** : bandeau large inscrit dans 1920 × 462 px.

### Composer pas à pas

1. Ouvre **Affichage → Écran** pour choisir la [taille et l’orientation de l’écran](Screens-FR). La barre de titre affiche la résolution active en pixels.
2. Dépose un PNG ou un JPEG sur le canevas, ou clique sur **Fond** dans **Accueil** ou **Essentiels** pour ouvrir une image. Dans **Affichage → Style du fond**, choisis un fond **Uni**, **Dégradé linéaire** (avec angle) ou **Dégradé radial**, et règle **Assombrir (%)** ou **Flou (px)** pour améliorer la lisibilité.
3. Clique sur une tuile pour insérer le bloc au centre du canevas, ou glisse-la à l’endroit souhaité. **Essentiels** regroupe les mesures courantes, **Texte** et **Ajouter image** (calques PNG, JPEG et SVG) ; les onglets **CPU et GPU**, **Mémoire et disque**, **Réseau** et **Date et heure** donnent accès aux **30 mesures intégrées** et au **Capteur personnalisé** (`CUSTOM`). Voir [Mesures et options](Metrics-FR) pour la référence complète.
4. Utilise l’onglet **Dessin** pour insérer des **Formes** vectorielles (**Carré**, **Rond**, **Ligne**) avec **Rempli**, **Épaisseur (px)** (1 à 64 px), **Opacité (%)**, **Arrondi (px)**, 12 pastilles de couleur ou une couleur RVB personnalisée, ainsi que des calques **Ajouter image**.
5. Sélectionne un bloc (ou plusieurs simultanément pour l’édition groupée) afin de le personnaliser dans **Réglages du bloc** à droite :
   - **Texte du libellé** : modifie le texte directement et valide avec **Appliquer** (tu peux aussi déposer un fichier `.txt` UTF-8 sur le canevas pour créer un libellé, ou sur un libellé existant pour remplacer son texte).
   - **Style** : choisis un style compatible (**Valeur**, **Barre**, **Cercle** ou **Courbe**) pour les mesures.
   - **Police** : recherche parmi les 38 polices intégrées de Turing Smart Screen Python (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC et Source Han Sans) avec aperçu **Exemple** en direct. Les polices personnalisées des thèmes importés sont conservées.
   - **Taille (px)** : laisse **Auto** actif pour adapter la taille au bloc, ou désactive-le pour fixer une taille de **1 à 128 px**.
   - **Ancrage du texte** : règle **Horizontal** (**Gauche**, **Centré**, **Droite**) et **Vertical** (**Haut**, **Milieu**, **Bas**) selon les 9 positions d’ancrage.
   - **Couleur**, **Palette du fond** et **Pipette** : choisis n’importe quelle couleur RVB, clique sur l’une des 5 couleurs dominantes extraites automatiquement du fond, ou active la pipette pour prélever une couleur sur le canevas (**Échap** annule).
   - **Afficher le fond du bloc** et **Afficher le libellé** : active ou masque ces éléments lorsqu’ils sont pris en charge.
   - **Options avancées** : déplie cette section pour les réglages fins par bloc (unité, intervalle, bornes min/max, contour et couleur de piste de barre, format d’horloge, angles/épaisseur/sens radial, points d’historique/échelle auto/axes, etc. — voir [Mesures et options](Metrics-FR)).
6. Tu peux aussi déplier **Glisser les styles et couleurs** sous **Réglages du bloc** pour déposer directement un style ou une pastille de couleur sur un bloc.

![Panneau Réglages du bloc pour une mesure sélectionnée](images/guide-block-settings.png)

## Positionner, grille, presse-papiers et calques

- Glisse sur une zone vide du canevas pour tracer un **cadre de sélection** englobant plusieurs éléments, ou utilise **Ctrl + clic**. La barre de titre affiche le nombre de blocs sélectionnés.
- Glisse un élément pour le déplacer. Utilise sa poignée bleue pour le redimensionner, ou renseigne **X**, **Y**, **Largeur** et **Hauteur** dans **Géométrie (px)**. Valide avec **Entrée** ou en quittant le champ ; appuie sur **Échap** pour annuler. Le cadenas lie la largeur et la hauteur pour conserver les proportions.
- Dans **Affichage → Grille**, active **Afficher la grille**, **Aimanter** et choisis le **Pas de grille** (**4**, **8**, **10** ou **16 px**).
- Dans **Accueil**, utilise les commandes **Copier**, **Coller**, **Copier le style** et **Coller le style**.
- Dans **Organiser** (ou **Accueil → Disposition**), **Aligner** et **Même taille** prennent le dernier élément sélectionné comme référence, et **Répartir** égalise les écarts entre au moins trois éléments sur l’axe choisi.
- Utilise **Grouper** pour réunir les éléments sélectionnés (et **Dégrouper** pour les séparer). Glisse un membre pour déplacer le groupe et utilise la poignée du cadre pour le redimensionner. Le projet conserve les groupes et l’état de leur cadenas.
- Dans **Calques**, les groupes s’affichent en branches dépliables avec une flèche. Chaque ligne dispose de boutons **Masquer / Afficher le calque** (œil) et **Verrouiller / Déverrouiller le calque** (cadenas). Double-clique sur le nom d’un calque ou d’un groupe pour le renommer en ligne (1 à 80 caractères imprimables ; **Entrée** valide, **Échap** annule). Glisse les lignes pour les réordonner, dépose un élément sur un autre pour créer ou rejoindre un groupe, dépose-le dans un groupe, sur **Déposer hors du groupe** pour l’en extraire, ou vers la zone de suppression pour retirer un calque ou un groupe entier.

![Onglet Organiser avec un groupe sélectionné sur le canevas et dans les Calques](images/guide-arrange-layers.png)

## Prévisualiser et vérifier le canevas

- Active ou désactive **Pourtours** dans **Affichage** pour montrer ou masquer les contours en pointillés des objets non sélectionnés pendant l’édition.
- Clique sur **Aperçu** dans la barre d’accès rapide du ruban, **Accueil** ou **Affichage** pour masquer les guides d’édition et l’inspecteur. Change **Scénario d’aperçu** entre **Repos**, **En charge**, **Valeurs maximales** et **Temps réel (Linux)** (qui lit les vraies données CPU, fréquence, température, RAM, swap, disque, réseau, uptime et horloge sous Linux). Clique sur **Revenir à l’édition** pour reprendre la modification.
- Consulte **Vérification du thème** dans la barre de titre (**Thème prêt**, **Thème vide**, **1 problème** ou nombre de problèmes). Clique sur un élément de la liste pour sélectionner et centrer les blocs concernés sur le canevas.

![Mode Aperçu simulé affichant le scénario En charge sans les guides d’édition](images/guide-preview.png)

## Raccourcis du canevas

| Action | Raccourci |
| --- | --- |
| Déplacer la sélection de 1 px | Flèches |
| Déplacer la sélection de 10 px | Maj + flèches |
| Copier / Couper / Coller la sélection | Ctrl + C / Ctrl + X / Ctrl + V |
| Copier / Coller le style d’un bloc | Ctrl + Maj + C / Ctrl + Maj + V |
| Dupliquer les blocs ou groupes sélectionnés | Ctrl + D |
| Supprimer la sélection | Suppr |
| Enregistrer / Enregistrer sous… | Ctrl + S / Ctrl + Maj + S |
| Annuler / Rétablir | Ctrl + Z / Ctrl + Maj + Z (ou Ctrl + Y) |
| Zoomer autour du pointeur | Ctrl + molette |
| Déplacer la vue agrandie | Maintenir Espace et glisser |
| Annuler la pipette ou l’édition d’un champ | Échap |

Les commandes de zoom (**−**, pourcentage, **+** et **Ajuster**) se trouvent dans **Accueil** et **Affichage**. Consulte ensuite [Projets, import et export](Themes-FR).
