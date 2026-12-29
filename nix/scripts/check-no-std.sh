#!/usr/bin/env bash
# A script to check all examples and tests for no-std

set -ex
cd $(git rev-parse --show-toplevel 2>/dev/null)
cd examples/no-std-examples
cargo run --quiet --features=box --bin no-std-box
cargo run --quiet --features=option --bin no-std-option
cargo run --quiet --features=nesting --bin no-std-nesting
cargo run --quiet --features=simple-nesting --bin no-std-nesting
cargo run --quiet --features=pure-nesting --bin no-std-nesting

echo "Run catalyst in no-std, with a nested catalyst and a list of them"
cd ../no-std-complex-examples
cargo run --quiet --bin no-std-catalyst
cargo run --quiet --features=unsafe --bin no-std-catalyst
