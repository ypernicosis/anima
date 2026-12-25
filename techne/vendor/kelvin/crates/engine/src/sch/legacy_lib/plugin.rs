// Port of KiCad 10.0.8 eeschema/sch_io/kicad_legacy/sch_io_kicad_legacy.cpp (SaveSymbol, DeleteSymbol, CreateLibrary, DeleteLibrary,
// SaveLibrary, FormatPart), eeschema/sch_io/kicad_legacy/sch_io_kicad_legacy_lib_cache.cpp (Save, saveDocFile, DeleteSymbol) and
// eeschema/sch_io/sch_io_lib_cache.cpp (AddSymbol, removeSymbol).

use std::fmt::Write;
use std::fs;
use std::path::Path;

use crate::sch::field::FieldId;
use crate::sch::lib_symbol::{LibSymbol, SymbolLib};

use super::helpers::{LegacyLibError, R};
use super::write::{save_symbol, write_library};
use super::{DOCFILE_IDENT, LegacyLibCache};

fn io_error(message: String) -> LegacyLibError {
    LegacyLibError { message, line_number: 0, offset: 0 }
}

pub fn format_part(symbol: &LibSymbol) -> String {
    let mut out = String::new();
    save_symbol(&mut out, symbol, &[]);
    out
}

fn write_doc_library(library: &SymbolLib) -> String {
    let mut sorted: Vec<&LibSymbol> = library.symbols.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = String::new();
    let _ = writeln!(out, "{DOCFILE_IDENT}");
    for symbol in sorted {
        let text_of = |id: FieldId| symbol.field(id).map(|field| field.text.text.clone()).unwrap_or_default();
        let description = text_of(FieldId::Description);
        let datasheet = text_of(FieldId::Datasheet);
        if description.is_empty() && symbol.keywords.is_empty() && datasheet.is_empty() {
            continue;
        }
        let _ = write!(out, "#\n$CMP {}\n", symbol.name);
        if !description.is_empty() {
            let _ = writeln!(out, "D {description}");
        }
        if !symbol.keywords.is_empty() {
            let _ = writeln!(out, "K {}", symbol.keywords);
        }
        if !datasheet.is_empty() {
            let _ = writeln!(out, "F {datasheet}");
        }
        out.push_str("$ENDCMP\n");
    }
    out.push_str("#\n#End Doc Library\n");
    out
}

fn promote_first_child(library: &mut SymbolLib, root_name: &str) {
    let mut children: Vec<usize> =
        (0..library.symbols.len()).filter(|&at| library.symbols[at].is_derived && library.symbols[at].parent_name == root_name).collect();
    children.sort_by(|&a, &b| library.symbols[a].name.cmp(&library.symbols[b].name));
    let Some(&first_child) = children.first() else { return };
    let root = library.symbols.iter().find(|symbol| symbol.name == root_name).expect("the root symbol is in the library").clone();
    let new_root_name = library.symbols[first_child].name.clone();
    let child = &mut library.symbols[first_child];
    for field in &root.fields {
        if child.field_by_name(&field.display_name()).is_none() {
            child.fields.push(field.clone());
        }
    }
    child.items.extend(root.items.iter().cloned());
    child.is_derived = false;
    child.parent_name.clear();
    for &other in &children[1..] {
        library.symbols[other].parent_name = new_root_name.clone();
    }
}

impl LegacyLibCache {
    fn empty(path: &Path) -> LegacyLibCache {
        LegacyLibCache { symbols: Vec::new(), map: Default::default(), path: path.to_path_buf(), modified: true }
    }

    fn rebuild(&mut self, library: &SymbolLib) {
        let mut cache = LegacyLibCache::empty(&self.path);
        let mut sorted: Vec<&LibSymbol> = library.symbols.iter().collect();
        sorted.sort_by(|a, b| a.name.cmp(&b.name));
        for symbol in sorted.iter().filter(|symbol| !symbol.is_derived) {
            cache.insert((*symbol).clone(), None);
        }
        for symbol in sorted.iter().filter(|symbol| symbol.is_derived) {
            let parent = cache.map.get(&symbol.parent_name).copied();
            cache.insert((*symbol).clone(), parent);
        }
        *self = cache;
    }

