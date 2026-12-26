#!/bin/bash
set -euo pipefail

archive=source-vendored.tar.gz

# Archive the current Cargo workspace, vendor all crates.io and Git
# dependencies from the workspace root, and add Cargo's source replacement.
git-archive-all "$archive"
tar xzf "$archive"
rm -f "$archive"

cd source-vendored
cargo vendor vendor
mkdir -p .cargo
cat > .cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
EOF
cd ..

tar -czf "$archive" source-vendored
rm -rf source-vendored
