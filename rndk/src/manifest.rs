use crate::error::NdkError;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

/// Android [manifest element](https://developer.android.com/guide/topics/manifest/manifest-element), containing an [`Application`] element.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename = "manifest")]
pub struct AndroidManifest {
    /// Repositories to fetch `android_libs` from, ahead of Google Maven and
    /// Maven Central. Absent, both of those are searched in that order.
    #[serde(skip)]
    pub maven_repositories: Option<Vec<crate::maven::Repository>>,
    #[serde(rename(serialize = "@xmlns:android"))]
    #[serde(default = "default_namespace")]
    ns_android: String,
    #[serde(rename(serialize = "@package"), default)]
    pub package: String,
    #[serde(
        rename(serialize = "@android:sharedUserId"),
        skip_serializing_if = "Option::is_none"
    )]
    pub shared_user_id: Option<String>,
    #[serde(
        rename(serialize = "@android:versionCode"),
        skip_serializing_if = "Option::is_none"
    )]
    pub version_code: Option<u32>,
    #[serde(
        rename(serialize = "@android:versionName"),
        skip_serializing_if = "Option::is_none"
    )]
    pub version_name: Option<String>,

    #[serde(rename(serialize = "uses-sdk"))]
    #[serde(default)]
    pub sdk: Sdk,

    #[serde(rename(serialize = "uses-feature"))]
    #[serde(default)]
    pub uses_feature: Vec<Feature>,
    #[serde(rename(serialize = "uses-permission"))]
    #[serde(default)]
    pub uses_permission: Vec<Permission>,

    /// Permissions this manifest *defines*, as opposed to `uses_permission`
    /// which requests one. A library that defines a custom permission (to make
    /// its own non-exported components enforceable) needs the definition merged
    /// too, or the app requests a permission nothing declares.
    #[serde(rename(serialize = "permission"))]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permission: Vec<Permission>,

    #[serde(rename(serialize = "grant-uri-permission"))]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grant_uri_permission: Vec<GrantUriPermission>,

    #[serde(default)]
    pub queries: Option<Queries>,

    #[serde(default)]
    pub application: Application,
}

impl Default for AndroidManifest {
    fn default() -> Self {
        Self {
            maven_repositories: None,
            ns_android: default_namespace(),
            package: Default::default(),
            shared_user_id: Default::default(),
            version_code: Default::default(),
            version_name: Default::default(),
            sdk: Default::default(),
            uses_feature: Default::default(),
            uses_permission: Default::default(),
            permission: Default::default(),
            grant_uri_permission: Default::default(),
            queries: Default::default(),
            application: Default::default(),
        }
    }
}

impl AndroidManifest {
    pub fn write_to(&self, dir: &Path) -> Result<(), NdkError> {
        let xml = quick_xml::se::to_string(&self).map_err(NdkError::Serialize)?;
        std::fs::write(dir.join("AndroidManifest.xml"), xml.as_bytes())?;
        Ok(())
    }

    /// Folds a library's manifest into this one.
    ///
    /// Only the elements whose absence is fatal are merged: components the
    /// library declares as exported, its permissions, and its `meta-data`. The
    /// library's own `package`, `versionCode`, icon, label and theme are
    /// deliberately dropped — those belong to the app, and a library declaring
    /// them means it was not built for independent merging.
    pub fn merge_library(&mut self, library: &AndroidManifest, application_id: &str) {
        for permission in &library.uses_permission {
            let permission = Permission {
                name: substitute_application_id(&permission.name, application_id),
                max_sdk_version: permission.max_sdk_version,
                protection_level: None,
                uses_permission_flags: permission.uses_permission_flags.clone(),
            };
            if !self
                .uses_permission
                .iter()
                .any(|p| p.name == permission.name)
            {
                self.uses_permission.push(permission);
            }
        }

        for permission in &library.permission {
            let permission = Permission {
                name: substitute_application_id(&permission.name, application_id),
                max_sdk_version: permission.max_sdk_version,
                protection_level: permission.protection_level.clone(),
                uses_permission_flags: None,
            };
            if !self.permission.iter().any(|p| p.name == permission.name) {
                self.permission.push(permission);
            }
        }

        // The app's own factory wins: there can only be one, and it is the one
        // that has to instantiate the app's components.
        if self.application.app_component_factory.is_none() {
            self.application.app_component_factory =
                library.application.app_component_factory.clone();
        }
        // One network security config wins, and it is the app's own when declared.
        if self.application.network_security_config.is_none() {
            self.application.network_security_config =
                library.application.network_security_config.clone();
        }
        if self.application.large_heap.is_none() {
            self.application.large_heap = library.application.large_heap;
        }
        if self.application.supports_rtl.is_none() {
            self.application.supports_rtl = library.application.supports_rtl;
        }
        if self.application.allow_backup.is_none() {
            self.application.allow_backup = library.application.allow_backup;
        }
        if self.application.full_backup_content.is_none() {
            self.application.full_backup_content = library.application.full_backup_content.clone();
        }
        if self.application.data_extraction_rules.is_none() {
            self.application.data_extraction_rules =
                library.application.data_extraction_rules.clone();
        }
        if self.application.preserve_legacy_external_storage.is_none() {
            self.application.preserve_legacy_external_storage =
                library.application.preserve_legacy_external_storage;
        }
        if self.application.app_category.is_none() {
            self.application.app_category = library.application.app_category.clone();
        }
        if self.application.locale_config.is_none() {
            self.application.locale_config = library.application.locale_config.clone();
        }

        for uses_library in &library.application.uses_library {
            if !self
                .application
                .uses_library
                .iter()
                .any(|u| u.name == uses_library.name)
            {
                self.application.uses_library.push(uses_library.clone());
            }
        }

        for meta_data in &library.application.meta_data {
            if self
                .application
                .meta_data
                .iter()
                .any(|m| m.name == meta_data.name)
            {
                continue;
            }
            let mut meta_data = meta_data.clone();
            meta_data.name = substitute_application_id(&meta_data.name, application_id);
            if let Some(value) = &meta_data.value {
                meta_data.value = Some(substitute_application_id(value, application_id));
            }
            self.application.meta_data.push(meta_data);
        }

        for provider in &library.application.provider {
            if removed(provider.tools_node.as_deref()) {
                continue;
            }
            if let Some(existing) = self
                .application
                .provider
                .iter_mut()
                .find(|p| p.name == provider.name)
            {
                if replaces(provider.tools_node.as_deref()) {
                    *existing = provider.clone();
                }
                continue;
            }
            let mut provider = provider.clone();
            // A provider declared with `${applicationId}` in its authorities
            // only resolves once the app id is known.
            if let Some(authorities) = &provider.authorities {
                provider.authorities = Some(substitute_application_id(authorities, application_id));
            }
            for meta_data in &mut provider.meta_data {
                meta_data.name = substitute_application_id(&meta_data.name, application_id);
                if let Some(value) = &meta_data.value {
                    meta_data.value = Some(substitute_application_id(value, application_id));
                }
            }
            self.application.provider.push(provider);
        }

        for receiver in &library.application.receiver {
            if removed(receiver.tools_node.as_deref()) {
                continue;
            }
            if let Some(existing) = self
                .application
                .receiver
                .iter_mut()
                .find(|r| r.name == receiver.name)
            {
                if replaces(receiver.tools_node.as_deref()) {
                    *existing = receiver.clone();
                }
                continue;
            }
            let mut receiver = receiver.clone();
            receiver.name = substitute_application_id(&receiver.name, application_id);
            if let Some(permission) = &receiver.permission {
                receiver.permission = Some(substitute_application_id(permission, application_id));
            }
            for meta_data in &mut receiver.meta_data {
                meta_data.name = substitute_application_id(&meta_data.name, application_id);
            }
            self.application.receiver.push(receiver);
        }

        for activity in &library.application.activity {
            if removed(activity.tools_node.as_deref()) {
                continue;
            }
            if let Some(existing) = self
                .application
                .activity
                .iter_mut()
                .find(|a| a.name == activity.name)
            {
                if replaces(activity.tools_node.as_deref()) {
                    *existing = activity.clone();
                }
                continue;
            }
            let mut activity = activity.clone();
            activity.name = substitute_application_id(&activity.name, application_id);
            for meta_data in &mut activity.meta_data {
                meta_data.name = substitute_application_id(&meta_data.name, application_id);
                if let Some(value) = &meta_data.value {
                    meta_data.value = Some(substitute_application_id(value, application_id));
                }
            }
            self.application.activity.push(activity);
        }

        for alias in &library.application.activity_alias {
            if self
                .application
                .activity_alias
                .iter()
                .any(|a| a.name == alias.name)
            {
                continue;
            }
            let mut alias = alias.clone();
            alias.name = substitute_application_id(&alias.name, application_id);
            alias.target_activity =
                substitute_application_id(&alias.target_activity, application_id);
            self.application.activity_alias.push(alias);
        }

        for service in &library.application.service {
            if removed(service.tools_node.as_deref()) {
                continue;
            }
            if let Some(existing) = self
                .application
                .service
                .iter_mut()
                .find(|s| s.name == service.name)
            {
                if replaces(service.tools_node.as_deref()) {
                    *existing = service.clone();
                }
                continue;
            }
            let mut service = service.clone();
            service.name = substitute_application_id(&service.name, application_id);
            if let Some(permission) = &service.permission {
                service.permission = Some(substitute_application_id(permission, application_id));
            }
            for meta_data in &mut service.meta_data {
                meta_data.name = substitute_application_id(&meta_data.name, application_id);
            }
            self.application.service.push(service);
        }

        for feature in &library.uses_feature {
            let same = |f: &Feature| f.name == feature.name;
            if self.uses_feature.iter().any(same) {
                continue;
            }
            self.uses_feature.push(feature.clone());
        }

        for grant in &library.grant_uri_permission {
            if self.grant_uri_permission.iter().any(|g| g.uri == grant.uri) {
                continue;
            }
            self.grant_uri_permission.push(grant.clone());
        }

        if let Some(queries) = &library.queries {
            let target = self.queries.get_or_insert_with(Queries::default);
            for package in &queries.package {
                if !target.package.iter().any(|p| p.name == package.name) {
                    target.package.push(package.clone());
                }
            }
            for provider in &queries.provider {
                if !target
                    .provider
                    .iter()
                    .any(|p| p.authorities == provider.authorities && p.name == provider.name)
                {
                    target.provider.push(provider.clone());
                }
            }
            for intent in &queries.intent {
                target.intent.push(intent.clone());
            }
            for permission in &queries.permission {
                if !target.permission.iter().any(|p| p.name == permission.name) {
                    target.permission.push(permission.clone());
                }
            }
        }
    }
}

