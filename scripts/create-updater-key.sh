#!/bin/sh
# Creates the key pair that signs Reclaim's updates.
# Usage: scripts/create-updater-key.sh [folder]
# Writes updater.key, updater.key.pub and password to the folder, by default
# $RECLAIM_SIGNING_DIR or ~/.config/reclaim-signing. Refuses to overwrite a key.
set -eu

dir=${1:-${RECLAIM_SIGNING_DIR:-$HOME/.config/reclaim-signing}}

if [ -e "$dir/updater.key" ]; then
	echo "$dir/updater.key already exists. Every installed copy trusts only its public key." >&2
	exit 1
fi

umask 077
mkdir -p "$dir"
password=$(openssl rand -base64 32)
printf '%s\n' "$password" >"$dir/password"
pnpm --silent tauri signer generate --ci --password "$password" --write-keys "$dir/updater.key" >/dev/null
echo "Wrote $dir/updater.key, $dir/updater.key.pub and $dir/password."
