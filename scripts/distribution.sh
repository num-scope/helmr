#!/bin/sh
# Run once on macOS, then share the native icons and signed SSH payloads.
set -eu
cd "$(dirname "$0")/.."
dst=target/distribution
mkdir -p "$dst"
tmp=$(mktemp -d "$PWD/target/.icons.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/Helmr.iconset"
swift scripts/icon.swift "$tmp/Helmr.iconset"
iconutil -c icns "$tmp/Helmr.iconset" -o "$dst/Helmr.icns"
cp "$tmp/Helmr.iconset/icon_512x512.png" "$dst/Helmr.png"
python3 - "$tmp/Helmr.iconset" "$dst/Helmr.ico" <<'PY'
import pathlib, struct, sys
sizes = [16, 32, 64, 128, 256]
def image(size):
    folder = pathlib.Path(sys.argv[1])
    return (folder / ("icon_32x32@2x.png" if size == 64 else f"icon_{size}x{size}.png")).read_bytes()
data = [image(size) for size in sizes]
offset = 6 + 16 * len(data)
with open(sys.argv[2], 'wb') as out:
    out.write(struct.pack('<HHH', 0, 1, len(data)))
    for size, png in zip(sizes, data):
        out.write(struct.pack('<BBBBHHII', size % 256, size % 256, 0, 0, 1, 32, len(png), offset))
        offset += len(png)
    out.write(b''.join(data))
PY
./scripts/remote-cores.sh "$dst/cores"