/// Whether a library component asked to be dropped from the merged manifest.
fn removed(tools_node: Option<&str>) -> bool {
    matches!(tools_node, Some("remove") | Some("removeAll"))
}

/// Whether a library component asked to win over the app's own declaration.
fn replaces(tools_node: Option<&str>) -> bool {
    matches!(tools_node, Some("replace") | Some("replaceStrict"))
}

/// Resolves the placeholders a library manifest may use for the app's own id.
/// `applicationIdSuffix` is dropped rather than substituted, since cargo-rapk
/// does not append a suffix to the package name.
fn substitute_application_id(value: &str, application_id: &str) -> String {
    value
        .replace("${applicationId}", application_id)
        .replace("${applicationIdSuffix}", "")
}

/// A library's manifest, and what of it is not modelled.
///
/// Dropping part of a library's manifest is not a cosmetic loss: the parts
/// dropped are the parts a device reads back at install or launch time, so an
/// unmodelled `uses-permission` or `service` produces an app that installs and
/// then fails. A build therefore reports what it could not carry over rather
/// than shipping the gap silently.
#[derive(Clone, Debug, Default)]
pub struct LibraryManifest {
    pub manifest: AndroidManifest,
    /// A human-readable note per element or attribute that was declared and
    /// not modelled, sorted and deduplicated.
    pub unmodelled: Vec<String>,
}

