# Keep thin JNI bridge in :core process (all 6 native methods + class signature)
-keep class dev.androidcode.app.core.CoreNativeBridge {
    *;
}
-keepclasseswithmembernames class dev.androidcode.app.core.CoreNativeBridge {
    native <methods>;
}

# Keep Square Wire generated Protobuf messages and adapters
-keep class dev.androidcode.app.proto.** { *; }
-keep class com.squareup.wire.** { *; }
-dontwarn okio.**

# Keep Sora Editor classes (LGPL-2.1 compliance & reflection)
-keep class io.github.rosemoe.sora.** { *; }
-dontwarn io.github.rosemoe.sora.**

# Keep terminal emulator engine classes
-keep class dev.androidcode.terminal.** { *; }
