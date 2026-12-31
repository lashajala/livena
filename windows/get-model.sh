#!/bin/bash
# Puts the two speech models in windows/models, from where they are built into Livena.exe. Runs in Git Bash too.
set -euo pipefail
cd "$(dirname "$0")"
url=https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models/ka-hy.tzf.gz
mkdir -p models
sha256=$(command -v sha256sum || echo "shasum -a 256") # a Mac has only the second
curl -fL --retry 3 -o models/ka-hy.tzf.gz "$url"
echo "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b *models/ka-hy.tzf.gz" | $sha256 -c -
gunzip -f models/ka-hy.tzf.gz
gunzip -c ../app/src/main/assets/silero_vad.bin > models/silero_vad.onnx
