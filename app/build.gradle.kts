plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "ge.transcribe"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "ge.transcribe"   // the first name; a new id would install as a second app
        minSdk = 29          // first Android with playback capture
        targetSdk = 36
        versionCode = 7
        versionName = "0.6.1"
        // Phones are arm64. Build with -PwithX86 to add the emulator library.
        ndk { abiFilters += if (project.hasProperty("withX86")) listOf("arm64-v8a", "x86_64") else listOf("arm64-v8a") }
    }
    // The same key for every build, so that each installs over the last one.
    signingConfigs { getByName("debug") { storeFile = rootProject.file("debug.keystore") } }
    buildTypes { release {   // what people get: closed to debuggers
        signingConfig = signingConfigs.getByName("debug")
        vcsInfo.include = false
    } }
    androidResources { noCompress += "tzf" }   // the engine reads the model in place, see ModelFiles
    testOptions { unitTests.isIncludeAndroidResources = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

// The unit test runs the real engine, so it needs a library for this computer: tools/build-native.sh --host
dependencies {
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
    testImplementation("org.json:json:20250517")
}
tasks.withType<Test>().configureEach {
    forkEvery = 1   // a library can be loaded only once in a process, and both test classes use the engine
    systemProperty("java.library.path", rootProject.file("build/host").path)
    testLogging.showStandardStreams = true
}
