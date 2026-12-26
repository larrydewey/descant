pluginManagement {
    repositories { gradlePluginPortal(); mavenCentral(); google() }
}
dependencyResolutionManagement {
    repositories { mavenCentral(); google() }
}
rootProject.name = "descant"
include(":ui", ":desktop")
// The phone app needs the Android tools, so it joins only when asked for, with -Pphone.
if (providers.gradleProperty("phone").isPresent) include(":android")

