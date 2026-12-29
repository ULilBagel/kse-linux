#!/usr/bin/env bash
# Publish the AppImage built for a pushed tag only after all three uploaded assets match.
# The release workflow runs this after packaging/ci.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=ULilBagel/kse-linux
image=KSE-Linux-x86_64.AppImage
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml)
tag="v$version"
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
[[ ${1:-} == "$tag" && -f ${2:-} ]] || { echo "Usage: $0 $tag NOTES_FILE" >&2; exit 1; }
[[ -z $(git status --porcelain) ]] || { echo "Commit all changes before release" >&2; exit 1; }
head=$(git rev-parse HEAD)
[[ $(gh api "repos/$repo/commits/$tag" --jq .sha) == "$head" ]] || { echo "Push tag $tag for this commit first" >&2; exit 1; }
[[ $(gh api "repos/$repo/compare/$head...main" --jq .status) =~ ^(identical|ahead)$ ]] || { echo "The tagged commit is not on main" >&2; exit 1; }
if gh api "repos/$repo/releases/tags/$tag" --silent 2> /dev/null; then echo "Release $tag already exists" >&2; exit 1; fi
(cd artifacts && sha256sum -c "$image.sha256")
[[ $(artifacts/"$image" --appimage-extract-and-run --version) == "kse-linux $version" ]]
[[ $(artifacts/"$image" --appimage-updateinfo) == "$(cat packaging/update-info)" ]]
grep -aFxq "URL: https://github.com/$repo/releases/download/$tag/$image" "artifacts/$image.zsync"
grep -aFxq "SHA-1: $(sha1sum "artifacts/$image" | cut -d' ' -f1)" "artifacts/$image.zsync"

id=$(gh api --method POST "repos/$repo/releases" -f tag_name="$tag" -f target_commitish="$head" \
    -f name="KotOR Save Editor for Linux $tag" -f body="$(cat "$2"; printf '\n\n'; cat CREDITS.md)" -F draft=true --jq .id)
echo "Created draft $id"
for asset in "$image" "$image.sha256" "$image.zsync"; do
    digest=$(gh api --method POST "https://uploads.github.com/repos/$repo/releases/$id/assets?name=$asset" \
        -H 'Content-Type: application/octet-stream' --input "artifacts/$asset" --jq .digest)
    [[ "$digest" == "sha256:$(sha256sum "artifacts/$asset" | cut -d' ' -f1)" ]] || {
        echo "Upload verification failed for $asset. Draft $id remains unpublished." >&2
        exit 1
    }
    echo "Verified $asset"
done
gh api --method PATCH "repos/$repo/releases/$id" -F draft=false -f make_latest=true --jq .html_url
