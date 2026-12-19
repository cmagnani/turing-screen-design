# Projets, import et export

[Accueil](Home) · [Premiers pas](Guide-FR) · [English](Themes-EN) · **Français** · [Deutsch](Themes-DE) · [Español](Themes-ES)

## Enregistrer et rouvrir un projet

Les modifications sont sauvegardées automatiquement dans un fichier modifiable `.turing-project`. Il contient le profil d’écran, les calques, leurs styles, les groupes et le fond intégré. Le bouton **Dossier des projets** ouvre son emplacement dans le gestionnaire de fichiers. Par défaut, il s’agit de `~/.local/share/turing-screen-design/projects`, ou de `$XDG_DATA_HOME/turing-screen-design/projects` si un dossier de données personnalisé est configuré.

Dépose le fichier projet sur le canevas ou sélectionne-le avec **Ouvrir** pour reprendre la composition. Si le projet ouvert a changé ailleurs ou devient inaccessible en écriture, l’éditeur enregistre tes modifications dans une copie. **Ctrl + Z** permet d’annuler jusqu’à 50 modifications de la session en cours.

## Importer un thème existant

Utilise **Ouvrir** pour sélectionner son `theme.yaml`, ou dépose ce fichier ou son dossier sur le canevas. Conserve les images référencées dans le dossier du thème, en respectant leurs chemins relatifs.

L’import crée un nouveau projet. Les images statiques sont réunies dans le fond. Les libellés et les blocs de mesure pris en charge restent modifiables. Le bilan d’import signale les éléments ignorés, par exemple les capteurs non pris en charge ou les images manquantes.

## Exporter, installer et prévisualiser

1. Clique sur **Exporter** et choisis un dossier local, ou dépose le dossier sur ce bouton.
2. L’éditeur y crée un sous-dossier `turing-design-…` avec `theme.yaml` et `background.png`. Pour installer le thème, choisis le dossier `res/themes` de Turing Smart Screen Python comme destination ou copie le sous-dossier généré dedans.
3. Sélectionne le thème dans Turing Smart Screen Python. Pour le prévisualiser sur ton ordinateur, lance la commande suivante depuis le dossier du projet Python en remplaçant `turing-design-ABCD12` par le nom réel du sous-dossier. [Guide des thèmes de Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py turing-design-ABCD12
```

## Si l’export est bloqué

- **Éléments qui se recouvrent**. Sépare les zones de texte ou de mesure signalées. Le rafraîchissement du moniteur utilise une zone distincte pour chaque élément.
- **Mesures en double**. L’export accepte un seul bloc par couple mesure et style. Choisis un autre style compatible pour la copie ou supprime-la.
- **Canevas vide**. Ajoute au moins un fond ou un élément avant d’exporter.

Vérifie la résolution cible dans [Écrans et paramètres](Screens-FR).
