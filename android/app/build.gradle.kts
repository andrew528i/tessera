plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val rustLibraries = rootProject.layout.buildDirectory.dir("rust/jniLibs")
val rustBindings = rootProject.layout.buildDirectory.dir("rust/kotlin")

val release: String = providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.toml")).asText.get()
    .lineSequence()
    .map { it.substringBefore('#').trim() }
    .dropWhile { it != "[workspace.package]" }
    .drop(1)
    .takeWhile { !it.startsWith("[") }
    .firstNotNullOfOrNull { Regex("""^version\s*=\s*"([^"]+)"$""").find(it)?.groupValues?.get(1) }
    ?: error("Cargo.toml has no version in [workspace.package]")

val firebase: Map<String, String> = providers.gradleProperty("tessera.firebase").orNull
    ?.let(::file)
    ?.takeIf { it.isFile }
    ?.let { services ->
        @Suppress("UNCHECKED_CAST")
        val parsed = groovy.json.JsonSlurper().parse(services) as Map<String, Any?>
        val project = parsed["project_info"] as Map<String, Any?>
        val clients = parsed["client"] as List<Map<String, Any?>>
        val client = clients.first { ((it["client_info"] as Map<*, *>)["android_client_info"] as Map<*, *>)["package_name"] == "dev.panzer.tessera" }
        mapOf(
            "FIREBASE_PROJECT" to project["project_id"] as String,
            "FIREBASE_SENDER" to project["project_number"] as String,
            "FIREBASE_APP" to (client["client_info"] as Map<*, *>)["mobilesdk_app_id"] as String,
            "FIREBASE_KEY" to ((client["api_key"] as List<*>).first() as Map<*, *>)["current_key"] as String,
        )
    }
    .orEmpty()

android {
    namespace = "dev.panzer.tessera"
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "dev.panzer.tessera"
        minSdk = 33
        targetSdk = 37
        versionCode = 4
        versionName = release
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }

        listOf("FIREBASE_PROJECT", "FIREBASE_SENDER", "FIREBASE_APP", "FIREBASE_KEY").forEach { name ->
            buildConfigField("String", name, "\"${firebase[name].orEmpty()}\"")
        }
    }

    signingConfigs {
        create("release") {
            storeFile = file(providers.gradleProperty("tessera.keystore").get())
            storePassword = providers.gradleProperty("tessera.keystorePassword").get()
            keyAlias = "tessera"
            keyPassword = providers.gradleProperty("tessera.keystorePassword").get()
        }
        create("upload") {
            storeFile = file(providers.gradleProperty("tessera.uploadKeystore").get())
            storePassword = providers.gradleProperty("tessera.uploadKeystorePassword").get()
            keyAlias = "tessera"
            keyPassword = providers.gradleProperty("tessera.uploadKeystorePassword").get()
        }
    }

    flavorDimensions += "store"
    productFlavors {
        create("full") {
            dimension = "store"
            signingConfig = signingConfigs.getByName("release")
            buildConfigField("boolean", "SMS", "true")
            buildConfigField("boolean", "NOTIFICATION_CODES", "true")
        }
        create("play") {
            dimension = "store"
            signingConfig = signingConfigs.getByName("upload")
            buildConfigField("boolean", "SMS", "false")
            buildConfigField("boolean", "NOTIFICATION_CODES", "false")
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    sourceSets {
        getByName("main") {
            jniLibs.directories.add(rustLibraries.get().asFile.path)
            kotlin.directories.add(rustBindings.get().asFile.path)
        }
    }

    androidResources {
        generateLocaleConfig = true
        localeFilters += listOf("en", "ru", "de", "es", "pt-rBR", "fr", "pl", "it", "ja")
    }

    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures {
        buildConfig = true
        compose = true
    }
}

abstract class Shortcuts : DefaultTask() {
    @get:Input
    abstract val applicationId: Property<String>

    @get:InputFile
    abstract val template: RegularFileProperty

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    @TaskAction
    fun write() {
        val shortcuts = output.file("xml/shortcuts.xml").get().asFile
        shortcuts.parentFile.mkdirs()
        shortcuts.writeText(template.get().asFile.readText().replace("\${applicationId}", applicationId.get()))
    }
}

androidComponents {
    onVariants { variant ->
        val shortcuts = tasks.register<Shortcuts>("generate${variant.name.replaceFirstChar(Char::uppercase)}Shortcuts") {
            applicationId.set(variant.applicationId)
            template.set(layout.projectDirectory.file("src/main/res/xml/shortcuts.xml"))
        }
        variant.sources.res?.addGeneratedSourceDirectory(shortcuts, Shortcuts::output)
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.process)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.androidx.biometric)
    implementation(libs.androidx.fragment)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    implementation(libs.androidx.work.runtime)
    implementation(libs.androidx.autofill)
    implementation(libs.androidx.credentials)
    implementation(libs.androidx.credentials.play.services.auth)
    implementation(platform(libs.firebase.bom))
    implementation(libs.firebase.messaging)
    implementation(libs.zxing.core)
    implementation("${libs.jna.get()}@aar")
    testImplementation(libs.jna)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.material.icons)
    implementation(libs.kotlinx.coroutines.android)
    testImplementation(libs.junit)
    testImplementation(libs.json)
    testImplementation(libs.kotlinx.coroutines.test)
    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.androidx.test.junit)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.uiautomator)
    androidTestImplementation(libs.compose.ui.test.junit4)
    androidTestImplementation(libs.kotlinx.coroutines.test)
    androidTestImplementation(libs.androidx.work.testing)
    debugImplementation(libs.compose.ui.test.manifest)
}

tasks.withType<Test>().configureEach {
    systemProperty("jna.library.path", rootProject.file("../target/release").absolutePath)
    listOf("soakSeconds", "soakDeadline", "soakStartSeed").forEach { key ->
        val value = providers.gradleProperty("tessera.$key").orNull
        if (value != null) systemProperty("tessera.$key", value)
    }
}
