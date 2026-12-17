#!/bin/sh
# Install or upgrade Reclaim on macOS. curl downloads have no quarantine flag.
set -eu

repo=https://github.com/cmglezpdev/reclaim

fail() {
	echo "install.sh: $1" >&2
	exit 1
}

# Counts the running copies of Reclaim, wherever they are and whatever their folder is called.
running_copies() {
	osascript -l JavaScript <<'JXA'
ObjC.import('AppKit')
$.NSRunningApplication.runningApplicationsWithBundleIdentifier('io.github.cmglezpdev.reclaim').count
JXA
}

main() {
	[ "$(uname -s)" = Darwin ] || fail "Reclaim supports macOS only"
	command -v curl >/dev/null || fail "curl is not installed"

	tmp=$(mktemp -d)
	stage=
	trap 'rm -rf "$tmp" ${stage:+"$stage"}' EXIT
	trap 'exit 1' HUP INT TERM

	version=${RECLAIM_VERSION:-}
	if [ -z "$version" ]; then
		url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$repo/releases/latest")
		version=${url##*/v}
	fi
	version=${version#v}
	case $version in
	'' | *[!0-9A-Za-z.+-]* | [!0-9]*) fail "could not find a release version at $repo/releases" ;;
	esac

	echo "Downloading Reclaim $version"
	curl -fL --progress-bar -o "$tmp/Reclaim.app.tar.gz" \
		"$repo/releases/download/v$version/Reclaim_${version}_universal.app.tar.gz"
	mkdir "$tmp/unpacked"
	tar -xzf "$tmp/Reclaim.app.tar.gz" -C "$tmp/unpacked"

	if [ -n "${RECLAIM_INSTALL_DIR:-}" ]; then
		apps=$RECLAIM_INSTALL_DIR
	elif [ -w /Applications ]; then
		apps=/Applications
	else
		apps=$HOME/Applications
	fi
	mkdir -p "$apps"
	apps=$(cd "$apps" && pwd -P)
	app=$apps/Reclaim.app
	# Stage on the destination volume so replacement uses renames.
	stage=$(mktemp -d "$apps/.reclaim.XXXXXX")
	ditto "$tmp/unpacked/Reclaim.app" "$stage/Reclaim.app"
	# The app is ad-hoc signed, so this proves the bundle is whole, not who built it.
	codesign --verify --deep --strict -R='identifier "io.github.cmglezpdev.reclaim"' "$stage/Reclaim.app" ||
		fail "the download is not a whole Reclaim app"

	# Quitting Reclaim could stop a cleanup halfway, so the user quits it.
	copies=$(running_copies) || fail "could not look for running copies of Reclaim"
	[ "$copies" -eq 0 ] || fail "quit Reclaim, then run this again"

	# Keep the previous copy until the replacement succeeds.
	trap '' HUP INT TERM
	if [ -e "$app" ]; then mv "$app" "$stage/old.app"; fi
	if ! mv "$stage/Reclaim.app" "$app"; then
		if [ -e "$stage/old.app" ] && ! mv "$stage/old.app" "$app"; then
			backup=$stage/old.app
			stage=
			fail "could not restore $app; the previous copy is at $backup"
		fi
		fail "could not write $app"
	fi
	trap 'exit 1' HUP INT TERM
	echo "Installed $app"
	open "$app"
}

main
