//! MapSynth: materiais PBR procedurais gerados por simulação para a Engine 3D.
//!
//! O MapSynth (https://github.com/xirtus/Mapsynth, MPL-2.0, vendorizado em
//! `vendor/mapsynth`) cresce superfícies — casca, chão de floresta, rocha,
//! alvenaria — a partir de um preset e de uma seed, em vez de reproduzir uma
//! foto. Cada material sai em cinco mapas que o techne já usa no `.tmat`:
//! albedo sRGB, normal OpenGL (verde para cima), rugosidade, oclusão e altura,
//! todos RGBA8 em `Bitmap` (o mesmo contêiner do peel).
//!
//! Tudo aqui é função pura sobre pixels: roda em CPU, sem janela e sem GPU, e
//! é determinístico para a mesma dupla preset + seed + resolução.

use crate::peel::Bitmap;
use std::path::{Path, PathBuf};

/// Nome e motor de um preset MapSynth (para o seletor da interface).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetInfo {
    pub name: String,
    pub engine: String,
}

/// Os cinco mapas de um material gerado, cada um RGBA8 `size × size`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SynthMaps {
    pub albedo: Bitmap,
    pub normal: Bitmap,
    pub roughness: Bitmap,
    pub ao: Bitmap,
    pub height: Bitmap,
}

/// Caminhos relativos à raiz do projeto das texturas gravadas (mesmo formato
/// do `Peel`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextureSet {
    pub albedo: String,
    pub normal: Option<String>,
    pub roughness: Option<String>,
    pub ao: Option<String>,
    pub height: Option<String>,
}

/// Nomes de todos os presets compilados no MapSynth, em ordem.
pub fn preset_names() -> Vec<String> {
    mapsynth::presets::names().map(str::to_string).collect()
}

/// Metadados de todos os presets (nome e motor: bark/ground/rock/masonry).
pub fn presets() -> Vec<PresetInfo> {
    mapsynth::presets::names()
        .filter_map(|name| {
            mapsynth::presets::get(name).map(|preset| PresetInfo {
                name: name.to_string(),
                engine: preset.engine_name().to_string(),
            })
        })
        .collect()
}

/// Metadados de um preset, se ele existir.
pub fn preset_info(name: &str) -> Option<PresetInfo> {
    let preset = mapsynth::presets::get(name)?;
    Some(PresetInfo {
        name: preset.name.clone(),
        engine: preset.engine_name().to_string(),
    })
}

fn u8_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Gera os cinco mapas de um preset em `size × size` com a `seed` dada.
///
/// O custo cresce com `size²` (e a oclusão faz mais amostras por pixel): 256 é
/// rápido, 1024 leva alguns segundos em CPU e 2048 é bem mais caro. O tamanho
/// pedido é respeitado exatamente; resoluções fora de 16..=4096 são recusadas.
pub fn grow_maps(preset: &str, size: usize, seed: u64) -> Result<SynthMaps, String> {
    if !(16..=4096).contains(&size) {
        return Err(format!(
            "resolução MapSynth inválida: {size} (use de 16 a 4096)"
        ));
    }
    let mut p = mapsynth::presets::get(preset)
        .ok_or_else(|| format!("preset MapSynth desconhecido: {preset}"))?;
    *p.seed() = seed;
    let m = p.grow(size);
    let count = size
        .checked_mul(size)
        .ok_or_else(|| "resolução grande demais".to_string())?;
    if m.n != size || m.albedo.len() != count || m.height.d.len() != count {
        return Err(format!(
            "MapSynth devolveu um material de tamanho inesperado para {size}×{size}"
        ));
    }

    let normals = m.normals();
    let ao = m.ao();
    let height = m.height.normalized();
    if normals.len() != count || ao.d.len() != count || height.d.len() != count {
        return Err("MapSynth devolveu mapas de tamanho inesperado".to_string());
    }

    let mut albedo = Vec::with_capacity(count * 4);
    let mut normal = Vec::with_capacity(count * 4);
    let mut roughness = Vec::with_capacity(count * 4);
    let mut ao_rgba = Vec::with_capacity(count * 4);
    let mut height_rgba = Vec::with_capacity(count * 4);
    for i in 0..count {
        let c = m.albedo[i];
        albedo.extend_from_slice(&[
            u8_byte(mapsynth::material::to_srgb(c[0])),
            u8_byte(mapsynth::material::to_srgb(c[1])),
            u8_byte(mapsynth::material::to_srgb(c[2])),
            255,
        ]);

        let v = normals[i];
        normal.extend_from_slice(&[
            u8_byte(v[0] * 0.5 + 0.5),
            u8_byte(v[1] * 0.5 + 0.5),
            u8_byte(v[2] * 0.5 + 0.5),
            255,
        ]);

        let r = u8_byte(m.rough.d[i]);
        roughness.extend_from_slice(&[r, r, r, 255]);

        let a = u8_byte(ao.d[i]);
        ao_rgba.extend_from_slice(&[a, a, a, 255]);

        let h = u8_byte(height.d[i]);
        height_rgba.extend_from_slice(&[h, h, h, 255]);
    }

    Ok(SynthMaps {
        albedo: Bitmap::from_rgba(size, size, albedo)?,
        normal: Bitmap::from_rgba(size, size, normal)?,
        roughness: Bitmap::from_rgba(size, size, roughness)?,
        ao: Bitmap::from_rgba(size, size, ao_rgba)?,
        height: Bitmap::from_rgba(size, size, height_rgba)?,
    })
}

