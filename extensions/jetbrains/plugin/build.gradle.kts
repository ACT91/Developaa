plugins {
    java
    id("org.jetbrains.intellij.platform") version "2.1.0"
}

group = "dev.developaa"
version = "0.1.0"

repositories {
    mavenCentral()
    intellijPlatform {
        defaultRepositories()
        intellijDependencies()
    }
}

dependencies {
    implementation(project(":core"))
    intellijPlatform {
        intellijIdeaCommunity("2024.3.1")
        instrumentationTools()
    }
}

java {
    sourceCompatibility = JavaVersion.VERSION_21
    targetCompatibility = JavaVersion.VERSION_21
}

tasks.withType<JavaCompile>().configureEach {
    options.release.set(21)
    options.encoding = "UTF-8"
}

intellijPlatform {
    pluginConfiguration {
        id = "dev.developaa.jetbrains"
        name = "Developaa"
        version = "0.1.0"
        ideaVersion {
            sinceBuild = "243"
        }
    }
}
