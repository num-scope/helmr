#!/bin/sh
set -eu

contents=$1/Contents
binaries=${2:-$contents/MacOS}
bundle=$(plutil -extract CFBundleIdentifier raw "$contents/Info.plist")
identity=${HELMR_MACOS_SIGN_IDENTITY:--}
set -- --force --sign "$identity" --options runtime

# Without explicit identifiers, codesign can derive them from the Mach-O UUID.
for name in helmr helmr-core; do
    codesign "$@" --identifier "$bundle.$name" "$binaries/$name"
done
for core in "$contents"/Resources/cores/*-apple-darwin/helmr-core; do
    [ -f "$core" ] || continue
    codesign "$@" --identifier "$bundle.helmr-core" "$core"
done
