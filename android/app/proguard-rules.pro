# Preserve @JavascriptInterface methods exposed on the trusted Nuvora UI bridge
-keepclassmembers class com.nuvora.browser.bridge.NuvoraJsBridge {
    @android.webkit.JavascriptInterface <methods>;
}
-keepattributes JavascriptInterface
