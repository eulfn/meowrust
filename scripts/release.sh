#!/usr/bin/env bash
# Build a release meow-shell, strip a copy of the binary, and pack a single-user Linux tarball.
# dist/ is generated and gitignored; the cargo artifact under target/ is never modified.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$SCRIPT_DIR/.." && pwd)
cd "$ROOT"

TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
BIN=$TARGET_DIR/release/meow-shell
DIST=$ROOT/dist

say() { echo "release: $*" >&2; }
fail() { say "FAIL $*"; exit 1; }

command -v strip >/dev/null 2>&1 || fail "strip is not on PATH"

# A tag, or the abbreviated commit; --dirty keeps a working tree from masquerading as a release.
describe=$(git describe --always --dirty 2>/dev/null || echo unknown)
describe=$(printf '%s' "$describe" | tr -c 'A-Za-z0-9._-' '_')
name="meowrust-$describe-linux-x86_64"

# The TLS trust decision this binary carries (D166): Mozilla's root list as the `webpki-roots` crate
# froze it, compiled in, moved only by a Cargo.lock bump. A release says which one it ships.
roots=$(sed -n '/^name = "webpki-roots"$/,/^$/ { s/^version = "\(.*\)"$/\1/p }' Cargo.lock | head -1)
[ -n "$roots" ] || fail "no webpki-roots entry in Cargo.lock"
say "webpki-roots $roots"

started=$(date +%s)
cargo build --release -p meow-shell || fail "cargo build --release -p meow-shell"
built=$(date +%s)
[ -x "$BIN" ] || fail "no executable at $BIN after the build"
say "release build: $((built - started)) s"

stage=$(mktemp -d /tmp/meowrust-release.XXXXXX)
trap 'rm -rf "$stage"' EXIT

cp "$BIN" "$stage/meow-shell"
strip "$stage/meow-shell"
cp README.md "$stage/README.md"
cp docs/LICENSE "$stage/LICENSE"
cat > "$stage/meowrust.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=meowrust
Comment=A small web browser
Exec=meow-shell %u
Icon=meow-shell
Terminal=false
Categories=Network;WebBrowser;
MimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;
DESKTOP

mkdir -p "$DIST"
tarball="$DIST/$name.tar.gz"
tar -czf "$tarball" -C "$stage" meow-shell README.md LICENSE meowrust.desktop \
    || fail "cannot write $tarball"

binary_bytes=$(stat -c %s "$stage/meow-shell")
archive_bytes=$(stat -c %s "$tarball")
say "binary: $binary_bytes bytes (stripped)"
say "tarball: $archive_bytes bytes"
printf '%s\n' "$tarball"
