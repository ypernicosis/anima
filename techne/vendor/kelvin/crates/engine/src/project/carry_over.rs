use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::env_vars::Environment;
use super::library_table::{LibraryTable, LibraryTableType};
use super::platform::LocalTime;
use super::start_wizard::{
    LibrariesMode, Recent, TABLE_TYPES, apply_library_defaults, apply_settings_defaults, default_global_table_path, finish_libraries, invalid_global_tables, own_rows, recent_projects, source_name,
    table_file_name,
};
use crate::action::hotkeys_basic::{HotkeyMap, parse_hot_key_config};
use crate::action::{default_bindings, find_action};
use crate::atomic_file;
use crate::settings::settings_manager::{
    KICAD_CONFIG_DIR, LIBRARY_VARIABLES, Platform, SETTINGS_VERSION, calculate_user_settings_path, compare_versions, extract_version, kicad_user_settings_path, migrated_files,
};

const LEDGER_FILE: &str = "carry-over.json";
const UNDO_FOLDER: &str = "carry-over-undo";
const COMMON_FILE: &str = "kicad_common.json";
const HOTKEYS_FILE: &str = "user.hotkeys";
const FLATPAK: &str = ".var/app/org.kicad.KiCad/config/kicad";
const SNAP: &str = "snap/kicad/current/.config/kicad";
const OLDEST_MAJOR: i32 = 6;
const LEFT_PLUGINS: &str = "Plugins and packages stay in KiCad";
const LEFT_TOOLBARS: &str = "Custom toolbars stay in KiCad";

