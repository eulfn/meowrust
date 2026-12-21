# Installing a release tarball (one user, no root)

`scripts/release.sh` writes `dist/meowrust-<describe>-linux-x86_64.tar.gz` from a clean checkout.
The tarball contains a stripped `meow-shell` binary, `README.md`, `LICENSE`, `THIRD-PARTY-NOTICES` (the
licences of the crates compiled in) and a `meowrust.desktop` launcher. Nothing is installed system-wide. A
tree with uncommitted changes gets `-dirty` in its name.

## Install

Pick a versioned tarball name, then unpack it somewhere temporary:

```sh
ARCHIVE=meowrust-m1-82-gbc1fa79-linux-x86_64.tar.gz   # use the name you downloaded
WORK=$(mktemp -d)
tar -xzf "$ARCHIVE" -C "$WORK"
```

Install the binary into your own `PATH` directory and the launcher into your own applications
directory:

```sh
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
install -m 755 "$WORK/meow-shell" "$HOME/.local/bin/meow-shell"
install -m 644 "$WORK/meowrust.desktop" "$HOME/.local/share/applications/meowrust.desktop"
rm -rf "$WORK"
```

If `$HOME/.local/bin` is not already on your `PATH`, add this to your shell profile and open a new
shell:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Check the binary:

```sh
meow-shell --frames 1 https://example.com/   # prints `rendered 1 frames` and the adapter
```

## Register as a browser

Refresh the desktop database if the tool is installed:

```sh
command -v update-desktop-database >/dev/null 2>&1 &&
  update-desktop-database "$HOME/.local/share/applications"
```

Then make meowrust the default for HTML files and http(s) links:

```sh
xdg-mime default meowrust.desktop text/html
xdg-mime default meowrust.desktop x-scheme-handler/http
xdg-mime default meowrust.desktop x-scheme-handler/https
```

The `.desktop` file declares `Exec=meow-shell %u` and those three MIME types, so a desktop
environment can also offer it in its "Open with" menu without the `xdg-mime` lines.

## Requirements and limits

Linux x86_64, a Wayland compositor (or X11 through winit), and a graphics adapter wgpu can use.
Without an adapter the binary prints `meow-shell: no usable wgpu adapter ...` and exits 1 rather
than opening a window. `docs/USER_GUIDE.md` lists the keys and the current feature gaps.
Bookmarks, the visit history, the saved session and `localStorage` are per-user files under
`$XDG_DATA_HOME/meowrust` (default `~/.local/share/meowrust`); uninstalling leaves them.

## Uninstall

```sh
rm -f "$HOME/.local/bin/meow-shell" "$HOME/.local/share/applications/meowrust.desktop"
```

## Conformance data for source checkouts

`scripts/gate.sh` runs this itself when the data is missing (D512). To fetch it ahead, run
`bash scripts/fetch-conformance-ref.sh` once with network access from the repository root.
It fetches the pinned WPT tree-construction cases into `ref/wpt` and the tokenizer cases into
`ref/html5lib-tests`. Both are gitignored. Use `--replace` to move a mismatched checkout aside
and fetch the pin. Run the command in the main checkout to share its data with linked worktrees.
The gate uses the main checkout's `ref/` only when the worktree has no `ref/` of its own.
Explicit `MEOW_HTML5LIB_DIR` and `MEOW_HTML5LIB_TOKENIZER_DIR` paths take precedence.
Tests stay offline and the gate fails on `SKIP` by default.
