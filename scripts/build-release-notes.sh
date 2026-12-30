#!/usr/bin/env bash
set -euo pipefail

version=${RELEASE_NOTES_VERSION:-$(node -p "require('./package.json').version")}
repo="https://github.com/${GITHUB_REPOSITORY:-geek-fun/AnyTerm}"
previous=$(git describe --tags --abbrev=0 --match 'v[0-9]*' HEAD^ 2>/dev/null || true)
range=${previous:+"${previous}.."}HEAD

# Only publish the exact release section, never the Unreleased draft.
changes=$(awk -v section="[$version]" '
  /^## \[/ { if (found) exit; found = ($2 == section); next }
  found { print }
' CHANGELOG.md)
if [[ -z "${changes//[[:space:]]/}" ]]; then
  echo "::warning::No changelog entry for $version. Using the commit history."
  changes="See the changes and installation packages below."
fi

contributors=$(git shortlog -sn --no-merges "$range")
{
  printf '%s\n' "$changes" | sed -E \
    -e 's/^### Added$/### ✨ Added/' \
    -e 's/^### Changed$/### 🔧 Changed/' \
    -e 's/^### Fixed$/### 🐛 Fixed/' \
    -e 's/^### Security$/### 🔒 Security/' \
    -e 's/^### Deprecated$/### ⚠️ Deprecated/' \
    -e 's/^### Removed$/### 🗑 Removed/' \
    -e "s|\\(#([0-9]+)\\)|([#\\1]($repo/pull/\\1))|g"

  if [[ "$contributors" == *$'\n'* ]]; then
    printf '\n## 👥 Contributors\n\n'
    printf '%s\n' "$contributors" | awk -F'\t' '{
      printf "- **%s** (%d commit%s)\n", $2, $1, ($1 == 1 ? "" : "s")
    }'
  fi

  printf '\n---\n\n<details>\n<summary>📋 Commit history</summary>\n\n'
  if [[ -n "$previous" ]]; then
    printf '[Compare %s with v%s](%s/compare/%s...v%s)\n\n' "$previous" "$version" "$repo" "$previous" "$version"
  fi
  git log --no-merges --max-count=50 --format='- %h %s (%an)' "$range"
  printf '\n</details>\n\n---\n\n## 📦 Downloads\n\n'
  printf '%s\n' \
    '- **macOS** Universal DMG for Apple silicon and Intel' \
    '- **Windows** x64 EXE and MSI installers' \
    '- **Linux** x64 AppImage, DEB and RPM'
  if [[ -f .github/release-notes-footer.md ]]; then
    printf '\n'
    cat .github/release-notes-footer.md
  fi
} > release-notes.md
