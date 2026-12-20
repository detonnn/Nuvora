import java.io.File

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

fun readNuvoraProjectVersion(): String {
    val envVersion = System.getenv("NUVORA_RELEASE_VERSION")?.trim()?.removePrefix("v")
    if (!envVersion.isNullOrEmpty()) return envVersion

    val cargoToml = rootProject.projectDir.parentFile.resolve("Cargo.toml")
    if (cargoToml.isFile) {
        val regex = Regex("""(?m)^version\s*=\s*"([^"]+)"""")
        val match = regex.find(cargoToml.readText())
        if (match != null) {
            return match.groupValues[1].trim()
        }
    }
    return "1.0.0"
}

fun computeVersionCode(semver: String): Int {
    val envCode = System.getenv("NUVORA_VERSION_CODE")?.trim()?.toIntOrNull()
    if (envCode != null && envCode > 0) return envCode

    val core = semver.substringBefore('-').substringBefore('+')
    val parts = core.split('.').map { it.toIntOrNull() ?: 0 }
    val major = parts.getOrElse(0) { 1 }.coerceIn(0, 999)
    val minor = parts.getOrElse(1) { 0 }.coerceIn(0, 99)
    val patch = parts.getOrElse(2) { 0 }.coerceIn(0, 99)
    return (major * 10_000 + minor * 100 + patch).coerceAtLeast(1)
}

val nuvoraVersionName = readNuvoraProjectVersion()
val nuvoraVersionCode = computeVersionCode(nuvoraVersionName)

fun buildConfigString(raw: String): String =
    "\"" + raw.replace("\\", "\\\\").replace("\"", "\\\"") + "\""

fun readPulseSetting(envName: String, propertyName: String, defaultValue: String): String {
    val envValue = System.getenv(envName)?.trim()
    if (!envValue.isNullOrEmpty()) return envValue
    val propValue = providers.gradleProperty(propertyName).orNull?.trim()
    if (!propValue.isNullOrEmpty()) return propValue
    return defaultValue
}

val pulseFeedUrl = readPulseSetting(
    "NUVORA_PULSE_FEED_URL",
    "nuvora.pulse.feedUrl",
    "https://raw.githubusercontent.com/detonnn/Nuvora/main/pulse-feed.json"
)
val pulseReleasesApiUrl = readPulseSetting(
    "NUVORA_PULSE_RELEASES_URL",
    "nuvora.pulse.releasesUrl",
    "https://api.github.com/repos/detonnn/Nuvora/releases/latest"
)

val releaseKeystorePath = System.getenv("NUVORA_KEYSTORE_PATH")?.trim().orEmpty()
val releaseKeystorePassword = System.getenv("NUVORA_KEYSTORE_PASSWORD").orEmpty()
val releaseKeyAlias = System.getenv("NUVORA_KEY_ALIAS")?.trim().orEmpty()
val releaseKeyPassword = System.getenv("NUVORA_KEY_PASSWORD").orEmpty()
val hasProductionSigning =
    releaseKeystorePath.isNotEmpty() &&
        File(releaseKeystorePath).isFile &&
        releaseKeystorePassword.isNotEmpty() &&
        releaseKeyAlias.isNotEmpty() &&
        releaseKeyPassword.isNotEmpty()
val requireProductionSigning = System.getenv("NUVORA_REQUIRE_PRODUCTION_SIGNING")?.trim() == "1"

if (requireProductionSigning && !hasProductionSigning) {
    throw GradleException(
        "Production signing is required but missing. Configure NUVORA_KEYSTORE_PATH/NUVORA_KEYSTORE_PASSWORD/NUVORA_KEY_ALIAS/NUVORA_KEY_PASSWORD " +
            "(and ensure the keystore file exists). Refusing to produce a debug-signed production release."
    )
}

android {
    namespace = "com.nuvora.browser"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.nuvora.browser"
        minSdk = 26
        targetSdk = 35
        versionCode = nuvoraVersionCode
        versionName = nuvoraVersionName

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        buildConfigField("Boolean", "PRODUCTION_SIGNED", hasProductionSigning.toString())
        buildConfigField("String", "PULSE_FEED_URL", buildConfigString(pulseFeedUrl))
        buildConfigField("String", "PULSE_RELEASES_API_URL", buildConfigString(pulseReleasesApiUrl))
    }

    signingConfigs {
        if (hasProductionSigning) {
            create("release") {
                storeFile = File(releaseKeystorePath)
                storePassword = releaseKeystorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
                enableV1Signing = true
                enableV2Signing = true
            }
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
            isDebuggable = true
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
            // Production signing is required for published releases (enforced in CI via
            // NUVORA_REQUIRE_PRODUCTION_SIGNING=1). Local `assembleRelease` may fall back to the
            // debug key for installability and is marked via BuildConfig.PRODUCTION_SIGNED=false.
            signingConfig = if (hasProductionSigning) {
                signingConfigs.getByName("release")
            } else {
                logger.lifecycle(
                    "[Nuvora] Production signing secrets (NUVORA_KEYSTORE_*) not set; " +
                        "signing app-release.apk with fallback debug keystore (non-production, not for GitHub Release)."
                )
                signingConfigs.getByName("debug")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        buildConfig = true
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

val repoRoot: File = rootProject.projectDir.parentFile
val assetsOutDir: File = layout.projectDirectory.dir("src/main/assets").asFile

val syncSharedNuvoraAssets by tasks.registering {
    group = "nuvora"
    description = "Syncs shared React frontend bundle, Nuvora brand wallpapers/logo, and adblock filters into Android assets."

    val feDist = repoRoot.resolve("frontend/dist")
    val uiDir = repoRoot.resolve("ui")
    val filtersFile = repoRoot.resolve("src/adblock/default_filters.txt")

    inputs.dir(feDist)
    inputs.file(uiDir.resolve("logo.png"))
    inputs.dir(uiDir.resolve("wallpapers"))
    inputs.file(filtersFile)
    outputs.dir(assetsOutDir)

    doLast {
        check(feDist.resolve("index.html").isFile) {
            "Frontend bundle not found at ${feDist.absolutePath}. Run `npm run build` in frontend/ first."
        }
        assetsOutDir.deleteRecursively()

        val uiTarget = assetsOutDir.resolve("ui")
        feDist.copyRecursively(uiTarget, overwrite = true)
        uiDir.resolve("logo.png").copyTo(uiTarget.resolve("logo.png"), overwrite = true)
        uiDir.resolve("wallpapers").copyRecursively(uiTarget.resolve("wallpapers"), overwrite = true)

        val filterTarget = assetsOutDir.resolve("filters/default_filters.txt")
        filterTarget.parentFile.mkdirs()
        filtersFile.copyTo(filterTarget, overwrite = true)
    }
}

tasks.named("preBuild") {
    dependsOn(syncSharedNuvoraAssets)
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.activity:activity-ktx:1.9.3")
    implementation("androidx.webkit:webkit:1.12.1")
    implementation("androidx.work:work-runtime:2.10.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
