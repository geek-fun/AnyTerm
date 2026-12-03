#!/usr/bin/env bash
set -euo pipefail
shopt -s nullglob

: "${RELEASE_TAG:?Missing release tag}" "${GITHUB_REPOSITORY:?Missing GitHub repository}"
: "${TAURI_SIGNING_PUBLIC_KEY:?Missing updater verification key}"

directory=${1:?Missing release assets directory}
version=${RELEASE_TAG#v}
base_url="https://github.com/$GITHUB_REPOSITORY/releases/download/$RELEASE_TAG/"
manifest="$directory/latest.json"

fail() {
  printf '%s\n' "$*" >&2
  exit 1
}

dmg=("$directory"/*.dmg)
[[ ${#dmg[@]} == 1 ]] || fail "Expected one macOS DMG in the draft release"

jq -e --arg version "$version" '
  .version == $version and
  (.platforms as $platforms |
    [
      ["darwin-aarch64", ".app.tar.gz"],
      ["darwin-x86_64", ".app.tar.gz"],
      ["windows-x86_64-nsis", "-setup.exe"],
      ["windows-x86_64-msi", ".msi"],
      ["linux-x86_64-appimage", ".AppImage"],
      ["linux-x86_64-deb", ".deb"],
      ["linux-x86_64-rpm", ".rpm"]
    ] | all(.[]; . as [$target, $suffix] |
      ($platforms[$target].url // "" | endswith($suffix))
    )
  )
' "$manifest" >/dev/null || fail "Incomplete or incorrect updater manifest for $RELEASE_TAG"

temp_dir=$(mktemp -d)
trap 'rm -rf "$temp_dir"' EXIT
printf '%s' "$TAURI_SIGNING_PUBLIC_KEY" | tr -d '[:space:]' | base64 --decode > "$temp_dir/updater.pub"

jq -r '
  .platforms | to_entries[] |
    [.key, .value.url, (.value.signature | gsub("\\s+"; ""))] | @tsv
' "$manifest" > "$temp_dir/entries"

while IFS=$'\t' read -r target url signature; do
  [[ "$url" == "$base_url"* ]] || fail "Unversioned or unexpected download URL for $target"
  name=${url#"$base_url"}
  [[ "$name" =~ ^[A-Za-z0-9._-]+$ && "$name" != '.' && "$name" != '..' ]] ||
    fail "Invalid asset name for $target"
  bundle="$directory/$name"
  [[ -f "$bundle" && -f "$bundle.sig" ]] || fail "Missing updater assets for $target"
  [[ -n "$signature" && "$signature" == "$(tr -d '[:space:]' < "$bundle.sig")" ]] ||
    fail "Manifest signature differs from the uploaded signature for $name"

  printf '%s' "$signature" | base64 --decode > "$temp_dir/bundle.minisig"
  minisign -V -m "$bundle" -p "$temp_dir/updater.pub" -x "$temp_dir/bundle.minisig"
  awk -F '\t' -v "expected=version:$version" '
    NR == 3 {
      sub(/\r$/, "")
      for (i = 1; i <= NF; i++) if ($i == expected) found = 1
    }
    END { exit !found }
  ' "$temp_dir/bundle.minisig" || fail "Unexpected signed version for $name"
done < "$temp_dir/entries"
