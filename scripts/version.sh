#!/bin/sh
# Prints the version (from the root Cargo.toml), or with "build" the build number
# (commits in the history). See docs/releasing.md.
set -eu
cd "$(dirname "$0")/.."

if [ "${1:-}" = build ]; then
    if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
        echo "version.sh: shallow clone, so the build number would be wrong" >&2
        exit 1
    fi
    git rev-list --count HEAD
    exit 0
fi

version=$(awk -F'"' '/^\[/ { in_ws = ($0 == "[workspace.package]") } in_ws && /^version[ \t]*=/ { print $2; exit }' Cargo.toml)
[ -n "$version" ] || { echo "version.sh: no version in Cargo.toml" >&2; exit 1; }
branch=$(git rev-parse --abbrev-ref HEAD)
case "$branch" in
    release/*)
        [ "${branch#release/}" = "$version" ] || {
            echo "version.sh: branch $branch but Cargo.toml says $version" >&2
            exit 1
        } ;;
esac
echo "$version"
