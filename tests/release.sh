#!/usr/bin/env bash
# Exercise the release helpers without a GitHub token or a system keychain.
set -euo pipefail
scripts=$(cd "$(dirname "$0")/../scripts" && pwd)
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
cd "$fixture"
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
git init -q
git config user.name 'Test author'
git config user.email 'test@example.invalid'
git config commit.gpgsign false
git commit --allow-empty -qm 'Previous release'
git tag v1.0.0
git commit --allow-empty -qm 'First change'
printf '{"version":"1.2.3"}\n' > package.json
export GITHUB_REPOSITORY=example/project
cat > CHANGELOG.md <<'EOF'
## [Unreleased]
Unused draft
## [1.2.30]
Different version
## [1.2.3] - 2026-01-01
### Fixed
- Release fixture (#12)
## [1.0.0]
Earlier version
EOF
bash "$scripts/build-release-notes.sh"
grep -Fq '### 🐛 Fixed' release-notes.md
grep -Fq '([#12](https://github.com/example/project/pull/12))' release-notes.md
grep -Fq 'compare/v1.0.0...v1.2.3' release-notes.md
if grep -Eq 'Contributors|Previous release|Unused draft|Different version|Earlier version' release-notes.md; then
  exit 1
fi
git commit --allow-empty --author='Another author <other@example.invalid>' -qm 'Second change'
bash "$scripts/build-release-notes.sh"
grep -Fq 'Contributors' release-notes.md
RELEASE_NOTES_VERSION=1.2.4 bash "$scripts/build-release-notes.sh" > warning
grep -Fq 'No changelog entry' warning
grep -Fq 'Second change' release-notes.md

# Use synthetic identities and keep all signing side effects inside the fixture.
mkdir runner
export RUNNER_TEMP="$PWD/runner" GITHUB_ENV="$PWD/env"
export APPLE_ID=test@example.invalid APPLE_PASSWORD=fixture APPLE_TEAM_ID=TEST
export APPLE_CERTIFICATE=Zml4dHVyZQ== APPLE_CERTIFICATE_PASSWORD=fixture
cat > security <<'EOF'
#!/usr/bin/env bash
case "$1" in
  find-identity) cat identities ;;
  import) test "$(cat "$2")" = fixture ;;
  create-keychain|unlock-keychain|delete-keychain) ;;
  *) exit 1 ;;
esac
EOF
chmod +x security
export PATH="$PWD:$PATH"
printf '%s\n' '"Apple Development: Example (TEST)"' '"Developer ID Application: Other (OTHER)"' > identities
reject_identity() {
  if bash "$scripts/macos-signing-identity.sh" > /dev/null 2>&1; then exit 1; fi
  test ! -s "$GITHUB_ENV"
  test -z "$(ls -A "$RUNNER_TEMP")"
}
reject_identity
echo '"Developer ID Application: Example (TEST)"' >> identities
APPLE_PASSWORD='' reject_identity
bash "$scripts/macos-signing-identity.sh"
grep -Fxq 'CERT_ID=Developer ID Application: Example (TEST)' "$GITHUB_ENV"
test -z "$(ls -A "$RUNNER_TEMP")"
: > "$GITHUB_ENV"
echo '"Developer ID Application: Duplicate (TEST)"' >> identities
reject_identity
