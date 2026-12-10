#!/usr/bin/env bash
# Build do APK do ateliet mobile sem Gradle: aapt2 → javac → d8 → zipalign → apksigner.
#
#   ./build.sh                      # 0.1.0 (código 1)
#   ./build.sh --version-code 2 --version-name 0.2.0
#
# Requer: JDK 17, Android SDK com platforms/android-34 e build-tools/34.0.0.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17}"
SDK="${ANDROID_SDK_ROOT:-/opt/homebrew/share/android-commandlinetools}"
BT="$SDK/build-tools/34.0.0"
PLATFORM="$SDK/platforms/android-34/android.jar"

VERSION_CODE=1
VERSION_NAME="0.1.0"
APP_DIR="$ROOT/app"
OUT="$ROOT/dist"

while [ $# -gt 0 ]; do
  case "$1" in
    --version-code) VERSION_CODE="$2"; shift 2 ;;
    --version-name) VERSION_NAME="$2"; shift 2 ;;
    --app) APP_DIR="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    *) echo "argumento desconhecido: $1" >&2; exit 2 ;;
  esac
done

[ -x "$JAVA_HOME/bin/javac" ] || { echo "JDK não encontrado em $JAVA_HOME" >&2; exit 1; }
[ -f "$PLATFORM" ] || { echo "android.jar não encontrado em $PLATFORM" >&2; exit 1; }
[ -x "$BT/aapt2" ] || { echo "build-tools não encontrado em $BT" >&2; exit 1; }

export PATH="$JAVA_HOME/bin:$PATH"

WORK="$OUT/build"
rm -rf "$WORK"
mkdir -p "$WORK/classes" "$WORK/gen" "$WORK/dex" "$OUT"

echo "· compilando recursos"
"$BT/aapt2" compile --dir "$APP_DIR/res" -o "$WORK/res.zip"

echo "· ligando manifesto e recursos"
link() {
  "$BT/aapt2" link \
    -o "$WORK/base.apk" \
    -I "$PLATFORM" \
    --manifest "$APP_DIR/AndroidManifest.xml" \
    -R "$WORK/res.zip" \
    "$@" \
    --java "$WORK/gen" \
    --auto-add-overlay \
    --version-code "$VERSION_CODE" \
    --version-name "$VERSION_NAME"
}
if [ -d "$APP_DIR/assets" ]; then link -A "$APP_DIR/assets"; else link; fi

echo "· compilando java"
SOURCES=()
while IFS= read -r -d '' f; do SOURCES+=("$f"); done < <(find "$APP_DIR/src" "$WORK/gen" -name '*.java' -print0)
"$JAVA_HOME/bin/javac" \
  -encoding UTF-8 \
  -source 8 -target 8 \
  -bootclasspath "$PLATFORM:$BT/core-lambda-stubs.jar" \
  -Xlint:-options \
  -d "$WORK/classes" \
  "${SOURCES[@]}"

echo "· dex"
CLASSES=()
while IFS= read -r -d '' f; do CLASSES+=("$f"); done < <(find "$WORK/classes" -name '*.class' -print0)
"$BT/d8" --lib "$PLATFORM" --min-api 26 --output "$WORK/dex" "${CLASSES[@]}"

echo "· montando apk"
cp "$WORK/base.apk" "$WORK/unsigned.apk"
(cd "$WORK" && zip -q -j unsigned.apk dex/classes.dex)

"$BT/zipalign" -f 4 "$WORK/unsigned.apk" "$WORK/aligned.apk"

KEY="$ROOT/debug.keystore"
if [ ! -f "$KEY" ]; then
  echo "· criando chave de debug"
  "$JAVA_HOME/bin/keytool" -genkeypair -v \
    -keystore "$KEY" -alias androiddebugkey \
    -storepass android -keypass android \
    -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
fi

APK="$OUT/$(basename "$APP_DIR" | sed 's/^app$/ateliet/').apk"
case "$APP_DIR" in
  */ateliet*) APK="$OUT/ateliet.apk" ;;
  */anima*) APK="$OUT/anima.apk" ;;
esac

echo "· assinando"
"$BT/apksigner" sign \
  --ks "$KEY" --ks-pass pass:android --key-pass pass:android \
  --out "$APK" "$WORK/aligned.apk"

APP_NAME="$(basename "$APK" .apk)"
echo "· versão publicada"
cat > "$OUT/version-$APP_NAME.json" <<EOF
{"version":"$VERSION_NAME","versionCode":$VERSION_CODE,"apk":"$(basename "$APK")"}
EOF

echo
echo "ok: $APK"
ls -lh "$APK"
