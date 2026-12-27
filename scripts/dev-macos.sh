#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

if ! command -v cargo-watch >/dev/null; then
    echo "请先运行 cargo install cargo-watch --locked" >&2
    exit 1
fi

mkdir -p target/debug
lock=target/debug/.helmr-dev.pid
if ! shlock -p "$$" -f "$lock"; then
    echo "开发模式已在运行" >&2
    exit 1
fi
tmp=$(mktemp -d "$PWD/target/debug/.dev.XXXXXXXX")
cleanup() {
    if [ -n "${watcher:-}" ]; then
        kill "$watcher" 2>/dev/null || :
        wait "$watcher" 2>/dev/null || :
    fi
    rm -f "$tmp/reload" "$lock"
    rmdir "$tmp"
}
trap cleanup EXIT
trap 'exit 130' INT TERM HUP

if [ -z "${HELMR_CORE:-}" ] && [ ! -x ../helmr-core/target/release/helmr-core ] && [ ! -x ../helmr-core/target/debug/helmr-core ]; then
    (cd ../helmr-core && cargo build --locked -p helmr-daemon)
fi
./scripts/package-macos.sh --dev

# Keep the desktop alive until the new bundle builds and verifies successfully.
export HELMR_DEV_RELOAD="$tmp/reload"
mkfifo "$HELMR_DEV_RELOAD"
exec 3<>"$HELMR_DEV_RELOAD"
cargo watch --postpone -d 0.55 -w src -w assets -w Cargo.toml -w Cargo.lock -w scripts/icon.swift \
    -s './scripts/package-macos.sh --dev && printf r > "$HELMR_DEV_RELOAD"' &
watcher=$!
while :; do
    status=0
    "$PWD/target/debug/Helmr.app/Contents/MacOS/helmr" <&3 || status=$?
    [ "$status" = 75 ] || exit "$status"
done
