#!/bin/sh
# Installe la dernière version de ccmiru (Linux et macOS).
#   curl --proto =https --tlsv1.2 -LsSf https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.sh | sh
#
# Dossier d'installation : $CCMIRU_INSTALL_DIR, sinon $XDG_BIN_HOME,
# sinon $XDG_DATA_HOME/../bin, sinon ~/.local/bin. Le PATH n'est pas modifié.
set -eu

BASE_URL=${CCMIRU_DOWNLOAD_URL:-https://github.com/haruka-7/ccmiru/releases/latest/download}

die() {
    echo "ccmiru-installer: $*" >&2
    exit 1
}

case "$(uname -s)-$(uname -m)" in
Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
Darwin-x86_64) target=x86_64-apple-darwin ;;
Darwin-arm64) target=aarch64-apple-darwin ;;
*) die "unsupported platform: $(uname -s) $(uname -m)" ;;
esac

if [ -n "${CCMIRU_INSTALL_DIR:-}" ]; then
    dir=$CCMIRU_INSTALL_DIR
elif [ -n "${XDG_BIN_HOME:-}" ]; then
    dir=$XDG_BIN_HOME
elif [ -n "${XDG_DATA_HOME:-}" ]; then
    dir=$XDG_DATA_HOME/../bin
else
    [ -n "${HOME:-}" ] || die "HOME is not set"
    dir=$HOME/.local/bin
fi

command -v curl >/dev/null 2>&1 || die "curl is required"

archive="ccmiru-$target.tar.gz"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

fetch() {
    case "$BASE_URL" in
    https://*) curl --proto =https --tlsv1.2 -fsSL -o "$tmp/$1" "$BASE_URL/$1" ;;
    *) curl -fsSL -o "$tmp/$1" "$BASE_URL/$1" ;;
    esac || die "cannot download $BASE_URL/$1"
}

echo "Downloading $archive"
fetch "$archive"
fetch "$archive.sha256"

echo "Verifying checksum"
if command -v sha256sum >/dev/null 2>&1; then
    (cd "$tmp" && sha256sum -c "$archive.sha256" >/dev/null 2>&1) || die "checksum mismatch for $archive"
elif command -v shasum >/dev/null 2>&1; then
    (cd "$tmp" && shasum -a 256 -c "$archive.sha256" >/dev/null 2>&1) || die "checksum mismatch for $archive"
else
    die "sha256sum or shasum is required"
fi

tar -xzf "$tmp/$archive" -C "$tmp" ccmiru || die "cannot extract $archive"

mkdir -p "$dir" || die "cannot create $dir"
# Copie puis renommage : le remplacement est atomique, même si ccmiru tourne.
cp "$tmp/ccmiru" "$dir/.ccmiru.tmp.$$" || die "cannot write in $dir"
chmod 755 "$dir/.ccmiru.tmp.$$"
mv -f "$dir/.ccmiru.tmp.$$" "$dir/ccmiru" || die "cannot install $dir/ccmiru"

echo "Installed $("$dir/ccmiru" --version) in $dir/ccmiru"
case ":$PATH:" in
*":$dir:"*) ;;
*)
    echo
    echo "$dir is not in your PATH. Add this line to your shell profile:"
    echo "    export PATH=\"$dir:\$PATH\""
    ;;
esac
