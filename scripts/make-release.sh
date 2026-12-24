#!/usr/bin/env bash
# scripts/make-release.sh — builds the release package in dist/ from the release
# binaries (run `cargo build --release` in v2/ first):
#   linchat-<version>-linux-x86_64.tar.gz  -> LinCastr/linchat
# While somebody still runs 1.0.0, also to LinCastr/linchat-releases: it is the
# only place that version looks at.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT/v2/target/release"
ICON="$ROOT/v2/cliente/assets/icone-256.png"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/v2/cliente/Cargo.toml" | head -1)"

# Oldest glibc promised in the README (Ubuntu 22.04, Debian 12). A newer symbol
# goes into v2/cliente/src/glibc.rs. Weak ones do not stop the app from opening.
for b in linchat linchat-audio; do
  newer="$(objdump -T "$BIN/$b" | awk '$2 != "w"' | grep -F '*UND*' | grep -oP '\(GLIBC_\K[0-9.]+(?=\) \S)' \
    | sort -V | awk -F. '$1 > 2 || $2 > 35' | tail -1)" || true
  [[ -z "$newer" ]] || { echo "$b needs glibc $newer" >&2; exit 1; }
done

pack() {
  tar -C "$ROOT/dist" --owner=0 --group=0 --numeric-owner -czf "$ROOT/dist/$1.tar.gz" "$1"
  ( cd "$ROOT/dist" && sha256sum "$1.tar.gz" > "$1.tar.gz.sha256" )
  echo "$ROOT/dist/$1.tar.gz"
}

NAME="linchat-${VERSION}-linux-x86_64"
STAGE="$ROOT/dist/$NAME"
rm -rf "$STAGE"; mkdir -p "$STAGE"
install -m 755 "$BIN/linchat" "$BIN/linchat-audio" "$STAGE/"
install -m 644 "$ROOT/linchat.desktop" "$ICON" "$STAGE/"
cat > "$STAGE/install.sh" <<'INNER'
#!/usr/bin/env bash
# Installs Linchat for the current user (~/.local) or, with --prefix, elsewhere.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${HOME}/.local"
[[ "${1:-}" == "--prefix" ]] && PREFIX="${2:?missing path}"
install -D -m 755 "$HERE/linchat" "$PREFIX/bin/linchat"
install -D -m 755 "$HERE/linchat-audio" "$PREFIX/bin/linchat-audio"
install -D -m 644 "$HERE/icone-256.png" "$PREFIX/share/icons/hicolor/256x256/apps/linchat.png"
sed "s|^Exec=.*|Exec=$PREFIX/bin/linchat %u|" "$HERE/linchat.desktop" \
  | install -D -m 644 /dev/stdin "$PREFIX/share/applications/linchat.desktop"
# Lincast Chat is the old name of this app.
rm -f "$PREFIX/bin/lincast-chat" "$PREFIX/bin/concord-audio" \
  "$PREFIX/share/applications/lincast-chat.desktop" \
  "$PREFIX/share/icons/hicolor/256x256/apps/lincast-chat.png"
echo "Installed to $PREFIX. Close and reopen the app if it was running."
INNER
chmod +x "$STAGE/install.sh"
pack "$NAME"
