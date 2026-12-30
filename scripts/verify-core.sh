#!/usr/bin/env bash
# Download untrusted files as data only. Nothing from the Core release is executed.
set -euo pipefail
repo=num-scope/helmr-core
tag=${CORE_TAG:?}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
ref="refs/tags/$tag"
refs=$(git ls-remote --exit-code "https://github.com/$repo.git" "$ref" "$ref^{}")
sha=$(awk -v ref="$ref" '$2==ref {id=$1} $2==ref"^{}" {peeled=$1} END {print peeled ? peeled : id}' <<< "$refs")
[[ $sha =~ ^[a-f0-9]{40}$ ]]
mkdir -p target/core
cd target/core
download() {
    curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location --retry 3 \
        --max-filesize "$2" -o "$1" "https://github.com/$repo/releases/download/$tag/$1"
}
download core-release.json 16384
download core-release.sigstore.json 1048576
gh attestation verify core-release.json --repo "$repo" --bundle core-release.sigstore.json \
    --signer-workflow "$repo/.github/workflows/ci.yml" --source-ref "$ref" \
    --source-digest "$sha" --deny-self-hosted-runners
for platform in macos-aarch64 macos-x86_64 linux-x86_64 windows-x86_64.exe; do
    download "helmr-core-$platform" 134217728
    if jq -e --arg target "${platform%.exe}" '.assets[$target].xz != null' core-release.json >/dev/null; then
        download "helmr-core-$platform.xz" 134217728
    fi
done