/// Reads a library manifest into the subset that [`AndroidManifest::merge_library`]
/// folds into the app's.
///
/// This cannot use the serde deserializer. Attribute renames in this module are
/// declared with `rename(serialize = ...)`, which affects only output, and the
/// deserializer matches attributes by their exact name, so a field renamed
/// `@android:name` never sees the `android:name` in the document — it silently
/// reads as absent. The event reader's `local_name()` does drop the prefix, so
/// attributes are read here by hand. Serde still does all the writing.
pub fn parse_library_manifest(xml: &str) -> Result<LibraryManifest, String> {
    use quick_xml::events::Event;

    /// An element's attributes, remembering which have been asked for so that
    /// whatever is left over can be reported. Reading is done through this type
    /// rather than a `Vec`, so a newly read attribute is accounted for by
    /// construction and the report cannot drift from the parser.
    struct Attrs {
        pairs: Vec<(String, String)>,
        read: RefCell<BTreeSet<String>>,
    }

    impl Attrs {
        fn get(&self, name: &str) -> Option<&str> {
            self.read.borrow_mut().insert(name.to_owned());
            self.pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        }

        /// The attribute names nothing asked for.
        fn unread(&self) -> Vec<&str> {
            let read = self.read.borrow();
            self.pairs
                .iter()
                .map(|(key, _)| key.as_str())
                .filter(|key| !read.contains(*key))
                .collect()
        }
    }

    fn attributes(start: &quick_xml::events::BytesStart) -> Result<Attrs, String> {
        let mut pairs = Vec::new();
        let mut read = BTreeSet::new();
        for attr in start.attributes().with_checks(false) {
            let attr = attr.map_err(|e| e.to_string())?;
            let key = String::from_utf8_lossy(attr.key.local_name().as_ref()).into_owned();
            // `xmlns:` declares a namespace and `tools:` is a build-time
            // directive. Neither is application state, so neither is reported
            // as lost, though `tools:node` is still read by its local name.
            let prefix: Option<Vec<u8>> = attr.key.prefix().map(|p| p.as_ref().to_vec());
            if matches!(prefix.as_deref(), Some(b"xmlns" | b"tools")) {
                read.insert(key.clone());
            }
            pairs.push((
                key,
                attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map_err(|e| e.to_string())?
                    .into_owned(),
            ));
        }
        Ok(Attrs {
            pairs,
            read: RefCell::new(read),
        })
    }

    fn get<'a>(attrs: &'a Attrs, name: &str) -> Option<&'a str> {
        attrs.get(name)
    }

    fn flag(attrs: &Attrs, name: &str) -> Option<bool> {
        get(attrs, name).and_then(|v| v.parse().ok())
    }

    fn enabled(attrs: &Attrs) -> Option<Enabled> {
        get(attrs, "enabled").map(Enabled::parse)
    }

    fn number(attrs: &Attrs, name: &str) -> Option<u32> {
        get(attrs, name).and_then(|v| v.parse().ok())
    }

    fn signed_number(attrs: &Attrs, name: &str) -> Option<i32> {
        get(attrs, name).and_then(|v| v.parse().ok())
    }

    fn named(attrs: &Attrs) -> String {
        get(attrs, "name").unwrap_or_default().to_owned()
    }

    fn meta_data(attrs: &Attrs) -> MetaData {
        MetaData {
            name: named(attrs),
            value: get(attrs, "value").map(str::to_owned),
            resource: get(attrs, "resource").map(str::to_owned),
        }
    }

    fn intent_filter_attrs(attrs: &Attrs) -> Vec<String> {
        get(attrs, "name")
            .map(|n| vec![n.to_owned()])
            .unwrap_or_default()
    }

    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut manifest = AndroidManifest::default();
    let mut path: Vec<String> = Vec::new();
    let mut activity: Option<Activity> = None;
    let mut activity_alias: Option<ActivityAlias> = None;
    let mut service: Option<Service> = None;
    let mut provider: Option<Provider> = None;
    let mut receiver: Option<Receiver> = None;
    let mut filter: Option<IntentFilter> = None;
    let mut queries: Option<Queries> = None;
    let mut unmodelled: BTreeSet<String> = BTreeSet::new();

    loop {
        let (name, attrs, is_start) = match reader.read_event() {
            Ok(Event::Start(e)) => (
                String::from_utf8_lossy(e.local_name().as_ref()).into_owned(),
                attributes(&e)?,
                true,
            ),
            Ok(Event::Empty(e)) => (
                String::from_utf8_lossy(e.local_name().as_ref()).into_owned(),
                attributes(&e)?,
                false,
            ),
            Ok(Event::End(_)) => {
                let closed = path.pop();
                let owner = path.last().map(String::as_str).unwrap_or_default();
                match closed.as_deref() {
                    Some("provider") => {
                        if let Some(done) = provider.take() {
                            manifest.application.provider.push(done);
                        }
                    }
                    Some("receiver") => {
                        if let Some(done) = receiver.take() {
                            manifest.application.receiver.push(done);
                        }
                    }
                    Some("activity") => {
                        if let Some(done) = activity.take() {
                            manifest.application.activity.push(done);
                        }
                    }
                    Some("activity-alias") => {
                        if let Some(done) = activity_alias.take() {
                            manifest.application.activity_alias.push(done);
                        }
                    }
                    Some("service") => {
                        if let Some(done) = service.take() {
                            manifest.application.service.push(done);
                        }
                    }
                    Some("intent-filter") | Some("intent") => {
                        if let Some(done) = filter.take() {
                            match owner {
                                "queries" => {
                                    if let Some(queries) = queries.as_mut() {
                                        queries.intent.push(done);
                                    }
                                }
                                "receiver" => {
                                    if let Some(receiver) = receiver.as_mut() {
                                        receiver.intent_filter.push(done);
                                    }
                                }
                                "activity" => {
                                    if let Some(activity) = activity.as_mut() {
                                        activity.intent_filter.push(done);
                                    }
                                }
                                "activity-alias" => {
                                    if let Some(alias) = activity_alias.as_mut() {
                                        alias.intent_filter.push(done);
                                    }
                                }
                                "service" => {
                                    if let Some(service) = service.as_mut() {
                                        service.intent_filter.push(done);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Some("queries") => {
                        if let Some(done) = queries.take() {
                            manifest.queries = Some(done);
                        }
                    }
                    _ => {}
                }
                continue;
            }
            Ok(Event::Eof) => break,
            Ok(_) => continue,
            Err(e) => return Err(e.to_string()),
        };

        let parent = path.last().map(String::as_str).unwrap_or_default();

        match (parent, name.as_str()) {
            ("", "manifest") => {
                // The library's own identity and version, which the app's
                // supersede and so are read only to be accounted for.
                get(&attrs, "package");
                get(&attrs, "versionCode");
                get(&attrs, "versionName");
            }
            ("manifest", "uses-permission") => manifest.uses_permission.push(Permission {
                name: named(&attrs),
                max_sdk_version: number(&attrs, "maxSdkVersion"),
                protection_level: None,
                uses_permission_flags: get(&attrs, "usesPermissionFlags").map(str::to_owned),
            }),
            ("manifest", "permission") => manifest.permission.push(Permission {
                name: named(&attrs),
                max_sdk_version: number(&attrs, "maxSdkVersion"),
                protection_level: get(&attrs, "protectionLevel").map(str::to_owned),
                uses_permission_flags: None,
            }),
            ("manifest", "uses-sdk") => {
                get(&attrs, "minSdkVersion");
                get(&attrs, "targetSdkVersion");
            }
            // A container that is descended into but carries nothing to merge.
            ("manifest", "application") => {
                manifest.application.app_component_factory =
                    get(&attrs, "appComponentFactory").map(str::to_owned);
                manifest.application.network_security_config =
                    get(&attrs, "networkSecurityConfig").map(str::to_owned);
                manifest.application.large_heap = flag(&attrs, "largeHeap");
                manifest.application.supports_rtl = flag(&attrs, "supportsRtl");
                manifest.application.allow_backup = flag(&attrs, "allowBackup");
                manifest.application.full_backup_content =
                    get(&attrs, "fullBackupContent").map(str::to_owned);
                manifest.application.data_extraction_rules =
                    get(&attrs, "dataExtractionRules").map(str::to_owned);
                manifest.application.preserve_legacy_external_storage =
                    flag(&attrs, "preserveLegacyExternalStorage");
                manifest.application.app_category = get(&attrs, "appCategory").map(str::to_owned);
                manifest.application.locale_config = get(&attrs, "localeConfig").map(str::to_owned);
            }
            ("application", "uses-library") => {
                manifest.application.uses_library.push(UsesLibrary {
                    name: named(&attrs),
                    required: flag(&attrs, "required"),
                })
            }
            ("manifest", "queries") if is_start => queries = Some(Queries::default()),
            ("queries", "package") => {
                if let Some(q) = queries.as_mut() {
                    q.package.push(Package {
                        name: named(&attrs),
                    });
                }
            }
            ("queries", "provider") => {
                if let Some(q) = queries.as_mut() {
                    q.provider.push(QueryProvider {
                        authorities: get(&attrs, "authorities").unwrap_or_default().to_owned(),
                        name: get(&attrs, "name").map(str::to_owned),
                    });
                }
            }
            ("queries", "permission") => {
                if let Some(q) = queries.as_mut() {
                    q.permission.push(Package {
                        name: named(&attrs),
                    });
                }
            }
            ("manifest", "uses-feature") => manifest.uses_feature.push(Feature {
                name: get(&attrs, "name").map(str::to_owned),
                required: flag(&attrs, "required"),
                version: number(&attrs, "version"),
                opengles_version: get(&attrs, "glEsVersion")
                    .and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok())
                    .map(|v| ((v >> 16) as u8, v as u8)),
            }),
            ("manifest", "grant-uri-permission") => manifest
                .grant_uri_permission
                .push(GrantUriPermission { uri: named(&attrs) }),
            ("application", "activity") => {
                let built = Activity {
                    name: named(&attrs),
                    config_changes: get(&attrs, "configChanges").map(str::to_owned),
                    label: get(&attrs, "label").map(str::to_owned),
                    launch_mode: get(&attrs, "launchMode").map(str::to_owned),
                    orientation: get(&attrs, "screenOrientation").map(str::to_owned),
                    exported: flag(&attrs, "exported"),
                    enabled: enabled(&attrs),
                    theme: get(&attrs, "theme").map(str::to_owned),
                    exclude_from_recents: flag(&attrs, "excludeFromRecents"),
                    fits_system_windows: flag(&attrs, "fitsSystemWindows"),
                    state_not_needed: flag(&attrs, "stateNotNeeded"),
                    resizeable_activity: flag(&attrs, "resizeableActivity"),
                    always_retain_task_state: flag(&attrs, "alwaysRetainTaskState"),
                    window_soft_input_mode: get(&attrs, "windowSoftInputMode").map(str::to_owned),
                    task_affinity: get(&attrs, "taskAffinity").map(str::to_owned),
                    finish_on_task_launch: flag(&attrs, "finishOnTaskLaunch"),
                    clear_task_on_launch: flag(&attrs, "clearTaskOnLaunch"),
                    allow_task_reparenting: flag(&attrs, "allowTaskReparenting"),
                    auto_remove_from_recents: flag(&attrs, "autoRemoveFromRecents"),
                    supports_picture_in_picture: flag(&attrs, "supportsPictureInPicture"),
                    document_launch_mode: get(&attrs, "documentLaunchMode").map(str::to_owned),
                    lock_task_mode: get(&attrs, "lockTaskMode").map(str::to_owned),
                    relaunch_on_rotation: flag(&attrs, "relaunchOnRotation"),
                    tools_node: get(&attrs, "node").map(str::to_owned),
                    meta_data: Vec::new(),
                    intent_filter: Vec::new(),
                };
                if is_start {
                    activity = Some(built);
                } else {
                    manifest.application.activity.push(built);
                }
            }
            ("application", "activity-alias") => {
                let built = ActivityAlias {
                    name: named(&attrs),
                    target_activity: get(&attrs, "targetActivity").unwrap_or_default().to_owned(),
                    enabled: enabled(&attrs),
                    exported: flag(&attrs, "exported"),
                    icon: get(&attrs, "icon").map(str::to_owned),
                    round_icon: get(&attrs, "roundIcon").map(str::to_owned),
                    label: get(&attrs, "label").map(str::to_owned),
                    intent_filter: Vec::new(),
                };
                if is_start {
                    activity_alias = Some(built);
                } else {
                    manifest.application.activity_alias.push(built);
                }
            }
            ("activity", "meta-data") => {
                if let Some(a) = activity.as_mut() {
                    a.meta_data.push(meta_data(&attrs));
                }
            }
            ("activity", "intent-filter") if is_start => {
                filter = Some(IntentFilter {
                    priority: signed_number(&attrs, "priority"),
                    ..Default::default()
                })
            }
            ("application", "service") => {
                let built = Service {
                    name: named(&attrs),
                    exported: flag(&attrs, "exported"),
                    enabled: enabled(&attrs),
                    visible_to_instant_apps: flag(&attrs, "visibleToInstantApps"),
                    foreground_service_type: get(&attrs, "foregroundServiceType")
                        .map(str::to_owned),
                    label: get(&attrs, "label").map(str::to_owned),
                    icon: get(&attrs, "icon").map(str::to_owned),
                    permission: get(&attrs, "permission").map(str::to_owned),
                    process: get(&attrs, "process").map(str::to_owned),
                    description: get(&attrs, "description").map(str::to_owned),
                    direct_boot_aware: flag(&attrs, "directBootAware"),
                    stop_with_task: flag(&attrs, "stopWithTask"),
                    isolated_process: flag(&attrs, "isolatedProcess"),
                    use_app_zygote: flag(&attrs, "useAppZygote"),
                    tools_node: get(&attrs, "node").map(str::to_owned),
                    meta_data: Vec::new(),
                    intent_filter: Vec::new(),
                };
                if is_start {
                    service = Some(built);
                } else {
                    manifest.application.service.push(built);
                }
            }
            ("service", "meta-data") => {
                if let Some(s) = service.as_mut() {
                    s.meta_data.push(meta_data(&attrs));
                }
            }
            ("service", "intent-filter") if is_start => {
                filter = Some(IntentFilter {
                    priority: signed_number(&attrs, "priority"),
                    ..Default::default()
                })
            }
            ("application", "meta-data") => manifest.application.meta_data.push(meta_data(&attrs)),
            ("application", "provider") => {
                let built = Provider {
                    name: named(&attrs),
                    authorities: get(&attrs, "authorities").map(str::to_owned),
                    exported: flag(&attrs, "exported"),
                    enabled: enabled(&attrs),
                    init_order: get(&attrs, "initOrder").and_then(|v| v.parse().ok()),
                    multiprocess: flag(&attrs, "multiprocess"),
                    process: get(&attrs, "process").map(str::to_owned),
                    grant_uri_permissions: flag(&attrs, "grantUriPermissions"),
                    permission: get(&attrs, "permission").map(str::to_owned),
                    read_permission: get(&attrs, "readPermission").map(str::to_owned),
                    write_permission: get(&attrs, "writePermission").map(str::to_owned),
                    direct_boot_aware: flag(&attrs, "directBootAware"),
                    tools_node: get(&attrs, "node").map(str::to_owned),
                    meta_data: Vec::new(),
                };
                if is_start {
                    provider = Some(built);
                } else {
                    manifest.application.provider.push(built);
                }
            }
            ("provider", "meta-data") => {
                if let Some(p) = provider.as_mut() {
                    p.meta_data.push(meta_data(&attrs));
                }
            }
            ("application", "receiver") => {
                let built = Receiver {
                    name: named(&attrs),
                    exported: flag(&attrs, "exported"),
                    enabled: enabled(&attrs),
                    permission: get(&attrs, "permission").map(str::to_owned),
                    label: get(&attrs, "label").map(str::to_owned),
                    icon: get(&attrs, "icon").map(str::to_owned),
                    direct_boot_aware: flag(&attrs, "directBootAware"),
                    process: get(&attrs, "process").map(str::to_owned),
                    tools_node: get(&attrs, "node").map(str::to_owned),
                    meta_data: Vec::new(),
                    intent_filter: Vec::new(),
                };
                if is_start {
                    receiver = Some(built);
                } else {
                    manifest.application.receiver.push(built);
                }
            }
            ("receiver", "meta-data") => {
                if let Some(r) = receiver.as_mut() {
                    r.meta_data.push(meta_data(&attrs));
                }
            }
            ("receiver", "intent-filter") | ("queries", "intent") if is_start => {
                filter = Some(IntentFilter {
                    priority: signed_number(&attrs, "priority"),
                    ..Default::default()
                })
            }
            ("intent-filter" | "intent", "action") => {
                if let Some(f) = filter.as_mut() {
                    f.actions.extend(intent_filter_attrs(&attrs));
                }
            }
            ("intent-filter" | "intent", "category") => {
                if let Some(f) = filter.as_mut() {
                    f.categories.extend(intent_filter_attrs(&attrs));
                }
            }
            ("intent-filter" | "intent", "data") => {
                if let Some(f) = filter.as_mut() {
                    f.data.push(IntentFilterData {
                        scheme: get(&attrs, "scheme").map(str::to_owned),
                        host: get(&attrs, "host").map(str::to_owned),
                        port: get(&attrs, "port").map(str::to_owned),
                        path: get(&attrs, "path").map(str::to_owned),
                        path_pattern: get(&attrs, "pathPattern").map(str::to_owned),
                        path_prefix: get(&attrs, "pathPrefix").map(str::to_owned),
                        path_suffix: get(&attrs, "pathSuffix").map(str::to_owned),
                        path_advanced_pattern: get(&attrs, "pathAdvancedPattern")
                            .map(str::to_owned),
                        mime_type: get(&attrs, "mimeType").map(str::to_owned),
                    });
                }
            }
            // An element nothing claimed is not modelled, so say which rather
            // than let the app launch without it.
            _ => {
                unmodelled.insert(format!("<{parent}/{name}>"));
            }
        }
        for key in attrs.unread() {
            unmodelled.insert(format!("<{parent}/{name}> attribute `{key}`"));
        }

        if is_start {
            path.push(name);
        }
    }

    if let Some(a) = activity.take() {
        manifest.application.activity.push(a);
    }
    if let Some(sv) = service.take() {
        manifest.application.service.push(sv);
    }
    if let Some(p) = provider.take() {
        manifest.application.provider.push(p);
    }
    if let Some(r) = receiver.take() {
        manifest.application.receiver.push(r);
    }
    if let Some(q) = queries.take() {
        manifest.queries = Some(q);
    }
    Ok(LibraryManifest {
        manifest,
        unmodelled: unmodelled.into_iter().collect(),
    })
}

/// Android [application element](https://developer.android.com/guide/topics/manifest/application-element), containing one or more [`Activity`] and [`Service`] elements.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Application {
    #[serde(
        rename(serialize = "@android:debuggable"),
        skip_serializing_if = "Option::is_none"
    )]
    pub debuggable: Option<bool>,
    #[serde(
        rename(serialize = "@android:theme"),
        skip_serializing_if = "Option::is_none"
    )]
    pub theme: Option<String>,
    #[serde(rename(serialize = "@android:hasCode"))]
    #[serde(default)]
    pub has_code: bool,
    #[serde(
        rename(serialize = "@android:icon"),
        skip_serializing_if = "Option::is_none"
    )]
    pub icon: Option<String>,
    #[serde(rename(serialize = "@android:label"))]
    #[serde(default)]
    pub label: String,
    #[serde(
        rename(serialize = "@android:extractNativeLibs"),
        skip_serializing_if = "Option::is_none"
    )]
    pub extract_native_libs: Option<bool>,
    #[serde(
        rename(serialize = "@android:usesCleartextTraffic"),
        skip_serializing_if = "Option::is_none"
    )]
    pub uses_cleartext_traffic: Option<bool>,
    #[serde(
        rename(serialize = "@android:networkSecurityConfig"),
        skip_serializing_if = "Option::is_none"
    )]
    pub network_security_config: Option<String>,
    #[serde(
        rename(serialize = "@android:enableOnBackInvokedCallback"),
        skip_serializing_if = "Option::is_none"
    )]
    pub enable_on_back_invoked_callback: Option<bool>,
    #[serde(
        rename(serialize = "@android:requestLegacyExternalStorage"),
        skip_serializing_if = "Option::is_none"
    )]
    pub request_legacy_external_storage: Option<bool>,
    #[serde(
        rename(serialize = "@android:allowNativeHeapPointerTagging"),
        skip_serializing_if = "Option::is_none"
    )]
    pub allow_native_heap_pointer_tagging: Option<bool>,
    #[serde(
        rename(serialize = "@android:installLocation"),
        skip_serializing_if = "Option::is_none"
    )]
    pub install_location: Option<String>,
    #[serde(
        rename(serialize = "@android:largeHeap"),
        skip_serializing_if = "Option::is_none"
    )]
    pub large_heap: Option<bool>,
    #[serde(
        rename(serialize = "@android:supportsRtl"),
        skip_serializing_if = "Option::is_none"
    )]
    pub supports_rtl: Option<bool>,
    #[serde(
        rename(serialize = "@android:allowBackup"),
        skip_serializing_if = "Option::is_none"
    )]
    pub allow_backup: Option<bool>,
    #[serde(
        rename(serialize = "@android:fullBackupContent"),
        skip_serializing_if = "Option::is_none"
    )]
    pub full_backup_content: Option<String>,
    #[serde(
        rename(serialize = "@android:dataExtractionRules"),
        skip_serializing_if = "Option::is_none"
    )]
    pub data_extraction_rules: Option<String>,
    #[serde(
        rename(serialize = "@android:preserveLegacyExternalStorage"),
        skip_serializing_if = "Option::is_none"
    )]
    pub preserve_legacy_external_storage: Option<bool>,
    #[serde(
        rename(serialize = "@android:appCategory"),
        skip_serializing_if = "Option::is_none"
    )]
    pub app_category: Option<String>,
    #[serde(
        rename(serialize = "@android:localeConfig"),
        skip_serializing_if = "Option::is_none"
    )]
    pub locale_config: Option<String>,

    #[serde(rename(serialize = "meta-data"))]
    #[serde(default)]
    pub meta_data: Vec<MetaData>,
    #[serde(
        rename(serialize = "@android:appComponentFactory"),
        skip_serializing_if = "Option::is_none"
    )]
    pub app_component_factory: Option<String>,
    #[serde(rename(serialize = "uses-library"))]
    #[serde(default)]
    pub uses_library: Vec<UsesLibrary>,
    #[serde(default = "default_activities")]
    #[serde(deserialize_with = "deserialize_activities")]
    pub activity: Vec<Activity>,
    #[serde(rename(serialize = "activity-alias"))]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activity_alias: Vec<ActivityAlias>,
    #[serde(default)]
    #[serde(deserialize_with = "deserialize_services")]
    pub service: Vec<Service>,
    #[serde(default)]
    #[serde(deserialize_with = "deserialize_receivers")]
    pub receiver: Vec<Receiver>,
    #[serde(default)]
    pub provider: Vec<Provider>,
    #[serde(rename(serialize = "profileable"))]
    #[serde(default)]
    pub profileable: Option<Profileable>,
    #[serde(rename(serialize = "uses-native-library"))]
    #[serde(default)]
    pub uses_native_library: Vec<NativeLibrary>,
}

