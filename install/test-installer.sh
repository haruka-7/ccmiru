#!/bin/sh
# Tests de ccmiru-installer.sh : l'installeur est lancé sur une fausse release
# locale (CCMIRU_DOWNLOAD_URL=file://…), dans un HOME temporaire.
#   sh install/test-installer.sh
set -eu

here=$(cd "$(dirname "$0")" && pwd)
installer="$here/ccmiru-installer.sh"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

case "$(uname -s)-$(uname -m)" in
Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
Darwin-x86_64) target=x86_64-apple-darwin ;;
Darwin-arm64) target=aarch64-apple-darwin ;;
*)
    echo "unsupported test host: $(uname -s) $(uname -m)" >&2
    exit 1
    ;;
esac
archive="ccmiru-$target.tar.gz"
rel="$T/release"

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi
}

# Fausse release dont le binaire affiche « ccmiru 9.9.9 ».
make_release() {
    rm -rf "$rel"
    mkdir -p "$rel/pkg"
    printf '#!/bin/sh\necho "ccmiru 9.9.9"\n' >"$rel/pkg/ccmiru"
    chmod 755 "$rel/pkg/ccmiru"
    for f in README.md LICENSE CHANGELOG.md; do
        echo "$f" >"$rel/pkg/$f"
    done
    (cd "$rel/pkg" && tar -czf "../$archive" ccmiru README.md LICENSE CHANGELOG.md)
    (cd "$rel" && sha256 "$archive" >"$archive.sha256")
}

# Ancien binaire qui affiche « ccmiru 0.0.1 ».
old_binary() {
    mkdir -p "$1"
    printf '#!/bin/sh\necho "ccmiru 0.0.1"\n' >"$1/ccmiru"
    chmod 755 "$1/ccmiru"
}

# Lance l'installeur dans un environnement vide ; les arguments sont des
# affectations VAR=valeur (les dernières l'emportent). Sortie dans $T/out.
run() {
    rm -rf "${T:?}/home"
    mkdir -p "$T/home"
    env -i HOME="$T/home" PATH="$PATH" CCMIRU_DOWNLOAD_URL="file://$rel" "$@" \
        sh "$installer" >"$T/out" 2>&1
}

fail() {
    echo "FAIL $1" >&2
    sed 's/^/    /' "$T/out" >&2
    exit 1
}
ok() { echo "ok $1"; }

version_is() { [ "$("$1" --version)" = "ccmiru $2" ]; }

make_release

t=installs_into_install_dir
run CCMIRU_INSTALL_DIR="$T/bin" || fail $t
version_is "$T/bin/ccmiru" 9.9.9 || fail $t
ok $t

t=creates_missing_dir
run CCMIRU_INSTALL_DIR="$T/a/b/c" || fail $t
version_is "$T/a/b/c/ccmiru" 9.9.9 || fail $t
ok $t

t=installs_into_dir_with_spaces
run CCMIRU_INSTALL_DIR="$T/with space/bin" || fail $t
version_is "$T/with space/bin/ccmiru" 9.9.9 || fail $t
ok $t

t=respects_xdg_bin_home
run XDG_BIN_HOME="$T/xdg" XDG_DATA_HOME="$T/data/share" || fail $t
version_is "$T/xdg/ccmiru" 9.9.9 || fail $t
ok $t

t=respects_xdg_data_home
run XDG_DATA_HOME="$T/data/share" || fail $t
version_is "$T/data/bin/ccmiru" 9.9.9 || fail $t
ok $t

t=defaults_to_local_bin
run || fail $t
version_is "$T/home/.local/bin/ccmiru" 9.9.9 || fail $t
ok $t

t=prints_path_hint
run CCMIRU_INSTALL_DIR="$T/hint" || fail $t
grep -q 'export PATH=' "$T/out" || fail $t
ok $t

t=rejects_bad_checksum
printf '%064d  %s\n' 0 "$archive" >"$rel/$archive.sha256"
if run CCMIRU_INSTALL_DIR="$T/bad"; then fail $t; fi
[ ! -e "$T/bad/ccmiru" ] || fail $t
make_release
ok $t

t=missing_asset_keeps_old_binary
old_binary "$T/keep"
rm "$rel/$archive"
if run CCMIRU_INSTALL_DIR="$T/keep"; then fail $t; fi
version_is "$T/keep/ccmiru" 0.0.1 || fail $t
make_release
ok $t

t=replaces_existing_binary
old_binary "$T/upd"
run CCMIRU_INSTALL_DIR="$T/upd" || fail $t
version_is "$T/upd/ccmiru" 9.9.9 || fail $t
[ "$(ls -A "$T/upd")" = ccmiru ] || fail $t
ok $t

t=extracts_dot_prefixed_archive
(cd "$rel/pkg" && tar -czf "../$archive" .)
(cd "$rel" && sha256 "$archive" >"$archive.sha256")
run CCMIRU_INSTALL_DIR="$T/dot" || fail $t
version_is "$T/dot/ccmiru" 9.9.9 || fail $t
make_release
ok $t

t=rejects_unsupported_platform
mkdir -p "$T/fakebin"
printf '#!/bin/sh\ncase "$1" in -m) echo amd64 ;; *) echo FreeBSD ;; esac\n' >"$T/fakebin/uname"
chmod 755 "$T/fakebin/uname"
if run CCMIRU_INSTALL_DIR="$T/bsd" PATH="$T/fakebin:$PATH"; then fail $t; fi
grep -qi unsupported "$T/out" || fail $t
[ ! -e "$T/bsd/ccmiru" ] || fail $t
ok $t

echo "all installer tests passed"
