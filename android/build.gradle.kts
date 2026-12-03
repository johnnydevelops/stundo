import java.util.Properties

plugins {
    id("com.android.application") version "9.4.1" apply false
    // Compose compiler for :wear; its version must match the Kotlin that AGP bundles.
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.10" apply false
}

// Shared by :app and :wear. The watch app is installed under the phone's application id
// (the Data Layer only connects apps with the same id and signing key), so both read the
// version and the release key from here.

// The Cargo workspace is the parent of `android/`.
val workspaceDir: File = rootDir.parentFile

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
val keystorePropsFile: File = file("keystore.properties")
val keystoreProps = Properties().apply {
    if (keystorePropsFile.isFile) keystorePropsFile.inputStream().use { load(it) }
}
val hasReleaseKey = keystorePropsFile.isFile &&
    listOf("storeFile", "storePassword", "keyAlias", "keyPassword").all { keystoreProps.getProperty(it) != null }

extra["workspaceDir"] = workspaceDir
extra["appVersion"] = appVersion
extra["appVersionCode"] = appVersionCode
extra["keystoreProps"] = keystoreProps
extra["hasReleaseKey"] = hasReleaseKey

// Release builds must be signed with the project key: fail early and clearly without it.
subprojects {
    val checkReleaseSigning = tasks.register("checkReleaseSigning") {
        val ok = hasReleaseKey
        val path = keystorePropsFile.path
        doLast {
            if (!ok) {
                throw GradleException(
                    "Release signing is not configured: $path is missing or incomplete.\n" +
                        "It needs storeFile, storePassword, keyAlias and keyPassword " +
                        "(see docs/DEVELOPMENT.md, \"Android\")."
                )
            }
        }
    }
    tasks.matching { it.name == "preReleaseBuild" }.configureEach { dependsOn(checkReleaseSigning) }
}
