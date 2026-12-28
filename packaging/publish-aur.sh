#!/usr/bin/env bash
set -euo pipefail

base_name=turing-screen-design
root=$(cd -- "$(dirname -- "$0")/.." && pwd)

variant=both
version=""
pkgrel=1
maintainer="${AUR_MAINTAINER:-}"
repo=""
source_sha256=""
bin_sha256=""
output_dir=""
test_build=false
dry_run=false
ssh_key="${AUR_SSH_KEY:-}"
commit_message=""
assume_yes=false

usage() {
    cat <<'EOF'
Usage: packaging/publish-aur.sh [options]

Génère et soumet les paquets AUR Arch Linux pour turing-screen-design
(compilation depuis les sources Rust/Cargo) et/ou turing-screen-design-bin
(binaire précompilé issu de la release GitHub).

Options :
  --variant <source|bin|both>  Variante(s) AUR cible(s) (défaut : both)
  --version <X.Y.Z>            Version à publier (défaut : Cargo.toml)
  --pkgrel <N>                 Numéro pkgrel Arch (défaut : 1)
  --maintainer "Nom <mail>"    Ligne Maintainer (défaut : $AUR_MAINTAINER ou git config)
  --repo <owner/name>          Dépôt GitHub (défaut : remote origin ou cmagnani/turing-screen-design)
  --source-sha256 <hex>        Empreinte SHA-256 du tarball source v<version>.tar.gz
  --bin-sha256 <hex>           Empreinte SHA-256 du binaire linux-x86_64.tgz
  --output-dir <dir>           Copie <pkgname>/{PKGBUILD,.SRCINFO} dans ce dossier
  --test-build                 Exécute une construction makepkg propre en dossier temporaire
  --dry-run                    Génère (et teste si demandé) sans contacter AUR ni pousser
  --ssh-key <path>             Clé SSH privée pour AUR (défaut : $AUR_SSH_KEY)
  --commit-message <msg>       Message de commit Git personnalisé
  -y, --yes                    N'affiche pas de confirmation avant git push
  -h, --help                   Affiche cette aide

Exemples :
  packaging/publish-aur.sh --dry-run --test-build --output-dir /tmp/aur-preview
  packaging/publish-aur.sh
  packaging/publish-aur.sh --variant bin --pkgrel 2
  packaging/publish-aur.sh --ssh-key ~/.ssh/aur --yes
EOF
}

die() {
    printf 'Erreur : %s\n' "$*" >&2
    exit 1
}

require_cmd() {
    local cmd="$1"
    command -v "$cmd" >/dev/null 2>&1 || die "Commande requise introuvable : $cmd"
}

require_arg() {
    local opt="$1"
    if [[ $# -lt 2 || -z "${2:-}" ]]; then
        die "L'option $opt nécessite une valeur."
    fi
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --variant)
            require_arg "$@"
            variant="$2"
            shift 2
            ;;
        --version)
            require_arg "$@"
            version="$2"
            shift 2
            ;;
        --pkgrel)
            require_arg "$@"
            pkgrel="$2"
            shift 2
            ;;
        --maintainer)
            require_arg "$@"
            maintainer="$2"
            shift 2
            ;;
        --repo)
            require_arg "$@"
            repo="$2"
            shift 2
            ;;
        --source-sha256)
            require_arg "$@"
            source_sha256="$2"
            shift 2
            ;;
        --bin-sha256)
            require_arg "$@"
            bin_sha256="$2"
            shift 2
            ;;
        --output-dir)
            require_arg "$@"
            output_dir="$2"
            shift 2
            ;;
        --test-build)
            test_build=true
            shift
            ;;
        --dry-run)
            dry_run=true
            shift
            ;;
        --ssh-key)
            require_arg "$@"
            ssh_key="$2"
            shift 2
            ;;
        --commit-message)
            require_arg "$@"
            commit_message="$2"
            shift 2
            ;;
        -y|--yes)
            assume_yes=true
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "Option inconnue : $1 (utilisez --help pour l'aide)"
            ;;
    esac
done

case "$variant" in
    source) variants=('source') ;;
    bin)    variants=('bin') ;;
    both)   variants=('source' 'bin') ;;
    *)      die "Variante invalide : '$variant' (attendu : source, bin ou both)." ;;
esac

if [[ -z "$version" ]]; then
    version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' "$root/Cargo.toml")
fi
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    die "Version invalide : '$version' (format attendu : major.minor.patch)."
fi

