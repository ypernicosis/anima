//! Importação de um projeto Godot 4 (texto) para o formato nativo do Anima.
//!
//! Lê `project.godot`, converte `.tscn` em `.tcena`, converte materiais
//! `StandardMaterial3D`/`ORMMaterial3D` em `.tmat` e copia o resto dos assets
//! (modelos, texturas, áudio, scripts, plugins, `.res` binário opaco) mantendo
//! um manifesto em `meta.godot` para a exportação.

use crate::documento::{Bloco, Campo, Documento};
use crate::erro::{Erro, Resultado};
use crate::formato::*;
use crate::fs_util::{
    caminhar_arquivos, caminho_asset_anima, caminho_unico, copiar_arquivo, escrever_json,
    ler_texto, preparar_destino, sanitizar_nome, tipo_asset,
};
use crate::projeto_godot::ProjetoGodot;
use crate::recurso::{
    campo_raws, eh_material_convertivel, extrair_ext_resources, extrair_material,
    extrair_sub_resources, RecursoTexto,
};
use crate::transform::decompor_transform3d;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Importa `origem_godot` (pasta com `project.godot`) para `destino_anima`
/// (pasta nova ou vazia). Nunca lê/escreve fora de `origem_godot` e
/// `destino_anima`; o destino não pode ser a origem nem ficar dentro dela.
pub fn importar_godot(origem_godot: &Path, destino_anima: &Path) -> Resultado<Relatorio> {
    if !origem_godot.is_dir() {
        return Err(Erro::formato(format!(
            "origem Godot não é um diretório: {}",
            origem_godot.display()
        )));
    }
    let projeto_path = origem_godot.join("project.godot");
    if !projeto_path.is_file() {
        return Err(Erro::formato(format!(
            "project.godot não encontrado em {}",
            origem_godot.display()
        )));
    }
    preparar_destino(origem_godot, destino_anima)?;

    let projeto_godot = ProjetoGodot::analisar(&ler_texto(&projeto_path)?)?;
    let nome_projeto = projeto_godot
        .nome()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            origem_godot
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("projeto")
                .to_string()
        });
    let gravidade = projeto_godot.gravidade().unwrap_or(9.8);
    let cena_principal_godot = projeto_godot.cena_principal().unwrap_or_default();

    let (arquivos, ignorados) = caminhar_arquivos(origem_godot)?;
    let mut imp = Importador {
        origem: origem_godot.to_path_buf(),
        destino: destino_anima.to_path_buf(),
        relatorio: Relatorio {
            recursos_ignorados: ignorados,
            ..Relatorio::default()
        },
        usados_anima: HashMap::new(),
        assets: Vec::new(),
        asset_por_godot: HashMap::new(),
        asset_por_anima: HashMap::new(),
        tres_materiais: HashMap::new(),
        recursos_opacos: Vec::new(),
        materiais_inline: HashMap::new(),
        tipos_desconhecidos: BTreeSet::new(),
    };

    let mut cenas_rel = Vec::new();
    let mut tres_rel = Vec::new();
    for rel in &arquivos {
        if rel == "project.godot" {
            continue;
        }
        if rel.starts_with("addons/") {
            // Plugins são copiados sem conversão (inclusive .tscn/.tres/.gd).
            imp.copiar_asset(rel)?;
            continue;
        }
        let lower = rel.to_ascii_lowercase();
        if lower.ends_with(".tscn") {
            cenas_rel.push(rel.clone());
        } else if lower.ends_with(".tres") {
            tres_rel.push(rel.clone());
        } else {
            imp.copiar_asset(rel)?;
        }
    }

    for rel in &tres_rel {
        imp.processar_tres(rel)?;
    }

    let mut cena_mapa: HashMap<String, String> = HashMap::new();
    let mut uid_mapa: HashMap<String, String> = HashMap::new();
    let mut cenas_anima = Vec::new();
    for rel in &cenas_rel {
        let (tcena_rel, qtd_nos, _nome, uid) = imp.processar_cena(rel)?;
        cena_mapa.insert(format!("res://{rel}"), tcena_rel.clone());
        if let Some(uid) = uid {
            uid_mapa.entry(uid).or_insert_with(|| tcena_rel.clone());
        }
        cenas_anima.push(tcena_rel);
        imp.relatorio.cenas += 1;
        imp.relatorio.nos += qtd_nos;
    }
    cenas_anima.sort();

    let principal = cena_principal_godot.trim().to_string();
    let main_scene = if principal.is_empty() {
        if let Some(primeira) = cenas_anima.first() {
            primeira.clone()
        } else {
            imp.relatorio.avisos.push(
                "projeto sem run/main_scene e sem .tscn; gerando cena mínima cenas/main.tcena"
                    .to_string(),
            );
            gerar_cena_minima(&imp.destino, &mut cenas_anima, &mut imp.relatorio)?
        }
    } else if let Some(caminho) = cena_mapa.get(&principal) {
        caminho.clone()
    } else if let Some(caminho) = uid_mapa.get(&principal) {
        imp.relatorio.avisos.push(format!(
            "cena principal {principal:?} resolvida pelo uid para {caminho:?}"
        ));
        caminho.clone()
    } else if let Some(primeira) = cenas_anima.first() {
        imp.relatorio.avisos.push(format!(
            "cena principal {principal:?} não corresponde a nenhuma cena .tscn convertida; usando {primeira:?}"
        ));
        primeira.clone()
    } else {
        imp.relatorio.avisos.push(format!(
            "cena principal {principal:?} não corresponde a nenhuma cena .tscn convertida e não há cenas; gerando cena mínima cenas/main.tcena"
        ));
        gerar_cena_minima(&imp.destino, &mut cenas_anima, &mut imp.relatorio)?
    };
    cenas_anima.sort();

    for tipo in &imp.tipos_desconhecidos {
        imp.relatorio.avisos.push(format!(
            "tipo de nó Godot {tipo:?} não mapeado; preservado como node3d com meta.godot.type"
        ));
    }
    if imp.relatorio.recursos_opacos > 0 {
        imp.relatorio.avisos.push(format!(
            "{} recurso(s) .res binário(s) copiado(s) sem decodificação",
            imp.relatorio.recursos_opacos
        ));
    }

    let mut assets = imp.assets.clone();
    assets.sort_by(|a, b| a.anima.cmp(&b.anima));
    let mut recursos_opacos = imp.recursos_opacos.clone();
    recursos_opacos.sort();
    let origem_can =
        std::fs::canonicalize(origem_godot).unwrap_or_else(|_| origem_godot.to_path_buf());
    let meta_godot = MetaProjetoGodot {
        projeto_godot,
        assets,
        recursos_opacos,
        origem: Some(origem_can.to_string_lossy().into_owned()),
    };

    let mut projeto = ProjetoAnima::novo(nome_projeto, main_scene);
    projeto.scenes = cenas_anima;
    projeto.physics.gravity = gravidade as f32;
    definir_meta_godot(&mut projeto.meta, &meta_godot);
    escrever_json(&destino_anima.join("projeto.tanima"), &projeto)?;

    Ok(imp.relatorio)
}

