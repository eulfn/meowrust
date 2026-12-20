#!/usr/bin/env bash
set -euo pipefail

readonly WPT_REVISION=0f9391c
readonly TOKENIZER_REVISION=c5495c539ca8a79c3c5107f5f14010bcff9a35d5

if (( $# > 1 )) || [[ $# == 1 && $1 != --replace ]]; then
  echo "usage: bash scripts/fetch-conformance-ref.sh [--replace]" >&2
  exit 2
fi
readonly replace=${1:-}
cd -- "$(dirname -- "$0")/.."
if [[ -L ref ]]; then
  echo "ref is a symlink, refusing to write through it" >&2
  exit 1
fi
mkdir -p ref

fetch_suite() {
  local repo=$1 rev=$2 path=$3 dest=ref/${1##*/} current stage
  if [[ -L $dest ]]; then
    echo "$dest is a symlink, refusing to replace it" >&2
    exit 1
  fi
  # Git fetch needs the full object ID for an unadvertised commit.
  if (( ${#rev} < 40 )); then
    rev=$(curl -fsSL -H 'Accept: application/vnd.github.sha' \
      "https://api.github.com/repos/$repo/commits/$rev")
    if [[ ! $rev =~ ^[0-9a-f]{40}$ || $rev != "$2"* ]]; then
      echo "Cannot resolve $repo at $2" >&2
      exit 1
    fi
  fi
  if [[ -e $dest ]]; then
    current=$(git -C "$dest" rev-parse HEAD 2>/dev/null || true)
    if [[ -d $dest/.git && $current == "$rev" && -d $dest/$path ]]; then
      echo "$dest already at $rev"
      return
    fi
    if [[ $replace != --replace ]]; then
      echo "$dest at ${current:-unknown} differs from $rev or is incomplete. Use --replace." >&2
      exit 1
    fi
  fi

  stage=$(mktemp -d "ref/.${repo##*/}.XXXXXXXX")
  git init -q "$stage"
  git -C "$stage" remote add origin "https://github.com/$repo.git"
  git -C "$stage" sparse-checkout set --cone "$path"
  git -C "$stage" fetch --depth=1 --filter=blob:none origin "$rev"
  git -C "$stage" checkout --detach "$rev"
  if [[ ! -d $stage/$path ]]; then
    echo "$repo at $rev lacks $path" >&2
    exit 1
  fi
  if [[ -e $dest ]]; then
    mv -T "$dest" "$stage.old"
    echo "Previous $dest saved at $stage.old"
  fi
  mv -T "$stage" "$dest"
  echo "Fetched $repo at $rev into $dest/$path"
}

fetch_suite web-platform-tests/wpt "$WPT_REVISION" html/syntax/parsing/resources
fetch_suite html5lib/html5lib-tests "$TOKENIZER_REVISION" tokenizer
