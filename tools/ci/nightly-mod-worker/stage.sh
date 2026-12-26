#!/usr/bin/env bash
# Stage public release inputs only. No registry package code runs here.
set -euo pipefail

root=$1
candidate=$2
sha=$3
mode=${4:-live}
[[ "$mode" == live || "$mode" == smoke ]]
repo=${GITHUB_REPOSITORY:-horizon-rust/horizon}
if [[ "$mode" == smoke ]]; then repo=horizon-rust/horizon; fi

title=$(gh release view nightly --repo "$repo" --json name --jq .name)
if [[ ! "$title" =~ ^Nightly\ ([0-9]{4}-[0-9]{2}-[0-9]{2})\ ·\ ([0-9a-f]{7})$ ]]; then
    echo 'No previous published Nightly with an exact build name.' >&2
    exit 1
fi
baseline="nightly-${BASH_REMATCH[1]}-${BASH_REMATCH[2]}"
mirror="$root/mirror"
mkdir -p "$mirror/$baseline"
gh release download nightly --repo "$repo" --dir "$mirror/$baseline" \
    --pattern sdk.json --pattern SHA256SUMS --pattern SHA256SUMS.v2.sig
previous=$(python3 -c '
import json, sys
with open(sys.argv[1]) as stream:
    print(json.load(stream)["build"]["commit"])
' "$mirror/$baseline/sdk.json")
[[ "$previous" =~ ^[0-9a-f]{40}$ && "$baseline" == *"${previous:0:7}" ]]

if [[ "$mode" == smoke ]]; then
    # A branch dry run tests the worker with a real, signed public SDK. It
    # cannot vouch for the unpublished, throwaway-signed candidate.
    candidate=$baseline
    sha=$previous
else
    [[ "$sha" =~ ^[0-9a-f]{40}$ ]]
    [[ "$candidate" =~ ^nightly-[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]{7}$ && "$candidate" == *"${sha:0:7}" ]]
    mkdir -p "$mirror/$candidate"
    cp "$root/candidate-index/sdk.json" "$mirror/$candidate/sdk.json"
    cp "$root/candidate-signature"/SHA256SUMS{,.v2.sig} "$mirror/$candidate/"
fi
for commit in $(printf '%s\n' "$previous" "$sha" | sort -u); do
    mkdir -p "$mirror/sdk-$commit"
    gh release download "sdk-$commit" --repo "$repo" --dir "$mirror/sdk-$commit" \
        --pattern sdk.json --pattern SHA256SUMS --pattern SHA256SUMS.sig \
        --pattern '*-x86_64-unknown-linux-gnu.tar.xz' \
        --pattern surface.json --pattern calls.json \
        --pattern build-data.tar.xz --pattern api-source.tar.xz
done
printf '%s\n' "$baseline" > "$root/baseline"
printf '%s\n' "$candidate" > "$root/candidate"
