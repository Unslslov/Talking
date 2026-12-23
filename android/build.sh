#!/bin/bash
set -euo pipefail
umask 077
src="$(cd "$(dirname "$0")" && pwd)"
secrets="$(realpath -m "${1:?Pass the absolute path to the TalkingMic secrets directory}")"
mkdir -p "$HOME/talking-runtime/android"
cd "$HOME/talking-runtime/android"
sdk="$PWD/android-35/android.jar"
tool="$PWD/android-15"
if [[ -n "${ANDROID_HOME:-}" ]]; then
    sdk="$ANDROID_HOME/platforms/android-35/android.jar"
    tool="$ANDROID_HOME/build-tools/${BUILD_TOOLS_VERSION:-35.0.0}"
fi
[[ -f "$sdk" && -x "$tool/aapt2" ]] || { echo "Check ANDROID_HOME and BUILD_TOOLS_VERSION" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$secrets" "$tmp/assets"
if [[ ! -s "$secrets/server.pem" ]]; then
    openssl req -x509 -newkey rsa:3072 -nodes -days 1825 -sha256 -subj '/CN=Talking Desktop' -keyout "$tmp/tls.key" -out "$tmp/pc.crt"
    cat "$tmp/tls.key" "$tmp/pc.crt" > "$secrets/server.pem"
fi
openssl x509 -in "$secrets/server.pem" -out "$tmp/assets/pc.crt"
if [[ ! -s signing.p12 ]]; then
    openssl rand -hex 32 >signpass
    keytool -genkeypair -alias talking -keystore signing.p12 -storepass:file signpass -keyalg RSA -keysize 3072 -validity 3650 -dname 'CN=Talking Mic'
fi
mkdir "$tmp/classes"
"$tool/aapt2" link -I "$sdk" --manifest "$src/AndroidManifest.xml" -A "$tmp/assets" -o "$tmp/raw.apk"
javac -encoding UTF-8 -source 8 -target 8 -classpath "$sdk" -d "$tmp/classes" "$src/"*.java
"$tool/d8" --min-api 26 --lib "$sdk" --output "$tmp" "$tmp"/classes/local/talking/mic/*.class
jar uf "$tmp/raw.apk" -C "$tmp" classes.dex
"$tool/zipalign" -f 4 "$tmp/raw.apk" "$tmp/aligned.apk"
"$tool/apksigner" sign --ks signing.p12 --ks-pass file:signpass --out "$tmp/ready.apk" "$tmp/aligned.apk"
"$tool/apksigner" verify --verbose "$tmp/ready.apk"
cp "$tmp/ready.apk" "$src/../TalkingMic.apk"
