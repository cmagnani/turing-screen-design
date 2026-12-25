# Mesures, capteurs personnalisés et options avancées

[Accueil](Home) · [Premiers pas](Guide-FR) · [Projets et thèmes](Themes-FR) · [Écrans et paramètres](Screens-FR) · [English](Metrics-EN) · **Français** · [Deutsch](Metrics-DE) · [Español](Metrics-ES)

Turing Screen Design inclut **30 mesures intégrées** compatibles avec Turing Smart Screen Python 3.10.0, la gestion des **capteurs personnalisés (`CUSTOM`)** et des **Options avancées** propres à chaque type de bloc.

## Mesures intégrées (30)

Le tableau indique l’onglet du ruban, le chemin `STATS` exporté dans `theme.yaml` (et le champ texte par défaut le cas échéant), les styles compatibles et la disponibilité dans le scénario d’aperçu **Temps réel (Linux)** (lecture de `/proc`, `sysfs`/`hwmon`, du disque `/` et de l’horloge locale).

### CPU et GPU

| Groupe | Mesure | Chemin `STATS` | Styles compatibles | Temps réel (Linux) |
| --- | --- | --- | --- | --- |
| Processeur | **CPU** | `CPU / PERCENTAGE` | Valeur, Barre, Cercle, Courbe | Oui (`/proc/stat`) |
| Processeur | **Fréq. CPU** | `CPU / FREQUENCY` | Valeur, Barre, Courbe | Oui (`cpufreq` / `/proc/cpuinfo`) |
| Processeur | **Temp. CPU** | `CPU / TEMPERATURE` | Valeur, Barre, Cercle, Courbe | Oui (`hwmon` / `thermal_zone0`) |
| Processeur | **Vent. CPU** | `CPU / FAN_SPEED` | Valeur, Barre, Cercle, Courbe | Simulé |
| Carte graphique | **GPU** | `GPU / PERCENTAGE` | Valeur, Barre, Cercle, Courbe | Simulé |
| Carte graphique | **VRAM utilisée** | `GPU / MEMORY_USED` | Valeur | Simulé |
| Carte graphique | **VRAM %** | `GPU / MEMORY_PERCENT` | Valeur, Barre, Cercle, Courbe | Simulé |
| Carte graphique | **Temp. GPU** | `GPU / TEMPERATURE` | Valeur, Barre, Cercle, Courbe | Oui (`hwmon` : `amdgpu`/`nouveau`/`radeon`) |
| Carte graphique | **Vent. GPU** | `GPU / FAN_SPEED` | Valeur, Barre, Cercle, Courbe | Simulé |
| Carte graphique | **FPS GPU** | `GPU / FPS` | Valeur, Barre, Courbe | Simulé |

### Mémoire et disque

| Groupe | Mesure | Chemin `STATS` | Styles compatibles | Temps réel (Linux) |
| --- | --- | --- | --- | --- |
| Mémoire | **RAM** | `MEMORY / VIRTUAL` (`PERCENT_TEXT`) | Valeur, Barre, Cercle, Courbe | Oui (`/proc/meminfo`) |
| Mémoire | **RAM utilisée** | `MEMORY / VIRTUAL` (`USED`) | Valeur | Oui (`/proc/meminfo`) |
| Mémoire | **RAM libre** | `MEMORY / VIRTUAL` (`FREE`) | Valeur | Oui (`/proc/meminfo`) |
| Mémoire | **RAM totale** | `MEMORY / VIRTUAL` (`TOTAL`) | Valeur | Oui (`/proc/meminfo`) |
| Mémoire | **Swap %** | `MEMORY / SWAP` (`PERCENT_TEXT`) | Valeur, Barre, Cercle, Courbe | Oui (`/proc/meminfo`) |
| Mémoire | **Swap utilisé** | `MEMORY / SWAP` (`USED`) | Valeur | Oui (`/proc/meminfo`) |
| Mémoire | **Swap libre** | `MEMORY / SWAP` (`FREE`) | Valeur | Oui (`/proc/meminfo`) |
| Mémoire | **Swap total** | `MEMORY / SWAP` (`TOTAL`) | Valeur | Oui (`/proc/meminfo`) |
| Disque | **Disque %** | `DISK / USED` (`PERCENT_TEXT`) | Valeur, Barre, Cercle, Courbe | Oui (système `/`) |
| Disque | **Disque utilisé** | `DISK / USED` (`TEXT`) | Valeur | Oui (système `/`) |
| Disque | **Disque libre** | `DISK / FREE` (`TEXT`) | Valeur | Oui (système `/`) |
| Disque | **Disque total** | `DISK / TOTAL` (`TEXT`) | Valeur | Oui (système `/`) |

### Réseau

