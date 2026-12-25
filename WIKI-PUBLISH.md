# Publier le wiki sur GitHub

Les pages à publier se trouvent dans [le dossier `wiki/`](wiki/). `Home.md` est l’accueil multilingue et `_Sidebar.md` fournit la navigation. Les liens entre pages utilisent les noms du wiki sans l’extension `.md`. [Documentation de la barre latérale GitHub](https://docs.github.com/fr/communities/documenting-your-project-with-wikis/creating-a-footer-or-sidebar-for-your-wiki)

## Préparer le dépôt GitHub

1. Dans les paramètres du dépôt GitHub de l’application, active **Wikis** si nécessaire.
2. Ouvre l’onglet **Wiki**. Pour un wiki neuf, crée sa première page pour que GitHub initialise son dépôt séparé.
3. Récupère l’URL de clonage du wiki, qui se termine par `.wiki.git`. [Documentation GitHub sur le clonage d’un wiki](https://docs.github.com/fr/communities/documenting-your-project-with-wikis/adding-or-editing-wiki-pages)

## Copier et publier les pages

Depuis la racine du dépôt local de l’application, remplace `COMPTE/DEPOT` par le propriétaire et le nom du dépôt GitHub.

```sh
git clone https://github.com/COMPTE/DEPOT.wiki.git ../turing-screen-design-wiki &&
  cp -i wiki/*.md ../turing-screen-design-wiki/ &&
  mkdir -p ../turing-screen-design-wiki/images &&
  cp -i wiki/images/*.png ../turing-screen-design-wiki/images/
```

`cp -i` demande confirmation si un fichier existe déjà. Vérifie notamment l’accueil et la barre latérale si le wiki contient déjà de la documentation.

```sh
cd ../turing-screen-design-wiki
git status --short
git add -- Home.md _Sidebar.md Guide-*.md Metrics-*.md Themes-*.md Screens-*.md images/*.png
git diff --cached --stat
```

Une fois les changements vérifiés, publie-les sur la branche par défaut du wiki, puis ouvre l’onglet **Wiki** pour vérifier l’accueil et la navigation dans les quatre langues. [Documentation GitHub sur la modification locale](https://docs.github.com/fr/communities/documenting-your-project-with-wikis/adding-or-editing-wiki-pages)

```sh
git commit -m "Add multilingual project wiki"
git push
```
