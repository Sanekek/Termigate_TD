#!/usr/bin/env bash
# Called after every platform has built and tested the tagged commit.
set -euo pipefail
assets=()
while IFS= read -r name; do
  [[ -s "dist/$name" ]] || { echo "Missing or empty asset: $name" >&2; exit 1; }
  assets+=("dist/$name")
done < packaging/release-assets.txt

release=$(gh api --paginate 'repos/{owner}/{repo}/releases?per_page=100' |
  jq -sc --arg tag "$TAG" 'add | map(select(.tag_name == $tag)) | first')
if [[ $release == null ]]; then
  gh release create "$TAG" --verify-tag --draft --generate-notes "${assets[@]}"
elif [[ $(jq -r .draft <<< "$release") == true ]]; then
  # Keep an already reviewed asset's ID when a different platform was retried.
  for asset in "${assets[@]}"; do
    digest="sha256:$(sha256sum "$asset" | cut -d' ' -f1)"
    if ! jq -e --arg name "${asset##*/}" --arg digest "$digest" \
        'any(.assets[]; .name == $name and .digest == $digest)' <<< "$release" >/dev/null; then
      gh release upload "$TAG" --clobber "$asset"
    fi
  done
else
  echo "Release $TAG is already published."
fi

id=$(gh release view "$TAG" --json databaseId --jq .databaseId)
release_assets=$(gh api "repos/{owner}/{repo}/releases/$id/assets")
for asset in "${assets[@]}"; do
  digest="sha256:$(sha256sum "$asset" | cut -d' ' -f1)"
  jq -e --arg name "${asset##*/}" --arg digest "$digest" \
    'any(.[]; .name == $name and .state == "uploaded" and .digest == $digest)' \
    <<< "$release_assets" >/dev/null || { echo "Digest mismatch: $asset" >&2; exit 1; }
done
