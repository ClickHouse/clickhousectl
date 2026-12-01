#!/usr/bin/env bash
# Run from the directory containing the approved public release assets.
set -euo pipefail

repo=${GITHUB_REPOSITORY:?}
tag=${GITHUB_REF_NAME:?}
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
assets=(clickhousectl-*.tar.gz SHA256SUMS)
[[ ${#assets[@]} -eq 5 ]]
sha256sum --check --strict SHA256SUMS

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Only an explicit not-found response permits release creation. Other API
# failures must not be mistaken for an absent release.
if ! gh api --include "repos/$repo/releases/tags/$tag" >"$work/lookup" 2>"$work/error"; then
    if ! grep -qE '^HTTP/[0-9.]+ 404([[:space:]]|$)' "$work/lookup"; then
        cat "$work/error" >&2
        exit 1
    fi
    gh release create "$tag" --repo "$repo" --verify-tag --generate-notes "${assets[@]}"
fi

# Do not publish or repair a partial draft, or replace assets on a retry.
expected=$(printf '%s\n' "${assets[@]}" | jq -Rn '[inputs] | sort')
gh release view "$tag" --repo "$repo" --json tagName,isDraft,isPrerelease,assets |
    jq -e --arg tag "$tag" --argjson expected "$expected" '
        .tagName == $tag and .isDraft == false and .isPrerelease == false and
        ([.assets[].name] | sort) == $expected
    ' >/dev/null

mkdir "$work/download"
gh release download "$tag" --repo "$repo" --dir "$work/download" --pattern '*'
for asset in "${assets[@]}"; do
    if ! cmp -s -- "$asset" "$work/download/$asset"; then
        printf 'GitHub release asset differs from approved bytes: %s\n' "$asset" >&2
        exit 1
    fi
done