fn safe_stem(stem: &str) -> Result<&str, String> {
    let stem = stem.trim();
    let path = Path::new(stem);
    if stem.is_empty()
        || stem == "."
        || stem == ".."
        || stem.contains('/')
        || stem.contains('\\')
        || path.components().count() != 1
    {
        return Err(format!("nome de textura inválido: {stem:?}"));
    }
    Ok(stem)
}

/// Grava os cinco PNGs de mapas já gerados em `<assets>/texturas/`.
///
/// Devolve os caminhos relativos seguros (`assets/texturas/<stem>.png`,
/// `_normal.png`, `_roughness.png`, `_ao.png`, `_height.png`) que o `.tmat`
/// deve referenciar.
pub fn save_synth_textures(
    project_dir: &Path,
    assets_dir: &str,
    stem: &str,
    maps: &SynthMaps,
) -> Result<TextureSet, String> {
    let stem = safe_stem(stem)?;
    let assets_rel =
        motor::project::safe_relative(assets_dir).unwrap_or_else(|| PathBuf::from("assets"));
    let dir = project_dir.join(&assets_rel).join("texturas");
    maps.albedo.save_png(&dir.join(format!("{stem}.png")))?;
    maps.normal
        .save_png(&dir.join(format!("{stem}_normal.png")))?;
    maps.roughness
        .save_png(&dir.join(format!("{stem}_roughness.png")))?;
    maps.ao.save_png(&dir.join(format!("{stem}_ao.png")))?;
    maps.height
        .save_png(&dir.join(format!("{stem}_height.png")))?;

    let prefix = assets_rel.to_string_lossy().replace('\\', "/");
    let rel = |suffix: &str| format!("{prefix}/texturas/{stem}{suffix}.png");
    Ok(TextureSet {
        albedo: rel(""),
        normal: Some(rel("_normal")),
        roughness: Some(rel("_roughness")),
        ao: Some(rel("_ao")),
        height: Some(rel("_height")),
    })
}

