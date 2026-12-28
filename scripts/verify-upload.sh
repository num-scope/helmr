#!/usr/bin/env bash
# Sourced by both publishers after selecting the R2 endpoint.
verify_upload() {
    local key=$1 file=$2 response
    local -a options=(--head --output /dev/null)
    if [[ $key == core/* ]]; then
        options=(--output "$file.check")
    fi
    response=$(curl --silent --show-error --retry 4 "${options[@]}" \
        --write-out '%{http_code}:%header{x-helmr-source}' "$HELMR_UPDATE_URL/$key")
    case "$response" in
        200:r2)
            if [[ $key == core/* ]]; then
                cmp "$file.check" "$file"
                rm "$file.check"
            fi
            ;;
        403:*)
            echo "::warning::Public check returned 403 for $key. Comparing the uploaded bytes directly in R2."
            aws s3 cp "s3://$R2_BUCKET/$key" - --endpoint-url "$endpoint" --only-show-errors | cmp - "$file"
            ;;
        *)
            echo "Cannot verify $key through the production R2 binding ($response)" >&2
            return 1
            ;;
    esac
}