    pub fn add_symbol(&mut self, symbol: &LibSymbol) {
        let mut library = self.symbol_lib();
        if library.symbols.iter().any(|existing| existing.name == symbol.name) {
            let name = symbol.name.clone();
            self.remove_symbol_from(&mut library, &name);
        }
        library.symbols.push(symbol.clone());
        self.rebuild(&library);
    }

    fn remove_symbol_from(&self, library: &mut SymbolLib, name: &str) {
        let is_root = library.symbols.iter().any(|symbol| symbol.name == name && !symbol.is_derived);
        if is_root {
            promote_first_child(library, name);
        }
        library.symbols.retain(|symbol| symbol.name != name);
    }

    pub fn delete_symbol(&mut self, name: &str) -> R<()> {
        let mut library = self.symbol_lib();
        let Some(symbol) = library.symbols.iter().find(|symbol| symbol.name == name) else {
            let file = self.path.file_name().map(|file| file.to_string_lossy().into_owned()).unwrap_or_default();
            return Err(io_error(format!("library {file} does not contain a symbol named {name}")));
        };
        if symbol.is_derived {
            library.symbols.retain(|symbol| symbol.name != name);
        } else {
            library.symbols.retain(|symbol| symbol.name != name && !(symbol.is_derived && symbol.parent_name == name));
        }
        self.rebuild(&library);
        Ok(())
    }

    pub fn save(&mut self, write_doc_file: bool) -> R<()> {
        if !self.modified {
            return Ok(());
        }
        self.write_to(&self.path.clone(), write_doc_file)?;
        self.modified = false;
        Ok(())
    }

    pub fn save_library_as(&self, path: &Path, write_doc_file: bool) -> R<()> {
        self.write_to(path, write_doc_file)
    }

    fn write_to(&self, path: &Path, write_doc_file: bool) -> R<()> {
        let library = self.symbol_lib();
        crate::atomic_file::write_text(path, &write_library(&library)).map_err(|error| io_error(format!("{}: {error}", path.display())))?;
        if write_doc_file {
            let doc_path = path.with_extension("dcm");
            crate::atomic_file::write_text(&doc_path, &write_doc_library(&library)).map_err(|error| io_error(format!("{}: {error}", doc_path.display())))?;
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub fn create_library(path: &Path, write_doc_file: bool) -> R<()> {
    if path.exists() {
        return Err(io_error(format!("Symbol library '{}' already exists.", path.display())));
    }
    let mut cache = LegacyLibCache::empty(path);
    cache.save(write_doc_file)?;
    LegacyLibCache::load(path).map(|_| ())
}

pub fn save_symbol_to_library(path: &Path, symbol: &LibSymbol, write_doc_file: bool) -> R<()> {
    let mut cache = LegacyLibCache::load(path)?;
    cache.add_symbol(symbol);
    cache.save(write_doc_file)
}

pub fn delete_symbol_from_library(path: &Path, name: &str, write_doc_file: bool) -> R<()> {
    let mut cache = LegacyLibCache::load(path)?;
    cache.delete_symbol(name)?;
    cache.save(write_doc_file)
}

pub fn save_library(path: &Path, cache: Option<&LegacyLibCache>, write_doc_file: bool) -> R<()> {
    match cache {
        Some(cache) => cache.save_library_as(path, write_doc_file),
        None => LegacyLibCache::empty(path).save_library_as(path, write_doc_file),
    }
}

pub fn delete_library(path: &Path) -> R<bool> {
    if !path.is_file() {
        return Ok(false);
    }
    fs::remove_file(path).map_err(|_| io_error(format!("Symbol library '{}' cannot be deleted.", path.display())))?;
    Ok(true)
}
