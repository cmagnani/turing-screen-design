# Paquets Linux

Les fichiers prêts à distribuer se trouvent dans `dist/`. Ils utilisent le même binaire Linux x86-64, compilé sur Ubuntu 22.04 avec glibc 2.35 et GTK 4.6. Choisis le format correspondant à ton gestionnaire de paquets.

| Système | Fichier | Installation |
| --- | --- | --- |
| Debian, Ubuntu, Linux Mint et dérivées | `.deb` | `sudo apt install ./turing-screen-design_0.4.0-1_amd64.deb` |
| Fedora | `.rpm` | `sudo dnf install ./turing-screen-design-0.4.0-1.x86_64.rpm` |
| openSUSE | `.rpm` | `sudo zypper install ./turing-screen-design-0.4.0-1.x86_64.rpm` |
| Arch Linux, Manjaro et dérivées | `.pkg.tar.zst` | `sudo pacman -U ./turing-screen-design-0.4.0-1-x86_64.pkg.tar.zst` |
| Autres distributions x86-64 avec des bibliothèques compatibles | `.tgz` | Extrais l’archive et lance `./usr/bin/turing-screen-design` depuis le dossier extrait. |

Les paquets installent une entrée **Turing Screen Design** dans le menu des applications. L’archive inclut un fichier `INSTALL.md` pour lancer le binaire sans installation système. Pour publier une version sur GitHub, joins les quatre fichiers et `SHA256SUMS` à la release.

Place-toi dans le dossier contenant les fichiers téléchargés pour en vérifier l’intégrité.

```sh
sha256sum -c SHA256SUMS
```

## Reconstruire les paquets

Compile le binaire dans un environnement Ubuntu 22.04 x86-64 avec Rust, un compilateur C, `pkg-config`, `libgtk-4-dev` et `dpkg-dev`. Cela évite de relever la version minimale requise de glibc en reconstruisant sur une distribution plus récente.

Depuis la racine du dépôt dans cet environnement, exécute les commandes suivantes pour obtenir le binaire et les dépendances Debian calculées à partir de ses symboles.

```sh
cargo build --release --locked
release_dir=$(mktemp -d)
install -m 755 target/release/turing-screen-design "$release_dir/"
strip --strip-unneeded "$release_dir/turing-screen-design"
mkdir "$release_dir/debian"
cp packaging/debian-control "$release_dir/debian/control"
(
    cd "$release_dir"
    dpkg-shlibdeps -O -e./turing-screen-design > debian-dependencies
)
```

Sur une machine disposant de `dpkg-deb`, `rpmbuild`, `makepkg` et `desktop-file-validate`, lance ensuite cette commande depuis le dépôt. Si tu as utilisé un conteneur pour compiler, récupère d’abord le binaire et le fichier `debian-dependencies`.

```sh
packaging/package-linux.sh "$release_dir/turing-screen-design" "$release_dir/debian-dependencies"
```

## Publier sur AUR (Arch Linux)

Le script `packaging/publish-aur.sh` génère `PKGBUILD` et `.SRCINFO`, vérifie les empreintes SHA-256 et pousse les paquets sur la branche `master` d’AUR :

- `turing-screen-design` : compilé depuis les sources Rust via Cargo (architectures `x86_64` et `aarch64`).
- `turing-screen-design-bin` : binaire précompilé `turing-screen-design-X.Y.Z-linux-x86_64.tgz` issu de la release GitHub (`x86_64`).

### Prérequis

- Le tag Git `vX.Y.Z` et la release GitHub (contenant `turing-screen-design-X.Y.Z-linux-x86_64.tgz`) doivent déjà être publiés.
- Un compte AUR avec une clé SSH publique enregistrée et configurée dans `~/.ssh/config` (ou passée via `--ssh-key ~/.ssh/aur`) :

```sshconfig
Host aur.archlinux.org
    IdentityFile ~/.ssh/aur
    User aur
```

### Exemples d’utilisation

Prévisualiser les fichiers générés et tester la compilation localement sans pousser vers AUR :

```sh
packaging/publish-aur.sh --dry-run --test-build --output-dir /tmp/aur-preview
```

Publier les deux paquets (`turing-screen-design` et `turing-screen-design-bin`) :

```sh
packaging/publish-aur.sh
```

Publier une seule variante ou incrémenter `pkgrel` :

```sh
packaging/publish-aur.sh --variant bin --pkgrel 2
```
