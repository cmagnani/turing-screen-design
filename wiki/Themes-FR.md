# Projets, import et export

[Accueil](Home) · [Premiers pas](Guide-FR) · [Mesures et options](Metrics-FR) · [English](Themes-EN) · **Français** · [Deutsch](Themes-DE) · [Español](Themes-ES)

## Enregistrer, renommer, modèles et projets récents

Les projets sont enregistrés manuellement dans un fichier modifiable `.turing-project` lorsque tu cliques sur **Enregistrer** (dans **Fichier**, **Accueil** ou la barre d’accès rapide du ruban) ou appuies sur **Ctrl + S**. Utilise **Enregistrer sous…** (**Ctrl + Maj + S**) dans **Fichier** pour enregistrer une copie sous un nouveau nom ou emplacement. Le fichier contient le profil d’écran, le style et les effets du fond, les formes vectorielles, les calques d’images, les capteurs personnalisés, les calques, leurs noms personnalisés, les états masqué/verrouillé, les styles, les polices, les tailles fixes, les ancrages sur 9 positions, les options avancées, les groupes et le fond intégré.

- **Dossier des projets** : ouvre l’emplacement par défaut (`~/.local/share/turing-screen-design/projects`, ou `$XDG_DATA_HOME/turing-screen-design/projects`).
- **Modèles…** : ouvre **Fichier → Modèles…** pour démarrer à partir de l’un des 6 modèles prêts à l’emploi (3,5″ portrait, deux 3,5″ paysage, 5″ paysage, 2,1″/2,8″ rond et 9,2″ paysage).
- **Récents** : ouvre **Fichier → Récents** pour rouvrir rapidement jusqu’à 8 projets récents.
- **Renommer** : utilise **Renommer** dans **Fichier** ou **Accueil** pour renommer le fichier projet actuel (1 à 100 caractères ; sans séparateur de chemin, caractère de contrôle ni point initial ; aucun projet existant n’est écrasé).
- **Annuler / Rétablir** : **Ctrl + Z** et **Ctrl + Maj + Z** (ou **Ctrl + Y**) permettent d’annuler et de rétablir jusqu’à 50 actions de la session en cours.

La barre de titre affiche le nom du projet accompagné de l’indicateur **(Modifié)** dès qu’il existe des changements non sauvegardés. Fermer la fenêtre, créer un **Nouveau projet**, cliquer sur **Ouvrir** ou déposer un fichier `.turing-project` ou un thème sur le canevas avec des modifications en cours ouvre la fenêtre **Modifications non sauvegardées** proposant **Enregistrer**, **Fermer sans sauvegarder** / **Continuer sans sauvegarder** ou **Annuler**. Si le projet ouvert a changé ailleurs ou devient inaccessible en écriture lors de la sauvegarde, l’éditeur enregistre tes modifications dans une copie.

## Importer ou rouvrir un thème existant

Utilise **Ouvrir** pour sélectionner son `theme.yaml` ou son `theme.turing-project`, dépose le fichier ou son dossier sur le canevas, ou passe-le en ligne de commande. Conserve les images référencées dans le dossier du thème, en respectant leurs chemins relatifs.

- **Export Turing Screen Design non modifié** : lorsque les empreintes SHA-256 inscrites dans `theme.yaml` correspondent à `background.png` et `theme.turing-project`, l’éditeur restaure le projet éditable exact (fond d’origine, effets, formes vectorielles, calques d’images, capteurs personnalisés, groupes, noms personnalisés et options avancées) dans une copie détachée sans modifier le dossier exporté. Si l’export ne contient pas de nom interne, il reprend le nom du dossier parent.
- **Thème externe ou modifié** : l’éditeur crée un nouveau projet à partir de `theme.yaml` en déduisant son nom du dossier parent (ou du nom du fichier `.yaml` personnalisé). Les images statiques (`STATIC_IMAGES`) sont importées, et les libellés, **capteurs personnalisés (`CUSTOM`)** et blocs de mesure pris en charge (polices, tailles fixes, ancrages sur 9 positions, 42 mesures intégrées et options radiales/courbes/barres) restent modifiables. Le bilan d’import signale les éléments ignorés, par exemple les capteurs non pris en charge ou les images manquantes.

Les thèmes importés et exports rouverts démarrent sans indicateur de modification et ne sont écrits dans le dossier des projets que lorsque tu cliques sur **Enregistrer** (**Ctrl + S**) ou **Enregistrer sous…** (**Ctrl + Maj + S**).

## Exporter et prévisualiser

1. Vérifie **Vérification du thème** dans la barre de titre pour confirmer que le thème est prêt.
2. Clique sur **Exporter** dans **Fichier** ou **Accueil** et choisis un dossier local, ou dépose le dossier sur ce bouton.
3. L’éditeur crée un sous-dossier portant le nom du projet (avec `-2`, `-3`, … si ce dossier existe déjà), ou `turing-design-…` si le projet n’est pas nommé. Le dossier contient `theme.yaml`, `background.png` et une copie `theme.turing-project` vérifiée par empreinte pour une réédition fidèle :
   - Les **formes vectorielles** de l’onglet **Dessin** sont intégrées dans `background.png` et omises de `theme.yaml`, tout en restant modifiables à la réouverture de `theme.turing-project`.
   - Les **calques d’images** sont exportés via `STATIC_IMAGES`, les **capteurs personnalisés** sous `STATS / CUSTOM`, et les **options avancées** (jauge radiale, courbe, barre, texte, intervalle, min/max) sont écrites directement dans `theme.yaml`.
4. Pour installer manuellement le thème, choisis le dossier `res/themes` de Turing Smart Screen Python comme destination ou copie le sous-dossier généré dedans. Pour le prévisualiser depuis le dossier du projet Python, remplace `mon-theme` par le nom réel du sous-dossier. [Guide des thèmes de Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py mon-theme
```

## Installer et tester directement dans Turing Smart Screen Python

Utilise **Fichier → Installer & Tester** pour déployer et tester ton thème en un clic :

1. Renseigne le **Dossier Turing Smart Screen Python** dans **Fichier → Paramètres**.
2. Clique sur **Installer & Tester** sous **Fichier**.
3. L’éditeur exporte le thème dans `res/themes/<nom>`. Les dossiers déjà gérés (marqués `.turing-screen-design-managed`) sont mis à jour en sécurité ; les dossiers non gérés portant le même nom sont préservés grâce au suffixe `-2`, `-3`, ….
4. Il met à jour `THEME:` dans `config.yaml` et redémarre automatiquement le service `systemd` détecté (système ou utilisateur) ou lance `theme-editor.py`. Une authentification administrateur via `pkexec` n’est demandée que si nécessaire.

## Si l’export est bloqué

Ouvre **Vérification du thème** dans la barre de titre pour consulter tous les problèmes en cours. Les éléments concernés sont mis en évidence sur le canevas pendant l’édition, et un clic sur un problème les sélectionne et les centre dans la vue.

- **Éléments qui se recouvrent**. Sépare les zones de texte ou de mesure signalées. Le rafraîchissement du moniteur utilise une zone distincte pour chaque élément.
- **Mesures en double**. L’export accepte un seul bloc par couple mesure et style. Choisis un autre style compatible pour la copie ou supprime-la.
- **Éléments hors de la zone visible**. Replace l’élément signalé dans la zone visible de l’écran (important pour les écrans ronds 2,1″/2,8″ et la zone de 1920 × 462 px du 9,2″ en paysage).
- **Canevas vide**. Ajoute au moins un fond ou un élément avant d’exporter.

Vérifie la résolution cible dans [Écrans et paramètres](Screens-FR).
