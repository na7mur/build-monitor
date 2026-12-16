# Spine. Copyright (c) 2026 Red CodeK, part of Spine. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
# Local build of the program, the inner installer and the installer window.  Run from the repository folder.
set -e
# A step that fails must say so, or Spine would think the build is still going.
trap 'code=$?; [ $code -eq 0 ] || echo "[check] exit $code"' EXIT
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\x1f' "--remap-path-prefix=$(cygpath -w "$PWD")=." "--remap-path-prefix=$(cygpath -w "$HOME")=~" -C 'link-arg=/PDBALTPATH:%_PDB%' -C target-feature=+crt-static | sed 's/\x1f$//')"
# Spine reads these lines: each step and how long it took.
echo "=== Building Spine ==="
last=$SECONDS
step() { local took=$((SECONDS - last)); printf '[time] %s: %d:%02d\n' "$1" $((took / 60)) $((took % 60)); last=$SECONDS; }
cargo fmt
cargo clippy --offline --all-targets -q -- -D warnings
step "lint"
cargo test --offline -q
step "tests"
cargo build --offline --release -q
step "program"
mkdir -p out && cp target/release/spine_setup.exe out/spine-remove.exe
"$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe" //Q installer/spine.iss
step "installer files"
SPINE_PAYLOAD="$(cygpath -w "$PWD/out/Spine-Core.exe")" cargo build --offline --release -q --bin spine_setup
cp target/release/spine_setup.exe out/Spine-Setup.exe
step "installer window"
ls -la out/*.exe
echo "Done: Spine built"
