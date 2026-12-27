# Create Android packages (APKs) from native Rust crates

[![Actions Status](https://github.com/mlm-games/cargo-rapk/actions/workflows/rust.yml/badge.svg)](https://github.com/mlm-games/cargo-rapk/actions)
[![Latest version](https://img.shields.io/crates/v/cargo-rapk.svg?logo=rust)](https://crates.io/crates/cargo-rapk)
[![MSRV](https://img.shields.io/badge/rustc-1.70.0+-ab6000.svg)](https://blog.rust-lang.org/2023/06/01/Rust-1.70.0.html)
[![Documentation](https://docs.rs/cargo-rapk/badge.svg)](https://docs.rs/cargo-rapk)
[![Lines of code](https://tokei.rs/b1/github/mlm-games/cargo-rapk)](https://github.com/mlm-games/cargo-rapk)
![MIT](https://img.shields.io/badge/License-MIT-green.svg)
![Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-green.svg)

Tool for creating Android packages from native Rust crates, requiring minimal setup and tooling.  Ideal for apps that provide a [`NativeActivity`] via the [`rndk` crate].

[`NativeActivity`]: https://developer.android.com/reference/android/app/NativeActivity
[`rndk` crate]: https://crates.io/crates/rndk

## Installation

From crates.io:

```console
$ cargo install cargo-rapk
```

From locally downloaded or cloned source:

```console
$ cargo install --path cargo-rapk/
```

## Crate configuration

Android and thus `cargo-rapk` require the [Cargo Target] to be a Shared Library, corresponding to Rust's `cdylib` `crate-type`.  For the sole library in a crate, configure this as follows in `Cargo.toml`:

```toml
[lib]
# Optionally supports a different library location using `path = "..."`
crate-type = ["cdylib"]
```

Example targets must be identified by their `name` or `path` in the list of `example`s:

```toml
[[example]]
name = "example_name" # Matching the filename in `examples/example_name.rs`, unless specified otherwise with `path = "..."`
crate-type = ["cdylib"]
```

[Cargo Target]: https://doc.rust-lang.org/cargo/reference/cargo-targets.html

## Commands

- `build`: Compile the selected crate and package it into an APK
- `run`: Compile, install and run the selected crate/package on an attached Android device via `adb`
- `gdb`: Start a gdb session on an attached Android device via `adb`, with symbols loaded

Invoke `cargo rapk help` for a more detailed overview of all available commands and their options (`cargo rapk run --help` or `cargo rapk help run` for example).

### Target selection

Like `cargo`, the above subcommands from `cargo rapk` support selecting the target to build and/or run using `--package`/`-p` (which picks the library target inside the crate) or `--example`, as long as the Cargo Target is a `cdylib` as described above.

### Page sizes

Android 15 devices may run with 16KiB pages. Libraries are linked with
`-Wl,-z,max-page-size=16384` for NDK versions older than r28 (which align by
default) and `zipalign`ed to a 16KiB page boundary, so the APK can be `mmap`ed
straight out of the archive. Older `build-tools` releases lack the `zipalign -P`
flag needed for this; on those, the `CARGO_RAPK_PAGE_SIZE_KB` environment
variable can set the page size explicitly (`4`, `16` or `64`).

### Rustflags

`cargo rapk` has to export `CARGO_ENCODED_RUSTFLAGS` so that its linker
arguments reach transitive `cdylib` builds, and Cargo gives that environment
variable precedence over its configuration files. To keep configuration from
being silently dropped, `build.rustflags` and `target.<triple>.rustflags` are
resolved from the Cargo configuration hierarchy and merged in, following the
same precedence Cargo applies. `target.<cfg>.rustflags` entries cannot be
evaluated without the target's full `rustc --print cfg` set and are reported
rather than applied; set `RUSTFLAGS` to use those.

## Manifest

`cargo rapk` reads additional configuration from Cargo's `[package.metadata]` table. The following configuration options are supported by `cargo rapk` under `[package.metadata.android]`:

```toml
[package.metadata.android]
# Specifies the package property of the manifest.
package = "com.foo.bar"

# Specifies the array of targets to build for.
build_targets = [ "armv7-linux-androideabi", "aarch64-linux-android", "i686-linux-android", "x86_64-linux-android" ]

# Path to your application's resources folder.
# If not specified, resources will not be included in the APK.
resources = "path/to/resources_folder"

# Path(s) to Java source directories that should be compiled and packaged
# into the APK (for helper/callback activities and other Java glue code).
# Accepts either a single path or an array of paths.
# `.java`/`.jar` need only a JDK (`javac`) + `d8` from the SDK.
# `*.kt` additionally needs `kotlinc` (see "Kotlin sources" below).
java_sources = "path/to/java_sources"
# java_sources = ["path/to/java_sources", "path/to/more_java_sources"]

# Optional: allow dependency crates to contribute Android glue.
# This block is read from every reachable Cargo package (including dependencies)
# and merged into the final APK config.
[package.metadata.android.cargo_rapk]
java_sources = "android"

[[package.metadata.android.cargo_rapk.activities]]
name = "rust.rlobkit.RlobKitPickerActivity"
exported = false

# Kotlin (`*.kt` in `java_sources`, e.g. rlobkit-app-events):
# Pure `.java`/`.jar` never calls `kotlinc`. With `.kt`, a missing compiler
# is fetched from Maven Central (same `kotlin-compiler-embeddable` the Gradle
# plugin resolves; jars `.sha1`-verified, run as `java -cp … K2JVMCompiler`),
# dist zip as fallback. Lookup: explicit path, Maven cache, PATH (version
# checked against pin), dist cache. Pins: `CARGO_RAPK_KOTLIN_VERSION`
# (default `2.2.10`), `CARGO_RAPK_KOTLIN_SHA256`,
# `CARGO_RAPK_FETCH_KOTLIN=never|force`, `CARGO_RAPK_NO_FETCH_KOTLIN=1`.

# Maven `group:artifact:version` coordinates to add to the APK's dex and to
# the `javac`/`kotlinc` classpath. Google's Maven is searched first and Maven
# Central second, so an artifact is found wherever it happens to be published;
# a `.sha1` sidecar is verified when the repository publishes one, and a
# mismatch fails. Downloads are cached in
# `$XDG_CACHE_HOME/cargo-rapk/maven/<group>/<artifact>/<version>`; pins are
# `CARGO_RAPK_FETCH_MAVEN=never|force` and `CARGO_RAPK_NO_FETCH_MAVEN=1`.
#
# To fetch from somewhere else, list the repositories in order. A secret
# belongs in an environment variable rather than here.
#
#   [[package.metadata.android.maven_repositories]]
#   url = "https://maven.internal.example.com/repo"
#   token = "${INTERNAL_MAVEN_TOKEN}"
#   include_groups = ["com.internal"]
#   exclude_groups = ["com.internal.legacy"]
#   username = "build"
#   password = "${INTERNAL_MAVEN_PASSWORD}"
#
# A global mirror is `CARGO_RAPK_MAVEN_GOOGLE` or `CARGO_RAPK_MAVEN_CENTRAL`;
# `CARGO_RAPK_MAVEN_REPOSITORIES` takes the same list as TOML.
#
# A token or password here is handed to `curl` on its standard input rather
# than as an argument, so it does not appear in `/proc/<pid>/cmdline` for the
# life of the download.
#
# An AAR's `res/` is compiled with `aapt2` and linked as an overlay alongside
# the app's own `resources`. A per-library `R` class is generated from the same
# overlay set, so `androidx.appcompat.R.id.x` resolves and the ids match the
# shipped table.
#
# Transitive resolution follows POMs and Gradle Module Metadata, so a single
# entry pulls its closure: `androidx.appcompat:appcompat:1.7.0` resolves 43
# artifacts. GMM is used when published, which is how a Kotlin Multiplatform
# root is redirected to its `-jvm` variant, and its variant selection honours
# `org.gradle.jvm.version` against the JDK the build uses. When two paths want
# different versions of one artifact the newest wins, whatever its distance, as
# Gradle does. A hard range the winner cannot satisfy is reported as a warning
# rather than failing; Gradle fails, and this differs deliberately, because a
# skewed patch level is routine in the AndroidX POM set and failing on it would
# make whole libraries unusable. A GMM `rejects` list is obeyed, not merely
# recorded, so a module published only at a rejected version is not selected.
# Maven artifacts at a given version are immutable, so resolution is
# reproducible from the pins alone and no lockfile is written.
#
# A platform coordinates versions for the whole graph rather than adding a jar,
# and it moves an artifact another path already put on the classpath. That is
# how a family of modules that must agree is reconciled, and it is the fix for
# the one resolution cannot reach — `kotlin-stdlib` 1.8 absorbed the
# `jdk7`/`jdk8` internals, so a stale `kotlin-stdlib-jdk7:1.6.21` contributes
# classes `kotlin-stdlib:1.8.22` already has:
#
#   android_libs = [
#     "org.jetbrains.kotlin:kotlin-bom:1.8.22!platform",
#     "androidx.appcompat:appcompat:1.7.0",
#   ]
#
# Without that the build stops before `d8` runs, naming each duplicated class
# and the two artifacts that define it.
#
# The role is a property of the entry, never of the module: Gradle reads it off
# `platform("...")` and applies no `<dependencyManagement>` to a module named as
# an ordinary dependency, whereas `<packaging>` cannot say which was meant. An
# unmarked entry is therefore guessed — a `pom`-packaged module carrying a
# `<dependencyManagement>` is treated as a platform — and the marker overrides
# the guess either way. `!platform` makes an entry a platform whatever its
# packaging, and `!library` makes it a library: its dependencies are resolved
# and its management is not applied to the graph, which is what a `pom`
# aggregator named as an ordinary dependency gets in Gradle.
#
# A relocated module ships nothing of its own; the coordinates that replaced it
# are resolved as a module in their own right, so `g:old` pointing at `g:new`
# and `g:old` at a version that was never relocated cannot both end up in one
# APK. A relocation to another version of the same coordinates is refused,
# because that names a module that publishes nothing under its own name.
#
# A build also stops when a library's own `uses-sdk` asks for a higher
# `minSdkVersion` than the app declares, since nothing would enforce it until
# the app failed on an older device.
#
# Resolution can only follow published metadata, and some of it is thin.
# `androidx.games:games-activity` declares no dependencies and publishes no
# `.module`, so it resolves to its own single AAR — which is all it needs, as
# the AAR carries no reference to anything outside itself. A module whose
# metadata is incomplete is a limitation of the published POM, not something
# resolution can work around.
#
# Merged into the app manifest: permissions, permission declarations (with
# `android:protectionLevel`, so a `signature` permission does not silently
# become a `normal` one), `meta-data`, `uses-feature` including
# `android:glEsVersion`, `grant-uri-permission`, `uses-library`, and `activity`,
# `service`, `receiver` and `provider` with their themes, `directBootAware`,
# and intent filters including their `<data>` deep links and `android:priority`.
# The app's own `appComponentFactory` wins over a library's. A library's
# `tools:node="remove"` drops its element and `tools:node="replace"` overrides
# the app's; otherwise the app's own declaration wins. A library's `package`,
# version, icon, label and theme are dropped, as those belong to the app.
# Anything declared that is not modelled is reported rather than dropped
# silently, since a dropped element is one the device is asked to honour and
# does not find.
# `android_libs = ["org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2"]
android_libs = "org.example:some-library:1.2.3"

# Path to the folder containing your application's assets.
# If not specified, assets will not be included in the APK.
assets = "path/to/assets_folder"

# Name for final APK file.
# Defaults to package name.
apk_name = "myapp"

# `default` (or unspecified) - Debug symbols, if they exist, are not treated
#                              specially.
#
# `strip`                    - Debug symbols are stripped from the shared
#                              libraries before being copied into the APK.
#
# `split`                    - Functions the same as `strip`, except the debug
#                              symbols are written to the apk output directory
#                              alongside the stripped shared libraries, with
#                              a `.dwarf` extension.
#
# Note that the `strip` and `split` options will only have an effect if
# debug symbols are present in the `.so` file(s) produced by your build, enabling
# https://doc.rust-lang.org/cargo/reference/profiles.html#strip or
# https://doc.rust-lang.org/cargo/reference/profiles.html#split-debuginfo
# in your cargo manifest can cause debug symbols to no longer be present
# in the `.so`.
strip = "default"

# Folder containing extra shared libraries intended to be dynamically loaded at runtime.
# Files matching `libs_folder/${android_abi}/*.so` are added to the apk
# according to the specified build_targets.
runtime_libs = "path/to/libs_folder"

# The name of a Linux user ID that is shared with other apps. By
# default, Android assigns each app its own unique user ID. However, if
# this attribute is set to the same value for two or more apps, they all
# share the same ID, provided that their certificate sets are identical.
# Apps with the same user ID can access each other's data and, if
# desired, run in the same process.
shared_user_id = "my.shared.user.id"

# Defaults to `$HOME/.android/debug.keystore` for the `dev` profile. Will ONLY
# generate a new debug.keystore if this file does NOT exist. A keystore is never
# auto-generated for other profiles.
#
# The keystore path can be absolute, or relative to the Cargo.toml file.
#
# The environment variables `CARGO_RAPK_<PROFILE>_KEYSTORE`,
# `CARGO_RAPK_<PROFILE>_KEYSTORE_PASSWORD`, (for AABs, required)
# `CARGO_RAPK_<PROFILE>_KEYSTORE_ALIAS` and (only when the key password differs
# from the keystore password) `CARGO_RAPK_<PROFILE>_KEYSTORE_KEY_PASSWORD` can
# be set to a keystore path, keystore password, key alias and key password
# respectively. The profile portion follows
# the same rules as `<cfg>`, it is the uppercased profile name with `-`
# replaced with `_`.
#
# AABs are signed with `jarsigner` (Google does not accept `apksigner` for
# bundles), which needs the key alias; APKs keep using `apksigner`.
#
# If present they take precedence over the signing information in the manifest.
[package.metadata.android.signing.<profile>]
path = "relative/or/absolute/path/to/my.keystore"
keystore_password = "android"
# Required when building `--format aab` (ignored for APKs by apksigner
# unless the keystore holds multiple keys).
alias = "mykey"
# Only needed when the key password differs from the keystore password.
key_password = "android"

# See https://developer.android.com/guide/topics/manifest/uses-sdk-element
#
# Defaults to a `min_sdk_version` of `23` and `target_sdk_version` of `35` (or lower if the detected NDK doesn't support this).
[package.metadata.android.sdk]
min_sdk_version = 23
target_sdk_version = 30
max_sdk_version = 29

# See https://developer.android.com/guide/topics/manifest/uses-feature-element
#
# Note: there can be multiple .uses_feature entries.
[[package.metadata.android.uses_feature]]
name = "android.hardware.vulkan.level"
required = true
version = 1

# See https://developer.android.com/guide/topics/manifest/uses-permission-element
#
# Note: there can be multiple .uses_permission entries.
[[package.metadata.android.uses_permission]]
name = "android.permission.WRITE_EXTERNAL_STORAGE"
max_sdk_version = 18

# BLE scanning without deriving physical location (Android 12+).
[[package.metadata.android.uses_permission]]
name = "android.permission.BLUETOOTH_SCAN"
uses_permission_flags = "neverForLocation"

# See https://developer.android.com/guide/topics/manifest/queries-element#provider
[[package.metadata.android.queries.provider]]
authorities = "org.khronos.openxr.runtime_broker;org.khronos.openxr.system_runtime_broker"
# `name` is optional and only needed for older cargo-rapk versions, which used
# aapt v1 and required it on every provider.
name = "org.khronos.openxr"

# See https://developer.android.com/guide/topics/manifest/queries-element#intent
[[package.metadata.android.queries.intent]]
actions = ["android.intent.action.SEND"]

# See https://developer.android.com/guide/topics/manifest/queries-element#intent
# Note: there can be several .data entries.
[[package.metadata.android.queries.intent.data]]
mime_type = "image/jpeg"

# See https://developer.android.com/guide/topics/manifest/queries-element#package
[[package.metadata.android.queries.package]]
name = "org.freedesktop.monado.openxr_runtime.in_process"

# See https://developer.android.com/guide/topics/manifest/application-element
[package.metadata.android.application]

# See https://developer.android.com/guide/topics/manifest/application-element#debug
#
# Defaults to false.
debuggable = false

# See https://developer.android.com/guide/topics/manifest/application-element#theme
#
# Example shows setting the theme of an application to fullscreen.
theme = "@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen"

# Virtual path your application's icon for any mipmap level.
# If not specified, an icon will not be included in the APK.
icon = "@mipmap/ic_launcher"

# See https://developer.android.com/guide/topics/manifest/application-element#label
#
# Defaults to the compiled artifact's name.
label = "Application Name"

# See https://developer.android.com/guide/topics/manifest/application-element#extractNativeLibs
extract_native_libs = true

# See https://developer.android.com/guide/topics/manifest/application-element#usesCleartextTraffic
uses_cleartext_traffic = true

# See https://developer.android.com/guide/topics/manifest/application-element#enableOnBackInvokedCallback
#
# Opt in to the platform back APIs so the Activity can register
# OnBackInvokedCallback (Android 13) and OnBackAnimationCallback (Android 14).
enable_on_back_invoked_callback = true

# See https://developer.android.com/guide/topics/manifest/application-element#largeHeap
large_heap = true

# See https://developer.android.com/guide/topics/manifest/application-element#supportsRtl
supports_rtl = true

# See https://developer.android.com/guide/topics/manifest/application-element#allowBackup
allow_backup = true

# See https://developer.android.com/guide/topics/manifest/application-element#fullBackupContent
full_backup_content = "@xml/backup_rules"

# See https://developer.android.com/guide/topics/manifest/application-element#dataExtractionRules
data_extraction_rules = "@xml/data_extraction_rules"

# Accept a broader locale selection in the app's resources.
# See https://developer.android.com/guide/topics/manifest/application-element#localeConfig
locale_config = "@xml/locales_config"

# See https://developer.android.com/guide/topics/manifest/application-element#requestLegacyExternalStorage
request_legacy_external_storage = true

# See https://developer.android.com/guide/topics/manifest/application-element#allowNativeHeapPointerTagging
allow_native_heap_pointer_tagging = true

# See https://developer.android.com/guide/topics/manifest/application-element#installLocation
#
# One of "auto", "internalOnly" or "preferExternal". Required by Meta Quest AppLab.
install_location = "auto"

# See https://developer.android.com/guide/topics/manifest/profileable-element
[package.metadata.android.application.profileable]
shell = true

# See https://developer.android.com/guide/topics/manifest/uses-native-library-element
#
# Vendor-provided shared libraries that the app must be linked against; they
# are not accessible by default when targeting Android 12 (API 31) or higher.
#
# Note: there can be multiple .uses_native_library entries.
[[package.metadata.android.application.uses_native_library]]
name = "libopenxr.google.so"
required = false

# See https://developer.android.com/guide/topics/manifest/meta-data-element
#
# Note: there can be several .meta_data entries.
# Note: an entry sets either `value` or `resource`, as for activities below.
[[package.metadata.android.application.meta_data]]
name = "com.samsung.android.vr.application.mode"
value = "vr_only"

# See https://developer.android.com/guide/topics/manifest/receiver-element
#
# `cargo rapk` accepts both a single `[...receiver]` table and repeated
# `[[...receiver]]` tables.
[[package.metadata.android.application.receiver]]
name = "com.example.BootReceiver"
exported = true

# See https://developer.android.com/guide/topics/manifest/intent-filter-element
[[package.metadata.android.application.receiver.intent_filter]]
actions = ["android.intent.action.BOOT_COMPLETED"]

# See https://developer.android.com/guide/topics/manifest/activity-element
#
# `cargo rapk` accepts both a single `[...activity]` table and repeated
# `[[...activity]]` tables. Use repeated tables to register multiple
# activities (for example, a NativeActivity plus helper callback activities).
[[package.metadata.android.application.activity]]

# See https://developer.android.com/guide/topics/manifest/activity-element#config
#
# Defaults to "orientation|keyboardHidden|screenSize".
config_changes = "orientation"

# See https://developer.android.com/guide/topics/manifest/activity-element#label
#
# Defaults to the application's label.
label = "Activity Name"

# See https://developer.android.com/guide/topics/manifest/activity-element#lmode
#
# Defaults to "standard".
launch_mode = "singleTop"

# See https://developer.android.com/guide/topics/manifest/activity-element#screen
#
# Defaults to "unspecified".
orientation = "landscape"

# See https://developer.android.com/guide/topics/manifest/activity-element#exported
#
# Unset by default, or true when targeting Android >= 31 (S and up).
exported = true

# See https://developer.android.com/guide/topics/manifest/activity-element#resizeableActivity
#
# Defaults to true on Android >= 24, no effect on earlier API levels
resizeable_activity = false

# See https://developer.android.com/guide/topics/manifest/activity-element#always
always_retain_task_state = true

# See https://developer.android.com/guide/topics/manifest/meta-data-element
#
# Note: there can be several .meta_data entries.
# Note: an entry sets either `value` or `resource`.
[[package.metadata.android.application.activity.meta_data]]
name = "com.oculus.vr.focusaware"
value = "true"

# A `resource` refers to a file under the resources folder, such as the device
# list a USB_DEVICE_ATTACHED intent filter needs (`res/xml/device_filter.xml`).
[[package.metadata.android.application.activity.meta_data]]
name = "android.hardware.usb.action.USB_DEVICE_ATTACHED"
resource = "@xml/device_filter"

# See https://developer.android.com/guide/topics/manifest/intent-filter-element
#
# Note: there can be several .intent_filter entries.
[[package.metadata.android.application.activity.intent_filter]]
# See https://developer.android.com/guide/topics/manifest/action-element
actions = ["android.intent.action.VIEW", "android.intent.action.WEB_SEARCH"]
# See https://developer.android.com/guide/topics/manifest/category-element
categories = ["android.intent.category.DEFAULT", "android.intent.category.BROWSABLE"]

# See https://developer.android.com/guide/topics/manifest/data-element
#
# Note: there can be several .data entries.
# Note: not specifying an attribute excludes it from the final data specification.
[[package.metadata.android.application.activity.intent_filter.data]]
scheme = "https"
host = "github.com"
port = "8080"
path = "/rust-windowing/android-ndk-rs/tree/master/cargo-rapk"
path_prefix = "/rust-windowing/"
mime_type = "image/jpeg"

# See https://developer.android.com/guide/topics/manifest/activity-alias-element
#
# Note: there can be several .activity_alias entries. Entries are serialized in
# the order they are declared.
[[package.metadata.android.application.activity_alias]]
name = "com.example.IconDefault"
target_activity = "com.example.MainActivity"
enabled = true
exported = true
icon = "@mipmap/ic_launcher"
round_icon = "@mipmap/ic_launcher_round"
label = "Example"

# See https://developer.android.com/guide/topics/manifest/intent-filter-element
[[package.metadata.android.application.activity_alias.intent_filter]]
actions = ["android.intent.action.MAIN"]
categories = ["android.intent.category.LAUNCHER"]

# Set up reverse port forwarding through `adb reverse`, meaning that if the
# Android device connects to `localhost` on port `1338` it will be routed to
# the host on port `1338` instead. Source and destination ports can differ,
# see the `adb` help page for possible configurations.
[package.metadata.android.reverse_port_forward]
"tcp:1338" = "tcp:1338"
```

If a manifest attribute is not supported by `cargo rapk` feel free to create a PR that adds the missing attribute.
