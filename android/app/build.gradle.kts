plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
    id("com.google.devtools.ksp")
}

android {
    namespace = "id.geoforcecare"
    compileSdk = 34

    defaultConfig {
        applicationId = "id.geoforcecare"
        minSdk = 26
        targetSdk = 34
        versionCode = 5
        versionName = "0.3.0"

        // Development backend reached through `adb reverse tcp:8001 tcp:8001`
        // (works for both the emulator and a USB device). Production uses HTTPS.
        buildConfigField("String", "GFC_API_BASE_URL", "\"http://127.0.0.1:8001\"")

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    flavorDimensions += "kind"

    productFlavors {
        // Two separate APKs: hiker beacons, KRB receives and relays. The kind is
        // compiled into the build so a QR for the other variant is rejected.
        create("hiker") {
            dimension = "kind"
            applicationIdSuffix = ".hiker"
            versionNameSuffix = "-hiker"
            resValue("string", "app_name", "GeoForceCare Pendaki")
            buildConfigField("String", "GFC_KIND", "\"hiker\"")
        }
        create("krb") {
            dimension = "kind"
            applicationIdSuffix = ".krb"
            versionNameSuffix = "-krb"
            resValue("string", "app_name", "GeoForceCare KRB")
            buildConfigField("String", "GFC_KIND", "\"krb_resident\"")
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = false
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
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
        compose = true
        buildConfig = true
    }

    sourceSets {
        // The golden vectors are shared with the Rust and Kotlin tests
        // (CLAUDE.md §6.1); the instrumented test reads them from assets.
        getByName("androidTest").assets.srcDir("../../crates/gfc-protocol/tests")
    }

    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.10.01")
    implementation(composeBom)
    androidTestImplementation(composeBom)

    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-service:2.8.7")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    debugImplementation("androidx.compose.ui:ui-tooling")

    implementation("androidx.room:room-runtime:2.6.1")
    implementation("androidx.room:room-ktx:2.6.1")
    ksp("androidx.room:room-compiler:2.6.1")

    implementation("androidx.work:work-runtime-ktx:2.9.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

    // UniFFI's Kotlin bindings call into the native library through JNA.
    implementation("net.java.dev.jna:jna:5.14.0@aar")

    // Offline QR scanning for the activation payload (Apache-2.0, ZXing core).
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.9.0")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test:rules:1.6.1")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.6.1")
}
