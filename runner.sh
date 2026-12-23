#!/bin/bash
set -eo pipefail
cd "$(dirname "$0")"
[[ "$1" == desktop ]] || exit 2
exec python3 desktop/vm.py
