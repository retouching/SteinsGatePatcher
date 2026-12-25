#!/bin/sh
# Prints the page of a release: scripts/release-notes.sh 0.2.0 <folder of its files>
#
# It is the part of CHANGELOG.md about this version, with the download buttons and the fingerprints.
set -eu
cd "$(dirname "$0")/.."
version=$1
files=$2
project=https://github.com/${GITHUB_REPOSITORY:-retouching/SteinsGatePatcher}

notes=$(awk -v version="$version" '/^## / { ours = $2 == version; next } ours' CHANGELOG.md)
[ -n "$notes" ] || { echo "CHANGELOG.md says nothing about $version." >&2; exit 1; }
# It stops here if one of the programs is not there.
ls "$files"/SteinsGatePatcher."$version".Win.* "$files"/SteinsGatePatcher."$version".Linux.* > /dev/null
download() {
    for file in "$files"/SteinsGatePatcher."$version"."$2".*; do
        echo "  <a href=\"$project/releases/download/v$version/$(basename "$file")\"><img src=\"docs/images/download-$1.svg\" height=\"48\" alt=\"Download for $3\"></a>"
    done
}

{
    # The buttons come after the introduction.
    echo "$notes" | awk '/^### / { exit } { print }'
    echo '<p align="center">'
    download windows Win Windows
    download linux Linux Linux
    echo '</p>'
    echo
    echo "$notes" | awk '/^### / { on = 1 } on'
    echo
    echo '<details><summary>SHA-256</summary>'
    echo
    echo '```'
    (cd "$files" && sha256sum SteinsGatePatcher.*)
    echo '```'
    echo
    echo '</details>'
} | sed -E \
    -e "s#src=\"(docs/[^\"]*)\"#src=\"$project/raw/v$version/\1\"#g" \
    -e "s#\]\(((docs/|README|LICENSE)[^)]*)\)#]($project/blob/v$version/\1)#g"
