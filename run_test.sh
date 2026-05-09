./gradlew :core:camera:testStableDebugUnitTest --tests "co.dmnk.filmic.core.camera.CameraXCameraSystemTest.takePicture_extractsHardwareBufferAndDispatchesToRawProcessingService" &
PID=$!
sleep 25
kill -3 $PID
sleep 5
kill -9 $PID
cat /usr/local/google/home/dmnk/tmp/camera_zero/jetpack-camera-app/core/camera/test_out*.log || echo "No log"
