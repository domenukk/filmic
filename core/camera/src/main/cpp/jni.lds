VERS_1.0 {
  # Export JNI symbols.
  global:
    Java_*;
    JNI_OnLoad;
    uniffi_*;
    ffi_*;

  # Hide everything else.
  local:
    *;
};
