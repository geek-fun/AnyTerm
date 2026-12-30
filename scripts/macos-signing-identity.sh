#!/usr/bin/env bash
set -euo pipefail

# Tauri imports the same certificate for signing. Use a disposable keychain
# for identity selection so the runner's default keychain stays untouched.
: "${APPLE_CERTIFICATE:?Missing Apple certificate}"
: "${APPLE_CERTIFICATE_PASSWORD:?Missing certificate password}"
: "${APPLE_ID:?Missing Apple ID}"
: "${APPLE_PASSWORD:?Missing notarization password}"
: "${APPLE_TEAM_ID:?Missing Apple team ID}"
: "${GITHUB_ENV:?Missing Actions environment file}"

umask 077
dir=$(mktemp -d "${RUNNER_TEMP:?}/anyterm-signing.XXXXXXXX")
keychain="$dir/identity.keychain-db"
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -f "$dir/certificate.p12" "$keychain"
  rmdir "$dir"
}
trap cleanup EXIT

printf '%s' "$APPLE_CERTIFICATE" | base64 --decode > "$dir/certificate.p12"
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$dir/certificate.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign

identity=$(security find-identity -v -p codesigning "$keychain" |
  awk -F'"' -v team="$APPLE_TEAM_ID" '
    $2 ~ /^Developer ID Application: / && substr($2, length($2) - length(team) - 1) == "(" team ")" { print $2 }
  ')
if [[ -z "$identity" || "$identity" == *$'\n'* ]]; then
  echo "::error::Expected one Developer ID Application identity for the configured team."
  exit 1
fi
printf 'CERT_ID=%s\n' "$identity" >> "$GITHUB_ENV"
