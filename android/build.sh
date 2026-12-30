#!/bin/bash
# Makes android/out/unsigned.apk with the tools of the Android SDK alone (no Gradle, no libraries).
# GitHub runs it, see .github/workflows/android.yml. Needed: ANDROID_HOME with a platform, build-tools
# and an NDK, Java, and Rust with the target aarch64-linux-android.
set -euo pipefail
cd "$(dirname "$0")"
newest() { ls -d "$1"/* | grep -E "/$2\$" | sort -V | tail -1; }
sdk=${ANDROID_HOME:-/usr/lib/android-sdk}
jar=${JAR:-$(newest "$sdk/platforms" 'android-[0-9]+')/android.jar}
tools=${TOOLS:-$(newest "$sdk/build-tools" '[0-9.]+')}
min=26
version=$(grep -m1 -oP '^version = "\K[0-9.]+' Cargo.toml)
IFS=. read -r a b c <<<"$version"
echo "Interust for Android $version, with $jar and $tools"
rm -rf out; mkdir -p out/{gen,cls,dex,apk/lib/arm64-v8a}

# ---- the Rust part
if [ -z "${SO:-}" ]; then
  ndk=${ANDROID_NDK_LATEST_HOME:-$(newest "$sdk/ndk" '[0-9.]+')}
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android$min-clang"
  # newer phones have memory pages of 16 KB
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS='-C link-arg=-Wl,-z,max-page-size=16384'
  cargo build --release --locked --target aarch64-linux-android
  SO=target/aarch64-linux-android/release/libinterust.so
  # what Java calls must be in there
  for f in event draw; do
    "$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-nm" -D --defined-only "$SO" | grep -q "Java_io_github_muhammqd_interust_Core_$f\$" || { echo "$f is missing in $SO" >&2; exit 1; }
  done
fi
cp "$SO" out/apk/lib/arm64-v8a/libinterust.so

# ---- pictures, the manifest and the Java part
"$tools/aapt2" compile --dir res -o out/res.zip
mkdir out/assets
cp THIRD-PARTY.txt ../LICENSE out/assets/
"$tools/aapt2" link -o out/unaligned.apk -I "$jar" --manifest AndroidManifest.xml --java out/gen -A out/assets \
  --min-sdk-version $min --target-sdk-version 34 --version-name "$version" --version-code $((a * 10000 + b * 100 + c)) out/res.zip
javac --release 8 -Xlint:-options -encoding UTF-8 -cp "$jar" ${NEWER:+-sourcepath "$NEWER"} -d out/cls $(find java out/gen -name '*.java')
if [ -n "${DX:-}" ]; then # only to check it on a computer without Google's newer tool
  rm -rf out/cls/android; "$DX" --dex --min-sdk-version=$min --output=out/dex/classes.dex out/cls
else
  "$tools/d8" --release --min-api $min --lib "$jar" --output out/dex $(find out/cls -name '*.class')
fi
cp out/dex/classes.dex out/apk/
(cd out/apk && zip -q -X -r ../unaligned.apk classes.dex lib)
"$tools/zipalign" -f -p 4 out/unaligned.apk out/unsigned.apk
ls -l out/unsigned.apk
