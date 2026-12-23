#!/usr/bin/env bash
# Autoconf looks for target-prefixed tools. Apple ar can silently produce an
# empty libsodium archive when asked to bundle Android ELF objects.
set -euo pipefail
ndk=${NDK_HOME:-${ANDROID_NDK_HOME:?Set NDK_HOME to your Android NDK}}
tools=("$ndk"/toolchains/llvm/prebuilt/*/bin)
test -x "${tools[0]}/llvm-ar" || { echo "Missing Android NDK toolchain" >&2; exit 1; }
wrappers=$(mktemp -d)
trap 'rm -rf "$wrappers"' EXIT
for target in aarch64-linux-android arm-linux-androideabi armv7-linux-androideabi x86_64-linux-android i686-linux-android; do
  for tool in ar nm ranlib strip; do
    ln -s "${tools[0]}/llvm-$tool" "$wrappers/$target-$tool"
  done
done
PATH="$wrappers:$PATH" npm run tauri -- android "$@"
