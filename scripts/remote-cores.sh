#!/bin/sh
# Build the four SSH payloads from the same locked workspace as the desktop app.
set -eu
dst=$1
targets="aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl"
(
    cd ../helmr-core
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
    set --
    for target in $targets; do
        set -- "$@" --target "$target"
    done
    cargo build --release --locked -p helmr-daemon "$@"
)
for target in $targets; do
    mkdir -p "$dst/$target"
    file="$dst/$target/helmr-core"
    cp "../helmr-core/target/$target/release/helmr-core" "$file"
    case "$target" in
        *-apple-darwin) codesign --force --sign - "$file" ;;
    esac
    chmod 644 "$file"
done
