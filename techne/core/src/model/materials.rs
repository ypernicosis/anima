//! The vault's material library.
//!
//! Named materials (base colour, metallic, roughness, optional image
//! reference) live in one JSON document inside the vault —
//! `Modelos/materiais.json` — so every model in the vault shares the same
//! palette and a library travels with the folder. The file is written with
//! [`super::io::write_atomic`], like every other techne document.
//!
//! Applying an entry to an object reuses the material data-block of the same
//! name in [`Main`] when there is one (updating its values) and otherwise
//! creates it, then puts it in the object's first slot.

use super::io::write_atomic;
use super::scene::{Id, Main, Material};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE: &str = "Modelos/materiais.json";
pub const FORMAT: &str = "techne.materials";

fn default_metallic() -> f32 {
    0.0
}

fn default_roughness() -> f32 {
    0.55
}

fn format_id() -> String {
    FORMAT.to_string()
}

fn version() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibMaterial {
    pub name: String,
    pub base_color: [f32; 3],
    #[serde(default = "default_metallic")]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

impl LibMaterial {
    pub fn new(name: impl Into<String>, base_color: [f32; 3]) -> LibMaterial {
        LibMaterial {
            name: name.into(),
            base_color,
            metallic: 0.0,
            roughness: 0.55,
            image: None,
        }
    }

    pub fn with_pbr(mut self, metallic: f32, roughness: f32) -> LibMaterial {
        self.metallic = metallic.clamp(0.0, 1.0);
        self.roughness = roughness.clamp(0.0, 1.0);
        self
    }

    pub fn from_material(m: &Material) -> LibMaterial {
        LibMaterial {
            name: m.name.clone(),
            base_color: m.base_color,
            metallic: m.metallic,
            roughness: m.roughness,
            image: m.image.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialLibrary {
    #[serde(default = "format_id")]
    pub format: String,
    #[serde(default = "version")]
    pub version: u32,
    #[serde(default)]
    pub materials: Vec<LibMaterial>,
}

impl Default for MaterialLibrary {
    fn default() -> Self {
        MaterialLibrary {
            format: format_id(),
            version: version(),
            materials: Vec::new(),
        }
    }
}

impl MaterialLibrary {
    /// Where the library lives inside a vault.
    pub fn path(root: &Path) -> PathBuf {
        root.join(FILE)
    }

    /// The starter palette offered the first time a vault opens the library.
    pub fn builtin() -> MaterialLibrary {
        MaterialLibrary {
            format: format_id(),
            version: version(),
            materials: vec![
                LibMaterial {
                    name: "papel".into(),
                    base_color: [0.64, 0.68, 0.74],
                    metallic: 0.0,
                    roughness: 0.55,
                    image: None,
                },
                LibMaterial {
                    name: "argila".into(),
                    base_color: [0.72, 0.45, 0.32],
                    metallic: 0.0,
                    roughness: 0.82,
                    image: None,
                },
                LibMaterial {
                    name: "ouro".into(),
                    base_color: [0.95, 0.74, 0.25],
                    metallic: 1.0,
                    roughness: 0.25,
                    image: None,
                },
                LibMaterial {
                    name: "ferro".into(),
                    base_color: [0.35, 0.37, 0.40],
                    metallic: 0.9,
                    roughness: 0.45,
                    image: None,
                },
                LibMaterial {
                    name: "vidro".into(),
                    base_color: [0.72, 0.86, 0.90],
                    metallic: 0.0,
                    roughness: 0.08,
                    image: None,
                },
                LibMaterial {
                    name: "carvão".into(),
                    base_color: [0.12, 0.12, 0.14],
                    metallic: 0.0,
                    roughness: 0.9,
                    image: None,
                },
            ],
        }
    }

    /// Reads the library from `root`. A vault without a library file gets the
    /// built-in palette; a corrupt file is an error (never silently replaced).
    pub fn load(root: &Path) -> Result<MaterialLibrary, String> {
        let path = Self::path(root);
        if !path.exists() {
            return Ok(Self::builtin());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let lib: MaterialLibrary = serde_json::from_str(&text)
            .map_err(|e| format!("biblioteca de materiais inválida: {e}"))?;
        if lib.format != FORMAT {
            return Err("não é uma biblioteca de materiais do techne".into());
        }
        Ok(lib)
    }

    /// Like [`Self::load`] but never fails: any problem falls back to the
    /// built-in palette (the UI keeps working while the file is broken).
    pub fn load_or_default(root: &Path) -> MaterialLibrary {
        Self::load(root).unwrap_or_else(|_| Self::builtin())
    }

    /// Atomic write to `Modelos/materiais.json` inside `root`.
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&Self::path(root), text.as_bytes())
    }

    pub fn get(&self, name: &str) -> Option<&LibMaterial> {
        self.materials.iter().find(|m| m.name == name)
    }

    /// Adds or replaces (by name). Returns true when an existing entry was
    /// replaced.
    pub fn insert(&mut self, m: LibMaterial) -> bool {
        if let Some(slot) = self.materials.iter_mut().find(|x| x.name == m.name) {
            *slot = m;
            true
        } else {
            self.materials.push(m);
            false
        }
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.materials.len();
        self.materials.retain(|m| m.name != name);
        self.materials.len() != before
    }

    /// Puts the named library material on the object's first slot. The
    /// material data-block of that name is reused if it exists in `main`.
    pub fn apply(&self, main: &mut Main, object: Id, name: &str) -> bool {
        let Some(entry) = self.get(name).cloned() else {
            return false;
        };
        if main.object(object).is_none() {
            return false;
        }
        let id = match main.materials.iter_mut().find(|m| m.name == entry.name) {
            Some(m) => {
                m.base_color = entry.base_color;
                m.metallic = entry.metallic;
                m.roughness = entry.roughness;
                m.image = entry.image.clone();
                m.id
            }
            None => {
                let id = main.add_material(entry.name.clone(), entry.base_color);
                if let Some(m) = main.materials.iter_mut().find(|m| m.id == id) {
                    m.metallic = entry.metallic;
                    m.roughness = entry.roughness;
                    m.image = entry.image.clone();
                }
                id
            }
        };
        if let Some(o) = main.object_mut(object) {
            if o.materials.is_empty() {
                o.materials.push(id);
            } else {
                o.materials[0] = id;
            }
        }
        main.revision += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Primitive;

    #[test]
    fn roundtrip_no_cofre_preserva_nome_cor_metalico_rugosidade_e_imagem() {
        let d = tempfile::tempdir().unwrap();
        let mut lib = MaterialLibrary::builtin();
        let mut custom = LibMaterial::new("cobre", [0.85, 0.45, 0.30]).with_pbr(1.0, 0.32);
        custom.image = Some("Imagens/cobre.png".into());
        assert!(!lib.insert(custom.clone()));
        assert!(
            lib.insert(LibMaterial::new("ouro", [0.99, 0.80, 0.20]).with_pbr(1.0, 0.1)),
            "mesmo nome substitui"
        );
        assert_eq!(lib.get("ouro").unwrap().base_color, [0.99, 0.80, 0.20]);

        lib.save(d.path()).unwrap();
        assert!(MaterialLibrary::path(d.path()).is_file());
        let back = MaterialLibrary::load(d.path()).unwrap();
        assert_eq!(back, lib, "a biblioteca volta idêntica do disco");
        assert_eq!(
            back.get("cobre").unwrap().image.as_deref(),
            Some("Imagens/cobre.png")
        );
        assert_eq!(back.get("cobre").unwrap().metallic, 1.0);
        assert_eq!(back.get("cobre").unwrap().roughness, 0.32);

        // excluir e salvar persiste a exclusão
        let mut lib2 = back;
        assert!(lib2.remove("cobre"));
        assert!(!lib2.remove("cobre"));
        lib2.save(d.path()).unwrap();
        let again = MaterialLibrary::load(d.path()).unwrap();
        assert!(again.get("cobre").is_none());
        assert!(again.get("argila").is_some());
    }

    #[test]
    fn cofre_sem_arquivo_usa_a_paleta_embutida_e_arquivo_ruim_da_erro() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            MaterialLibrary::load(d.path()).unwrap(),
            MaterialLibrary::builtin()
        );
        std::fs::create_dir_all(d.path().join("Modelos")).unwrap();
        std::fs::write(MaterialLibrary::path(d.path()), "{ isto não é json").unwrap();
        assert!(MaterialLibrary::load(d.path()).is_err());
        assert_eq!(
            MaterialLibrary::load_or_default(d.path()),
            MaterialLibrary::builtin(),
            "a interface cai na paleta embutida"
        );
        std::fs::write(
            MaterialLibrary::path(d.path()),
            r#"{"format":"outra.coisa","materials":[]}"#,
        )
        .unwrap();
        assert!(MaterialLibrary::load(d.path()).is_err());
    }

    #[test]
    fn aplicar_no_objeto_reusa_o_material_de_mesmo_nome_e_atualiza_os_valores() {
        let mut main = Main::new();
        let id = main.add_primitive(Primitive::Cube, 2.0);
        let mut lib = MaterialLibrary::builtin();
        assert!(lib.apply(&mut main, id, "ouro"));
        let mats = main.object(id).unwrap().materials.clone();
        assert_eq!(mats.len(), 1);
        let m = main.materials.iter().find(|m| m.id == mats[0]).unwrap();
        assert_eq!(m.name, "ouro");
        assert_eq!(m.base_color, [0.95, 0.74, 0.25]);
        assert_eq!(m.metallic, 1.0);
        assert_eq!(m.roughness, 0.25);
        let before_count = main.materials.len();

        // update the library entry and apply again: same data-block, new values
        lib.insert(LibMaterial::new("ouro", [0.80, 0.60, 0.10]).with_pbr(0.5, 0.6));
        assert!(lib.apply(&mut main, id, "ouro"));
        assert_eq!(main.materials.len(), before_count, "não duplica o material");
        let m = main.materials.iter().find(|m| m.id == mats[0]).unwrap();
        assert_eq!(m.base_color, [0.80, 0.60, 0.10]);
        assert_eq!(m.roughness, 0.6);

        // applying an unknown entry changes nothing
        assert!(!lib.apply(&mut main, id, "inexistente"));
        assert_eq!(main.object(id).unwrap().materials, mats);
        assert!(!lib.apply(&mut main, 9999, "ouro"));
    }

    #[test]
    fn material_do_main_vira_entrada_da_biblioteca() {
        let mut main = Main::new();
        let mid = main.add_material("azul", [0.1, 0.2, 0.9]);
        main.materials
            .iter_mut()
            .find(|m| m.id == mid)
            .unwrap()
            .metallic = 0.3;
        let m = main.materials.iter().find(|m| m.id == mid).unwrap();
        let entry = LibMaterial::from_material(m);
        assert_eq!(entry.name, "azul");
        assert_eq!(entry.base_color, [0.1, 0.2, 0.9]);
        assert_eq!(entry.metallic, 0.3);
        assert_eq!(entry.roughness, 0.55);
    }
}
