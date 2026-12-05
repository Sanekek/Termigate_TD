#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
npm --prefix web run build
mkdir -p target/dist
python3 - <<'PY'
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile
root = Path("web/dist")
with ZipFile("target/dist/Termigate-TD-web.zip", "w", ZIP_DEFLATED) as archive:
    archive.write("LICENSE", "LICENSE")
    for path in sorted(root.rglob("*")):
        if path.is_file():
            archive.write(path, path.relative_to(root))
PY
npm --prefix web run smoke -- ../target/dist/Termigate-TD-web.zip
