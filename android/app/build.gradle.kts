plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
    id("com.squareup.wire")
}

android {
    namespace = "dev.androidcode.app"
    compileSdk = 35

    defaultConfig {
        applicationId = "dev.androidcode.app"
        minSdk = 28
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0-mvp"

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            // Only ship 64-bit ABIs that bundle our native Rust runtime (prevents 32-bit
            // AndroidX stubs like armeabi-v7a/x86 from causing UnsatisfiedLinkError).
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
        vectorDrawables {
            useSupportLibrary = true
        }
    }

    flavorDimensions += "distribution"

    productFlavors {
        create("sideload") {
            dimension = "distribution"
            applicationId = "dev.androidcode.app.sideload"
            targetSdk = 28
            buildConfigField("String", "DISTRIBUTION_FLAVOR", "\"sideload\"")
            buildConfigField("boolean", "LOCAL_PACKS_ENABLED", "true")
        }
        create("play") {
            dimension = "distribution"
            applicationId = "dev.androidcode.app"
            targetSdk = 35
            buildConfigField("String", "DISTRIBUTION_FLAVOR", "\"play\"")
            buildConfigField("boolean", "LOCAL_PACKS_ENABLED", "false")
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        isCoreLibraryDesugaringEnabled = true
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

wire {
    sourcePath {
        srcDir(rootProject.file("../proto"))
    }
    kotlin {
        android = false
    }
}

dependencies {
    implementation(project(":terminal-emulator-ext"))

    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.4")

    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.documentfile:documentfile:1.0.1")
    implementation("androidx.webkit:webkit:1.12.1")
    implementation("androidx.work:work-runtime-ktx:2.10.0")
    implementation("androidx.browser:browser:1.8.0")
    implementation("androidx.biometric:biometric:1.1.0")

    implementation(platform("androidx.compose:compose-bom:2024.12.01"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")

    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("com.squareup.wire:wire-runtime:5.1.0")

    implementation(platform("io.github.Rosemoe.sora-editor:bom:0.23.5"))
    implementation("io.github.Rosemoe.sora-editor:editor")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.9.0")

    androidTestImplementation(platform("androidx.compose:compose-bom:2024.12.01"))
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test:rules:1.6.1")
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")

    debugImplementation("androidx.compose.ui:ui-tooling")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}

val webUiDistDir = project.file("../../web-ui/dist")
val webUiAssetsDir = project.layout.projectDirectory.dir("src/main/assets/ui")

val syncWebUiAssets by tasks.registering(Copy::class) {
    description = "Copies offline web-ui/dist bundle into app assets/ui when present."
    group = "build"
    onlyIf { webUiDistDir.exists() && webUiDistDir.isDirectory }
    doFirst {
        project.delete(webUiAssetsDir.asFile)
    }
    from(webUiDistDir)
    into(webUiAssetsDir)
}

tasks.named("preBuild") {
    dependsOn(syncWebUiAssets)
}

tasks.matching { it.name.startsWith("merge") && it.name.endsWith("Assets") }.configureEach {
    dependsOn(syncWebUiAssets)
}