/// Gera uma cena mínima válida (`anima.cena` v1, um `node3d` raiz) em
/// `cenas/main.tcena`, registra em `cenas_anima` e devolve o caminho relativo.
fn gerar_cena_minima(
    destino: &Path,
    cenas_anima: &mut Vec<String>,
    relatorio: &mut Relatorio,
) -> Resultado<String> {
    let rel = "cenas/main.tcena".to_string();
    let raiz = NoAnima::novo("n0", "Main", "node3d", None);
    let mut cena = CenaAnima::nova("Main");
    cena.nodes.push(raiz);
    escrever_json(&destino.join(&rel), &cena)?;
    if !cenas_anima.iter().any(|c| c == &rel) {
        cenas_anima.push(rel.clone());
    }
    relatorio.cenas += 1;
    relatorio.nos += 1;
    Ok(rel)
}

struct Importador {
    origem: PathBuf,
    destino: PathBuf,
    relatorio: Relatorio,
    usados_anima: HashMap<String, String>,
    assets: Vec<AssetGodot>,
    asset_por_godot: HashMap<String, String>,
    asset_por_anima: HashMap<String, String>,
    tres_materiais: HashMap<String, String>,
    recursos_opacos: Vec<String>,
    materiais_inline: HashMap<(String, String), String>,
    tipos_desconhecidos: BTreeSet<String>,
}

