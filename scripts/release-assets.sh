#!/usr/bin/env bash
set -euo pipefail
shopt -s nullglob

output=release-assets

fail() {
  printf '%s\n' "$*" >&2
  exit 1
}

bundle_specs() {
  # Build target | artifact platform | bundle directory | filename suffix | updater targets
  cat <<'SPECS'
universal-apple-darwin|macOS|dmg|.dmg|
universal-apple-darwin|macOS|macos|.app.tar.gz|darwin-aarch64 darwin-x86_64
x86_64-pc-windows-msvc|Windows|nsis|-setup.exe|windows-x86_64-nsis
x86_64-pc-windows-msvc|Windows|msi|.msi|windows-x86_64-msi
x86_64-unknown-linux-gnu|Linux|appimage|.AppImage|linux-x86_64-appimage
x86_64-unknown-linux-gnu|Linux|deb|.deb|linux-x86_64-deb
x86_64-unknown-linux-gnu|Linux|rpm|.rpm|linux-x86_64-rpm
SPECS
}

find_bundle() {
  local directory=$1 suffix=$2
  local matches=("$directory"/*"$suffix")
  if [[ ${#matches[@]} != 1 || ! -f ${matches[0]} ]]; then
    fail "Expected one $suffix bundle in $directory"
  fi
  printf '%s\n' "${matches[0]}"
}

normalize_base64() {
  tr -d '[:space:]'
}

configure_updater() {
  local key
  key=$(normalize_base64 < "$output/updater.pub")
  [[ "$key" =~ ^[A-Za-z0-9+/]+={0,2}$ ]] || fail "Invalid updater verification key"
  printf '{"bundle":{"createUpdaterArtifacts":true},"plugins":{"updater":{"pubkey":"%s"}}}\n' \
    "$key" > updater-config.local.json
}

collect_assets() {
  local requested_target=${1:?Missing build target}
  local target directory suffix updater_targets bundle
  local found=false

  mkdir -p "$output"
  while IFS='|' read -r target _ directory suffix updater_targets; do
    [[ "$target" == "$requested_target" ]] || continue
    found=true
    bundle=$(find_bundle "src-tauri/target/$target/release/bundle/$directory" "$suffix")
    cp "$bundle" "$output/"
    if [[ -n "$updater_targets" ]]; then
      cp "$bundle.sig" "$output/"
    fi
  done < <(bundle_specs)
  [[ "$found" == true ]] || fail "Unknown build target: $requested_target"
}

verify_signed_version() {
  local signature_file=$1 version=$2
  awk -F '\t' -v "expected=version:$version" '
    NR == 3 {
      sub(/\r$/, "")
      for (i = 1; i <= NF; i++) if ($i == expected) found = 1
    }
    END { exit !found }
  ' "$signature_file"
}

verify_assets() (
  : "${RELEASE_TAG:?Missing release tag}" "${GITHUB_REPOSITORY:?Missing GitHub repository}"
  local version=${RELEASE_TAG#v}
  local base_url="https://github.com/$GITHUB_REPOSITORY/releases/download/$RELEASE_TAG"
  local expected_key temp_dir
  expected_key=$(printf '%s' "${TAURI_SIGNING_PUBLIC_KEY:-}" | normalize_base64)
  [[ -n "$expected_key" ]] || fail "Missing updater verification key"

  temp_dir=$(mktemp -d)
  trap 'rm -rf "$temp_dir"' EXIT
  printf '%s' "$expected_key" | base64 --decode > "$temp_dir/updater.pub"

  local _target platform _directory suffix updater_targets source key bundle name signature url updater_target
  local targets=()
  mkdir -p "$output"
  while IFS='|' read -r _target platform _directory suffix updater_targets; do
    source="platform-assets/bundles-$platform"
    key=$(normalize_base64 < "$source/updater.pub")
    [[ "$key" == "$expected_key" ]] || fail "Unexpected updater public key for $platform"
    bundle=$(find_bundle "$source" "$suffix")
    cp "$bundle" "$output/"
    [[ -n "$updater_targets" ]] || continue

    signature=$(normalize_base64 < "$bundle.sig")
    printf '%s' "$signature" | base64 --decode > "$temp_dir/bundle.minisig"
    minisign -V -m "$bundle" -p "$temp_dir/updater.pub" -x "$temp_dir/bundle.minisig"
    name=${bundle##*/}
    verify_signed_version "$temp_dir/bundle.minisig" "$version" ||
      fail "Unexpected signed version for $name"
    cp "$bundle.sig" "$output/"
    url="$base_url/$(jq -nr --arg name "$name" '$name | @uri')"
    IFS=' ' read -r -a targets <<< "$updater_targets"
    for updater_target in "${targets[@]}"; do
      jq -n --arg target "$updater_target" --arg signature "$signature" --arg url "$url" \
        '{($target): {signature: $signature, url: $url}}' >> "$temp_dir/platforms.json"
    done
  done < <(bundle_specs)

  jq -s --arg version "$version" \
    '{version: $version, pub_date: (now | todateiso8601), platforms: add}' \
    "$temp_dir/platforms.json" > "$output/latest.json"
)

add_notes() {
  local manifest="$output/latest.json"
  jq --rawfile notes release-notes.md '.notes = ($notes | gsub("^\\s+|\\s+$"; ""))' \
    "$manifest" > "$manifest.tmp"
  mv "$manifest.tmp" "$manifest"
}

case "${1:-}" in
  configure) configure_updater ;;
  collect) collect_assets "${2:-}" ;;
  verify) verify_assets ;;
  notes) add_notes ;;
  *) fail "Usage: $0 {configure|collect <target>|verify|notes}" ;;
esac
