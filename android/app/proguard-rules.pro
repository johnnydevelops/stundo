# Rust calls Bridge's static methods by name/signature via JNI and implements its
# `external` functions as Java_dev_johnnydevelops_stundo_Bridge_*: keep all of it as is.
-keep class dev.johnnydevelops.stundo.Bridge { *; }
# Called from JavaScript in the Microsoft 365 sign-in page (SsoActivity).
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
-keepclasseswithmembernames,includedescriptorclasses class * {
    native <methods>;
}
