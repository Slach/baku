#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
repo="${BLOOD_REPO:-$HOME/work/blood}"
mkdir -p pkg target
stage=$(mktemp -d "$PWD/target/http.XXXXXX")
trap 'rm -rf "$stage"' EXIT
# Load only the client surface. Server and test batches share file-private
# names that the standalone 0.0.4 loader treats as package-wide.
rev="${BLOOD_UI_REV:-HEAD}"
files=(pkg/http/{http,client,fetch,sse}.blood)
if git -C "$repo" cat-file -e "$rev:pkg/http/socket.blood" 2>/dev/null; then
  files+=(pkg/http/{socket,conn,response,route,routes,html,form,reactor,h2,h2_socket,h2_recv,h2_send,h2_fields,hpack,pool}.blood)
fi
git -C "$repo" archive "$rev" "${files[@]}" pkg/{tls,tlsio} | tar xf - -C "$stage"
echo 'Package { name: "http", deps: [Dep { name: "tls", allow_ffi: true }], ffi: .Some { value: Ffi {} } }' >"$stage/pkg/http/package.blood"
for lib in tls tlsio; do
  dir="$stage/pkg/$lib"
  rm -f "$dir"/*_tests.blood
  sed '/^    batches:/,$d' "$dir/package.blood" >"$dir/core"
  echo '}' >>"$dir/core"
  mv "$dir/core" "$dir/package.blood"
done
for lib in http tls tlsio; do
  rm -rf "pkg/$lib"
  mv "$stage/pkg/$lib" pkg/
done
