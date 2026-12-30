#!/usr/bin/env bash
# The pictures and the recording of the website. No build can make them all, as
# they come from three systems, so they are kept in the branch site-media: one
# commit without history, which replaces the one before.
#
#   scripts/site-media.sh fetch     into target/, before scripts/check.sh site
#   scripts/site-media.sh store     from target/ into the branch
#
# target/site-pictures is what scripts/site-pictures.sh and site-pictures.yml
# take, with one gallery.json, and target/site-showcase/web what
# site/showcase/publish.py makes. target/site-pictures/guides/<guide> has the
# program of a guide as <platform>-light.png and -dark.png, taken by hand.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
branch=site-media
parts=(site-pictures site-showcase/web)

case ${1:-} in
    fetch)
        git fetch --quiet --depth 1 origin "$branch"
        mkdir -p target
        for part in "${parts[@]}"; do
            rm -rf "target/${part:?}"
        done
        git archive FETCH_HEAD "${parts[@]}" | tar --extract --directory target
        ;;
    store)
        for file in site-pictures/gallery.json site-showcase/web/showcase.json; do
            [[ -s target/$file ]] || { echo "target/$file is not there" >&2; exit 1; }
        done
        index=$(mktemp -u)
        trap 'rm -f "$index"' EXIT
        # An index of its own: that of the checkout stays as it is.
        export GIT_INDEX_FILE=$index
        git -C target --work-tree=. add --force \
            site-pictures/gallery.json site-pictures/{gtk,web,win32,appkit,guides} site-showcase/web
        commit=$(git commit-tree "$(git write-tree)" \
            -m "The pictures of the website, made at $(git rev-parse --short=12 HEAD)")
        git push --quiet --force origin "$commit:refs/heads/$branch"
        git ls-tree -r --long "$commit" | awk '{ sum += $4 } END { print NR " files, " int(sum / 1000) " KB" }'
        ;;
    *)
        echo "usage: scripts/site-media.sh fetch | store" >&2
        exit 2
        ;;
esac
