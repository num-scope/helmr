#!/usr/bin/env bash
# Package URLs are immutable. Publish all payloads before moving the update feeds.
set -euo pipefail
cd target/publish
tag=${GITHUB_REF_NAME:?}
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
sha256sum -c SHA256SUMS
latest=$(gh api "repos/$GITHUB_REPOSITORY/releases" --jq '[.[] | select(.draft == false and .prerelease == false)][0].tag_name // empty')
if [[ -n $latest && $(printf '%s\n' "$latest" "$tag" | sort -V | tail -1) != "$tag" ]]; then
    echo 'Refusing to replace a newer stable release' >&2
    exit 1
fi
if [[ $latest == "$tag" ]]; then
    echo 'This tag has already been released' >&2
    exit 1
fi
if [[ -n ${R2_BUCKET:-}${R2_ACCOUNT_ID:-}${AWS_ACCESS_KEY_ID:-}${AWS_SECRET_ACCESS_KEY:-} ]]; then
    : "${R2_BUCKET:?}" "${R2_ACCOUNT_ID:?}" "${HELMR_UPDATE_URL:?}" "${AWS_ACCESS_KEY_ID:?}" "${AWS_SECRET_ACCESS_KEY:?}"
    [[ $R2_ACCOUNT_ID =~ ^[a-f0-9]{32}$ && $HELMR_UPDATE_URL =~ ^https://[a-zA-Z0-9.-]+/updates$ ]]
    endpoint="https://$R2_ACCOUNT_ID.r2.cloudflarestorage.com"
    aws s3 cp . "s3://$R2_BUCKET/$tag/" --recursive \
        --endpoint-url "$endpoint" --cache-control 'public,max-age=31536000,immutable'
    for package in *.nupkg *-Setup.exe *-Setup.pkg *.AppImage; do
        source=$(curl --fail --silent --show-error --retry 4 -I -o /dev/null \
            -w '%header{x-helmr-source}' "$HELMR_UPDATE_URL/$tag/$package")
        if [[ $source != r2 ]]; then
            echo "Pages cannot read $tag/$package from the production R2 binding" >&2
            exit 1
        fi
    done
fi
gh release create "$tag" --verify-tag --generate-notes --title "Helmr $tag" --latest ./*
if [[ -n ${R2_BUCKET:-} ]]; then
    printf '%s' "$tag" | aws s3 cp - "s3://$R2_BUCKET/latest/version" \
        --endpoint-url "$endpoint" --cache-control 'no-store' --content-type text/plain
fi