if [[ ! "$pkgrel" =~ ^[1-9][0-9]*$ ]]; then
    die "pkgrel invalide : '$pkgrel' (entier >= 1 attendu)."
fi

if [[ -z "$maintainer" ]]; then
    git_name=$(git -C "$root" config user.name || true)
    git_email=$(git -C "$root" config user.email || true)
    if [[ -n "$git_name" && -n "$git_email" ]]; then
        maintainer="$git_name <$git_email>"
    fi
fi
if [[ -z "$maintainer" ]]; then
    die "Mainteneur non défini. Utilisez --maintainer \"Nom <mail>\", AUR_MAINTAINER ou configurez git user.name/user.email."
fi
if [[ "$maintainer" == *$'\n'* || "$maintainer" == *$'\r'* ]]; then
    die "La valeur --maintainer ne doit pas contenir de retour à la ligne."
fi

if [[ -z "$repo" ]]; then
    origin_url=$(git -C "$root" remote get-url origin 2>/dev/null || true)
    if [[ -n "$origin_url" ]]; then
        repo="$origin_url"
        repo="${repo#https://github.com/}"
        repo="${repo#http://github.com/}"
        repo="${repo#git@github.com:}"
        repo="${repo#ssh://git@github.com/}"
        repo="${repo%.git}"
    fi
    if [[ -z "$repo" || ! "$repo" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]]; then
        repo="cmagnani/turing-screen-design"
    fi
fi
if [[ ! "$repo" =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]]; then
    die "Dépôt GitHub invalide : '$repo' (format attendu : owner/name)."
fi

if [[ -n "$ssh_key" ]]; then
    [[ -f "$ssh_key" ]] || die "Clé SSH introuvable : $ssh_key"
    printf -v quoted_key '%q' "$ssh_key"
    export GIT_SSH_COMMAND="ssh -i $quoted_key -o IdentitiesOnly=yes"
fi

# Vérification des outils requis
require_cmd makepkg
require_cmd git
require_cmd sha256sum

need_curl=false
for v in "${variants[@]}"; do
    if [[ "$v" == source && -z "$source_sha256" ]]; then
        need_curl=true
    elif [[ "$v" == bin && -z "$bin_sha256" ]]; then
        need_curl=true
    fi
done
if $need_curl; then
    require_cmd curl
fi
if ! $dry_run; then
    require_cmd ssh
fi

validate_sha256() {
    local label="$1"
    local value="$2"
    if [[ ! "$value" =~ ^[0-9a-fA-F]{64}$ ]]; then
        die "Empreinte SHA-256 invalide pour $label : '$value' (64 caractères hexadécimaux attendus)."
    fi
    printf '%s' "${value,,}"
}

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

fetch_sha256() {
    local kind="$1"
    local url="$2"
    local override="$3"
    local tmp_file="$work/download-${kind}"

    if [[ -n "$override" ]]; then
        validate_sha256 "$kind" "$override"
        return 0
    fi

    printf 'Téléchargement de %s pour calcul SHA-256...\n' "$url" >&2
    if ! curl -fSL --retry 3 --output "$tmp_file" "$url"; then
        die "Impossible de télécharger $url. Vérifiez que le tag v${version} et la release GitHub associée sont bien publiés."
    fi

    local digest
    digest=$(sha256sum -- "$tmp_file" | cut -d ' ' -f1)
    digest="${digest,,}"

    if [[ "$kind" == bin && -f "$root/dist/SHA256SUMS" ]]; then
        local asset="${base_name}-${version}-linux-x86_64.tgz"
        local local_digest
        local_digest=$(awk -v f="$asset" '$2 == f || $2 == "*" f { print tolower($1); exit }' "$root/dist/SHA256SUMS")
        if [[ -n "$local_digest" && "$local_digest" != "$digest" ]]; then
            die "Divergence SHA-256 pour $asset : GitHub=$digest vs dist/SHA256SUMS=$local_digest"
        fi
    fi

    printf '%s' "$digest"
}

