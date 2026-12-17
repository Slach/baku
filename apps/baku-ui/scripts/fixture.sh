#!/usr/bin/env bash
# Materialize the one-pixel rival take used by the A/B fixture.
set -eu
cd "$(dirname "$0")/.."
plate=testdata/film/shots/s09b/p2-25.png
if [[ ! -f "$plate" ]]; then
  mkdir -p "$(dirname "$plate")"
  printf '%s' 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==' | base64 --decode >"$plate"
fi