impl Default for Application {
    fn default() -> Self {
        Self {
            debuggable: None,
            theme: None,
            has_code: false,
            icon: None,
            label: String::new(),
            extract_native_libs: None,
            uses_cleartext_traffic: None,
            network_security_config: None,
            enable_on_back_invoked_callback: None,
            request_legacy_external_storage: None,
            allow_native_heap_pointer_tagging: None,
            install_location: None,
            large_heap: None,
            supports_rtl: None,
            allow_backup: None,
            full_backup_content: None,
            data_extraction_rules: None,
            preserve_legacy_external_storage: None,
            app_category: None,
            locale_config: None,
            meta_data: Vec::new(),
            app_component_factory: None,
            uses_library: Vec::new(),
            activity: default_activities(),
            activity_alias: Vec::new(),
            service: Vec::new(),
            receiver: Vec::new(),
            provider: Vec::new(),
            profileable: None,
            uses_native_library: Vec::new(),
        }
    }
}

fn default_activities() -> Vec<Activity> {
    vec![Activity::default()]
}

fn deserialize_activities<'de, D>(deserializer: D) -> Result<Vec<Activity>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany<T> {
        One(T),
        Many(Vec<T>),
    }

    match OneOrMany::<Activity>::deserialize(deserializer)? {
        OneOrMany::One(activity) => Ok(vec![activity]),
        OneOrMany::Many(activities) => Ok(activities),
    }
}

/// Android [activity element](https://developer.android.com/guide/topics/manifest/activity-element).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Activity {
    #[serde(
        rename(serialize = "@android:configChanges"),
        skip_serializing_if = "Option::is_none"
    )]
    #[serde(default = "default_config_changes")]
    pub config_changes: Option<String>,
    #[serde(
        rename(serialize = "@android:label"),
        skip_serializing_if = "Option::is_none"
    )]
    pub label: Option<String>,
    #[serde(
        rename(serialize = "@android:launchMode"),
        skip_serializing_if = "Option::is_none"
    )]
    pub launch_mode: Option<String>,
    #[serde(rename(serialize = "@android:name"))]
    #[serde(default = "default_activity_name")]
    pub name: String,
    /// `tools:node` from a library manifest. It steers merging and is never
    /// written out: a merger directive has no meaning to the platform, and the
    /// root element declares no `tools` namespace, so emitting it would make
    /// the manifest unparseable.
    #[serde(skip_serializing)]
    pub tools_node: Option<String>,
    #[serde(
        rename(serialize = "@android:screenOrientation"),
        skip_serializing_if = "Option::is_none"
    )]
    pub orientation: Option<String>,
    #[serde(
        rename(serialize = "@android:exported"),
        skip_serializing_if = "Option::is_none"
    )]
    pub exported: Option<bool>,
    #[serde(
        rename(serialize = "@android:enabled"),
        skip_serializing_if = "Option::is_none"
    )]
    pub enabled: Option<Enabled>,
    #[serde(
        rename(serialize = "@android:theme"),
        skip_serializing_if = "Option::is_none"
    )]
    pub theme: Option<String>,
    #[serde(
        rename(serialize = "@android:excludeFromRecents"),
        skip_serializing_if = "Option::is_none"
    )]
    pub exclude_from_recents: Option<bool>,
    #[serde(
        rename(serialize = "@android:fitsSystemWindows"),
        skip_serializing_if = "Option::is_none"
    )]
    pub fits_system_windows: Option<bool>,
    #[serde(
        rename(serialize = "@android:stateNotNeeded"),
        skip_serializing_if = "Option::is_none"
    )]
    pub state_not_needed: Option<bool>,
    #[serde(
        rename(serialize = "@android:resizeableActivity"),
        skip_serializing_if = "Option::is_none"
    )]
    pub resizeable_activity: Option<bool>,
    #[serde(
        rename(serialize = "@android:alwaysRetainTaskState"),
        skip_serializing_if = "Option::is_none"
    )]
    pub always_retain_task_state: Option<bool>,
    #[serde(
        rename(serialize = "@android:windowSoftInputMode"),
        skip_serializing_if = "Option::is_none"
    )]
    pub window_soft_input_mode: Option<String>,
    #[serde(
        rename(serialize = "@android:taskAffinity"),
        skip_serializing_if = "Option::is_none"
    )]
    pub task_affinity: Option<String>,
    #[serde(
        rename(serialize = "@android:finishOnTaskLaunch"),
        skip_serializing_if = "Option::is_none"
    )]
    pub finish_on_task_launch: Option<bool>,
    #[serde(
        rename(serialize = "@android:clearTaskOnLaunch"),
        skip_serializing_if = "Option::is_none"
    )]
    pub clear_task_on_launch: Option<bool>,
    #[serde(
        rename(serialize = "@android:allowTaskReparenting"),
        skip_serializing_if = "Option::is_none"
    )]
    pub allow_task_reparenting: Option<bool>,
    #[serde(
        rename(serialize = "@android:autoRemoveFromRecents"),
        skip_serializing_if = "Option::is_none"
    )]
    pub auto_remove_from_recents: Option<bool>,
    #[serde(
        rename(serialize = "@android:supportsPictureInPicture"),
        skip_serializing_if = "Option::is_none"
    )]
    pub supports_picture_in_picture: Option<bool>,
    #[serde(
        rename(serialize = "@android:documentLaunchMode"),
        skip_serializing_if = "Option::is_none"
    )]
    pub document_launch_mode: Option<String>,
    #[serde(
        rename(serialize = "@android:lockTaskMode"),
        skip_serializing_if = "Option::is_none"
    )]
    pub lock_task_mode: Option<String>,
    #[serde(
        rename(serialize = "@android:relaunchOnRotation"),
        skip_serializing_if = "Option::is_none"
    )]
    pub relaunch_on_rotation: Option<bool>,

    #[serde(rename(serialize = "meta-data"))]
    #[serde(default)]
    pub meta_data: Vec<MetaData>,
    /// If no `MAIN` action exists in any intent filter, a default `MAIN` filter is serialized by `cargo-rapk`.
    #[serde(rename(serialize = "intent-filter"))]
    #[serde(default)]
    pub intent_filter: Vec<IntentFilter>,
}

