# Projets, import et export

[Accueil](Home) · [Premiers pas](Guide-FR) · [English](Themes-EN) · **Français** · [Deutsch](Themes-DE) · [Español](Themes-ES)

## Enregistrer, renommer et rouvrir un projet

Les modifications sont sauvegardées automatiquement dans un fichier modifiable `.turing-project`. Il contient le profil d’écran, les calques, les noms personnalisés des calques et groupes, les styles, les polices, les tailles de police fixes, les ancrages sur 9 positions, les groupes et le fond intégré. Le bouton **Dossier des projets** sous **Fichier** ouvre son emplacement dans le gestionnaire de fichiers. Par défaut, il s’agit de `~/.local/share/turing-screen-design/projects`, ou de `$XDG_DATA_HOME/turing-screen-design/projects` si un dossier de données personnalisé est configuré.

Utilise **Renommer** dans **Fichier** ou **Accueil** pour renommer le fichier projet actuel (1 à 100 caractères ; sans séparateur de chemin, caractère de contrôle ni point initial ; aucun projet existant n’est écrasé).

Dépose le fichier projet sur le canevas, sélectionne-le avec **Ouvrir** ou passe-le en argument (ou ouvre-le depuis le gestionnaire de fichiers) pour reprendre la composition. Si le projet ouvert a changé ailleurs ou devient inaccessible en écriture, l’éditeur enregistre tes modifications dans une copie. **Ctrl + Z** permet d’annuler jusqu’à 50 modifications de la session en cours.

## Importer ou rouvrir un thème existant

Utilise **Ouvrir** pour sélectionner son `theme.yaml` ou son `theme.turing-project`, dépose le fichier ou son dossier sur le canevas, ou passe-le en ligne de commande. Conserve les images référencées dans le dossier du thème, en respectant leurs chemins relatifs.

- **Export Turing Screen Design non modifié** : lorsque les empreintes SHA-256 inscrites dans `theme.yaml` correspondent à `background.png` et `theme.turing-project`, l’éditeur restaure le projet éditable exact (fond d’origine, groupes, noms personnalisés et réglages) dans une copie détachée sans modifier le dossier exporté.
- **Thème externe ou modifié** : l’éditeur crée un nouveau projet à partir de `theme.yaml`. Les images statiques sont réunies dans le fond, et les libellés et blocs de mesure pris en charge (dont les polices, tailles fixes, ancrages sur 9 positions, **VRAM utilisée** et options radiales/courbes) restent modifiables. Le bilan d’import signale les éléments ignorés, par exemple les capteurs non pris en charge ou les images manquantes.

## Exporter, installer et prévisualiser

1. Vérifie **Vérification du thème** dans la barre de titre pour confirmer que le thème est prêt.
2. Clique sur **Exporter** dans **Fichier** ou **Accueil** et choisis un dossier local, ou dépose le dossier sur ce bouton.
3. L’éditeur crée un sous-dossier portant le nom du projet (avec `-2`, `-3`, … si ce dossier existe déjà), ou `turing-design-…` si le projet n’est pas nommé. Le dossier contient `theme.yaml`, `background.png` et une copie `theme.turing-project` vérifiée par empreinte pour une réédition fidèle. Pour installer le thème, choisis le dossier `res/themes` de Turing Smart Screen Python comme destination ou copie le sous-dossier généré dedans.
4. Sélectionne le thème dans Turing Smart Screen Python. Pour le prévisualiser sur ton ordinateur, lance la commande suivante depuis le dossier du projet Python en remplaçant `mon-theme` par le nom réel du sous-dossier. [Guide des thèmes de Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py mon-theme
```

## Si l’export est bloqué

Ouvre **Vérification du thème** dans la barre de titre pour consulter tous les problèmes en cours. Les éléments concernés sont mis en évidence sur le canevas pendant l’édition, et un clic sur un problème les sélectionne et les centre dans la vue.

- **Éléments qui se recouvrent**. Sépare les zones de texte ou de mesure signalées. Le rafraîchissement du moniteur utilise une zone distincte pour chaque élément.
- **Mesures en double**. L’export accepte un seul bloc par couple mesure et style. Choisis un autre style compatible pour la copie ou supprime-la.
- **Éléments hors de la zone visible**. Replace l’élément signalé dans la zone visible de l’écran (important pour les écrans ronds 2,1″/2,8″ et la zone de 1920 × 462 px du 9,2″ en paysage).
- **Canevas vide**. Ajoute au moins un fond ou un élément avant d’exporter.

Vérifie la résolution cible dans [Écrans et paramètres](Screens-FR).
