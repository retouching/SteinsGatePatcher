#!/bin/sh
# Prepares a release: scripts/release.sh 0.2.0
#
# Writes the version in the program, in the download links of the README and in the changelog, runs the
# tests, commits and puts the tag. GitHub publishes the release when the tag arrives there.
set -eu
cd "$(dirname "$0")/.."

stop() {
    echo "$1" >&2
    exit 1
}

version=${1:-}
echo "$version" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9a-z.]+)?$' || stop "Give a version, for example 0.2.0."
[ -z "$(git status --porcelain)" ] || stop "Commit your changes first."
[ -z "$(git tag --list "v$version")" ] || stop "The tag v$version is already there."
grep -qE "^## $version( |\$)" CHANGELOG.md || stop "Say what is new under \"## $version\" in CHANGELOG.md first."

sed -i "s/^version = \".*\"\$/version = \"$version\"/" Cargo.toml
sed -i "s/^## $version\$/## $version ($(date +%F))/" CHANGELOG.md
case $version in
    # The README stays on the last finished version.
    *-*) ;;
    *) sed -i -E "s#/v[^/\"]+/SteinsGatePatcher\.[^\"]+\.(Win|Linux)\.#/v$version/SteinsGatePatcher.$version.\1.#g" README.md ;;
esac

cargo test --workspace
git diff --quiet || git commit --quiet --all --message "chore: release $version"
git tag "v$version"
echo "v$version is ready. To publish it: git push origin HEAD v$version"