impl Default for Activity {
    fn default() -> Self {
        Self {
            config_changes: default_config_changes(),
            label: None,
            launch_mode: None,
            name: default_activity_name(),
            orientation: None,
            exported: None,
            enabled: None,
            theme: None,
            exclude_from_recents: None,
            fits_system_windows: None,
            state_not_needed: None,
            resizeable_activity: None,
            always_retain_task_state: None,
            window_soft_input_mode: None,
            task_affinity: None,
            finish_on_task_launch: None,
            clear_task_on_launch: None,
            allow_task_reparenting: None,
            auto_remove_from_recents: None,
            supports_picture_in_picture: None,
            document_launch_mode: None,
            lock_task_mode: None,
            relaunch_on_rotation: None,
            tools_node: None,
            meta_data: Default::default(),
            intent_filter: Default::default(),
        }
    }
}

/// Android [activity-alias element](https://developer.android.com/guide/topics/manifest/activity-alias-element).
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct ActivityAlias {
    #[serde(rename(serialize = "@android:name"), default)]
    pub name: String,
    #[serde(rename(serialize = "@android:targetActivity"), default)]
    pub target_activity: String,
    #[serde(
        rename(serialize = "@android:enabled"),
        skip_serializing_if = "Option::is_none"
    )]
    pub enabled: Option<Enabled>,
    #[serde(
        rename(serialize = "@android:exported"),
        skip_serializing_if = "Option::is_none"
    )]
    pub exported: Option<bool>,
    #[serde(
        rename(serialize = "@android:icon"),
        skip_serializing_if = "Option::is_none"
    )]
    pub icon: Option<String>,
    #[serde(
        rename(serialize = "@android:roundIcon"),
        skip_serializing_if = "Option::is_none"
    )]
    pub round_icon: Option<String>,
    #[serde(
        rename(serialize = "@android:label"),
        skip_serializing_if = "Option::is_none"
    )]
    pub label: Option<String>,
    #[serde(rename(serialize = "intent-filter"))]
    #[serde(default)]
    pub intent_filter: Vec<IntentFilter>,
}

/// Android [service element](https://developer.android.com/guide/topics/manifest/service-element).
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct Service {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
    /// `tools:node` from a library manifest. It steers merging and is never
    /// written out: a merger directive has no meaning to the platform, and the
    /// root element declares no `tools` namespace, so emitting it would make
    /// the manifest unparseable.
    #[serde(skip_serializing)]
    pub tools_node: Option<String>,
    #[serde(
        rename(serialize = "@android:exported"),
        skip_serializing_if = "Option::is_none"
    )]
    pub exported: Option<bool>,
    #[serde(
        rename(serialize = "@android:enabled"),
        skip_serializing_if = "Option::is_none"
    )]
    pub enabled: Option<Enabled>,
    #[serde(
        rename(serialize = "@android:visibleToInstantApps"),
        skip_serializing_if = "Option::is_none"
    )]
    pub visible_to_instant_apps: Option<bool>,
    #[serde(
        rename(serialize = "@android:foregroundServiceType"),
        skip_serializing_if = "Option::is_none"
    )]
    pub foreground_service_type: Option<String>,
    #[serde(
        rename(serialize = "@android:label"),
        skip_serializing_if = "Option::is_none"
    )]
    pub label: Option<String>,
    #[serde(
        rename(serialize = "@android:icon"),
        skip_serializing_if = "Option::is_none"
    )]
    pub icon: Option<String>,
    #[serde(
        rename(serialize = "@android:permission"),
        skip_serializing_if = "Option::is_none"
    )]
    pub permission: Option<String>,
    #[serde(
        rename(serialize = "@android:process"),
        skip_serializing_if = "Option::is_none"
    )]
    pub process: Option<String>,
    #[serde(
        rename(serialize = "@android:description"),
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    #[serde(
        rename(serialize = "@android:directBootAware"),
        skip_serializing_if = "Option::is_none"
    )]
    pub direct_boot_aware: Option<bool>,
    #[serde(
        rename(serialize = "@android:stopWithTask"),
        skip_serializing_if = "Option::is_none"
    )]
    pub stop_with_task: Option<bool>,
    #[serde(
        rename(serialize = "@android:isolatedProcess"),
        skip_serializing_if = "Option::is_none"
    )]
    pub isolated_process: Option<bool>,
    #[serde(
        rename(serialize = "@android:useAppZygote"),
        skip_serializing_if = "Option::is_none"
    )]
    pub use_app_zygote: Option<bool>,

    #[serde(rename(serialize = "meta-data"))]
    #[serde(default)]
    pub meta_data: Vec<MetaData>,
    #[serde(rename(serialize = "intent-filter"))]
    #[serde(default)]
    pub intent_filter: Vec<IntentFilter>,
}

fn deserialize_services<'de, D>(deserializer: D) -> Result<Vec<Service>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany<T> {
        One(T),
        Many(Vec<T>),
    }

    match OneOrMany::<Service>::deserialize(deserializer)? {
        OneOrMany::One(service) => Ok(vec![service]),
        OneOrMany::Many(services) => Ok(services),
    }
}

/// `android:enabled` is a plain boolean in the app's own config, but a library
/// routinely gates a component on an API-dependent default, as
/// `androidx.work` does with `android:enabled="@bool/enable_system_alarm_service_default"`.
/// Collapsing that to a boolean would ship the component enabled when the
/// library meant it disabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enabled {
    Always(bool),
    WhenResource(String),
}

impl Enabled {
    pub fn parse(value: &str) -> Self {
        match value {
            "true" => Self::Always(true),
            "false" => Self::Always(false),
            reference => Self::WhenResource(reference.to_owned()),
        }
    }
}

impl Serialize for Enabled {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl fmt::Display for Enabled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Always(true) => f.write_str("true"),
            Self::Always(false) => f.write_str("false"),
            Self::WhenResource(reference) => f.write_str(reference),
        }
    }
}

impl<'de> Deserialize<'de> for Enabled {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Flag(bool),
            Reference(String),
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Flag(flag) => Self::Always(flag),
            Raw::Reference(reference) => Self::parse(&reference),
        })
    }
}

/// Android [receiver element](https://developer.android.com/guide/topics/manifest/receiver-element).
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct Receiver {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
    /// `tools:node` from a library manifest. It steers merging and is never
    /// written out: a merger directive has no meaning to the platform, and the
    /// root element declares no `tools` namespace, so emitting it would make
    /// the manifest unparseable.
    #[serde(skip_serializing)]
    pub tools_node: Option<String>,
    #[serde(
        rename(serialize = "@android:exported"),
        skip_serializing_if = "Option::is_none"
    )]
    pub exported: Option<bool>,
    #[serde(
        rename(serialize = "@android:enabled"),
        skip_serializing_if = "Option::is_none"
    )]
    pub enabled: Option<Enabled>,
    #[serde(
        rename(serialize = "@android:permission"),
        skip_serializing_if = "Option::is_none"
    )]
    pub permission: Option<String>,
    #[serde(
        rename(serialize = "@android:label"),
        skip_serializing_if = "Option::is_none"
    )]
    pub label: Option<String>,
    #[serde(
        rename(serialize = "@android:icon"),
        skip_serializing_if = "Option::is_none"
    )]
    pub icon: Option<String>,
    #[serde(
        rename(serialize = "@android:directBootAware"),
        skip_serializing_if = "Option::is_none"
    )]
    pub direct_boot_aware: Option<bool>,
    #[serde(
        rename(serialize = "@android:process"),
        skip_serializing_if = "Option::is_none"
    )]
    pub process: Option<String>,

    #[serde(rename(serialize = "meta-data"))]
    #[serde(default)]
    pub meta_data: Vec<MetaData>,
    #[serde(rename(serialize = "intent-filter"))]
    #[serde(default)]
    pub intent_filter: Vec<IntentFilter>,
}

fn deserialize_receivers<'de, D>(deserializer: D) -> Result<Vec<Receiver>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany<T> {
        One(T),
        Many(Vec<T>),
    }

    match OneOrMany::<Receiver>::deserialize(deserializer)? {
        OneOrMany::One(receiver) => Ok(vec![receiver]),
        OneOrMany::Many(receivers) => Ok(receivers),
    }
}

/// Android [profileable element](https://developer.android.com/guide/topics/manifest/profileable-element).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Profileable {
    #[serde(
        rename(serialize = "@android:shell"),
        skip_serializing_if = "Option::is_none"
    )]
    pub shell: Option<bool>,
    #[serde(
        rename(serialize = "@android:enabled"),
        skip_serializing_if = "Option::is_none"
    )]
    pub enabled: Option<bool>,
}

/// Android [uses-native-library element](https://developer.android.com/guide/topics/manifest/uses-native-library-element).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct NativeLibrary {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
    #[serde(
        rename(serialize = "@android:required"),
        skip_serializing_if = "Option::is_none"
    )]
    pub required: Option<bool>,
}

/// Android [intent filter element](https://developer.android.com/guide/topics/manifest/intent-filter-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct IntentFilter {
    /// Serialize strings wrapped in `<action android:name="..." />`
    #[serde(serialize_with = "serialize_actions")]
    #[serde(rename(serialize = "action"))]
    #[serde(default)]
    pub actions: Vec<String>,
    /// Serialize as vector of structs for proper xml formatting
    #[serde(serialize_with = "serialize_catergories")]
    #[serde(rename(serialize = "category"))]
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub data: Vec<IntentFilterData>,
    #[serde(
        rename(serialize = "@android:priority"),
        skip_serializing_if = "Option::is_none"
    )]
    pub priority: Option<i32>,
}

fn serialize_actions<S>(actions: &[String], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    use serde::ser::SerializeSeq;

    #[derive(Serialize)]
    struct Action {
        #[serde(rename(serialize = "@android:name"))]
        name: String,
    }
    let mut seq = serializer.serialize_seq(Some(actions.len()))?;
    for action in actions {
        seq.serialize_element(&Action {
            name: action.clone(),
        })?;
    }
    seq.end()
}

