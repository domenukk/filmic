#!/bin/sh
set -eu
exec python3 "${PROJECT_DIR}/../../scripts/embed_apple_rust.py" macos
