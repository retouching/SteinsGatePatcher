#!/bin/sh
# Prepares a release: scripts/release.sh 0.2.0
#
# Write what is new in CHANGELOG.md first, without committing it. This writes the version and the date,
# puts the download buttons in the README, runs the tests, commits all of it and puts the tag. GitHub
# publishes the release when the tag arrives there.
set -eu
cd "$(dirname "$0")/.."

stop() {
    echo "$1" >&2
    exit 1
}

version=${1:-}
echo "$version" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9a-z.]+)?$' || stop "Give a version, for example 0.2.0."
[ -z "$(git tag --list "v$version")" ] || stop "The tag v$version is already there."
git status --porcelain | grep -vqE '^...?(CHANGELOG\.md|docs/images/)' && stop "Commit your other changes first."
grep -qsE "^## $version( |\$)" CHANGELOG.md || stop "Say what is new under \"## $version\" in CHANGELOG.md first."

button() {
    link=https://github.com/retouching/SteinsGatePatcher/releases/download/v$version/SteinsGatePatcher.$version.$1
    echo "  <a href=\"$link\"><img src=\"docs/images/download-$2.svg\" height=\"48\" alt=\"Download for $3\"></a>"
}

download() {
    echo '<p align="center">'
    button Win.x86_64.exe windows Windows
    button Linux.x86_64 linux Linux
    echo '</p>'
    echo
    echo '<p align="center">Run the file, there is nothing to install. On Linux, make it executable first.<br>See <a href="CHANGELOG.md">what is new</a> in this version.</p>'
}

sed -i "s/^version = \".*\"\$/version = \"$version\"/" Cargo.toml
sed -i "s/^## $version\$/## $version ($(date +%F))/" CHANGELOG.md
case $version in
    # The README stays on the last finished version.
    *-*) ;;
    *)
        readme=$(BUTTONS=$(download) awk '
            /^<!-- \/download -->$/ { print ENVIRON["BUTTONS"]; is_hidden = 0 }
            !is_hidden { print }
            /^<!-- download -->$/ { is_hidden = 1 }
        ' README.md)
        echo "$readme" > README.md
        ;;
esac

cargo test --workspace
git add --all
git commit --quiet --message "chore: release $version"
git tag "v$version"
echo "v$version is ready. To publish it: git push origin HEAD v$version"
