#!/bin/sh
# In ra phiên bản trong Cargo.toml, nơi duy nhất khai báo phiên bản.
set -eu
sed -n 's/^version = "\(.*\)"$/\1/p' "$(dirname "$0")/../Cargo.toml" | head -n 1