fn serialize_catergories<S>(categories: &[String], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    use serde::ser::SerializeSeq;

    #[derive(Serialize)]
    struct Category {
        #[serde(rename(serialize = "@android:name"))]
        pub name: String,
    }

    let mut seq = serializer.serialize_seq(Some(categories.len()))?;
    for category in categories {
        seq.serialize_element(&Category {
            name: category.clone(),
        })?;
    }
    seq.end()
}

/// Android [intent filter data element](https://developer.android.com/guide/topics/manifest/data-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct IntentFilterData {
    #[serde(
        rename(serialize = "@android:scheme"),
        skip_serializing_if = "Option::is_none"
    )]
    pub scheme: Option<String>,
    #[serde(
        rename(serialize = "@android:host"),
        skip_serializing_if = "Option::is_none"
    )]
    pub host: Option<String>,
    #[serde(
        rename(serialize = "@android:port"),
        skip_serializing_if = "Option::is_none"
    )]
    pub port: Option<String>,
    #[serde(
        rename(serialize = "@android:path"),
        skip_serializing_if = "Option::is_none"
    )]
    pub path: Option<String>,
    #[serde(
        rename(serialize = "@android:pathPattern"),
        skip_serializing_if = "Option::is_none"
    )]
    pub path_pattern: Option<String>,
    #[serde(
        rename(serialize = "@android:pathPrefix"),
        skip_serializing_if = "Option::is_none"
    )]
    pub path_prefix: Option<String>,
    #[serde(
        rename(serialize = "@android:pathSuffix"),
        skip_serializing_if = "Option::is_none"
    )]
    pub path_suffix: Option<String>,
    #[serde(
        rename(serialize = "@android:pathAdvancedPattern"),
        skip_serializing_if = "Option::is_none"
    )]
    pub path_advanced_pattern: Option<String>,
    #[serde(
        rename(serialize = "@android:mimeType"),
        skip_serializing_if = "Option::is_none"
    )]
    pub mime_type: Option<String>,
}

/// Android [meta-data element](https://developer.android.com/guide/topics/manifest/meta-data-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct MetaData {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
    #[serde(
        rename(serialize = "@android:value"),
        skip_serializing_if = "Option::is_none"
    )]
    pub value: Option<String>,
    /// A reference to a resource, such as the `@xml/device_filter` that a
    /// `USB_DEVICE_ATTACHED` intent filter reads its device list from.
    #[serde(
        rename(serialize = "@android:resource"),
        skip_serializing_if = "Option::is_none"
    )]
    pub resource: Option<String>,
}

/// Android [uses-feature element](https://developer.android.com/guide/topics/manifest/uses-feature-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Feature {
    #[serde(
        rename(serialize = "@android:name"),
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<String>,
    #[serde(
        rename(serialize = "@android:required"),
        skip_serializing_if = "Option::is_none"
    )]
    pub required: Option<bool>,
    /// The `version` field is currently used for the following features:
    ///
    /// - `name="android.hardware.vulkan.compute"`: The minimum level of compute features required. See the [Android documentation](https://developer.android.com/reference/android/content/pm/PackageManager#FEATURE_VULKAN_HARDWARE_COMPUTE)
    ///   for available levels and the respective Vulkan features required/provided.
    ///
    /// - `name="android.hardware.vulkan.level"`: The minimum Vulkan requirements. See the [Android documentation](https://developer.android.com/reference/android/content/pm/PackageManager#FEATURE_VULKAN_HARDWARE_LEVEL)
    ///   for available levels and the respective Vulkan features required/provided.
    ///
    /// - `name="android.hardware.vulkan.version"`: Represents the value of Vulkan's `VkPhysicalDeviceProperties::apiVersion`. See the [Android documentation](https://developer.android.com/reference/android/content/pm/PackageManager#FEATURE_VULKAN_HARDWARE_VERSION)
    ///   for available levels and the respective Vulkan features required/provided.
    #[serde(
        rename(serialize = "@android:version"),
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<u32>,
    #[serde(
        rename(serialize = "@android:glEsVersion"),
        skip_serializing_if = "Option::is_none"
    )]
    #[serde(serialize_with = "serialize_opengles_version")]
    pub opengles_version: Option<(u8, u8)>,
}

fn serialize_opengles_version<S>(
    version: &Option<(u8, u8)>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match version {
        Some(version) => {
            let opengles_version = format!("0x{:04}{:04}", version.0, version.1);
            serializer.serialize_some(&opengles_version)
        }
        None => serializer.serialize_none(),
    }
}

/// Android [uses-permission element](https://developer.android.com/guide/topics/manifest/uses-permission-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Permission {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
    #[serde(
        rename(serialize = "@android:maxSdkVersion"),
        skip_serializing_if = "Option::is_none"
    )]
    pub max_sdk_version: Option<u32>,
    /// Flags for a requested permission, such as `neverForLocation` for
    /// `android.permission.BLUETOOTH_SCAN`. Not used by permission declarations.
    #[serde(
        rename(serialize = "@android:usesPermissionFlags"),
        skip_serializing_if = "Option::is_none"
    )]
    pub uses_permission_flags: Option<String>,
    /// A `signature`-level permission dropped here becomes a `normal` one,
    /// which any app on the device can then hold.
    #[serde(
        rename(serialize = "@android:protectionLevel"),
        skip_serializing_if = "Option::is_none"
    )]
    pub protection_level: Option<String>,
}

/// Android [uses-library element](https://developer.android.com/guide/topics/manifest/uses-library-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct UsesLibrary {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
    #[serde(
        rename(serialize = "@android:required"),
        skip_serializing_if = "Option::is_none"
    )]
    pub required: Option<bool>,
}

/// Android [grant-uri-permission element](https://developer.android.com/guide/topics/manifest/grant-uri-permission-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct GrantUriPermission {
    #[serde(rename(serialize = "@android:name"))]
    pub uri: String,
}

/// Android [package element](https://developer.android.com/guide/topics/manifest/queries-element#package).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Package {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
}

/// Android [provider element](https://developer.android.com/guide/topics/manifest/queries-element#provider).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct QueryProvider {
    #[serde(rename(serialize = "@android:authorities"))]
    pub authorities: String,

    // Optional per the spec, and aapt2 (which cargo-rapk now uses) accepts a
    // provider without it. It was mandatory while the APK path ran aapt v1.
    #[serde(
        rename(serialize = "@android:name"),
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<String>,
}

/// Android [provider element](https://developer.android.com/guide/topics/manifest/provider-element),
/// as contributed by library manifests.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Provider {
    #[serde(rename(serialize = "@android:name"))]
    pub name: String,
    /// `tools:node` from a library manifest. It steers merging and is never
    /// written out: a merger directive has no meaning to the platform, and the
    /// root element declares no `tools` namespace, so emitting it would make
    /// the manifest unparseable.
    #[serde(skip_serializing)]
    pub tools_node: Option<String>,
    #[serde(
        rename(serialize = "@android:authorities"),
        skip_serializing_if = "Option::is_none"
    )]
    pub authorities: Option<String>,
    #[serde(
        rename(serialize = "@android:exported"),
        skip_serializing_if = "Option::is_none"
    )]
    pub exported: Option<bool>,
    #[serde(
        rename(serialize = "@android:enabled"),
        skip_serializing_if = "Option::is_none"
    )]
    pub enabled: Option<Enabled>,
    #[serde(
        rename(serialize = "@android:directBootAware"),
        skip_serializing_if = "Option::is_none"
    )]
    pub direct_boot_aware: Option<bool>,
    #[serde(
        rename(serialize = "@android:initOrder"),
        skip_serializing_if = "Option::is_none"
    )]
    pub init_order: Option<i32>,
    #[serde(
        rename(serialize = "@android:multiprocess"),
        skip_serializing_if = "Option::is_none"
    )]
    pub multiprocess: Option<bool>,
    #[serde(
        rename(serialize = "@android:process"),
        skip_serializing_if = "Option::is_none"
    )]
    pub process: Option<String>,
    #[serde(
        rename(serialize = "@android:grantUriPermissions"),
        skip_serializing_if = "Option::is_none"
    )]
    pub grant_uri_permissions: Option<bool>,
    #[serde(
        rename(serialize = "@android:permission"),
        skip_serializing_if = "Option::is_none"
    )]
    pub permission: Option<String>,
    #[serde(
        rename(serialize = "@android:readPermission"),
        skip_serializing_if = "Option::is_none"
    )]
    pub read_permission: Option<String>,
    #[serde(
        rename(serialize = "@android:writePermission"),
        skip_serializing_if = "Option::is_none"
    )]
    pub write_permission: Option<String>,
    #[serde(rename(serialize = "meta-data"), default)]
    pub meta_data: Vec<MetaData>,
}

/// Android [queries element](https://developer.android.com/guide/topics/manifest/queries-element).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Queries {
    #[serde(default)]
    pub package: Vec<Package>,
    #[serde(default)]
    pub intent: Vec<IntentFilter>,
    #[serde(default)]
    pub provider: Vec<QueryProvider>,
    #[serde(default)]
    pub permission: Vec<Package>,
}

/// Android [uses-sdk element](https://developer.android.com/guide/topics/manifest/uses-sdk-element).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Sdk {
    #[serde(
        rename(serialize = "@android:minSdkVersion"),
        skip_serializing_if = "Option::is_none"
    )]
    pub min_sdk_version: Option<u32>,
    #[serde(
        rename(serialize = "@android:targetSdkVersion"),
        skip_serializing_if = "Option::is_none"
    )]
    pub target_sdk_version: Option<u32>,
    #[serde(
        rename(serialize = "@android:maxSdkVersion"),
        skip_serializing_if = "Option::is_none"
    )]
    pub max_sdk_version: Option<u32>,
    /// Optional base `version_code` override, read from
    /// `[package.metadata.android.sdk]`. When absent, the base is derived
    /// from the package semver. Never serialized: it is not part of the
    /// `uses-sdk` element.
    #[serde(default, skip_serializing)]
    pub version_code: Option<u32>,
}

impl Default for Sdk {
    fn default() -> Self {
        Self {
            min_sdk_version: Some(23),
            target_sdk_version: None,
            max_sdk_version: None,
            version_code: None,
        }
    }
}

