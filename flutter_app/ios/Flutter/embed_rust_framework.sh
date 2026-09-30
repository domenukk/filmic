#!/bin/sh
set -eu

export PATH="${HOME}/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:${PATH}"

WORKSPACE_ROOT="$(cd "${PROJECT_DIR}/../.." && pwd)"
MANIFEST_PATH="${WORKSPACE_ROOT}/core/camera/rust/filmic_engine/Cargo.toml"

if [ "${PLATFORM_NAME:-iphonesimulator}" = "iphonesimulator" ]; then
  case "${ARCHS:-arm64}" in
    *arm64*)
      RUST_TARGET="aarch64-apple-ios-sim"
      ;;
    *)
      RUST_TARGET="x86_64-apple-ios"
      ;;
  esac
else
  RUST_TARGET="aarch64-apple-ios"
fi

DYLIB_PATH="${WORKSPACE_ROOT}/target/${RUST_TARGET}/release/libfilmic_engine.dylib"

if command -v cargo >/dev/null 2>&1; then
  cargo build -p filmic_engine \
    --manifest-path "${MANIFEST_PATH}" \
    --target "${RUST_TARGET}" \
    --release \
    -j 4
fi

if [ ! -f "${DYLIB_PATH}" ]; then
  echo "error: Missing Rust library at ${DYLIB_PATH}" >&2
  exit 1
fi

FRAMEWORK_DIR="${TARGET_BUILD_DIR}/${FRAMEWORKS_FOLDER_PATH}/filmic_engine.framework"
mkdir -p "${FRAMEWORK_DIR}"
cp -f "${DYLIB_PATH}" "${FRAMEWORK_DIR}/filmic_engine"
chmod 755 "${FRAMEWORK_DIR}/filmic_engine"

install_name_tool -id "@rpath/filmic_engine.framework/filmic_engine" "${FRAMEWORK_DIR}/filmic_engine"

MIN_OS="${IPHONEOS_DEPLOYMENT_TARGET:-14.0}"
cat > "${FRAMEWORK_DIR}/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleExecutable</key>
  <string>filmic_engine</string>
  <key>CFBundleIdentifier</key>
  <string>co.dmnk.filmic.engine</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>filmic_engine</string>
  <key>CFBundlePackageType</key>
  <string>FMWK</string>
  <key>CFBundleShortVersionString</key>
  <string>0.1.0</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>MinimumOSVersion</key>
  <string>${MIN_OS}</string>
</dict>
</plist>
EOF

SIGN_IDENTITY="${EXPANDED_CODE_SIGN_IDENTITY:--}"
if [ -z "${SIGN_IDENTITY}" ]; then
  SIGN_IDENTITY="-"
fi
codesign --force --sign "${SIGN_IDENTITY}" --timestamp=none "${FRAMEWORK_DIR}"
