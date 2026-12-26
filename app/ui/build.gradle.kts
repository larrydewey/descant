plugins {
    kotlin("multiplatform")
    kotlin("plugin.serialization")
    kotlin("plugin.compose")
    id("org.jetbrains.compose")
    id("com.android.kotlin.multiplatform.library") apply false
}
val phones = providers.gradleProperty("phone").isPresent
if (phones) apply(plugin = "com.android.kotlin.multiplatform.library")

kotlin {
    jvm()
    jvmToolchain(21)
    if (phones) (this as ExtensionAware).extensions.configure<com.android.build.api.dsl.KotlinMultiplatformAndroidLibraryTarget>("android") {
        namespace = "descant.ui"
        compileSdk { version = release(37) { minorApiLevel = 2 } }
        minSdk = 29
        androidResources.enable = true
    }
    sourceSets {
        // The way to the Rust side is the same on a computer and on Android.
        jvmMain { kotlin.srcDir("src/jvmAndAndroid/kotlin") }
        if (phones) getByName("androidMain") { kotlin.srcDir("src/jvmAndAndroid/kotlin") }
        commonMain.dependencies {
            api("org.jetbrains.compose.foundation:foundation:1.13.0")
            api("org.jetbrains.compose.material3:material3:1.13.0")
            implementation("org.jetbrains.compose.components:components-resources:1.13.0")
            implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
        }
        jvmTest.dependencies {
            implementation(kotlin("test-junit"))
            implementation("org.jetbrains.compose.ui:ui-test-junit4:1.13.0")
            implementation(compose.desktop.currentOs)
        }
    }
}
compose.resources { packageOfResClass = "descant.res" }

tasks.withType<Test>().configureEach {
    systemProperty("descant.native", rootDir.resolve("../target/release/" + System.mapLibraryName("descant")).path)
    maxHeapSize = "2g"
}