write_source_pkgbuild() {
    local dest="$1"
    local digest="$2"
    {
        printf '# Maintainer: %s\n' "$maintainer"
        printf 'pkgname=%s\n' "$base_name"
        printf 'pkgver=%s\n' "$version"
        printf 'pkgrel=%s\n' "$pkgrel"
        printf "pkgdesc='Drag-and-drop theme editor for Turing Smart Screen Python'\n"
        printf "arch=('x86_64' 'aarch64')\n"
        printf "url='https://github.com/%s'\n" "$repo"
        printf "license=('LicenseRef-Unspecified')\n"
        printf "depends=('cairo' 'gcc-libs' 'gdk-pixbuf2' 'glib2' 'glibc' 'gtk4' 'pango')\n"
        printf "makedepends=('cargo')\n"
        printf "options=('!lto')\n"
        cat <<'EOF'
source=("$pkgname-$pkgver.tar.gz::$url/archive/refs/tags/v$pkgver.tar.gz")
EOF
        printf "sha256sums=('%s')\n\n" "$digest"
        cat <<'EOF'
prepare() {
    cd "$pkgname-$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    cargo fetch --locked --target "$(rustc --print host-tuple)"
}

build() {
    cd "$pkgname-$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    export CARGO_TARGET_DIR=target
    cargo build --frozen --release --all-features
}

check() {
    cd "$pkgname-$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    export CARGO_TARGET_DIR=target
    cargo test --frozen --all-features
}

package() {
    cd "$pkgname-$pkgver"
    install -Dm755 "target/release/$pkgname" "$pkgdir/usr/bin/$pkgname"
    install -Dm644 "packaging/io.github.turingscreendesign.Editor.desktop" \
        "$pkgdir/usr/share/applications/io.github.turingscreendesign.Editor.desktop"
    install -Dm644 -t "$pkgdir/usr/share/doc/$pkgname" README*.md
}
EOF
    } > "$dest"
}

write_bin_pkgbuild() {
    local dest="$1"
    local digest="$2"
    {
        printf '# Maintainer: %s\n' "$maintainer"
        printf '_pkgname=%s\n' "$base_name"
        cat <<'EOF'
pkgname="${_pkgname}-bin"
EOF
        printf 'pkgver=%s\n' "$version"
        printf 'pkgrel=%s\n' "$pkgrel"
        printf "pkgdesc='Drag-and-drop theme editor for Turing Smart Screen Python (prebuilt binary)'\n"
        printf "arch=('x86_64')\n"
        printf "url='https://github.com/%s'\n" "$repo"
        printf "license=('LicenseRef-Unspecified')\n"
        printf "depends=('cairo' 'gcc-libs' 'gdk-pixbuf2' 'glib2' 'glibc' 'gtk4' 'pango')\n"
        cat <<'EOF'
provides=("$_pkgname")
conflicts=("$_pkgname")
options=('!strip' '!debug')
source=("$url/releases/download/v$pkgver/${_pkgname}-${pkgver}-linux-x86_64.tgz")
EOF
        printf "sha256sums=('%s')\n\n" "$digest"
        cat <<'EOF'
package() {
    cp -a --no-preserve=ownership -- "$srcdir/${_pkgname}-${pkgver}-linux-x86_64/usr" "$pkgdir/"
}
EOF
    } > "$dest"
}

verify_srcinfo() {
    local pkg_dir="$1"
    local pkgname="$2"
    local srcinfo="$pkg_dir/.SRCINFO"

    (cd -- "$pkg_dir" && makepkg --printsrcinfo > .SRCINFO)
    [[ -s "$srcinfo" ]] || die ".SRCINFO vide pour $pkgname"
    grep -Fxq "pkgbase = $pkgname" "$srcinfo" || die ".SRCINFO invalide pour $pkgname (pkgbase manquant)"
    grep -Fxq $'\tpkgver = '"$version" "$srcinfo" || die ".SRCINFO invalide pour $pkgname (pkgver attendu : $version)"
    grep -Fxq $'\tpkgrel = '"$pkgrel" "$srcinfo" || die ".SRCINFO invalide pour $pkgname (pkgrel attendu : $pkgrel)"

    if command -v namcap >/dev/null 2>&1; then
        printf 'Vérification namcap sur %s/PKGBUILD...\n' "$pkgname"
        namcap "$pkg_dir/PKGBUILD" || true
    fi
}

