import java.util.Properties
import javax.inject.Inject

plugins {
    id("com.android.application")
}

// The Cargo workspace is the parent of `android/`.
val workspaceDir: File = rootProject.projectDir.parentFile

/** `version` from `[workspace.package]` in the root Cargo.toml. */
val appVersion: String = Regex("""(?m)^version\s*=\s*"([^"]+)"""")
    .find(workspaceDir.resolve("Cargo.toml").readText())
    ?.groupValues?.get(1) ?: "0.0.0"

/** 1.2.3 -> 10203 */
val appVersionCode: Int = appVersion.split(".").map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
    .let { (it + listOf(0, 0, 0)).take(3) }
    .let { (major, minor, patch) -> major * 10000 + minor * 100 + patch }
    .coerceAtLeast(1)

// Release signing: android/keystore.properties (gitignored) points at android/release.keystore.
val keystorePropsFile: File = rootProject.file("keystore.properties")
val keystoreProps = Properties().apply {
    if (keystorePropsFile.isFile) keystorePropsFile.inputStream().use { load(it) }
}
val hasReleaseKey = keystorePropsFile.isFile &&
    listOf("storeFile", "storePassword", "keyAlias", "keyPassword").all { keystoreProps.getProperty(it) != null }

android {
    namespace = "dev.johnnydevelops.stundo"
    compileSdk = 36
    ndkVersion = "30.0.14904198"

    defaultConfig {
        applicationId = "dev.johnnydevelops.stundo"
        minSdk = 26
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersion
    }

    signingConfigs {
        if (hasReleaseKey) {
            create("release") {
                storeFile = rootProject.file(keystoreProps.getProperty("storeFile"))
                storePassword = keystoreProps.getProperty("storePassword")
                keyAlias = keystoreProps.getProperty("keyAlias")
                keyPassword = keystoreProps.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        debug {
            // Debuggable (the default for debug) so `adb shell run-as` can reach the files.
            isDebuggable = true
        }
        release {
            isDebuggable = false
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            if (hasReleaseKey) signingConfig = signingConfigs.getByName("release")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        jniLibs {
            // Needed by NativeActivity, which dlopens the library from the APK's lib dir.
            useLegacyPackaging = false
        }
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.work:work-runtime-ktx:2.11.2")
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
}

// ---------------------------------------------------------------------------
// Rust: builds libstundo.so with cargo-ndk (`cargo install cargo-ndk`) for every ABI in
// the `rustAbis` property, into a per-variant directory that AGP packages as jniLibs.
// ---------------------------------------------------------------------------

abstract class CargoNdkTask : DefaultTask() {
    @get:OutputDirectory abstract val outDir: DirectoryProperty
    @get:Input abstract val abis: ListProperty<String>
    /** Cargo profile: "release" or "dev". */
    @get:Input abstract val profile: Property<String>

    /** Build with the `demo` feature (developer builds). */
    @get:Input abstract val demo: Property<Boolean>
    @get:Internal abstract val workspace: DirectoryProperty
    @get:Internal abstract val sdkDir: DirectoryProperty
    @get:Internal abstract val ndkDir: DirectoryProperty
    @get:Inject abstract val execOps: ExecOperations

    init {
        // Cargo does its own up-to-date checks; always ask it.
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun build() {
        val out = outDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        val sdk = sdkDir.get().asFile
        val home = System.getProperty("user.home")
        val cargo = File(home, ".cargo/bin/cargo").takeIf { it.canExecute() }?.path ?: "cargo"
        val args = mutableListOf("ndk", "--platform", "26")
        abis.get().forEach { args += listOf("-t", it) }
        args += listOf("-o", out.path, "build", "-p", "stundo", "--lib", "--profile", profile.get())
        if (demo.get()) args += listOf("--features", "demo")
        execOps.exec {
            workingDir = workspace.get().asFile
            executable = cargo
            args(args)
            environment("ANDROID_HOME", sdk.path)
            environment("ANDROID_SDK_ROOT", sdk.path)
            environment("ANDROID_NDK_HOME", ndkDir.get().asFile.path)
            // Slint's android backend compiles a Java helper against this jar.
            environment("ANDROID_JAR", File(sdk, "platforms/android-36/android.jar").path)
            environment("PATH", "$home/.cargo/bin:" + System.getenv("PATH"))
        }
    }
}

val rustAbis: List<String> = providers.gradleProperty("rustAbis").getOrElse("arm64-v8a,x86_64")
    .split(",").map { it.trim() }.filter { it.isNotEmpty() }
val rustProfile: String = providers.gradleProperty("rustProfile").getOrElse("release")

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar { it.uppercase() }
        val task = tasks.register<CargoNdkTask>("cargoBuild$name") {
            group = "rust"
            description = "Builds libstundo.so for $rustAbis ($rustProfile profile)"
            abis.set(rustAbis)
            profile.set(rustProfile)
            // Demo accounts only in debug (developer) builds.
            demo.set(variant.buildType == "debug")
            workspace.set(workspaceDir)
            sdkDir.set(sdkComponents.sdkDirectory)
            ndkDir.set(sdkComponents.ndkDirectory)
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(task, CargoNdkTask::outDir)
    }
}

// Release builds must be signed with the project key: fail early and clearly without it.
val checkReleaseSigning = tasks.register("checkReleaseSigning") {
    val ok = hasReleaseKey
    val path = keystorePropsFile.path
    doLast {
        if (!ok) {
            throw GradleException(
                "Release signing is not configured: $path is missing or incomplete.\n" +
                    "It needs storeFile, storePassword, keyAlias and keyPassword " +
                    "(see README, \"Android\")."
            )
        }
    }
}
tasks.matching { it.name == "preReleaseBuild" }.configureEach { dependsOn(checkReleaseSigning) }
