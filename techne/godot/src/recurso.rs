//! Recursos em texto do Godot (`.tres` / `[sub_resource]`) e conversão de
//! materiais `StandardMaterial3D`/`ORMMaterial3D` para `.tmat`.

use crate::documento::{Bloco, Campo, Documento};
use crate::erro::{Erro, Resultado};
use crate::formato::{
    definir_meta_godot, CampoRaw, ExtResourceGodot, MaterialAnima, MetaMaterialGodot,
    SubResourceGodot,
};
use crate::variant::Variant;

/// Documento de recurso texto (`.tres`), que pode ser `StandardMaterial3D`,
/// `ORMMaterial3D`, `Environment`, `ShaderMaterial` ou qualquer outro.
#[derive(Clone, Debug, PartialEq)]
pub struct RecursoTexto {
    pub documento: Documento,
}

impl RecursoTexto {
    pub fn analisar(texto: &str) -> Resultado<Self> {
        let documento = Documento::analisar(texto)?;
        let primeiro = documento
            .blocos
            .first()
            .ok_or_else(|| Erro::formato("recurso texto sem blocos"))?;
        if primeiro.tag != "gd_resource" {
            return Err(Erro::formato(format!(
                "recurso texto começa com [{}], esperava [gd_resource]",
                primeiro.tag
            )));
        }
        Ok(RecursoTexto { documento })
    }

    pub fn escrever(&self) -> String {
        self.documento.escrever()
    }

    pub fn cabecalho(&self) -> Option<&Bloco> {
        self.documento
            .blocos
            .iter()
            .find(|b| b.tag == "gd_resource")
    }

    pub fn tipo(&self) -> Option<&str> {
        self.cabecalho().and_then(|b| b.atributo_texto("type"))
    }

    pub fn bloco_resource(&self) -> Option<&Bloco> {
        self.documento.blocos.iter().find(|b| b.tag == "resource")
    }

    pub fn ext_resources(&self) -> Vec<ExtResourceGodot> {
        extrair_ext_resources(&self.documento)
    }
}

/// Tipos de material que viram `.tmat` (têm albedo/metallic/roughness).
pub fn eh_material_convertivel(tipo: &str) -> bool {
    matches!(
        tipo,
        "StandardMaterial3D" | "ORMMaterial3D" | "BaseMaterial3D"
    )
}

/// Extrai os blocos `[ext_resource]` de um documento.
pub fn extrair_ext_resources(doc: &Documento) -> Vec<ExtResourceGodot> {
    doc.blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .map(|b| ExtResourceGodot {
            tipo: b.atributo_texto("type").unwrap_or_default().to_string(),
            path: b.atributo_texto("path").unwrap_or_default().to_string(),
            id: b.atributo_texto("id").unwrap_or_default().to_string(),
            extras: b
                .atributos
                .iter()
                .filter(|c| !matches!(c.chave.as_str(), "type" | "path" | "id"))
                .map(|c| CampoRaw::novo(&c.chave, &c.bruto))
                .collect(),
        })
        .collect()
}

/// Extrai os blocos `[sub_resource]` de um documento.
pub fn extrair_sub_resources(doc: &Documento) -> Vec<SubResourceGodot> {
    doc.blocos
        .iter()
        .filter(|b| b.tag == "sub_resource")
        .map(|b| SubResourceGodot {
            tipo: b.atributo_texto("type").unwrap_or_default().to_string(),
            id: b.atributo_texto("id").unwrap_or_default().to_string(),
            properties: campo_raws(&b.propriedades),
            extras: b
                .atributos
                .iter()
                .filter(|c| !matches!(c.chave.as_str(), "type" | "id"))
                .map(|c| CampoRaw::novo(&c.chave, &c.bruto))
                .collect(),
        })
        .collect()
}

/// Converte propriedades de bloco em pares `{ key, raw }` para `meta.godot`.
pub fn campo_raws(campos: &[Campo]) -> Vec<CampoRaw> {
    campos
        .iter()
        .map(|c| CampoRaw::novo(&c.chave, &c.bruto))
        .collect()
}

fn campo<'a>(campos: &'a [Campo], chave: &str) -> Option<&'a Campo> {
    campos.iter().find(|c| c.chave == chave)
}

fn valor_f32(campos: &[Campo], chave: &str, padrao: f32) -> f32 {
    campo(campos, chave).and_then(|c| c.f32()).unwrap_or(padrao)
}

fn valor_bool(campos: &[Campo], chave: &str, padrao: bool) -> bool {
    campo(campos, chave)
        .and_then(|c| c.booleano())
        .unwrap_or(padrao)
}

fn cor_rgba(campos: &[Campo], chave: &str, padrao: [f32; 4]) -> [f32; 4] {
    campo(campos, chave)
        .and_then(|c| c.valor.as_color())
        .unwrap_or(padrao)
}

/// Monta um `MaterialAnima` a partir do tipo e das propriedades de um material
/// Godot (`[resource]` de um `.tres` ou `[sub_resource]` de uma cena).
///
/// `resolver` recebe o `path` de um `[ext_resource]` (ex.: `res://tex.png`) e
/// devolve o caminho relativo do asset no projeto Anima.
pub fn extrair_material(
    nome: &str,
    tipo: &str,
    propriedades: &[Campo],
    ext_resources: &[ExtResourceGodot],
    resolver: &dyn Fn(&str) -> Option<String>,
    meta_godot: MetaMaterialGodot,
) -> MaterialAnima {
    let mut material = MaterialAnima::novo(nome);
    material.albedo = cor_rgba(propriedades, "albedo_color", [1.0, 1.0, 1.0, 1.0]);
    material.metallic = valor_f32(propriedades, "metallic", 0.0);
    material.roughness = valor_f32(propriedades, "roughness", 1.0);

    let emission_enabled = valor_bool(propriedades, "emission_enabled", false);
    let emission_cor = cor_rgba(propriedades, "emission", [0.0, 0.0, 0.0, 1.0]);
    material.emission = if emission_enabled {
        [emission_cor[0], emission_cor[1], emission_cor[2]]
    } else {
        [0.0, 0.0, 0.0]
    };

    let textura = |nome: &str| -> Option<String> {
        let campo_textura = campo(propriedades, nome)?;
        let id = campo_textura.ext_id()?;
        let ext = ext_resources.iter().find(|e| e.id == id)?;
        resolver(&ext.path)
    };
    material.albedo_texture = textura("albedo_texture");
    material.normal_texture = textura("normal_texture");
    material.roughness_texture = textura("roughness_texture");
    material.ao_texture = textura("ao_texture");

    let mut meta = meta_godot;
    meta.resource_type = tipo.to_string();
    definir_meta_godot(&mut material.meta, &meta);
    material
}

/// Propriedades de um `[sub_resource]` viram `Campo`s para reutilizar o parser.
pub fn campos_do_bloco(bloco: &Bloco) -> Vec<Campo> {
    bloco.propriedades.clone()
}

/// Valor de um Variant que pode vir como `Int`/`Float`.
pub fn variant_f32(v: &Variant) -> Option<f32> {
    v.as_f32()
}