run_test_build() {
    local pkg_dir="$1"
    local pkgname="$2"
    local build_root="$work/build-${pkgname}"

    mkdir -p -- "$build_root/out" "$build_root/srcdest" "$build_root/build"
    cp -- "$pkg_dir/PKGBUILD" "$build_root/PKGBUILD"
    printf 'Construction de test isolée pour %s...\n' "$pkgname"
    (
        cd -- "$build_root"
        export PKGDEST="$build_root/out"
        export SRCDEST="$build_root/srcdest"
        export BUILDDIR="$build_root/build"
        makepkg --syncdeps --clean --nocolor
    )
    if command -v namcap >/dev/null 2>&1; then
        for pkg_file in "$build_root/out"/*.pkg.tar.*; do
            [[ -f "$pkg_file" ]] || continue
            printf 'Vérification namcap sur %s...\n' "$(basename -- "$pkg_file")"
            namcap "$pkg_file" || true
        done
    fi
}

publish_package() {
    local pkg_dir="$1"
    local pkgname="$2"
    local aur_url="ssh://aur@aur.archlinux.org/${pkgname}.git"
    local aur_dir="$work/aur-${pkgname}"

    printf 'Clonage du dépôt AUR %s...\n' "$aur_url"
    git clone -- "$aur_url" "$aur_dir"

    local default_msg
    if ! git -C "$aur_dir" rev-parse --verify HEAD >/dev/null 2>&1; then
        git -C "$aur_dir" checkout -B master
        default_msg="Initial upload: ${pkgname} ${version}-${pkgrel}"
    else
        git -C "$aur_dir" checkout -B master origin/master
        default_msg="Update to ${version}-${pkgrel}"
    fi

    cp -- "$pkg_dir/PKGBUILD" "$pkg_dir/.SRCINFO" "$aur_dir/"
    git -C "$aur_dir" add -- PKGBUILD .SRCINFO

    if git -C "$aur_dir" diff --cached --quiet; then
        printf '%s est déjà à jour sur AUR (%s-%s).\n' "$pkgname" "$version" "$pkgrel"
        return 0
    fi

    printf '\n=== Changements prêts pour %s (%s-%s) ===\n' "$pkgname" "$version" "$pkgrel"
    git -C "$aur_dir" status --short
    git -C "$aur_dir" diff --cached

    if ! $assume_yes; then
        local reply=""
        if [[ -r /dev/tty ]]; then
            printf 'Pousser %s %s-%s vers AUR ? [o/N] ' "$pkgname" "$version" "$pkgrel" > /dev/tty
            IFS= read -r reply < /dev/tty || true
        else
            printf 'Pousser %s %s-%s vers AUR ? [o/N] ' "$pkgname" "$version" "$pkgrel"
            IFS= read -r reply || true
        fi
        case "$reply" in
            o|O|y|Y|oui|OUI|yes|YES) ;;
            *)
                printf 'Publication annulée pour %s.\n' "$pkgname"
                return 0
                ;;
        esac
    fi

    local msg="${commit_message:-$default_msg}"
    git -C "$aur_dir" commit -m "$msg"
    git -C "$aur_dir" push -u origin master
    printf 'Publié avec succès : https://aur.archlinux.org/packages/%s\n' "$pkgname"
}

if [[ -n "$output_dir" ]]; then
    mkdir -p -- "$output_dir"
fi

for v in "${variants[@]}"; do
    if [[ "$v" == source ]]; then
        pkgname="$base_name"
        src_url="https://github.com/${repo}/archive/refs/tags/v${version}.tar.gz"
        digest=$(fetch_sha256 source "$src_url" "$source_sha256")
        pkg_dir="$work/pkg-${pkgname}"
        mkdir -p -- "$pkg_dir"
        write_source_pkgbuild "$pkg_dir/PKGBUILD" "$digest"
    else
        pkgname="${base_name}-bin"
        bin_url="https://github.com/${repo}/releases/download/v${version}/${base_name}-${version}-linux-x86_64.tgz"
        digest=$(fetch_sha256 bin "$bin_url" "$bin_sha256")
        pkg_dir="$work/pkg-${pkgname}"
        mkdir -p -- "$pkg_dir"
        write_bin_pkgbuild "$pkg_dir/PKGBUILD" "$digest"
    fi

    verify_srcinfo "$pkg_dir" "$pkgname"
    printf 'Généré : %s (%s-%s, sha256=%s)\n' "$pkgname" "$version" "$pkgrel" "$digest"

    if [[ -n "$output_dir" ]]; then
        mkdir -p -- "$output_dir/$pkgname"
        cp -- "$pkg_dir/PKGBUILD" "$pkg_dir/.SRCINFO" "$output_dir/$pkgname/"
        printf 'Copié dans : %s/%s/{PKGBUILD,.SRCINFO}\n' "$output_dir" "$pkgname"
    fi

    if $test_build; then
        run_test_build "$pkg_dir" "$pkgname"
    fi

    if $dry_run; then
        printf 'Mode simulation (--dry-run) : aucun push effectué pour %s.\n' "$pkgname"
    else
        publish_package "$pkg_dir" "$pkgname"
    fi
done
