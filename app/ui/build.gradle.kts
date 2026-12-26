plugins {
    kotlin("multiplatform")
    kotlin("plugin.serialization")
    kotlin("plugin.compose")
    id("org.jetbrains.compose")
}
kotlin {
    jvm()
    jvmToolchain(21)
    sourceSets {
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