/// Gera e grava um preset em `<assets>/texturas/<stem>.png` e nos quatro mapas
/// ao lado, devolvendo os caminhos relativos para o `.tmat`.
pub fn write_synth_textures(
    project_dir: &Path,
    assets_dir: &str,
    stem: &str,
    preset: &str,
    seed: u64,
    size: usize,
) -> Result<TextureSet, String> {
    let stem = safe_stem(stem)?;
    let maps = grow_maps(preset, size, seed)?;
    save_synth_textures(project_dir, assets_dir, stem, &maps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peel::Bitmap as PeelBitmap;

    #[test]
    fn presets_existem_e_tem_motor() {
        let names = preset_names();
        assert!(names.len() >= 100, "presets: {}", names.len());
        assert!(names.iter().any(|n| n == "forest_floor"));
        let infos = presets();
        assert_eq!(infos.len(), names.len());
        let info = preset_info("forest_floor").expect("forest_floor");
        assert_eq!(info.name, "forest_floor");
        assert!(!info.engine.is_empty());
        assert!(preset_info("nao_existe_xyz").is_none());
    }

    #[test]
    fn grow_maps_gera_cinco_mapas_no_tamanho_e_deterministico() {
        let a = grow_maps("forest_floor", 64, 7).unwrap();
        let b = grow_maps("forest_floor", 64, 7).unwrap();
        let c = grow_maps("forest_floor", 64, 8).unwrap();
        for maps in [&a, &b, &c] {
            for bitmap in [
                &maps.albedo,
                &maps.normal,
                &maps.roughness,
                &maps.ao,
                &maps.height,
            ] {
                assert_eq!((bitmap.w, bitmap.h), (64, 64));
                assert_eq!(bitmap.rgba.len(), 64 * 64 * 4);
                assert!(bitmap.rgba.chunks(4).all(|p| p[3] == 255));
            }
        }
        assert_eq!(a, b, "mesma seed deve dar os mesmos bytes");
        assert_ne!(a.albedo.rgba, c.albedo.rgba, "outra seed deve variar");
        // O normal é OpenGL RGB8: B alto e canal alpha opaco.
        assert!(a.normal.rgba.chunks(4).any(|p| p[2] > 128));
    }

    #[test]
    fn grow_maps_em_128_respeita_o_tamanho_e_volta_do_png() {
        let dir = tempfile::tempdir().unwrap();
        let maps = grow_maps("bark_brown_01", 128, 3).unwrap();
        for (name, bitmap) in [
            ("albedo", &maps.albedo),
            ("normal", &maps.normal),
            ("roughness", &maps.roughness),
            ("ao", &maps.ao),
            ("height", &maps.height),
        ] {
            assert_eq!((bitmap.w, bitmap.h), (128, 128), "{name}");
            let path = dir.path().join(format!("{name}.png"));
            bitmap.save_png(&path).unwrap();
            let loaded = PeelBitmap::load(&path).unwrap();
            assert_eq!(loaded, *bitmap, "{name}");
        }
    }

    #[test]
    fn grow_maps_recusa_preset_e_tamanho_invalidos() {
        assert!(grow_maps("nao_existe_xyz", 64, 1).is_err());
        assert!(grow_maps("forest_floor", 0, 1).is_err());
        assert!(grow_maps("forest_floor", 8192, 1).is_err());
    }

    #[test]
    fn write_synth_textures_grava_pngs_e_caminhos_seguros() {
        let dir = tempfile::tempdir().unwrap();
        let textures =
            write_synth_textures(dir.path(), "assets", "parede", "forest_floor", 7, 64).unwrap();
        assert_eq!(textures.albedo, "assets/texturas/parede.png");
        assert_eq!(
            textures.normal.as_deref(),
            Some("assets/texturas/parede_normal.png")
        );
        assert_eq!(
            textures.roughness.as_deref(),
            Some("assets/texturas/parede_roughness.png")
        );
        assert_eq!(
            textures.ao.as_deref(),
            Some("assets/texturas/parede_ao.png")
        );
        assert_eq!(
            textures.height.as_deref(),
            Some("assets/texturas/parede_height.png")
        );
        for rel in [
            textures.albedo.as_str(),
            textures.normal.as_deref().unwrap(),
            textures.roughness.as_deref().unwrap(),
            textures.ao.as_deref().unwrap(),
            textures.height.as_deref().unwrap(),
        ] {
            assert!(motor::project::safe_relative(rel).is_some(), "{rel}");
            let loaded = PeelBitmap::load(&dir.path().join(rel)).unwrap();
            assert_eq!((loaded.w, loaded.h), (64, 64));
        }
    }

    #[test]
    fn write_synth_textures_recusa_stem_com_traversal() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            write_synth_textures(dir.path(), "assets", "../fora", "forest_floor", 7, 64).is_err()
        );
        assert!(write_synth_textures(dir.path(), "assets", "a/b", "forest_floor", 7, 64).is_err());
    }

    #[test]
    fn texturas_do_synth_sao_compativeis_com_tmat() {
        let dir = tempfile::tempdir().unwrap();
        let textures =
            write_synth_textures(dir.path(), "assets", "musgo", "forest_floor", 9, 64).unwrap();
        let mut material = motor::material::Material::new("Musgo", [1.0, 1.0, 1.0, 1.0]);
        material.albedo_texture = Some(textures.albedo.clone());
        material.normal_texture = textures.normal.clone();
        material.roughness_texture = textures.roughness.clone();
        material.ao_texture = textures.ao.clone();
        material.height_texture = textures.height.clone();
        let path = dir.path().join("assets/materiais/musgo.tmat");
        material.save(&path).unwrap();
        let loaded = motor::material::Material::load(&path).unwrap();
        assert_eq!(loaded.name, "Musgo");
        assert_eq!(
            loaded.albedo_texture.as_deref(),
            Some(textures.albedo.as_str())
        );
        assert_eq!(loaded.normal_texture, textures.normal);
        assert_eq!(loaded.roughness_texture, textures.roughness);
        assert_eq!(loaded.ao_texture, textures.ao);
        assert_eq!(loaded.height_texture, textures.height);
    }
}
