// Port of KiCad 10.0.8 kicad/pcm/pcm_data.cpp.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type StringMap = BTreeMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageType {
    Plugin,
    Fab,
    Library,
    Datasource,
    Colortheme,
    #[serde(other)]
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginCategory {
    General,
    Fab,
    #[serde(other)]
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VersionStatus {
    Stable = 1,
    Testing = 2,
    Development = 3,
    Deprecated = 4,
    #[serde(other)]
    Invalid = 0,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageRuntime {
    Swig,
    Ipc,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Contact {
    pub name: String,
    pub contact: StringMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageVersion {
    pub version: String,
    pub status: VersionStatus,
    pub kicad_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_epoch: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<PackageRuntime>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kicad_version_max: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_on_update: Vec<String>,
    #[serde(skip)]
    pub parsed_version: (i32, i32, i32, i32),
    #[serde(skip, default = "yes")]
    pub compatible: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawPackage")]
pub struct Package {
    pub name: String,
    pub description: String,
    pub description_full: String,
    pub identifier: String,
    #[serde(rename = "type")]
    pub kind: PackageType,
    #[serde(skip_serializing)]
    pub category: Option<PluginCategory>,
    pub author: Contact,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maintainer: Option<Contact>,
    pub license: String,
    pub resources: StringMap,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keep_on_update: Vec<String>,
    pub versions: Vec<PackageVersion>,
}

#[derive(Deserialize)]
struct RawPackage {
    name: String,
    description: String,
    description_full: String,
    identifier: String,
    #[serde(rename = "type")]
    kind: PackageType,
    #[serde(default)]
    category: Option<PluginCategory>,
    author: Contact,
    #[serde(default)]
    maintainer: Option<Contact>,
    license: String,
    resources: StringMap,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    keep_on_update: Vec<String>,
    versions: Vec<PackageVersion>,
}

impl From<RawPackage> for Package {
    fn from(raw: RawPackage) -> Package {
        let kind = if raw.kind == PackageType::Plugin && raw.category == Some(PluginCategory::Fab) { PackageType::Fab } else { raw.kind };
        Package {
            name: raw.name,
            description: raw.description,
            description_full: raw.description_full,
            identifier: raw.identifier,
            kind,
            category: raw.category,
            author: raw.author,
            maintainer: raw.maintainer,
            license: raw.license,
            resources: raw.resources,
            tags: raw.tags,
            keep_on_update: raw.keep_on_update,
            versions: raw.versions,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceReference {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub update_timestamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    pub name: String,
    pub packages: ResourceReference,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourceReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifests: Option<ResourceReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintainer: Option<Contact>,
    #[serde(skip, default = "schema_one")]
    pub schema_version: i32,
    #[serde(skip)]
    pub package_list: Vec<Package>,
}

fn schema_one() -> i32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallationEntry {
    pub package: Package,
    pub current_version: String,
    pub repository_id: String,
    pub repository_name: String,
    pub install_timestamp: u64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(skip)]
    pub update_available: bool,
}

pub fn dump(value: &impl Serialize) -> String {
    let value = serde_json::to_value(value).expect("PCM data serializes");
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b"    "));
    value.serialize(&mut serializer).expect("a JSON value writes");
    String::from_utf8(out).expect("JSON is UTF-8")
}
