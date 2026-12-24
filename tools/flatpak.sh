#!/bin/sh
# Builds folha as a Flatpak, in target/flatpak/folha.flatpak. Needs flatpak, flatpak-builder and Flathub.
set -eu
cd "$(dirname "$0")/.."
id=io.github.pmota173.folha
mkdir -p target/flatpak
# The build has no network: the crates in Cargo.lock are downloaded before it.
python3 - > target/flatpak/crates.json <<'END'
import json, tomllib
sources = [{"type": "inline", "dest": "cargo", "dest-filename": "config.toml", "contents":
    '[source.crates-io]\nreplace-with = "vendored"\n[source.vendored]\ndirectory = "cargo/vendor"\n'}]
for crate in tomllib.load(open("Cargo.lock", "rb"))["package"]:
    if "source" not in crate:
        continue
    assert crate["source"].startswith("registry+https://github.com/rust-lang/crates.io-index"), crate["name"]
    name, version, sha = crate["name"], crate["version"], crate["checksum"]
    dest = f"cargo/vendor/{name}-{version}"
    sources += [
        {"type": "archive", "archive-type": "tar-gzip", "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate", "sha256": sha, "dest": dest},
        {"type": "inline", "dest": dest, "dest-filename": ".cargo-checksum.json", "contents": json.dumps({"package": sha, "files": {}})},
    ]
print(json.dumps(sources, indent=1))
END
flatpak-builder --user --install-deps-from=flathub --force-clean --state-dir=target/flatpak/state --repo=target/flatpak/repo "$@" target/flatpak/build $id.yml
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo target/flatpak/repo target/flatpak/folha.flatpak $id stable
ls -lh target/flatpak/folha.flatpak
