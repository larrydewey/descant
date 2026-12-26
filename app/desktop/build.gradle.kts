import org.jetbrains.compose.desktop.application.dsl.TargetFormat

plugins {
    kotlin("jvm")
    kotlin("plugin.compose")
    id("org.jetbrains.compose")
}
kotlin { jvmToolchain(21) }
dependencies {
    implementation(project(":ui"))
    implementation(compose.desktop.currentOs)
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-swing:1.11.0")
}

val root = rootDir.parentFile
val release = root.resolve("cli/Cargo.toml").readLines().first { it.startsWith("version") }.substringAfter('"').substringBefore('"')

// What sits beside the program: the Rust library, the sounds and the licenses.
val files by tasks.registering(Sync::class) {
    val lib = System.mapLibraryName("descant")
    from(root.resolve("target/release")) { include(lib) }
    from(root.resolve("assets/sounds.sf2"))
    from(root.resolve("LICENSE"))
    from(root.resolve("assets")) { include("*.txt"); into("licenses") }
    from(root.resolve("assets/fonts")) { include("*-OFL.txt"); into("licenses") }
    from(root.resolve("target/THIRD-PARTY.txt")) { into("licenses") }
    into(layout.buildDirectory.dir("files/common"))
    val need = listOf(root.resolve("target/release/$lib"), root.resolve("assets/sounds.sf2"))
    doFirst {
        for (f in need) check(f.exists()) { "Missing $f. Run: cargo build --release && python3 tools/get_sounds.py" }
    }
}
tasks.matching { it.name == "prepareAppResources" || it.name.startsWith("createDistributable") }.configureEach { dependsOn(files) }

compose.desktop.application {
    mainClass = "descant.MainKt"
    jvmArgs("-Xmx1500m", "--enable-native-access=ALL-UNNAMED")
    nativeDistributions {
        targetFormats(TargetFormat.Deb, TargetFormat.Msi, TargetFormat.Dmg)
        packageName = "Descant"
        packageVersion = release
        description = "Write music"
        vendor = "Larry Dewey"
        copyright = "Copyright (c) 2026 Larry Dewey. MIT license."
        licenseFile.set(root.resolve("LICENSE"))
        appResourcesRootDir.set(layout.buildDirectory.dir("files"))
        modules("java.instrument", "jdk.unsupported")
        fileAssociation("application/x-descant", "descant", "Descant song")
        linux {
            packageName = "descant"
            iconFile.set(project.file("icons/icon.png"))
            menuGroup = "AudioVideo;Audio;Music"
            appCategory = "sound"
        }
        windows {
            iconFile.set(project.file("icons/icon.ico"))
            menu = true
            shortcut = true
            perUserInstall = true
            dirChooser = true
            upgradeUuid = "6b1f0c1e-6a0e-4f0e-9c55-2d1f0a4b7d10"
        }
        macOS {
            iconFile.set(project.file("icons/icon.icns"))
            bundleID = "app.descant.Descant"
            // Packages for macOS may not start with 0.
            packageVersion = release.replaceFirst("0.", "1.")
            infoPlist {
                extraKeysRawXml = "<key>NSMicrophoneUsageDescription</key><string>Descant listens when you hum a tune, to write it down.</string>"
            }
        }
    }
    buildTypes.release.proguard { isEnabled.set(false) }
}
