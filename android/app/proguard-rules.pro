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

# Keep Sora Editor classes and TextMate grammar runtime (LGPL-2.1 compliance & reflection)
-keep class io.github.rosemoe.sora.** { *; }
-keep class org.eclipse.tm4e.** { *; }
-dontwarn io.github.rosemoe.sora.**
-dontwarn org.eclipse.tm4e.**
-dontwarn org.joni.**
-dontwarn org.jcodings.**

# Keep terminal emulator engine classes
-keep class dev.androidcode.terminal.** { *; }