#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub found: Vec<Found>,
    pub too_new: Vec<String>,
    pub unreadable: Vec<Problem>,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    pub version: (i32, i32),
    pub last_used: Option<SystemTime>,
    pub settings: SettingsFound,
    pub keys: KeysFound,
    pub colours: ColoursFound,
    pub libraries: LibrariesFound,
    pub recent: Recent,
    pub problems: Vec<Problem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsFound {
    pub files: usize,
    pub variables: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeysFound {
    pub custom: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColoursFound {
    pub themes: Vec<String>,
    pub chosen: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibrariesFound {
    pub symbol: usize,
    pub footprint: usize,
    pub missing: Vec<MissingLibrary>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingLibrary {
    pub table: LibraryTableType,
    pub nickname: String,
    pub uri: String,
    pub expanded: PathBuf,
    pub because: Missing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Missing {
    VariableUnset(String),
    NotFound,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem {
    Unreadable { path: PathBuf, error: String },
    UnknownKeys { count: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Part {
    Settings,
    Keys,
    Colours,
    Libraries,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parts {
    pub settings: bool,
    pub keys: bool,
    pub colours: bool,
    pub libraries: bool,
}

impl Parts {
    pub fn holds(self, part: Part) -> bool {
        match part {
            Part::Settings => self.settings,
            Part::Keys => self.keys,
            Part::Colours => self.colours,
            Part::Libraries => self.libraries,
        }
    }

    fn selected(self) -> impl Iterator<Item = Part> {
        [Part::Settings, Part::Keys, Part::Colours, Part::Libraries].into_iter().filter(move |part| self.holds(*part))
    }

    fn join(self, other: Parts) -> Parts {
        Parts { settings: self.settings || other.settings, keys: self.keys || other.keys, colours: self.colours || other.colours, libraries: self.libraries || other.libraries }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failed {
    pub part: Part,
    pub path: PathBuf,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub brought: Vec<(Part, Vec<PathBuf>)>,
    pub failed: Vec<Failed>,
    pub left: Vec<String>,
    pub library_failures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaced {
    pub path: PathBuf,
    pub backup: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    pub at: String,
    pub source: PathBuf,
    pub source_name: String,
    pub parts: Parts,
    pub written: Vec<PathBuf>,
    pub replaced: Vec<Replaced>,
    pub fingerprints: BTreeMap<PathBuf, u64>,
    pub report: Report,
    pub problems: Vec<Problem>,
    pub missing: Vec<MissingLibrary>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UndoReport {
    pub removed: Vec<PathBuf>,
    pub restored: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UndoError {
    NothingBrought,
    Ledger(String),
}

impl std::fmt::Display for UndoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UndoError::NothingBrought => f.write_str("nothing was brought over"),
            UndoError::Ledger(error) => write!(f, "the record of what was brought over cannot be read: {error}"),
        }
    }
}

impl std::error::Error for UndoError {}

fn cause(error: &io::Error) -> String {
    let text = error.to_string();
    text.split(" (os error").next().unwrap_or(&text).to_owned()
}

fn unreadable(path: &Path, error: &io::Error) -> Problem {
    Problem::Unreadable { path: path.to_path_buf(), error: cause(error) }
}

fn candidates(platform: Platform, env: &dyn Fn(&str) -> Option<String>, scan: &mut Scan) -> Vec<(PathBuf, (i32, i32))> {
    let kicad = kicad_user_settings_path(platform, env);
    let mut bases = vec![(calculate_user_settings_path(platform, env, false, true), false)];
    if env("KICAD_CONFIG_HOME").is_some() {
        bases.push((calculate_user_settings_path(platform, env, false, false), false));
    }
    bases.push((kicad, true));
    if platform == Platform::Unix
        && let Some(home) = env("HOME")
    {
        bases.push((Path::new(&home).join(FLATPAK), true));
        bases.push((Path::new(&home).join(SNAP), true));
    }
    let mut folders: Vec<PathBuf> = Vec::new();
    for (base, of_kicad) in &bases {
        match fs::read_dir(base) {
            Ok(entries) => {
                for entry in entries {
                    match entry {
                        Ok(entry) if entry.path().is_dir() && (*of_kicad || entry.file_name() != SETTINGS_VERSION) => folders.push(entry.path()),
                        Ok(_) => {}
                        Err(error) => scan.unreadable.push(unreadable(base, &error)),
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => scan.unreadable.push(unreadable(base, &error)),
        }
        folders.push(base.clone());
    }
    let mut found: Vec<(PathBuf, (i32, i32))> = Vec::new();
    for folder in folders {
        let Some(name) = folder.file_name().map(|name| name.to_string_lossy().into_owned()) else { continue };
        let Some(version) = extract_version(&name) else { continue };
        if version.0 < OLDEST_MAJOR || found.iter().any(|(path, _)| *path == folder) {
            continue;
        }
        let listed = fs::read_dir(&folder).and_then(|entries| entries.map(|entry| entry.map(|entry| entry.file_name())).collect::<io::Result<Vec<_>>>());
        let newer = compare_versions(&name, SETTINGS_VERSION) > 0;
        match listed {
            Ok(names) if !names.iter().any(|file| file == COMMON_FILE) => {}
            Ok(_) if newer => scan.too_new.push(source_name(&folder)),
            Ok(_) => found.push((folder, version)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) if newer => scan.too_new.push(source_name(&folder)),
            Err(error) => scan.unreadable.push(unreadable(&folder, &error)),
        }
    }
    found
}

pub fn scan(platform: Platform, env: &dyn Fn(&str) -> Option<String>) -> Scan {
    let mut scan = Scan::default();
    let environment = Environment::from_process();
    scan.found = candidates(platform, env, &mut scan).into_iter().map(|(path, version)| look_at(&path, version, &environment)).collect();
    scan.found.sort_by(|a, b| b.version.cmp(&a.version).then(b.last_used.cmp(&a.last_used)));
    scan
}

fn read_bytes(path: &Path, problems: &mut Vec<Problem>) -> Option<Vec<u8>> {
    match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            problems.push(unreadable(path, &error));
            None
        }
    }
}

fn read_json(path: &Path, problems: &mut Vec<Problem>) -> Value {
    let Some(bytes) = read_bytes(path, problems) else { return Value::Null };
    match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => {
            problems.push(Problem::Unreadable { path: path.to_path_buf(), error: error.to_string() });
            Value::Null
        }
    }
}

fn source_variables(common: &Value) -> BTreeMap<String, String> {
    let variables = common.pointer("/environment/vars").and_then(Value::as_object);
    variables.into_iter().flatten().filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned()))).collect()
}

fn user_variables(variables: &BTreeMap<String, String>) -> impl Iterator<Item = (&String, &String)> {
    variables.iter().filter(|(name, _)| !LIBRARY_VARIABLES.contains(&name.as_str()))
}

fn part_of(relative: &Path) -> Part {
    let stem = relative.file_stem();
    if relative.starts_with("colors") {
        Part::Colours
    } else if TABLE_TYPES.into_iter().any(|table_type| stem.is_some_and(|stem| stem == table_file_name(table_type))) {
        Part::Libraries
    } else {
        Part::Settings
    }
}

fn custom_keys(path: &Path, problems: &mut Vec<Problem>) -> usize {
    let Some(bytes) = read_bytes(path, problems) else { return 0 };
    let mut keys = HotkeyMap::new();
    parse_hot_key_config(&String::from_utf8_lossy(&bytes), &mut keys);
    let unknown = keys.keys().filter(|name| !name.starts_with('#') && find_action(name).is_none()).count();
    if unknown > 0 {
        problems.push(Problem::UnknownKeys { count: unknown });
    }
    default_bindings().iter().filter(|bound| keys.get(bound.action.name).is_some_and(|&pair| pair != (bound.action.get_default_hot_key(), bound.action.get_default_hot_key_alt()))).count()
}

fn first_unset_variable(expanded: &str) -> Option<String> {
    let (_, after) = expanded.split_once("${").or_else(|| expanded.split_once("$("))?;
    after.split(['}', ')']).next().map(str::to_owned)
}

fn libraries(source: &Path, environment: &Environment, problems: &mut Vec<Problem>) -> LibrariesFound {
    let mut found = LibrariesFound::default();
    for table_type in [LibraryTableType::Symbol, LibraryTableType::Footprint] {
        let path = default_global_table_path(source, table_type);
        if fs::metadata(&path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
            continue;
        }
        let table = match LibraryTable::read(&path, table_type) {
            Ok(table) => table,
            Err(error) => {
                problems.push(Problem::Unreadable { path, error: error.to_string() });
                continue;
            }
        };
        let own: Vec<_> = own_rows(&table).collect();
        match table_type {
            LibraryTableType::Symbol => found.symbol = own.len(),
            _ => found.footprint = own.len(),
        }
        for row in own {
            if row.disabled || row.uri.contains("://") || row.uri.contains("KIPRJMOD") {
                continue;
            }
            let expanded = row.resolved_uri(environment, source);
            let because = match first_unset_variable(&environment.expand(&row.uri, true)) {
                Some(variable) => Missing::VariableUnset(variable),
                None if fs::metadata(&expanded).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) => Missing::NotFound,
                None => continue,
            };
            found.missing.push(MissingLibrary { table: table_type, nickname: row.nickname.clone(), uri: row.uri.clone(), expanded, because });
        }
    }
    found
}

fn look_at(path: &Path, version: (i32, i32), process: &Environment) -> Found {
    let mut problems = Vec::new();
    let variables = source_variables(&read_json(&path.join(COMMON_FILE), &mut problems));
    let mut environment = process.clone();
    for (name, value) in &variables {
        environment.set(name, value);
    }
    let migrated = migrated_files(path);
    problems.extend(migrated.unreadable.iter().map(|(relative, error)| unreadable(&path.join(relative), error)));
    let themes = migrated.files.iter().filter(|file| file.parent() == Some(Path::new("colors")) && file.extension().is_some_and(|extension| extension == "json"));
    let themes: Vec<String> = themes.filter_map(|file| file.file_stem()).map(|stem| stem.to_string_lossy().into_owned()).collect();
    let chosen = read_json(&path.join("pcbnew.json"), &mut problems).pointer("/appearance/color_theme").and_then(Value::as_str).map(str::to_owned);
    let files = migrated.files.iter().filter(|file| file.components().count() == 1 && part_of(file) == Part::Settings).count();
    Found {
        path: path.to_path_buf(),
        name: source_name(path),
        version,
        last_used: fs::metadata(path.join("kicad.json")).and_then(|file| file.modified()).ok(),
        settings: SettingsFound { files, variables: user_variables(&variables).map(|(name, value)| (name.clone(), value.clone())).collect() },
        keys: KeysFound { custom: custom_keys(&path.join(HOTKEYS_FILE), &mut problems) },
        colours: ColoursFound { themes, chosen },
        libraries: libraries(path, &environment, &mut problems),
        recent: recent_projects(path),
        problems,
    }
}

pub fn look(folder: &Path) -> Option<Found> {
    if !folder.join(COMMON_FILE).is_file() {
        return None;
    }
    let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let version = extract_version(&name).or_else(|| extract_version(SETTINGS_VERSION))?;
    Some(look_at(folder, version, &Environment::from_process()))
}

fn resolved(path: &Path) -> PathBuf {
    match fs::canonicalize(path) {
        Ok(real) => real,
        Err(_) => match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => resolved(parent).join(name),
            _ => path.to_path_buf(),
        },
    }
}

fn writes_into_kicad(target: &Path, source: &Path) -> bool {
    let (target, source) = (resolved(target), resolved(source));
    let kicad_folder = source.parent().filter(|parent| parent.file_name().is_some_and(|name| name == KICAD_CONFIG_DIR));
    target.starts_with(&source) || source.starts_with(&target) || kicad_folder.is_some_and(|folder| target.starts_with(folder))
}

fn fingerprint(path: &Path) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    fs::read(path).ok()?.hash(&mut hasher);
    Some(hasher.finish())
}

struct Run<'a> {
    target: &'a Path,
    undo: PathBuf,
    ours: BTreeMap<PathBuf, u64>,
    written: BTreeSet<PathBuf>,
    replaced: BTreeMap<PathBuf, PathBuf>,
    brought: BTreeMap<Part, Vec<PathBuf>>,
    failed: Vec<Failed>,
}

impl<'a> Run<'a> {
    fn new(target: &'a Path, parts: Parts, ours: BTreeMap<PathBuf, u64>) -> Run<'a> {
        let stamp = LocalTime::now().backup_stamp();
        let folder = Path::new(UNDO_FOLDER);
        let undo = (0..).map(|n| folder.join(if n == 0 { stamp.clone() } else { format!("{stamp}-{n}") })).find(|name| !target.join(name).exists()).unwrap_or_else(|| folder.join(&stamp));
        Run { target, undo, ours, written: BTreeSet::new(), replaced: BTreeMap::new(), brought: parts.selected().map(|part| (part, Vec::new())).collect(), failed: Vec::new() }
    }

    fn fail(&mut self, part: Part, path: &Path, error: &io::Error) {
        self.failed.push(Failed { part, path: path.to_path_buf(), error: cause(error) });
    }

    fn keep(&mut self, relative: &Path) -> io::Result<()> {
        if self.written.contains(relative) || self.replaced.contains_key(relative) {
            return Ok(());
        }
        let current = self.target.join(relative);
        let untouched_since_the_last_import = self.ours.get(relative).is_some_and(|ours| fingerprint(&current) == Some(*ours));
        if !current.exists() || untouched_since_the_last_import {
            return Ok(());
        }
        let backup = self.undo.join(relative);
        if let Some(parent) = self.target.join(&backup).parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_file::copy(&current, &self.target.join(&backup))?;
        self.replaced.insert(relative.to_path_buf(), backup);
        Ok(())
    }

    fn created(&mut self, relative: &Path) {
        if !self.replaced.contains_key(relative) && self.target.join(relative).exists() {
            self.written.insert(relative.to_path_buf());
        }
    }

    fn place(&mut self, relative: &Path, contents: io::Result<Vec<u8>>, part: Part, blamed: &Path) {
        let to = self.target.join(relative);
        let placed = contents.and_then(|contents| {
            self.keep(relative)?;
            to.parent().map_or(Ok(()), fs::create_dir_all)?;
            atomic_file::write(&to, &contents)
        });
        match placed {
            Ok(()) => {
                self.created(relative);
                self.brought.entry(part).or_default().push(relative.to_path_buf());
            }
            Err(error) => self.fail(part, blamed, &error),
        }
    }

    fn copy(&mut self, source: &Path, relative: &Path, part: Part) {
        let from = source.join(relative);
        self.place(relative, fs::read(&from), part, &from);
    }

    fn libraries(&mut self, parts: Parts, environment: &Environment) -> Vec<String> {
        let missing = invalid_global_tables(self.target);
        let rewritten = TABLE_TYPES.into_iter().filter(|table_type| parts.libraries || missing.contains(table_type));
        let mut failures = Vec::new();
        for name in rewritten.map(|table_type| Path::new(table_file_name(table_type))) {
            if let Err(error) = self.keep(name) {
                failures.push(format!("{}: {}", self.target.join(name).display(), cause(&error)));
            }
        }
        if failures.is_empty() {
            failures = match parts.libraries {
                true => finish_libraries(self.target, environment, LibrariesMode::Import),
                false => apply_library_defaults(self.target, environment),
            };
        }
        for table_type in missing {
            self.created(Path::new(table_file_name(table_type)));
        }
        failures
    }

    fn common(&mut self, source: &Path, parts: Parts) {
        let name = Path::new(COMMON_FILE);
        let from = source.join(name);
        let to = self.target.join(name);
        if parts.settings && from.is_file() {
            let contents = if parts.libraries { fs::read(&from) } else { edited(&from, |variables| LIBRARY_VARIABLES.iter().for_each(|key| drop(variables.remove(*key)))) };
            return self.place(name, contents, Part::Settings, &from);
        }
        if !to.exists() {
            apply_settings_defaults(self.target);
            self.created(name);
        }
        if parts.libraries && !parts.settings && from.is_file() {
            match fs::read(&from).and_then(|bytes| Ok(serde_json::from_slice::<Value>(&bytes)?)) {
                Ok(common) => {
                    let variables = source_variables(&common);
                    let brought: Vec<(String, Value)> = user_variables(&variables).map(|(name, value)| (name.clone(), Value::String(value.clone()))).collect();
                    if !brought.is_empty() {
                        self.place(name, edited(&to, |held| held.extend(brought)), Part::Libraries, &from);
                    }
                }
                Err(error) => self.fail(Part::Libraries, &from, &error),
            }
        }
    }
}

fn object(value: Option<Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(members)) => members,
        _ => Map::new(),
    }
}

fn edited(common: &Path, edit: impl FnOnce(&mut Map<String, Value>)) -> io::Result<Vec<u8>> {
    let mut settings = object(Some(serde_json::from_slice(&fs::read(common)?)?));
    let mut environment = object(settings.remove("environment"));
    let mut variables = object(environment.remove("vars"));
    edit(&mut variables);
    environment.insert("vars".to_owned(), Value::Object(variables));
    settings.insert("environment".to_owned(), Value::Object(environment));
    Ok(serde_json::to_vec_pretty(&settings)?)
}

fn left_behind(source: &Path) -> Vec<String> {
    let mut left = Vec::new();
    if source.join("installed_packages.json").exists() || source.join("3rdparty").exists() {
        left.push(LEFT_PLUGINS.to_owned());
    }
    if source.join("toolbars").exists() {
        left.push(LEFT_TOOLBARS.to_owned());
    }
    left
}

pub fn bring_over(target: &Path, source: &Path, parts: Parts) -> Report {
    if writes_into_kicad(target, source) {
        let refused = "Kelvin's settings folder is inside KiCad's, so nothing was copied";
        return Report { failed: parts.selected().map(|part| Failed { part, path: target.to_path_buf(), error: refused.to_owned() }).collect(), ..Report::default() };
    }
    let environment = Environment::from_process();
    let earlier = read_ledger(target);
    let ours = earlier.as_ref().ok().and_then(Option::as_ref).map(|ledger| ledger.fingerprints.clone()).unwrap_or_default();
    let mut run = Run::new(target, parts, ours);
    if let Err(error) = fs::create_dir_all(target) {
        for part in parts.selected() {
            run.fail(part, target, &error);
        }
        return Report { failed: run.failed, ..Report::default() };
    }
    let migrated = migrated_files(source);
    for (relative, error) in &migrated.unreadable {
        let affected: Vec<Part> = if relative.as_os_str().is_empty() { parts.selected().collect() } else { vec![part_of(relative)] };
        for part in affected.into_iter().filter(|part| parts.holds(*part)) {
            run.fail(part, &source.join(relative), error);
        }
    }
    for file in migrated.files.iter().filter(|file| *file != Path::new(COMMON_FILE)) {
        let part = part_of(file);
        if parts.holds(part) {
            run.copy(source, file, part);
        }
    }
    if parts.keys && source.join(HOTKEYS_FILE).exists() {
        run.copy(source, Path::new(HOTKEYS_FILE), Part::Keys);
    }
    let library_failures = run.libraries(parts, &environment);
    run.common(source, parts);
    let mut report = Report { brought: run.brought.into_iter().collect(), failed: run.failed, left: left_behind(source), library_failures };
    let found = extract_version(&source.file_name().unwrap_or_default().to_string_lossy()).map(|version| look_at(source, version, &environment));
    let fingerprints = run.written.iter().chain(run.replaced.keys()).filter_map(|path| Some((path.clone(), fingerprint(&target.join(path))?))).collect();
    let mut ledger = Ledger {
        at: LocalTime::now().backup_stamp(),
        source: source.to_path_buf(),
        source_name: source_name(source),
        parts,
        written: run.written.into_iter().collect(),
        replaced: run.replaced.into_iter().map(|(path, backup)| Replaced { path, backup }).collect(),
        fingerprints,
        report: report.clone(),
        problems: found.as_ref().map(|found| found.problems.clone()).unwrap_or_default(),
        missing: found.map(|found| found.libraries.missing).unwrap_or_default(),
    };
    let record = target.join(LEDGER_FILE);
    let saved = match earlier {
        Ok(earlier) => {
            if let Some(earlier) = earlier {
                ledger.follow(earlier);
            }
            Ok(())
        }
        Err(_) => atomic_file::copy(&record, &target.join(format!("{LEDGER_FILE}.unreadable"))),
    };
    if let Err(error) = saved.and_then(|()| write_ledger(&record, &ledger)) {
        report.failed.push(Failed { part: Part::Settings, path: record, error: cause(&error) });
    }
    report
}

impl Ledger {
    fn follow(&mut self, earlier: Ledger) {
        let mut replaced: BTreeMap<PathBuf, PathBuf> = earlier.replaced.into_iter().map(|entry| (entry.path, entry.backup)).collect();
        replaced.extend(std::mem::take(&mut self.replaced).into_iter().map(|entry| (entry.path, entry.backup)));
        let mut written: BTreeSet<PathBuf> = std::mem::take(&mut self.written).into_iter().chain(earlier.written).collect();
        written.retain(|path| !replaced.contains_key(path));
        self.replaced = replaced.into_iter().map(|(path, backup)| Replaced { path, backup }).collect();
        self.written = written.into_iter().collect();
        for (path, ours) in earlier.fingerprints {
            self.fingerprints.entry(path).or_insert(ours);
        }

        let now = self.parts;
        let mut brought: BTreeMap<Part, Vec<PathBuf>> = earlier.report.brought.into_iter().filter(|(part, _)| !now.holds(*part)).collect();
        brought.extend(std::mem::take(&mut self.report.brought));
        self.report.brought = brought.into_iter().collect();
        self.report.failed.extend(earlier.report.failed.into_iter().filter(|failed| !now.holds(failed.part)));
        if !now.libraries {
            self.report.library_failures = earlier.report.library_failures;
        }
        self.parts = earlier.parts.join(now);
    }
}

fn write_ledger(path: &Path, ledger: &Ledger) -> io::Result<()> {
    atomic_file::write(path, serde_json::to_string_pretty(ledger).map_err(io::Error::other)?.as_bytes())
}

fn inside(relative: &Path) -> bool {
    !relative.as_os_str().is_empty() && relative.components().all(|part| matches!(part, Component::Normal(_)))
}

pub fn read_ledger(target: &Path) -> Result<Option<Ledger>, UndoError> {
    let text = match fs::read_to_string(target.join(LEDGER_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(UndoError::Ledger(cause(&error))),
    };
    let ledger: Ledger = serde_json::from_str(&text).map_err(|error| UndoError::Ledger(error.to_string()))?;
    let replaced = ledger.replaced.iter().flat_map(|entry| [&entry.path, &entry.backup]);
    let outside = ledger.written.iter().chain(replaced).find(|path| !inside(path)).cloned();
    match outside {
        Some(path) => Err(UndoError::Ledger(format!("{} is outside the settings folder", path.display()))),
        None => Ok(Some(ledger)),
    }
}

pub fn undo(target: &Path) -> Result<UndoReport, UndoError> {
    let Some(mut ledger) = read_ledger(target)? else { return Err(UndoError::NothingBrought) };
    let mut report = UndoReport::default();
    ledger.replaced.retain(|entry| match fs::rename(target.join(&entry.backup), target.join(&entry.path)) {
        Ok(()) => {
            report.restored.push(entry.path.clone());
            false
        }
        Err(error) => {
            report.failed.push((entry.path.clone(), cause(&error)));
            true
        }
    });
    ledger.written.retain(|path| match fs::remove_file(target.join(path)) {
        Ok(()) => {
            report.removed.push(path.clone());
            false
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => {
            report.failed.push((path.clone(), cause(&error)));
            true
        }
    });
    let record = target.join(LEDGER_FILE);
    let kept = match report.failed.is_empty() {
        true => fs::remove_file(&record),
        false => write_ledger(&record, &ledger),
    };
    if let Err(error) = kept {
        report.failed.push((PathBuf::from(LEDGER_FILE), cause(&error)));
    }
    if !target.join(COMMON_FILE).exists() {
        apply_settings_defaults(target);
    }
    for failure in apply_library_defaults(target, &Environment::from_process()) {
        report.failed.push((target.to_path_buf(), failure));
    }
    Ok(report)
}
