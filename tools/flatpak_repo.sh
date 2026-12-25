#!/bin/sh
# Makes the repository that Flatpak updates folha from, with the bundle of a release:
#   tools/flatpak_repo.sh folha.flatpak <key fingerprint> <the site's folder>
# Needs flatpak and ostree, and the private key in gpg.
set -eu
bundle=$1 key=$2 site=$3
url=https://pmota173.github.io/folha
repo=$site/flatpak
public=$(gpg --export "$key" | base64 -w0)
[ -n "$public" ] || { echo "gpg doesn't have the key $key" >&2; exit 1; }
# Only the latest version: an update doesn't need the ones before it.
ostree init --repo="$repo" --mode=archive-z2
flatpak build-import-bundle --no-update-summary --gpg-sign="$key" "$repo" "$bundle"
flatpak build-update-repo --title=folha --gpg-sign="$key" "$repo"
cat > "$site/folha.flatpakref" <<REF
[Flatpak Ref]
Name=io.github.pmota173.folha
Branch=stable
Title=folha
IsRuntime=false
Url=$url/flatpak/
SuggestRemoteName=folha
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
GPGKey=$public
REF
