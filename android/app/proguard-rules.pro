# Preserve @JavascriptInterface methods exposed on the trusted Nuvora UI bridge
-keepclassmembers class com.nuvora.browser.bridge.NuvoraJsBridge {
    @android.webkit.JavascriptInterface <methods>;
}
-keepattributes JavascriptInterface

# WorkManager instantiates this worker by class name in release builds
-keep class com.nuvora.browser.pulse.PulseSyncWorker { *; }