fn default_namespace() -> String {
    "http://schemas.android.com/apk/res/android".to_string()
}

fn default_activity_name() -> String {
    "android.app.NativeActivity".to_string()
}

fn default_config_changes() -> Option<String> {
    Some("orientation|keyboardHidden|screenSize".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_scan_flags_serialize_from_app_metadata() {
        let manifest: AndroidManifest = toml::from_str(
            r#"
            [[uses_permission]]
            name = "android.permission.BLUETOOTH_SCAN"
            uses_permission_flags = "neverForLocation"
            [[uses_permission]]
            name = "android.permission.ACCESS_FINE_LOCATION"
            max_sdk_version = 30
        "#,
        )
        .unwrap();
        let xml = quick_xml::se::to_string(&manifest).unwrap();
        assert!(xml.contains(r#"android:name="android.permission.BLUETOOTH_SCAN" android:usesPermissionFlags="neverForLocation""#));
        assert!(xml.contains(
            r#"android:name="android.permission.ACCESS_FINE_LOCATION" android:maxSdkVersion="30""#
        ));
        assert_eq!(xml.matches("android:usesPermissionFlags=").count(), 1);
    }

    #[test]
    fn library_scan_flags_survive_parsing_and_merging() {
        let library = parse_library_manifest(
            r#"
            <manifest xmlns:android="http://schemas.android.com/apk/res/android">
                <uses-permission android:name="android.permission.BLUETOOTH_SCAN"
                    android:usesPermissionFlags="neverForLocation" />
            </manifest>
        "#,
        )
        .unwrap();
        assert!(library.unmodelled.is_empty());
        let mut app = AndroidManifest::default();
        app.merge_library(&library.manifest, "com.example.app");
        assert_eq!(
            app.uses_permission[0].uses_permission_flags.as_deref(),
            Some("neverForLocation")
        );

        // A library must not impose this assertion on an app that already
        // declares the permission (and may actually derive location from it).
        app.uses_permission[0].uses_permission_flags = None;
        app.merge_library(&library.manifest, "com.example.app");
        assert_eq!(app.uses_permission.len(), 1);
        assert!(app.uses_permission[0].uses_permission_flags.is_none());
    }

    fn activity_xml(toml_source: &str) -> String {
        let activity: Activity = toml::from_str(toml_source).unwrap();
        quick_xml::se::to_string(&activity).unwrap()
    }

    #[test]
    fn meta_data_can_reference_a_resource() {
        let xml = activity_xml(
            r#"
            [[meta_data]]
            name = "android.hardware.usb.action.USB_DEVICE_ATTACHED"
            resource = "@xml/device_filter"
            "#,
        );

        assert!(xml.contains(
            r#"<meta-data android:name="android.hardware.usb.action.USB_DEVICE_ATTACHED" android:resource="@xml/device_filter"/>"#
        ));
        assert!(!xml.contains("android:value"));
    }

    #[test]
    fn meta_data_values_are_unchanged() {
        let xml = activity_xml(
            r#"
            [[meta_data]]
            name = "android.app.lib_name"
            value = "example"
            "#,
        );

        assert!(xml.contains(
            r#"<meta-data android:name="android.app.lib_name" android:value="example"/>"#
        ));
        assert!(!xml.contains("android:resource"));
    }

    #[test]
    fn enable_on_back_invoked_callback_serializes() {
        let application: Application =
            toml::from_str("enable_on_back_invoked_callback = true").unwrap();
        let xml = quick_xml::se::to_string(&application).unwrap();
        assert!(xml.contains(r#"android:enableOnBackInvokedCallback="true""#));
    }

    #[test]
    fn activity_aliases_serialize_in_declared_order() {
        let application: Application = toml::from_str(
            r#"
            [[activity_alias]]
            name = "com.example.IconDefault"
            target_activity = "com.example.Main"
            enabled = true
            exported = true
            icon = "@mipmap/ic_launcher"
            round_icon = "@mipmap/ic_launcher_round"

            [[activity_alias]]
            name = "com.example.IconBlue"
            target_activity = "com.example.Main"
            enabled = false
            exported = true
            icon = "@mipmap/ic_launcher_blue"
            round_icon = "@mipmap/ic_launcher_blue"
        "#,
        )
        .unwrap();
        let xml = quick_xml::se::to_string(&application).unwrap();
        for expected in [
            r#"<activity-alias android:name="com.example.IconDefault" android:targetActivity="com.example.Main" android:enabled="true" android:exported="true" android:icon="@mipmap/ic_launcher" android:roundIcon="@mipmap/ic_launcher_round"/>"#,
            r#"<activity-alias android:name="com.example.IconBlue" android:targetActivity="com.example.Main" android:enabled="false" android:exported="true" android:icon="@mipmap/ic_launcher_blue" android:roundIcon="@mipmap/ic_launcher_blue"/>"#,
        ] {
            assert!(xml.contains(expected), "{expected} missing from {xml}");
        }
        let default_index = xml.find("IconDefault").unwrap();
        let blue_index = xml.find("IconBlue").unwrap();
        assert!(default_index < blue_index, "{xml}");
    }

    #[test]
    fn application_optional_attributes_serialize() {
        let application: Application = toml::from_str(
            r#"
            large_heap = true
            supports_rtl = true
            allow_backup = false
            full_backup_content = "@xml/backup_rules"
            data_extraction_rules = "@xml/data_extraction_rules"
            preserve_legacy_external_storage = true
            app_category = "video"
            locale_config = "@xml/locales_config"
        "#,
        )
        .unwrap();
        let xml = quick_xml::se::to_string(&application).unwrap();
        for expected in [
            r#"android:largeHeap="true""#,
            r#"android:supportsRtl="true""#,
            r#"android:allowBackup="false""#,
            r#"android:fullBackupContent="@xml/backup_rules""#,
            r#"android:dataExtractionRules="@xml/data_extraction_rules""#,
            r#"android:preserveLegacyExternalStorage="true""#,
            r#"android:appCategory="video""#,
            r#"android:localeConfig="@xml/locales_config""#,
        ] {
            assert!(xml.contains(expected), "{expected} missing from {xml}");
        }
    }

    #[test]
    fn component_optional_attributes_serialize() {
        let activity: Activity = toml::from_str(
            r#"
            name = ".Main"
            window_soft_input_mode = "adjustResize"
            task_affinity = "com.example.task"
            finish_on_task_launch = true
            clear_task_on_launch = true
            allow_task_reparenting = true
            auto_remove_from_recents = true
            supports_picture_in_picture = true
            document_launch_mode = "always"
            lock_task_mode = "insignificant"
            relaunch_on_rotation = true
        "#,
        )
        .unwrap();
        let xml = quick_xml::se::to_string(&activity).unwrap();
        for expected in [
            r#"android:windowSoftInputMode="adjustResize""#,
            r#"android:taskAffinity="com.example.task""#,
            r#"android:finishOnTaskLaunch="true""#,
            r#"android:clearTaskOnLaunch="true""#,
            r#"android:allowTaskReparenting="true""#,
            r#"android:autoRemoveFromRecents="true""#,
            r#"android:supportsPictureInPicture="true""#,
            r#"android:documentLaunchMode="always""#,
            r#"android:lockTaskMode="insignificant""#,
            r#"android:relaunchOnRotation="true""#,
        ] {
            assert!(xml.contains(expected), "{expected} missing from {xml}");
        }

        let service: Service = toml::from_str(
            r#"
            name = ".Sync"
            stop_with_task = true
            isolated_process = true
            use_app_zygote = true
        "#,
        )
        .unwrap();
        let xml = quick_xml::se::to_string(&service).unwrap();
        for expected in [
            r#"android:stopWithTask="true""#,
            r#"android:isolatedProcess="true""#,
            r#"android:useAppZygote="true""#,
        ] {
            assert!(xml.contains(expected), "{expected} missing from {xml}");
        }

        let receiver: Receiver = toml::from_str(
            r#"
            name = ".Boot"
            process = ":remote"
        "#,
        )
        .unwrap();
        let xml = quick_xml::se::to_string(&receiver).unwrap();
        assert!(xml.contains(r#"android:process=":remote""#), "{xml}");

        let provider: Provider = toml::from_str(
            r#"
            name = ".Files"
            authorities = "com.example.files"
            permission = "com.example.permission"
            read_permission = "com.example.read"
            write_permission = "com.example.write"
        "#,
        )
        .unwrap();
        let xml = quick_xml::se::to_string(&provider).unwrap();
        for expected in [
            r#"android:permission="com.example.permission""#,
            r#"android:readPermission="com.example.read""#,
            r#"android:writePermission="com.example.write""#,
        ] {
            assert!(xml.contains(expected), "{expected} missing from {xml}");
        }
    }
}

#[cfg(test)]
mod library_manifest_tests {
    use super::*;

    /// A library manifest exercising every element kind the merger reads, in
    /// both the self-closing and the container form.
    const LIBRARY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:tools="http://schemas.android.com/tools" package="androidx.lib">
  <uses-permission android:name="android.permission.WAKE_LOCK" />
  <uses-feature android:name="android.hardware.vulkan.version" android:version="0x400003" />
  <grant-uri-permission android:name="content://media" />
  <application android:networkSecurityConfig="@xml/lib_network_security_config">
    <service
        android:name="androidx.lib.AlarmService"
        android:exported="false"
        android:enabled="@bool/alarm_default" />
    <service android:name="androidx.lib.JobService" android:exported="true" />
    <activity android:name=".Main" android:exported="true" />
    <receiver android:name=".Boot" android:exported="true" />
    <provider
        android:name="androidx.lib.Init"
        android:authorities="${applicationId}.lib"
        android:exported="false"
        tools:node="merge">
      <meta-data android:name="androidx.lib.Init" android:value="androidx.startup" />
    </provider>
    <service android:name="androidx.lib.Dropped" tools:node="remove" />
    <meta-data android:name="androidx.lib.meta" android:value="v" />
  </application>
</manifest>"#;

    fn merged() -> AndroidManifest {
        let library = parse_library_manifest(LIBRARY)
            .expect("library parses")
            .manifest;
        let mut app = AndroidManifest {
            package: "com.example.app".into(),
            ..Default::default()
        };
        app.merge_library(&library, "com.example.app");
        app
    }

    #[test]
    fn self_closing_and_container_components_are_both_read() {
        let app = merged();
        // Self-closing `<service ... />` used to be skipped entirely.
        let services: Vec<&str> = app
            .application
            .service
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert!(
            services.contains(&"androidx.lib.AlarmService"),
            "{services:?}"
        );
        assert!(
            services.contains(&"androidx.lib.JobService"),
            "{services:?}"
        );
        assert_eq!(app.application.receiver.len(), 1);
        assert_eq!(app.application.activity.len(), 2); // library's + the default
    }

    #[test]
    fn negative_intent_filter_priority_survives_merge() {
        let library = parse_library_manifest(
            r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="androidx.lib">
                <application>
                    <receiver android:name=".Push" android:exported="true">
                        <intent-filter android:priority="-500">
                            <action android:name="org.unifiedpush.android.connector.MESSAGE" />
                        </intent-filter>
                    </receiver>
                </application>
            </manifest>"#,
        )
        .expect("library parses")
        .manifest;
        let mut app = AndroidManifest {
            package: "com.example.app".into(),
            ..Default::default()
        };
        app.merge_library(&library, "com.example.app");
        assert_eq!(app.application.receiver.len(), 1);
        assert_eq!(app.application.receiver[0].intent_filter.len(), 1);
        assert_eq!(
            app.application.receiver[0].intent_filter[0].priority,
            Some(-500)
        );
        let xml = quick_xml::se::to_string(&app).expect("serializes");
        assert!(xml.contains(r#"android:priority="-500""#), "{xml}");
    }

    #[test]
    fn features_and_grant_uri_permissions_are_merged() {
        let app = merged();
        assert_eq!(app.uses_feature.len(), 1);
        assert_eq!(
            app.uses_feature[0].name.as_deref(),
            Some("android.hardware.vulkan.version")
        );
        assert_eq!(app.grant_uri_permission.len(), 1);
        assert_eq!(app.grant_uri_permission[0].uri, "content://media");
    }

    #[test]
    fn network_security_config_is_merged_from_library() {
        let app = merged();
        assert_eq!(
            app.application.network_security_config.as_deref(),
            Some("@xml/lib_network_security_config")
        );

        let library = parse_library_manifest(LIBRARY)
            .expect("library parses")
            .manifest;
        let mut app = AndroidManifest {
            package: "com.example.app".into(),
            ..Default::default()
        };
        app.application.network_security_config = Some("@xml/app_network_security_config".into());
        app.merge_library(&library, "com.example.app");
        assert_eq!(
            app.application.network_security_config.as_deref(),
            Some("@xml/app_network_security_config")
        );
    }

    #[test]
    fn optional_attributes_survive_parsing_and_merging() {
        let library = parse_library_manifest(
            r#"
            <manifest xmlns:android="http://schemas.android.com/apk/res/android">
                <queries>
                    <permission android:name="android.permission.BLUETOOTH_SCAN" />
                    <intent>
                        <action android:name="org.unifiedpush.android.connector.DISTRIBUTOR" />
                        <data android:scheme="unifiedpush" />
                    </intent>
                </queries>
                <application
                    android:dataExtractionRules="@xml/lib_data_extraction_rules"
                    android:largeHeap="true">
                    <service android:name=".Sync" android:stopWithTask="true" />
                    <provider
                        android:name=".Files"
                        android:authorities="androidx.lib.files"
                        android:readPermission="androidx.lib.READ" />
                    <receiver android:name=".Remote" android:process=":remote" />
                </application>
            </manifest>
        "#,
        )
        .unwrap();
        assert!(library.unmodelled.is_empty());
        let mut app = AndroidManifest::default();
        app.merge_library(&library.manifest, "com.example.app");
        assert_eq!(
            app.application.data_extraction_rules.as_deref(),
            Some("@xml/lib_data_extraction_rules")
        );
        assert_eq!(app.application.large_heap, Some(true));
        assert_eq!(app.application.service[0].stop_with_task, Some(true));
        assert_eq!(
            app.application.provider[0].read_permission.as_deref(),
            Some("androidx.lib.READ")
        );
        assert_eq!(
            app.application.receiver[0].process.as_deref(),
            Some(":remote")
        );
        let queries = app.queries.expect("queries merged");
        assert_eq!(queries.permission.len(), 1);
        assert_eq!(
            queries.permission[0].name,
            "android.permission.BLUETOOTH_SCAN"
        );
        assert_eq!(queries.intent.len(), 1);
        assert_eq!(
            queries.intent[0].actions,
            ["org.unifiedpush.android.connector.DISTRIBUTOR"]
        );
        assert_eq!(
            queries.intent[0].data[0].scheme.as_deref(),
            Some("unifiedpush")
        );
    }

    #[test]
    fn application_id_is_substituted_in_authorities() {
        let app = merged();
        assert_eq!(
            app.application.provider[0].authorities.as_deref(),
            Some("com.example.app.lib")
        );
    }

    #[test]
    fn tools_node_remove_drops_the_element() {
        let app = merged();
        assert!(
            !app.application
                .service
                .iter()
                .any(|s| s.name == "androidx.lib.Dropped"),
            "tools:node=\"remove\" must drop the library's declaration"
        );
    }

    #[test]
    fn an_intent_filter_reaches_the_component_that_owns_it() {
        // An activity or service filter used to be dropped, or worse filed
        // under whichever receiver happened to be open.
        let library = parse_library_manifest(
            r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="l">
                 <application>
                   <activity android:name=".A" android:exported="true">
                     <intent-filter>
                       <action android:name="android.intent.action.MAIN" />
                       <category android:name="android.intent.category.LAUNCHER" />
                     </intent-filter>
                   </activity>
                   <service android:name="S">
                     <intent-filter><action android:name="x" /></intent-filter>
                   </service>
                   <receiver android:name="R" />
                 </application>
               </manifest>"#,
        )
        .unwrap()
        .manifest;
        let mut app = AndroidManifest::default();
        app.merge_library(&library, "com.example.app");
        let activity = app
            .application
            .activity
            .iter()
            .find(|a| a.name == ".A")
            .unwrap();
        assert_eq!(activity.intent_filter.len(), 1);
        assert_eq!(
            activity.intent_filter[0].actions,
            vec!["android.intent.action.MAIN".to_owned()]
        );
        assert_eq!(
            activity.intent_filter[0].categories,
            vec!["android.intent.category.LAUNCHER".to_owned()]
        );
        let service = app
            .application
            .service
            .iter()
            .find(|s| s.name == "S")
            .unwrap();
        assert_eq!(service.intent_filter.len(), 1);
        let receiver = app
            .application
            .receiver
            .iter()
            .find(|r| r.name == "R")
            .unwrap();
        assert!(
            receiver.intent_filter.is_empty(),
            "a filter must not be filed under the wrong component"
        );
    }

    #[test]
    fn gl_es_version_is_read_from_its_hexadecimal_attribute() {
        let app = parse_library_manifest(
            r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="l">
                 <uses-feature android:glEsVersion="0x00030000" android:required="true" />
               </manifest>"#,
        )
        .unwrap()
        .manifest;
        assert_eq!(app.uses_feature[0].opengles_version, Some((3, 0)));
        assert_eq!(app.uses_feature[0].required, Some(true));
    }

    #[test]
    fn enabled_keeps_a_resource_reference_rather_than_collapsing_it() {
        // `androidx.work` gates its services on a library-owned default.
        // Reading it as a bool and dropping the attribute would ship the
        // service enabled when the library meant it disabled.
        let app = merged();
        let alarm = app
            .application
            .service
            .iter()
            .find(|s| s.name.ends_with("AlarmService"))
            .expect("the library's service merged");
        assert_eq!(
            alarm.enabled,
            Some(Enabled::WhenResource("@bool/alarm_default".into()))
        );
    }

    #[test]
    fn enabled_serializes_as_a_plain_attribute_value() {
        assert_eq!(Enabled::Always(true).to_string(), "true");
        assert_eq!(Enabled::Always(false).to_string(), "false");
        assert_eq!(
            Enabled::WhenResource("@bool/x".into()).to_string(),
            "@bool/x"
        );
    }

    #[test]
    fn enabled_reads_a_plain_boolean_from_the_app_own_config() {
        #[derive(Deserialize)]
        struct Holder {
            enabled: Option<Enabled>,
        }
        let from_bool: Holder = toml::from_str("enabled = true").unwrap();
        assert_eq!(from_bool.enabled, Some(Enabled::Always(true)));
        let from_string: Holder = toml::from_str(r#"enabled = "@bool/x""#).unwrap();
        assert_eq!(
            from_string.enabled,
            Some(Enabled::WhenResource("@bool/x".into()))
        );
    }

    #[test]
    fn tools_directives_never_reach_the_output_manifest() {
        let app = merged();
        let dir = std::env::temp_dir().join("cargo-rapk-tools-node-test");
        std::fs::create_dir_all(&dir).unwrap();
        app.write_to(&dir).unwrap();
        let xml = std::fs::read_to_string(dir.join("AndroidManifest.xml")).unwrap();
        // A `tools:` attribute would need a namespace the root does not
        // declare, making the manifest unparseable by aapt2.
        assert!(
            !xml.contains("tools:"),
            "tools: leaked into the manifest: {xml}"
        );
    }

    #[test]
    fn the_app_declaration_wins_unless_the_library_says_replace() {
        let library = parse_library_manifest(
            r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="l">
                 <application>
                   <service android:name="S" android:exported="false" />
                   <service android:name="R" android:exported="false" tools:node="replace" />
                 </application>
               </manifest>"#,
        )
        .unwrap()
        .manifest;
        let mut app = AndroidManifest {
            package: "com.example.app".into(),
            ..Default::default()
        };
        app.application.service.push(Service {
            name: "S".into(),
            exported: Some(true),
            ..Default::default()
        });
        app.application.service.push(Service {
            name: "R".into(),
            exported: Some(true),
            ..Default::default()
        });
        app.merge_library(&library, "com.example.app");
        let s = app
            .application
            .service
            .iter()
            .find(|s| s.name == "S")
            .unwrap();
        let r = app
            .application
            .service
            .iter()
            .find(|s| s.name == "R")
            .unwrap();
        assert_eq!(s.exported, Some(true), "the app's own declaration must win");
        assert_eq!(
            r.exported,
            Some(false),
            "tools:node=\"replace\" must override"
        );
    }
}
