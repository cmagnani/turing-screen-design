# Premiers pas et utilisation du canevas

[Accueil](Home) · [English](Guide-EN) · **Français** · [Deutsch](Guide-DE) · [Español](Guide-ES)

## Lancer sous Linux

Installe Rust 1.92 ou ultérieur, `pkg-config` et les fichiers de développement GTK4 (GTK 4.6 ou ultérieur). Lance cette commande depuis la racine du dépôt de l’application.

```sh
cargo run --locked
```

Tu peux aussi passer un fichier `.turing-project`, un fichier `theme.yaml` ou un dossier de thème en argument, ou l’ouvrir directement depuis ton gestionnaire de fichiers.

## Créer une première composition

La barre supérieure s’organise en ruban repliable (**Fichier**, **Accueil**, **Affichage**, **Organiser**, **Essentiels**, **CPU et GPU**, **Mémoire et disque**, **Réseau** et **Date et heure**). Le chevron en haut à droite permet de le réduire ou de le développer. La barre d’accès rapide voisine garde toujours accessibles **Annuler**, **Scénario d’aperçu** (en mode aperçu), **Aperçu** et **À propos**.

1. Ouvre **Affichage → Écran** pour choisir la [taille et l’orientation de l’écran](Screens-FR). La barre de titre affiche la résolution active en pixels.
2. Dépose un PNG ou un JPEG sur le canevas, ou clique sur **Fond** dans **Accueil** ou **Essentiels** pour ouvrir une image.
3. Clique sur une tuile pour insérer le bloc au centre du canevas, ou glisse-la à l’endroit souhaité. **Essentiels** regroupe les mesures courantes et **Texte** ; les onglets **CPU et GPU**, **Mémoire et disque**, **Réseau** et **Date et heure** donnent accès aux 23 mesures (dont **VRAM utilisée** sous **Carte graphique**).
4. Sélectionne un bloc pour le personnaliser dans **Réglages du bloc** à droite :
   - **Texte du libellé** : modifie le texte directement et valide avec **Appliquer** (tu peux aussi déposer un fichier `.txt` UTF-8 sur le canevas pour créer un libellé, ou sur un libellé existant pour remplacer son texte).
   - **Style** : choisis un style compatible (**Valeur**, **Barre**, **Cercle** ou **Courbe**) pour les mesures.
   - **Police** : recherche parmi les 38 polices intégrées de Turing Smart Screen Python (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC et Source Han Sans). Les polices personnalisées des thèmes importés sont conservées.
   - **Taille (px)** : laisse **Auto** actif pour adapter la taille au bloc, ou désactive-le pour fixer une taille de **1 à 128 px**.
   - **Ancrage du texte** : règle **Horizontal** (**Gauche**, **Centré**, **Droite**) et **Vertical** (**Haut**, **Milieu**, **Bas**) selon les 9 positions d’ancrage.
   - **Couleur** : choisis n’importe quelle couleur RVB.
   - **Afficher le fond du bloc** et **Afficher le libellé** : active ou masque ces éléments lorsqu’ils sont pris en charge.
5. Tu peux aussi déplier **Glisser les styles et couleurs** sous **Réglages du bloc** pour déposer directement un style ou l’une des 5 pastilles de couleur sur un bloc.

## Positionner, grouper et gérer les calques

- Glisse un élément pour le déplacer. Utilise sa poignée bleue pour le redimensionner, ou renseigne **X**, **Y**, **Largeur** et **Hauteur** dans **Géométrie (px)**. Valide avec **Entrée** ou en quittant le champ ; appuie sur **Échap** pour annuler. Le cadenas lie la largeur et la hauteur pour conserver les proportions.
- Utilise **Ctrl + clic** pour sélectionner plusieurs éléments. Dans **Organiser** (ou **Accueil → Disposition**), **Aligner** et **Même taille** prennent le dernier élément sélectionné comme référence, et **Répartir** égalise les écarts entre au moins trois éléments sur l’axe choisi.
- Utilise **Grouper** pour réunir les éléments sélectionnés (et **Dégrouper** pour les séparer). Glisse un membre pour déplacer le groupe et utilise la poignée du cadre pour le redimensionner. Le projet conserve les groupes et l’état de leur cadenas.
- Dans **Calques**, les groupes s’affichent en branches dépliables avec une flèche. Double-clique sur le nom d’un calque ou d’un groupe pour le renommer en ligne (1 à 80 caractères imprimables ; **Entrée** valide, **Échap** annule). Glisse les lignes pour les réordonner, dépose un élément sur un autre pour créer ou rejoindre un groupe, dépose-le dans un groupe, sur **Déposer hors du groupe** pour l’en extraire, ou vers la zone de suppression pour retirer un calque ou un groupe entier.

## Prévisualiser et vérifier le canevas

- Active ou désactive **Pourtours** dans **Affichage** pour montrer ou masquer les contours en pointillés des objets non sélectionnés pendant l’édition.
- Clique sur **Aperçu** dans la barre d’accès rapide du ruban, **Accueil** ou **Affichage** pour masquer les guides d’édition et l’inspecteur. Change **Scénario d’aperçu** entre **Repos**, **En charge** et **Valeurs maximales**. Clique sur **Revenir à l’édition** pour reprendre la modification.
- Consulte **Vérification du thème** dans la barre de titre (**Thème prêt**, **Thème vide**, **1 problème** ou nombre de problèmes). Clique sur un élément de la liste pour sélectionner et centrer les blocs concernés sur le canevas.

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

Les commandes de zoom (**−**, pourcentage, **+** et **Ajuster**) se trouvent dans **Accueil** et **Affichage**. Consulte ensuite [Projets, import et export](Themes-FR).
