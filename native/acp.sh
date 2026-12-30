#!/bin/bash
set -eo pipefail
root=$PWD
if [[ -s "$HOME/.nvm/nvm.sh" ]]; then source "$HOME/.nvm/nvm.sh"; fi
mkdir -p "$HOME/.local/share/talking/tasks"
cd "$HOME/.local/share/talking/tasks"
export DSH_PERMISSION_MODE=read-only
if [[ "$1" == opencode ]]; then export OPENCODE_API_KEY="${OPENCODE_API_KEY:-public}"; fi
if [[ "$1" == talking-local ]]; then export TALKING_LOCAL_KEY=local; fi
umask 077
patch=$(mktemp --suffix=.yml)
trap 'rm -f -- "$patch"' EXIT
printf '%s\n' "$2" > "$patch"
printf '%s\n' "$PWD"
# The app keeps one process for many prompts. It ends when stdin closes.
timeout 6h dsh acp --patch "$root/account.yml" --patch "$patch"