impl Importador {
    /// Copia um arquivo do projeto Godot para o Anima e registra no manifesto.
    fn copiar_asset(&mut self, rel: &str) -> Resultado<()> {
        let godot = format!("res://{rel}");
        let desejado = caminho_asset_anima(rel);
        let anima = caminho_unico(&mut self.usados_anima, &desejado, &godot);
        let origem = self.origem.join(rel);
        let destino = self.destino.join(&anima);
        copiar_arquivo(&origem, &destino)?;
        let tipo = tipo_asset(rel).to_string();
        if tipo == "opaque_res" {
            self.relatorio.recursos_opacos += 1;
            self.recursos_opacos.push(godot.clone());
        }
        self.assets.push(AssetGodot {
            anima: anima.clone(),
            godot: godot.clone(),
            tipo,
        });
        self.asset_por_godot.insert(godot.clone(), anima.clone());
        self.asset_por_anima.insert(anima, godot);
        self.relatorio.assets_copiados += 1;
        Ok(())
    }

    /// Traduz um `res://...` para o caminho relativo no projeto Anima.
    fn resolver_res(&self, res: &str) -> Option<String> {
        if let Some(anima) = self.asset_por_godot.get(res) {
            return Some(anima.clone());
        }
        let rel = res.strip_prefix("res://")?;
        if self.origem.join(rel).is_file() {
            Some(caminho_asset_anima(rel))
        } else {
            None
        }
    }

