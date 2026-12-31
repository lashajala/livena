#!/bin/bash
# Downloads the Georgian speech model (37 MB) from tinyasr and unpacks it to where the app is built from.
set -euo pipefail
url=https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models/ka-hy.tzf.gz
out=$(cd "$(dirname "$0")/../app/src/main/assets" && pwd)/ka-hy.tzf
trap 'rm -f "$out.gz" "$out.tmp"' EXIT
curl -fL --retry 3 -o "$out.gz" "$url"
echo "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b  $out.gz" | sha256sum -c -
gunzip -c "$out.gz" > "$out.tmp"
mv "$out.tmp" "$out"
