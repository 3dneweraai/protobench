#!/usr/bin/env bash
# Brings a version of 3dneweraai/protobench-parts into the program: the file,
# and beside it which one it is. Without a version, the last one released.
set -euo pipefail
cd "$(dirname "$0")"

from=3dneweraai/protobench-parts
version=${1:-$(gh release view --repo "$from" --json tagName --jq .tagName)}
commit=$(gh api "repos/$from/commits/$version" --jq .sha)
curl --fail --silent --show-error --location --output protobench.library \
  "https://raw.githubusercontent.com/$from/$commit/protobench.library"
sha256=$(sha256sum protobench.library | cut -d' ' -f1)
cat > ours.json <<EOF
{
  "from": "$from",
  "version": "$version",
  "commit": "$commit",
  "sha256": "$sha256"
}
EOF
echo "$from $version, $commit"

# A new part is on the page of the shop too, with its picture, and in the list
# of docs/parts.md. Needs a graphics card, or lavapipe.
cd ..
PROTOBENCH_SHOP=1 cargo test -p protobench --lib --locked -- \
  --ignored --exact shopping::window_tests::each_part_has_a_picture_for_the_page
git status --short library web/shop docs/parts.md
