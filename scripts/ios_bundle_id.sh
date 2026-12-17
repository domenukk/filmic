#!/bin/sh
set -eu
exec python3 "$(dirname "$0")/ios_bundle_id.py" "$@"
