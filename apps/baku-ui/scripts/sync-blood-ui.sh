#!/usr/bin/env bash
# Sync upstream Blood pkg/ui packages from a local Blood checkout ($BLOOD_REPO).
set -euo pipefail
cd "$(dirname "$0")/.."
repo="${BLOOD_REPO:-$HOME/work/blood}"
rev="${BLOOD_UI_REV:-HEAD}"
if [[ ! -d "$repo/.git" ]]; then
  echo "Set BLOOD_REPO to a local Blood checkout containing pkg/ui (default: $HOME/work/blood)." >&2
  exit 1
fi
mkdir -p target
scripts/fixture.sh
stage="$(mktemp -d "$PWD/target/pkg.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
git -C "$repo" archive "$rev" pkg/{abi,image,ui,ui_authority,ui_doc,ui_handoff,ui_render_plan,ui_kit} | tar xf - -C "$stage"
# UiA11yNode has no string identifier slot. Unpack the app's AX metadata only
# at the native boundary; preserve the upstream numeric ids for routing.
(cd "$stage" && patch -p1 < "$OLDPWD/scripts/haunt.diff")
rm -rf pkg
mv "$stage/pkg" pkg
if [[ -f deps/engine/src/metal.blood ]]; then
  scripts/sync-blood-gpu.sh
else
  scripts/sync-blood-gpu.sh --portable
fi
scripts/sync-client.sh
scripts/blood load .