    fn processar_tres(&mut self, rel: &str) -> Resultado<()> {
        let caminho = self.origem.join(rel);
        let texto = match ler_texto(&caminho) {
            Ok(t) => t,
            Err(e) => {
                self.relatorio
                    .avisos
                    .push(format!("{rel}: copiado sem conversão ({e})"));
                return self.copiar_asset(rel);
            }
        };
        let recurso = match RecursoTexto::analisar(&texto) {
            Ok(r) => r,
            Err(e) => {
                self.relatorio.avisos.push(format!(
                    "{rel}: .tres não reconhecido, copiado como está ({e})"
                ));
                return self.copiar_asset(rel);
            }
        };
        let tipo = recurso.tipo().unwrap_or("").to_string();
        if !eh_material_convertivel(&tipo) {
            return self.copiar_asset(rel);
        }
        let props = recurso
            .bloco_resource()
            .map(|b| b.propriedades.clone())
            .unwrap_or_default();
        let ext = recurso.ext_resources();
        let header_extra = recurso
            .cabecalho()
            .map(|b| {
                b.atributos
                    .iter()
                    .filter(|c| !matches!(c.chave.as_str(), "type" | "format" | "load_steps"))
                    .map(|c| CampoRaw::novo(&c.chave, &c.bruto))
                    .collect()
            })
            .unwrap_or_default();
        let meta = MetaMaterialGodot {
            resource_type: tipo.clone(),
            path: Some(format!("res://{rel}")),
            inline_scene: None,
            inline_id: None,
            header_extra,
            ext_resources: ext.clone(),
            properties: campo_raws(&props),
        };
        let nome = Path::new(rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("material")
            .to_string();
        let material = {
            let resolver = |res: &str| self.resolver_res(res);
            extrair_material(&nome, &tipo, &props, &ext, &resolver, meta)
        };
        let sem_ext = rel.strip_suffix(".tres").unwrap_or(rel);
        let desejado = if rel.starts_with("materiais/") {
            format!("{sem_ext}.tmat")
        } else {
            format!("materiais/{sem_ext}.tmat")
        };
        let godot_res = format!("res://{rel}");
        let tmat_rel = caminho_unico(&mut self.usados_anima, &desejado, &godot_res);
        escrever_json(&self.destino.join(&tmat_rel), &material)?;
        self.tres_materiais.insert(godot_res, tmat_rel);
        self.relatorio.materiais += 1;
        Ok(())
    }

    fn material_inline(
        &mut self,
        cena_rel: &str,
        cena_godot_path: &str,
        sub_id: &str,
        sub_blocks: &HashMap<&str, &Bloco>,
        ext_resources: &[ExtResourceGodot],
    ) -> Option<String> {
        let chave = (cena_godot_path.to_string(), sub_id.to_string());
        if let Some(existente) = self.materiais_inline.get(&chave) {
            return Some(existente.clone());
        }
        let bloco = sub_blocks.get(sub_id)?;
        let tipo = bloco.atributo_texto("type")?.to_string();
        if !eh_material_convertivel(&tipo) {
            return None;
        }
        let props = bloco.propriedades.clone();
        let meta = MetaMaterialGodot {
            resource_type: tipo.clone(),
            path: None,
            inline_scene: Some(cena_godot_path.to_string()),
            inline_id: Some(sub_id.to_string()),
            header_extra: Vec::new(),
            ext_resources: Vec::new(),
            properties: campo_raws(&props),
        };
        let material = {
            let resolver = |res: &str| self.resolver_res(res);
            extrair_material(sub_id, &tipo, &props, ext_resources, &resolver, meta)
        };
        let sem_ext = cena_rel.strip_suffix(".tscn").unwrap_or(cena_rel);
        let desejado = format!("materiais/{sem_ext}__{}.tmat", sanitizar_nome(sub_id));
        let chave_recurso = format!("{cena_godot_path}#{sub_id}");
        let tmat_rel = caminho_unico(&mut self.usados_anima, &desejado, &chave_recurso);
        if let Err(e) = escrever_json(&self.destino.join(&tmat_rel), &material) {
            self.relatorio.avisos.push(format!(
                "{cena_rel}: não consegui gravar material inline {sub_id}: {e}"
            ));
            return None;
        }
        self.relatorio.materiais += 1;
        self.materiais_inline.insert(chave, tmat_rel.clone());
        Some(tmat_rel)
    }

    fn processar_cena(&mut self, rel: &str) -> Resultado<(String, usize, String, Option<String>)> {
        let texto = ler_texto(&self.origem.join(rel))?;
        let doc = Documento::analisar(&texto).map_err(|e| Erro::formato(format!("{rel}: {e}")))?;
        let cabecalho = doc
            .blocos
            .first()
            .ok_or_else(|| Erro::formato(format!("{rel}: cena vazia")))?;
        if cabecalho.tag != "gd_scene" {
            return Err(Erro::formato(format!(
                "{rel}: esperava [gd_scene], veio [{}]",
                cabecalho.tag
            )));
        }
        let cena_godot_path = format!("res://{rel}");
        let ext_resources = extrair_ext_resources(&doc);
        let sub_resources = extrair_sub_resources(&doc);
        let extr_por_id: HashMap<&str, &ExtResourceGodot> =
            ext_resources.iter().map(|e| (e.id.as_str(), e)).collect();
        let sub_blocks: HashMap<&str, &Bloco> = doc
            .blocos
            .iter()
            .filter(|b| b.tag == "sub_resource")
            .filter_map(|b| b.atributo_texto("id").map(|id| (id, b)))
            .collect();
        let header_attrs: Vec<CampoRaw> = cabecalho
            .atributos
            .iter()
            .filter(|c| !matches!(c.chave.as_str(), "format" | "load_steps"))
            .map(|c| CampoRaw::novo(&c.chave, &c.bruto))
            .collect();
        let extra_blocks: Vec<String> = doc
            .blocos
            .iter()
            .filter(|b| {
                !matches!(
                    b.tag.as_str(),
                    "gd_scene" | "ext_resource" | "sub_resource" | "node"
                )
            })
            .map(Bloco::escrever)
            .collect();

        let nos_blocos: Vec<&Bloco> = doc.blocos.iter().filter(|b| b.tag == "node").collect();
        let n_nos = nos_blocos.len();
        let root_idx = nos_blocos
            .iter()
            .position(|b| b.atributo("parent").is_none())
            .or(if n_nos > 0 { Some(0) } else { None });
        let root_idx = match root_idx {
            Some(i) => i,
            None => {
                self.relatorio
                    .avisos
                    .push(format!("{rel}: cena sem nós [node]"));
                0
            }
        };

        // Caminhos relativos à raiz e pai de cada nó.
        let mut caminho_por_id: Vec<Option<String>> = vec![None; n_nos];
        let mut chave_para_id: HashMap<String, usize> = HashMap::new();
        if n_nos > 0 {
            caminho_por_id[root_idx] = Some(String::new());
            chave_para_id.insert(String::new(), root_idx);
            let mut progresso = true;
            while progresso {
                progresso = false;
                for (i, bloco) in nos_blocos.iter().enumerate() {
                    if caminho_por_id[i].is_some() {
                        continue;
                    }
                    let Some(parent_attr) = bloco.atributo_texto("parent") else {
                        continue;
                    };
                    let parent_chave = if parent_attr == "." { "" } else { parent_attr };
                    if chave_para_id.contains_key(parent_chave) {
                        let nome = bloco.atributo_texto("name").unwrap_or("No");
                        let chave = if parent_chave.is_empty() {
                            nome.to_string()
                        } else {
                            format!("{parent_chave}/{nome}")
                        };
                        caminho_por_id[i] = Some(chave.clone());
                        chave_para_id.entry(chave).or_insert(i);
                        progresso = true;
                    }
                }
            }
            for (i, bloco) in nos_blocos.iter().enumerate() {
                if caminho_por_id[i].is_none() {
                    let nome = bloco.atributo_texto("name").unwrap_or("No");
                    self.relatorio.avisos.push(format!(
                        "{rel}: nó {nome:?} com parent ausente ou desconhecido; ligado à raiz"
                    ));
                    caminho_por_id[i] = Some(nome.to_string());
                }
            }
        }

        let mut nos = Vec::with_capacity(n_nos);
        for (i, bloco) in nos_blocos.iter().enumerate() {
            let id = format!("n{i}");
            let nome = bloco.atributo_texto("name").unwrap_or("No").to_string();
            let parent = if i == root_idx {
                None
            } else {
                let parent_attr = bloco.atributo_texto("parent");
                let pai = parent_attr
                    .map(|p| if p == "." { "" } else { p })
                    .and_then(|chave| chave_para_id.get(chave).copied())
                    .or(Some(root_idx));
                match pai {
                    Some(pid) if pid != i => Some(format!("n{pid}")),
                    _ => None,
                }
            };
            let mut no = NoAnima::novo(id, &nome, "node3d", parent);
            let tipo_original = bloco.atributo_texto("type").map(|s| s.to_string());
            let header_extra: Vec<CampoRaw> = bloco
                .atributos
                .iter()
                .filter(|c| !matches!(c.chave.as_str(), "name" | "type" | "parent"))
                .map(|c| CampoRaw::novo(&c.chave, &c.bruto))
                .collect();
            let mut meta_no = MetaNoGodot {
                tipo: tipo_original.clone(),
                header_extra,
                properties: campo_raws(&bloco.propriedades),
                godot_path: Some(caminho_por_id[i].clone().unwrap_or_default()),
                ..MetaNoGodot::default()
            };

            // Script
            if let Some(campo_script) = bloco.propriedade("script") {
                if let Some(ext_id) = campo_script.ext_id() {
                    match extr_por_id.get(ext_id) {
                        Some(ext) => match self.resolver_res(&ext.path) {
                            Some(anima) => {
                                no.script = Some(anima);
                                meta_no.script_ext = Some(ext_id.to_string());
                            }
                            None => self.relatorio.avisos.push(format!(
                                "{rel}: script {:?} ({nome}) não existe no projeto",
                                ext.path
                            )),
                        },
                        None => self.relatorio.avisos.push(format!(
                            "{rel}: nó {nome:?} referencia ExtResource({ext_id:?}) inexistente"
                        )),
                    }
                }
            }

            // Transform
            let mut transform = TransformAnima::default();
            if let Some(campo_transform) = bloco.propriedade("transform") {
                if let Some(vals) = campo_transform.valor.as_transform3d() {
                    let (translacao, rotacao, escala) = decompor_transform3d(vals);
                    transform.translation = translacao;
                    transform.rotation = rotacao;
                    transform.scale = escala;
                }
            } else {
                if let Some(p) = bloco
                    .propriedade("position")
                    .and_then(|c| c.valor.as_vec3())
                {
                    transform.translation = p;
                }
                if let Some(q) = bloco
                    .propriedade("quaternion")
                    .and_then(|c| c.valor.as_quaternion())
                {
                    transform.rotation = q;
                }
                if let Some(s) = bloco.propriedade("scale").and_then(|c| c.valor.as_vec3()) {
                    transform.scale = s;
                }
            }
            no.transform = transform;
            no.visible = campo_bool(&bloco.propriedades, "visible", true);

            // Tipo/kind
            no.kind = match tipo_original.as_deref() {
                Some("Node3D") => "node3d".to_string(),
                Some("Node") => {
                    if no.script.is_some() {
                        "script".to_string()
                    } else {
                        "node3d".to_string()
                    }
                }
                Some("MeshInstance3D") => "mesh_instance".to_string(),
                Some("Camera3D") => "camera".to_string(),
                Some("DirectionalLight3D") => "directional_light".to_string(),
                Some("OmniLight3D") => "omni_light".to_string(),
                Some("SpotLight3D") => "spot_light".to_string(),
                Some("StaticBody3D") => "static_body".to_string(),
                Some("CharacterBody3D") => "character_body".to_string(),
                Some("RigidBody3D") => "rigid_body".to_string(),
                Some("Area3D") => "area".to_string(),
                Some("CollisionShape3D") => "collision_shape".to_string(),
                Some("WorldEnvironment") => "environment".to_string(),
                Some("Marker3D") => "marker".to_string(),
                Some(outro) => {
                    self.tipos_desconhecidos.insert(outro.to_string());
                    "node3d".to_string()
                }
                None => "node3d".to_string(),
            };

            // Malha / primitiva
            if let Some(campo_mesh) = bloco.propriedade("mesh") {
                if let Some(ext_id) = campo_mesh.ext_id() {
                    if let Some(ext) = extr_por_id.get(ext_id) {
                        if let Some(anima) = self.resolver_res(&ext.path) {
                            no.mesh = Some(anima);
                            meta_no.mesh_ref = Some("ext".to_string());
                        }
                    }
                } else if let Some(sub_id) = campo_mesh.sub_id() {
                    if let Some(sub) = sub_blocks.get(sub_id) {
                        let tipo = sub.atributo_texto("type").unwrap_or("Mesh").to_string();
                        let properties = sub
                            .propriedades
                            .iter()
                            .map(|p| (p.chave.clone(), p.bruto.clone()))
                            .collect::<BTreeMap<_, _>>();
                        no.primitive = Some(PrimitiveAnima { tipo, properties });
                        meta_no.mesh_ref = Some("sub".to_string());
                        meta_no.primitive_id = Some(sub_id.to_string());
                    }
                }
            }

            // Materiais (material_override / surface_material_override/N)
            let mut refs_material = Vec::new();
            for prop in &bloco.propriedades {
                if prop.chave != "material_override"
                    && !prop.chave.starts_with("surface_material_override/")
                {
                    continue;
                }
                let tmat = if let Some(ext_id) = prop.ext_id() {
                    extr_por_id
                        .get(ext_id)
                        .and_then(|ext| self.tres_materiais.get(&ext.path))
                        .cloned()
                } else if let Some(sub_id) = prop.sub_id() {
                    self.material_inline(rel, &cena_godot_path, sub_id, &sub_blocks, &ext_resources)
                } else {
                    None
                };
                if let Some(tmat) = tmat {
                    refs_material.push(MaterialRefGodot {
                        property: prop.chave.clone(),
                        tmat,
                    });
                }
            }
            if !refs_material.is_empty() {
                let primaria = refs_material
                    .iter()
                    .find(|r| r.property == "material_override")
                    .or_else(|| refs_material.first())
                    .map(|r| r.property.clone());
                if let Some(chave) = &primaria {
                    no.material = refs_material
                        .iter()
                        .find(|r| &r.property == chave)
                        .map(|r| r.tmat.clone());
                    meta_no.primary_material_property = Some(chave.clone());
                }
                meta_no.materials = refs_material;
            }

            // Câmera / luz / corpo / colisão
            match no.kind.as_str() {
                "camera" => {
                    let projection = match campo_i64(&bloco.propriedades, "projection", 0) {
                        1 => "orthogonal",
                        2 => "frustum",
                        _ => "perspective",
                    };
                    no.camera = Some(CameraAnima {
                        fov: campo_f32(&bloco.propriedades, "fov", 75.0),
                        near: campo_f32(&bloco.propriedades, "near", 0.05),
                        far: campo_f32(&bloco.propriedades, "far", 4000.0),
                        current: campo_bool(&bloco.propriedades, "current", false),
                        projection: projection.to_string(),
                        size: campo_f32(&bloco.propriedades, "size", 1.0),
                    });
                }
                "directional_light" | "omni_light" | "spot_light" => {
                    let color = bloco
                        .propriedade("light_color")
                        .and_then(|c| c.valor.as_color())
                        .map(|c| [c[0], c[1], c[2]])
                        .unwrap_or([1.0, 1.0, 1.0]);
                    let mut luz = LightAnima {
                        color,
                        energy: campo_f32(&bloco.propriedades, "light_energy", 1.0),
                        shadow_enabled: campo_bool(&bloco.propriedades, "shadow_enabled", false),
                        ..LightAnima::default()
                    };
                    match no.kind.as_str() {
                        "omni_light" => {
                            luz.range = Some(campo_f32(&bloco.propriedades, "omni_range", 5.0));
                            luz.attenuation =
                                Some(campo_f32(&bloco.propriedades, "omni_attenuation", 1.0));
                        }
                        "spot_light" => {
                            luz.range = Some(campo_f32(&bloco.propriedades, "spot_range", 5.0));
                            luz.attenuation =
                                Some(campo_f32(&bloco.propriedades, "spot_attenuation", 1.0));
                            luz.spot_angle =
                                Some(campo_f32(&bloco.propriedades, "spot_angle", 45.0));
                            luz.spot_angle_attenuation = Some(campo_f32(
                                &bloco.propriedades,
                                "spot_angle_attenuation",
                                1.0,
                            ));
                        }
                        _ => {}
                    }
                    no.light = Some(luz);
                }
                "static_body" => {
                    no.body = Some(BodyAnima::default());
                }
                "rigid_body" => {
                    no.body = Some(BodyAnima {
                        mass: Some(campo_f32(&bloco.propriedades, "mass", 1.0)),
                        gravity_scale: Some(campo_f32(&bloco.propriedades, "gravity_scale", 1.0)),
                        freeze: Some(campo_bool(&bloco.propriedades, "freeze", false)),
                        freeze_mode: Some(campo_i64(&bloco.propriedades, "freeze_mode", 0)),
                        lock_rotation: Some(campo_bool(
                            &bloco.propriedades,
                            "lock_rotation",
                            false,
                        )),
                        linear_damp: Some(campo_f32(&bloco.propriedades, "linear_damp", 0.0)),
                        angular_damp: Some(campo_f32(&bloco.propriedades, "angular_damp", 0.0)),
                        ..BodyAnima::default()
                    });
                }
                "character_body" => {
                    let up = bloco
                        .propriedade("up_direction")
                        .and_then(|c| c.valor.as_vec3())
                        .unwrap_or([0.0, 1.0, 0.0]);
                    no.body = Some(BodyAnima {
                        motion_mode: Some(campo_i64(&bloco.propriedades, "motion_mode", 0)),
                        up_direction: Some(up),
                        floor_snap_length: Some(campo_f32(
                            &bloco.propriedades,
                            "floor_snap_length",
                            0.1,
                        )),
                        max_slides: Some(campo_i64(&bloco.propriedades, "max_slides", 4)),
                        ..BodyAnima::default()
                    });
                }
                "area" => {
                    no.body = Some(BodyAnima {
                        monitoring: Some(campo_bool(&bloco.propriedades, "monitoring", true)),
                        monitorable: Some(campo_bool(&bloco.propriedades, "monitorable", true)),
                        priority: Some(campo_i64(&bloco.propriedades, "priority", 0)),
                        gravity: Some(campo_f32(&bloco.propriedades, "gravity", 9.8)),
                        ..BodyAnima::default()
                    });
                }
                "collision_shape" => {
                    if let Some(campo_shape) = bloco.propriedade("shape") {
                        if let Some(sub_id) = campo_shape.sub_id() {
                            if let Some(sub) = sub_blocks.get(sub_id) {
                                let tipo_shape = sub.atributo_texto("type").unwrap_or("Shape3D");
                                let props = &sub.propriedades;
                                let mut colisao = CollisionAnima::default();
                                meta_no.collision_shape_type = Some(tipo_shape.to_string());
                                match tipo_shape {
                                    "BoxShape3D" => {
                                        colisao.shape = "box".to_string();
                                        colisao.size =
                                            Some(campo_vec3(props, "size", [1.0, 1.0, 1.0]));
                                    }
                                    "SphereShape3D" => {
                                        colisao.shape = "sphere".to_string();
                                        colisao.radius = Some(campo_f32(props, "radius", 0.5));
                                    }
                                    "CapsuleShape3D" => {
                                        colisao.shape = "capsule".to_string();
                                        colisao.radius = Some(campo_f32(props, "radius", 0.5));
                                        colisao.height = Some(campo_f32(props, "height", 2.0));
                                    }
                                    "CylinderShape3D" => {
                                        colisao.shape = "cylinder".to_string();
                                        colisao.radius = Some(campo_f32(props, "radius", 0.5));
                                        colisao.height = Some(campo_f32(props, "height", 2.0));
                                    }
                                    "WorldBoundaryShape3D" => {
                                        colisao.shape = "world_boundary".to_string();
                                    }
                                    "ConvexPolygonShape3D" => {
                                        colisao.shape = "convex_polygon".to_string();
                                    }
                                    "ConcavePolygonShape3D" => {
                                        colisao.shape = "concave_polygon".to_string();
                                    }
                                    _ => {
                                        colisao.shape = "unknown".to_string();
                                    }
                                }
                                if let Some(m) = props
                                    .iter()
                                    .find(|p| p.chave == "margin")
                                    .and_then(|p| p.f32())
                                {
                                    colisao.margin = Some(m);
                                }
                                no.collision = Some(colisao);
                                meta_no.collision_sub_id = Some(sub_id.to_string());
                            }
                        }
                    }
                }
                _ => {}
            }

            definir_meta_godot(&mut no.meta, &meta_no);
            nos.push(no);
        }

        let nome_cena = if n_nos > 0 {
            nos_blocos[root_idx]
                .atributo_texto("name")
                .unwrap_or("cena")
                .to_string()
        } else {
            Path::new(rel)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("cena")
                .to_string()
        };
        let meta_cena = MetaCenaGodot {
            path: cena_godot_path.clone(),
            header_attrs,
            ext_resources,
            sub_resources,
            extra_blocks,
            preamble: doc.preambulo.clone(),
        };
        let mut cena = CenaAnima::nova(nome_cena.clone());
        cena.nodes = nos;
        definir_meta_godot(&mut cena.meta, &meta_cena);

        let sem_ext = rel.strip_suffix(".tscn").unwrap_or(rel);
        let desejado = format!("cenas/{sem_ext}.tcena");
        let chave = format!("{cena_godot_path}#tcena");
        let tcena_rel = caminho_unico(&mut self.usados_anima, &desejado, &chave);
        escrever_json(&self.destino.join(&tcena_rel), &cena)?;
        let uid = cabecalho.atributo_texto("uid").map(|s| s.to_string());
        Ok((tcena_rel, n_nos, nome_cena, uid))
    }
}

fn campo_f32(props: &[Campo], chave: &str, padrao: f32) -> f32 {
    props
        .iter()
        .find(|c| c.chave == chave)
        .and_then(|c| c.f32())
        .unwrap_or(padrao)
}

fn campo_i64(props: &[Campo], chave: &str, padrao: i64) -> i64 {
    props
        .iter()
        .find(|c| c.chave == chave)
        .and_then(|c| c.i64())
        .unwrap_or(padrao)
}

fn campo_bool(props: &[Campo], chave: &str, padrao: bool) -> bool {
    props
        .iter()
        .find(|c| c.chave == chave)
        .and_then(|c| c.booleano())
        .unwrap_or(padrao)
}

fn campo_vec3(props: &[Campo], chave: &str, padrao: [f32; 3]) -> [f32; 3] {
    props
        .iter()
        .find(|c| c.chave == chave)
        .and_then(|c| c.valor.as_vec3())
        .unwrap_or(padrao)
}
