#!/usr/bin/env bash
# Fetch the conformance data the gate reads (D512): a shallow, sparse checkout of exactly the pinned
# commit of each suite into the gitignored ref/, checked to be that commit. Running it again with the
# data in place changes nothing; a copy at another commit is replaced only with --replace.
set -euo pipefail

readonly WPT_REVISION=0f9391c3d0e2bcdec494dc0f16118b80fee6b187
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
  if ! git -C "$stage" fetch --depth=1 --filter=blob:none origin "$rev"; then
    rm -rf -- "$stage"
    echo "could not fetch $repo at $rev: no network, or the revision is gone" >&2
    exit 1
  fi
  git -C "$stage" checkout -q --detach "$rev"
  # The pin is the commit the counts were taken at: refuse anything else the remote answered with.
  if [[ $(git -C "$stage" rev-parse HEAD) != "$rev" ]]; then
    rm -rf -- "$stage"
    echo "$repo answered with a commit other than $rev" >&2
    exit 1
  fi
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
