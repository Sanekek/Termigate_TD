#!/usr/bin/env bash
set -euo pipefail

die() { echo "$*" >&2; exit 1; }
help() {
  cat <<'EOF'
Usage: scripts/release.sh vMAJOR.MINOR[.PATCH] [--publish] [--verify-local] [--skip-aur]

  --publish       Publish the draft after assets and AUR metadata are ready.
  --verify-local  Run tests, release builds, smoke tests, and the web archive locally.
  --skip-aur      Leave packaging/aur metadata unchanged.
EOF
}
usage() { echo "Usage: scripts/release.sh vMAJOR.MINOR[.PATCH] [--publish] [--verify-local] [--skip-aur]" >&2; exit 1; }
[[ ${1:-} == --help || ${1:-} == -h ]] && { help; exit 0; }
[[ $# -ge 1 ]] || usage
tag=$1
shift
publish=
verify_local=
skip_aur=
for arg in "$@"; do
  case "$arg" in
    --publish) publish=1 ;;
    --verify-local) verify_local=1 ;;
    --skip-aur) skip_aur=1 ;;
    *) usage ;;
  esac
done
[[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(\.([1-9][0-9]*))?$ ]] || usage
version="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.${BASH_REMATCH[4]:-0}"

cd "$(git rev-parse --show-toplevel)"
[[ $(git branch --show-current) == main ]] || die "Check out main first."
[[ -z $(git status --porcelain) ]] || die "Commit or stash local changes first."
repo=$(gh repo view "$(git remote get-url origin)" --json nameWithOwner --jq .nameWithOwner)
export GH_REPO="$repo"
gh auth status >/dev/null
git fetch origin main
remote_tag=$(git ls-remote origin "refs/tags/$tag" "refs/tags/$tag^{}")
commit=$(git rev-parse HEAD)
local_tag=$(git rev-parse -q --verify "refs/tags/$tag^{commit}" || true)
current=$(cargo metadata --format-version 1 --locked --no-deps |
  jq -er '.packages[] | select(.name == "termigate-td") | .version')

if [[ -n $remote_tag ]]; then
  git fetch origin "refs/tags/$tag:refs/tags/$tag"
  commit=$(git rev-parse "$tag^{commit}")
  [[ $current == "$version" ]] || die "$tag has a different Cargo version."
  git merge-base --is-ancestor "$commit" origin/main || die "$tag is outside origin/main."
elif [[ -n $local_tag ]]; then
  commit=$local_tag
  [[ $current == "$version" ]] || die "Conflicting local tag $tag."
else
  if [[ $current == "$version" && $(git log -1 --format=%s) == "Release $tag" ]]; then
    # A previous invocation stopped between the version commit and the tag.
    [[ $(git rev-parse HEAD^) == "$(git rev-parse origin/main)" ]] ||
      die "The release commit no longer follows origin/main."
  else
    [[ $commit == "$(git rev-parse origin/main)" ]] || die "Synchronize main with origin/main first."
    python3 - "$current" "$version" <<'PY'
import sys
old, new = (tuple(map(int, value.split("."))) for value in sys.argv[1:])
if new <= old:
    sys.exit(f"Version {sys.argv[2]} must be greater than {sys.argv[1]}")
PY
    if [[ -n $verify_local ]]; then
      echo "Running local tests and package builds; CI verifies the same commit."
      command -v wasm-bindgen >/dev/null && [[ $(wasm-bindgen --version) == "wasm-bindgen $(scripts/bindgen-version.sh)" ]] ||
        die "Install the matching wasm-bindgen CLI as described in RELEASE.md."
      rustup target list --installed | grep -qx wasm32-unknown-unknown || die "Install the wasm32-unknown-unknown target."
      npm ci --prefix web
      if [[ -z ${CHROMIUM_PATH:-} ]]; then (cd web && npx playwright install chromium); fi
    else
      echo "Skipping local tests and package builds; CI verifies this commit."
    fi
    scripts/version.sh bump "$version"
    cargo fmt --all -- --check
    if [[ -n $verify_local ]]; then
      cargo test --all-targets --locked
      cargo build --release --locked
      python3 packaging/smoke.py "${CARGO_TARGET_DIR:-$PWD/target}/release/termigate-td"
      packaging/web-archive.sh
    fi
    git add -- Cargo.toml Cargo.lock
    git commit -m "Release $tag" -- Cargo.toml Cargo.lock
    commit=$(git rev-parse HEAD)
  fi
  git tag "$tag" "$commit"
fi

if [[ -z $remote_tag ]]; then
  git push --atomic origin refs/heads/main "refs/tags/$tag"
fi

watch_workflow() {
  local workflow=$1 event=$2 id runs attempt
  # GitHub registers the run asynchronously. A dispatch for this SHA is a different run.
  for ((attempt=0; attempt<60; attempt++)); do
    runs=$(gh run list --workflow "$workflow" --event "$event" --commit "$commit" \
      --limit 100 --json databaseId,headBranch,displayTitle)
    id=$(jq -r --arg tag "$tag" --arg event "$event" \
      'map(select(if $event == "release" then .displayTitle == ("Deploy " + $tag) else .headBranch == $tag end)) | first.databaseId // empty' <<< "$runs")
    if [[ -n $id ]]; then
      echo "https://github.com/$repo/actions/runs/$id"
      gh run watch "$id" --exit-status || die "Inspect run $id. Retry with gh run rerun $id --failed, then repeat this release command."
      return
    fi
    sleep 3
  done
  die "No $workflow $event run found for $tag ($commit). Check Actions and the credentials that triggered the event."
}

watch_workflow package.yml push
release=$(gh release view "$tag" --json databaseId,isDraft,url)
release_id=$(jq -r .databaseId <<< "$release")
assets=$(gh api "repos/{owner}/{repo}/releases/$release_id/assets")
while IFS= read -r name; do
  jq -e --arg name "$name" 'any(.[]; .name == $name and .size > 0 and .state == "uploaded"
    and (.digest | test("^sha256:[0-9a-f]{64}$")))' <<< "$assets" >/dev/null ||
    die "Missing or incomplete release asset: $name"
done < packaging/release-assets.txt
jq -r .url <<< "$release"

if [[ -z $skip_aur ]]; then
  scripts/version.sh sync-aur "$tag"
  if [[ -n $(git status --porcelain -- packaging/aur/PKGBUILD packaging/aur/.SRCINFO) ]]; then
    git add -- packaging/aur/PKGBUILD packaging/aur/.SRCINFO
    git commit -m "Update $tag release metadata" -- packaging/aur/PKGBUILD packaging/aur/.SRCINFO
    git push origin refs/heads/main
  fi
fi

if [[ $(jq -r .isDraft <<< "$release") == true ]]; then
  if [[ -z $publish ]]; then
    echo "Draft ready. Review the assets, then publish in GitHub or run $0 $tag --publish."
    exit 0
  fi
  gh release edit "$tag" --draft=false
fi
watch_workflow pages.yml release
url=$(gh api 'repos/{owner}/{repo}/pages' --jq .html_url)
review=$(mktemp -d)
trap 'rm -rf "$review"' EXIT
gh release download "$tag" --pattern Termigate-TD-web.zip --dir "$review"
python3 packaging/check-pages.py "$review/Termigate-TD-web.zip" "$url"
echo "$url"
