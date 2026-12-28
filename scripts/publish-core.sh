#!/usr/bin/env bash
# Promote all four signed feeds together. Never change the desktop version pointer.
set -euo pipefail
tag=${CORE_TAG:?}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ ${R2_ACCOUNT_ID:?} =~ ^[a-f0-9]{32}$ && ${HELMR_UPDATE_URL:?} =~ ^https://[a-zA-Z0-9.-]+/updates$ ]]
bucket=${R2_BUCKET:?}
endpoint="https://$R2_ACCOUNT_ID.r2.cloudflarestorage.com"
prefix="s3://$bucket/core"
pointer=core/latest/version
existing=$(aws s3api list-objects-v2 --bucket "$bucket" --prefix "$pointer" --max-keys 1 --no-paginate \
    --endpoint-url "$endpoint" --query 'Contents[0].Key' --output text)
[[ $existing == "$pointer" || $existing == None ]]
if [[ $existing == "$pointer" ]]; then
    latest=$(aws s3 cp "$prefix/latest/version" - --endpoint-url "$endpoint")
    [[ $latest =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
    if [[ $latest == "$tag" ]]; then
        echo "Already published $tag"
        exit 0
    fi
    if [[ $(printf '%s\n' "$latest" "$tag" | sort -V | tail -1) != "$tag" ]]; then
        echo "Refusing to roll back $latest to $tag" >&2
        exit 1
    fi
fi

cd target/core-feeds
for platform in macos-aarch64 macos-x86_64 linux-x86_64 windows-x86_64; do
    file="core-$platform.json"
    aws s3 cp "$file" "$prefix/$tag/$file" --endpoint-url "$endpoint" \
        --content-type application/json --cache-control 'public,max-age=31536000,immutable'
    curl --fail --silent --show-error --retry 3 "$HELMR_UPDATE_URL/core/$tag/$file" | cmp - "$file"
done
printf '%s' "$tag" | aws s3 cp - "$prefix/latest/version" \
    --endpoint-url "$endpoint" --cache-control 'no-store' --content-type text/plain
