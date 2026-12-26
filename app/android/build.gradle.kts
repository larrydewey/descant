plugins {
    id("com.android.application")
    kotlin("plugin.compose")
}
val root = rootDir.parentFile
val number = root.resolve("cli/Cargo.toml").readLines().first { it.startsWith("version") }.substringAfter('"').substringBefore('"')
val stage = layout.buildDirectory.dir("native")
val sounds = layout.buildDirectory.dir("sounds")

val nativeFiles by tasks.registering(Sync::class) {
    for ((target, abi) in listOf("aarch64-linux-android" to "arm64-v8a", "x86_64-linux-android" to "x86_64"))
        from(root.resolve("target/$target/release/libdescant.so")) { into(abi) }
    into(stage)
}
val soundFiles by tasks.registering(Sync::class) {
    from(root.resolve("assets/sounds.sf2"), root.resolve("LICENSE"), root.resolve("target/THIRD-PARTY.txt"), root.resolve("assets/FLUIDR3-LICENSE.txt"))
    into(sounds)
}
android {
    namespace = "app.descant"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "app.descant"
        minSdk = 29
        targetSdk = 36
        versionName = number
        versionCode = number.split('.').fold(0) { n, x -> n * 1000 + x.toInt() }
    }
    sourceSets["main"].jniLibs.directories.add(stage.get().asFile.path)
    sourceSets["main"].assets.directories.add(sounds.get().asFile.path)
    signingConfigs {
        System.getenv("DESCANT_KEYSTORE")?.let { path ->
            create("release") {
                storeFile = file(path)
                storePassword = System.getenv("DESCANT_KEYSTORE_PASSWORD")
                keyAlias = "descant"
                keyPassword = System.getenv("DESCANT_KEYSTORE_PASSWORD")
            }
        }
    }
    buildTypes {
        release { signingConfig = signingConfigs.findByName("release") }
    }
    lint { checkReleaseBuilds = false }
}
kotlin { jvmToolchain(21) }
tasks.named("preBuild") { dependsOn(nativeFiles, soundFiles) }
dependencies {
    implementation(project(":ui"))
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
}