| Groupe | Mesure | Chemin `STATS` | Styles compatibles | Temps réel (Linux) |
| --- | --- | --- | --- | --- |
| Ethernet | **Ethernet ↓** | `NET / ETH / DOWNLOAD` | Valeur, Courbe | Oui (`/proc/net/dev`) |
| Ethernet | **Ethernet ↑** | `NET / ETH / UPLOAD` | Valeur, Courbe | Oui (`/proc/net/dev`) |
| Ethernet | **Ping** | `NET / PING` | Valeur, Courbe | Simulé |
| Wi-Fi | **Wi-Fi ↓** | `NET / WLO / DOWNLOAD` | Valeur, Courbe | Oui (`/proc/net/dev`) |
| Wi-Fi | **Wi-Fi ↑** | `NET / WLO / UPLOAD` | Valeur, Courbe | Oui (`/proc/net/dev`) |

### Date et heure

| Groupe | Mesure | Chemin `STATS` | Styles compatibles | Temps réel (Linux) |
| --- | --- | --- | --- | --- |
| Horloge | **Date** | `DATE / DAY` | Valeur | Oui (horloge locale) |
| Horloge | **Heure** | `DATE / HOUR` | Valeur | Oui (horloge locale) |
| Système | **Uptime** | `UPTIME / FORMATTED` | Valeur | Oui (`/proc/uptime`) |

## Capteurs personnalisés (`CUSTOM`)

Dans **Date et heure → Capteur personnalisé**, insère un bloc pour afficher une donnée fournie par un script personnalisé dans Turing Smart Screen Python.

- **Nom du capteur (CUSTOM)** : identifiant écrit sous `STATS / CUSTOM / <nom>` dans `theme.yaml`.
- **Exemple d’aperçu** : texte affiché sur le canevas pendant l’édition et l’aperçu.
- **Styles compatibles** : **Valeur**, **Barre**, **Cercle** et **Courbe**, avec les mêmes réglages de police, de couleur et d’options avancées que les mesures intégrées.
- Les capteurs personnalisés sont conservés fidèlement à l’import d’un `theme.yaml` existant et à la réouverture d’un `.turing-project`.

## Options avancées par type de bloc

Déplie **Options avancées** dans **Réglages du bloc** pour affiner le rendu et l’export YAML de chaque élément.

| Type de bloc | Option | Description |
| --- | --- | --- |
| Mesure (commun) | **Afficher l’unité** | Affiche ou masque l’unité (`%`, `°C`, `GHz`, …) |
| Mesure (commun) | **Intervalle (s)** | Fréquence de rafraîchissement écrite dans `INTERVAL` |
| Mesure (commun) | **Valeur min** / **Valeur max** | Bornes d’échelle personnalisées pour barres, jauges et courbes |
| Mesure (commun) | **Libellé de la mesure** | Remplace le libellé affiché avec la mesure |
| Mesure (commun) | **Couleur du libellé** | Couleur RVB dédiée au libellé |
| Mesure (commun) | **Fond du bloc** | Couleur de fond RVB propre au bloc |
| Barre | **Contour de la barre** | Active ou masque le contour de la barre de progression |
| Barre | **Couleur de piste** | Couleur RVB de la partie vide de la barre |
| Horloge / Date | **Format** | Chaîne de format personnalisée pour la date ou l’heure |
| Jauge radiale | **Angle début** / **Angle fin** | Angles de l’arc en degrés (ex. `135°` à `45°` pour une jauge de 270°) |
| Jauge radiale | **Sens horaire** | Sens de remplissage de l’arc |
| Jauge radiale | **Épaisseur d’arc** | Largeur du tracé de la jauge |
| Jauge radiale | **Afficher la valeur** | Affiche ou masque le texte central |
| Jauge radiale | **Afficher la piste** | Affiche ou masque l’anneau de fond |
| Courbe historique | **Points d’historique** | Nombre d’échantillons conservés (`HISTORY_SIZE`) |
| Courbe historique | **Échelle auto** | Adapte automatiquement l’axe vertical aux valeurs récentes |
| Courbe historique | **Épaisseur du tracé** | Épaisseur de la courbe (`LINE_WIDTH`) |
| Courbe historique | **Afficher les axes** / **Couleur des axes** | Active les axes et définit leur couleur RVB |
| Formes (onglet **Dessin**) | **Rempli** | Remplit la forme ou dessine uniquement son contour |
| Formes (onglet **Dessin**) | **Épaisseur (px)** | Épaisseur du contour ou de la ligne (**1 à 64 px**) |
| Formes (onglet **Dessin**) | **Opacité (%)** | Transparence de la forme (**0 à 100 %**) |
| Formes (onglet **Dessin**) | **Arrondi (px)** | Rayon des coins pour créer des cartes arrondies |

Consulte ensuite [Projets, import et export](Themes-FR) ou [Écrans et paramètres](Screens-FR).
