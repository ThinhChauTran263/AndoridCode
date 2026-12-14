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

# Keep @JavascriptInterface methods exposed to embedded WebView (CRITICAL for Release R8)
-keepattributes JavascriptInterface
-keep class dev.androidcode.app.presentation.web.AndroidCodeJsBridge {
    *;
}
-keepclassmembers class dev.androidcode.app.presentation.web.AndroidCodeJsBridge {
    @android.webkit.JavascriptInterface <methods>;
}
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

# Keep WorkManager CoroutineWorker instantiated via reflection
-keep class dev.androidcode.app.core.AutomationTickWorker {
    public <init>(android.content.Context, androidx.work.WorkerParameters);
}
