plugins {
    java
    application
}

group = "dev.developaa"
version = "0.1.0"

dependencies {
    implementation(project(":core"))
}

java {
    sourceCompatibility = JavaVersion.VERSION_21
    targetCompatibility = JavaVersion.VERSION_21
}

application {
    mainClass.set("dev.developaa.probe.ConformanceProbe")
}

tasks.withType<JavaCompile>().configureEach {
    options.release.set(21)
    options.encoding = "UTF-8"
}
