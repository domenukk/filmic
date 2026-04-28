#!/bin/bash
set -e

echo "Running FrameDumpDeviceTest via Espresso..."
./gradlew connectedAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=com.google.jetpackcamera.FrameDumpDeviceTest

echo "Pulling frame dump from Android device..."
mkdir -p build/test-results/frame-dumps
adb pull /data/data/com.google.jetpackcamera/cache/frame_dump_0.jpeg build/test-results/frame-dumps/

# Assuming we have expected.jpeg somewhere in the project for diffing.
# If not, we just demonstrate the imagemagick command which the user can use later.
if [ -f "expected.jpeg" ]; then
    echo "Running imagemagick compare..."
    compare -metric AE build/test-results/frame-dumps/frame_dump_0.jpeg expected.jpeg diff.jpeg || true
    echo "ImageMagick diff complete. Check diff.jpeg."
else
    echo "No expected.jpeg found. Skipping imagemagick diff."
    echo "To compare manually: compare -metric AE build/test-results/frame-dumps/frame_dump_0.jpeg <your_expected.jpeg> diff.jpeg"
fi
