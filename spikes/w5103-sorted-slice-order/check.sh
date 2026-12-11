#!/bin/sh
set -eu

cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo build --quiet --manifest-path rust-consumer/Cargo.toml
consumer=rust-consumer/target/debug/sorted-consumer

go run ./cmd/producer --order go-cmp --out "$work/go-cmp.bin"
go run ./cmd/producer --order ieee-total --out "$work/ieee-total.bin"

"$consumer" --expect go-cmp "$work/go-cmp.bin"
"$consumer" --expect ieee-total "$work/ieee-total.bin"
"$consumer" --expect ieee-total --force-order "$work/go-cmp.bin"
"$consumer" --expect go-cmp --force-order "$work/ieee-total.bin"
"$consumer" --expect ieee-total --audit-adjacent "$work/go-cmp.bin"
"$consumer" --expect go-cmp --audit-adjacent "$work/ieee-total.bin"
