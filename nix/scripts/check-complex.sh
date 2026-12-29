#!/usr/bin/env bash
# A script to check all examples and tests with catalyst feature

set -ex
cd $(git rev-parse --show-toplevel 2>/dev/null)
cd examples/complex-examples

source ../../nix/scripts/verify_log.sh

verify_compile_fail() {
    # The crate must not compile; pin what the derive macro says about it.
    ( cd compile-fail && cargo build --quiet --color=never 2>&1 || true ) \
        | verify_log_output "$1"
}

cargo test --quiet -p substrate
cargo test --quiet -p catalyst
cargo test --quiet -p catalyst-src

echo "Run catalyst test with unsafe features"
cargo test --quiet -p catalyst --features unsafe
cargo test --quiet -p catalyst-src --features unsafe

echo "The error of a rejected struct is pinned"
verify_compile_fail outputs/generic-substrate.txt
