//! Exportação de um projeto Anima (`.tanima`, `.tcena`, `.tmat`) de volta
//! para um projeto Godot 4 em texto (`project.godot`, `.tscn`, `.tres`,
//! scripts/assets originais restaurados pelo manifesto em `meta.godot`).

use crate::documento::{Bloco, Campo, Documento};
use crate::erro::{Erro, Resultado};
use crate::formato::*;
use crate::fs_util::{
    caminhar_arquivos, copiar_arquivo, escrever_texto, preparar_destino, relativa_segura,
    res_para_relativa, sanitizar_nome,
};
use crate::projeto_godot::ProjetoGodot;
use crate::transform::compor_transform3d;
use crate::variant::{formatar_f32, Variant};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Exporta o projeto Anima em `origem_anima` para `destino_godot` (pasta nova
/// ou vazia). Nunca escreve na origem.
///
/// Prefere `projeto.tanima`; na falta dele aceita o único `.tanima` da origem.
/// Para escolher um `.tanima` específico (nome customizado ou vários na mesma
/// pasta), use [`exportar_anima_de`].
pub fn exportar_anima(origem_anima: &Path, destino_godot: &Path) -> Resultado<Relatorio> {
    if !origem_anima.is_dir() {
        return Err(Erro::formato(format!(
            "origem Anima não é um diretório: {}",
            origem_anima.display()
        )));
    }
    let (projeto, _projeto_path) = carregar_projeto_anima(origem_anima)?;
    exportar_projeto(origem_anima, projeto, destino_godot)
}

/// Exporta para `destino_godot` usando exatamente o arquivo `.tanima` em
/// `projeto_path` (absoluto ou relativo à `origem_anima`), sem preferir
/// `projeto.tanima` nem varrer a pasta. O projeto precisa estar dentro de
/// `origem_anima`.
pub fn exportar_anima_de(
    origem_anima: &Path,
    projeto_path: &Path,
    destino_godot: &Path,
) -> Resultado<Relatorio> {
    let projeto = carregar_projeto_especifico(origem_anima, projeto_path)?;
    exportar_projeto(origem_anima, projeto, destino_godot)
}

/// Exporta somente a cena `cena_rel` (relativa à origem Anima, ex.:
/// `cenas/main.tcena`) como um projeto Godot novo em `destino_godot`, com
/// `run/main_scene` apontando para o `.tscn` dela. Os demais `.tscn` do
/// projeto ficam de fora; materiais e assets referenciados são exportados
/// pelo mesmo núcleo de [`exportar_anima_de`].
pub fn exportar_anima_cena_de(
    origem_anima: &Path,
    projeto_path: &Path,
    cena_rel: &str,
    destino_godot: &Path,
) -> Resultado<Relatorio> {
    let projeto = carregar_projeto_especifico(origem_anima, projeto_path)?;
    let Some(seguro) = relativa_segura(cena_rel) else {
        return Err(Erro::formato(format!(
            "caminho de cena inválido para exportação: {cena_rel:?}"
        )));
    };
    if !origem_anima.join(&seguro).is_file() {
        return Err(Erro::formato(format!(
            "cena não encontrada em {}: {cena_rel}",
            origem_anima.display()
        )));
    }
    let mut filtrado = projeto;
    filtrado.main_scene = cena_rel.to_string();
    filtrado.scenes = vec![cena_rel.to_string()];
    exportar_projeto(origem_anima, filtrado, destino_godot)
}

fn carregar_projeto_especifico(
    origem_anima: &Path,
    projeto_path: &Path,
) -> Resultado<ProjetoAnima> {
    if !origem_anima.is_dir() {
        return Err(Erro::formato(format!(
            "origem Anima não é um diretório: {}",
            origem_anima.display()
        )));
    }
    let origem_can = std::fs::canonicalize(origem_anima).map_err(|e| {
        Erro::io(
            format!("não consegui resolver a origem {}", origem_anima.display()),
            e,
        )
    })?;
    let candidato = if projeto_path.is_absolute() {
        projeto_path.to_path_buf()
    } else {
        let relativo_origem = origem_anima.join(projeto_path);
        if relativo_origem.is_file() {
            relativo_origem
        } else {
            projeto_path.to_path_buf()
        }
    };
    if !candidato.is_file() {
        return Err(Erro::formato(format!(
            "projeto .tanima não encontrado: {}",
            candidato.display()
        )));
    }
    let candidato_can = std::fs::canonicalize(&candidato)
        .map_err(|e| Erro::io(format!("não consegui resolver {}", candidato.display()), e))?;
    if !candidato_can.starts_with(&origem_can) {
        return Err(Erro::formato(format!(
            "o projeto {} precisa estar dentro da origem {}",
            candidato.display(),
            origem_anima.display()
        )));
    }
    let eh_tanima = candidato_can
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tanima"));
    if !eh_tanima {
        return Err(Erro::formato(format!(
            "o caminho {} não é um arquivo .tanima",
            candidato.display()
        )));
    }
    let projeto: ProjetoAnima = crate::nativo::ler_projeto(&candidato_can)?;
    Ok(projeto)
}

fn exportar_projeto(
    origem_anima: &Path,
    projeto: ProjetoAnima,
    destino_godot: &Path,
) -> Resultado<Relatorio> {
    preparar_destino(origem_anima, destino_godot)?;

    let meta_projeto: MetaProjetoGodot = meta_godot(&projeto.meta);
    let mut exp = Exportador {
        origem: origem_anima.to_path_buf(),
        destino: destino_godot.to_path_buf(),
        projeto,
        meta_projeto,
        relatorio: Relatorio::default(),
        avisos_vistos: HashSet::new(),
        copiados: HashMap::new(),
        res_por_anima: HashMap::new(),
        materiais: BTreeMap::new(),
        metas_materiais: HashMap::new(),
        caminhos_externos: HashMap::new(),
        inline_por_cena: HashMap::new(),
        cenas: Vec::new(),
        cena_res_por_anima: HashMap::new(),
        materiais_exportados: HashSet::new(),
    };
    exp.executar()?;
    Ok(exp.relatorio)
}

fn carregar_projeto_anima(origem: &Path) -> Resultado<(ProjetoAnima, PathBuf)> {
    let preferido = origem.join("projeto.tanima");
    let caminho = if preferido.is_file() {
        preferido
    } else {
        let (arquivos, _) = caminhar_arquivos(origem)?;
        let encontrados: Vec<PathBuf> = arquivos
            .iter()
            .filter(|a| a.to_ascii_lowercase().ends_with(".tanima"))
            .filter_map(|a| relativa_segura(a).map(|r| origem.join(r)))
            .collect();
        match encontrados.len() {
            0 => {
                return Err(Erro::formato(format!(
                    "nenhum arquivo .tanima encontrado em {}",
                    origem.display()
                )));
            }
            1 => encontrados[0].clone(),
            n => {
                return Err(Erro::formato(format!(
                    "{n} arquivos .tanima em {}; deixe apenas um ou nomeie projeto.tanima",
                    origem.display()
                )));
            }
        }
    };
    let projeto: ProjetoAnima = crate::nativo::ler_projeto(&caminho)?;
    Ok((projeto, caminho))
}

struct Exportador {
    origem: PathBuf,
    destino: PathBuf,
    projeto: ProjetoAnima,
    meta_projeto: MetaProjetoGodot,
    relatorio: Relatorio,
    avisos_vistos: HashSet<String>,
    copiados: HashMap<String, PathBuf>,
    res_por_anima: HashMap<String, String>,
    materiais: BTreeMap<String, MaterialAnima>,
    metas_materiais: HashMap<String, MetaMaterialGodot>,
    caminhos_externos: HashMap<String, String>,
    inline_por_cena: HashMap<String, Vec<String>>,
    cenas: Vec<(String, CenaAnima)>,
    cena_res_por_anima: HashMap<String, String>,
    materiais_exportados: HashSet<String>,
}

impl Exportador {
    fn avisar(&mut self, mensagem: impl Into<String>) {
        let texto = mensagem.into();
        if self.avisos_vistos.insert(texto.clone()) {
            self.relatorio.avisos.push(texto);
        }
    }

    fn resolver_ativo(&mut self, anima: &str) -> String {
        if let Some(res) = self.res_por_anima.get(anima) {
            return res.clone();
        }
        let res = format!("res://{anima}");
        self.res_por_anima.insert(anima.to_string(), res.clone());
        res
    }

    fn copiar_ativo(&mut self, anima_rel: &str, res_destino: &str) -> Resultado<()> {
        let Some(src_rel) = relativa_segura(anima_rel) else {
            self.avisar(format!(
                "caminho de asset inválido na origem: {anima_rel:?}"
            ));
            self.relatorio.recursos_ignorados += 1;
            return Ok(());
        };
        let Some(dst_rel) = res_para_relativa(res_destino) else {
            self.avisar(format!(
                "caminho de destino inválido para {anima_rel:?}: {res_destino:?}"
            ));
            self.relatorio.recursos_ignorados += 1;
            return Ok(());
        };
        let chave_destino = dst_rel.to_string_lossy().replace('\\', "/");
        if self.copiados.contains_key(&chave_destino) {
            return Ok(());
        }
        let origem = self.origem.join(&src_rel);
        if !origem.is_file() {
            self.avisar(format!(
                "asset referenciado não encontrado: {anima_rel} (para {res_destino})"
            ));
            self.relatorio.recursos_ignorados += 1;
            return Ok(());
        }
        let destino = self.destino.join(&dst_rel);
        copiar_arquivo(&origem, &destino)?;
        // Conta também arquivos .res copiados pelo manifesto (opacos).
        if origem
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("res"))
        {
            self.relatorio.recursos_opacos += 1;
        }
        self.copiados.insert(chave_destino, origem);
        self.relatorio.assets_copiados += 1;
        Ok(())
    }

    fn executar(&mut self) -> Resultado<()> {
        self.copiar_assets_do_manifesto()?;
        self.carregar_cenas()?;
        self.carregar_materiais()?;
        self.copiar_assets_referenciados()?;
        self.escrever_materiais_externos()?;
        self.escrever_cenas()?;
        self.escrever_projeto_godot()?;
        self.relatorio.materiais = self.materiais_exportados.len();
        Ok(())
    }

    fn copiar_assets_do_manifesto(&mut self) -> Resultado<()> {
        for asset in &self.meta_projeto.assets {
            self.res_por_anima
                .insert(asset.anima.clone(), asset.godot.clone());
        }
        let lista = self.meta_projeto.assets.clone();
        let mut manifestados: HashSet<String> = HashSet::new();
        for asset in &lista {
            manifestados.insert(asset.anima.clone());
            self.copiar_ativo(&asset.anima, &asset.godot)?;
        }

        // Arquivos extras em assets/, scripts/ e addons/ de projetos Anima
        // escritos à mão (sem manifesto): vão para o mesmo caminho relativo.
        let (arquivos, ignorados) = caminhar_arquivos(&self.origem)?;
        self.relatorio.recursos_ignorados += ignorados;
        for rel in arquivos {
            if manifestados.contains(&rel) {
                continue;
            }
            let lower = rel.to_ascii_lowercase();
            if lower.ends_with(".tanima")
                || lower.ends_with(".tcena")
                || lower.ends_with(".tmat")
                || lower.ends_with(".tres")
            {
                continue;
            }
            if rel.starts_with("assets/")
                || rel.starts_with("scripts/")
                || rel.starts_with("addons/")
            {
                let res = format!("res://{rel}");
                self.res_por_anima
                    .entry(rel.clone())
                    .or_insert_with(|| res.clone());
                self.copiar_ativo(&rel, &res)?;
            }
        }
        Ok(())
    }

    fn carregar_cenas(&mut self) -> Resultado<()> {
        let mut caminhos = self.projeto.scenes.clone();
        if caminhos.is_empty() {
            let (arquivos, _) = caminhar_arquivos(&self.origem)?;
            caminhos = arquivos
                .into_iter()
                .filter(|a| a.starts_with("cenas/") && a.to_ascii_lowercase().ends_with(".tcena"))
                .collect();
            if !caminhos.is_empty() {
                self.avisar("lista scenes vazia; cenas encontradas em cenas/ foram usadas");
            }
        }
        caminhos.sort();
        caminhos.dedup();
        for rel in caminhos {
            let Some(seguro) = relativa_segura(&rel) else {
                return Err(Erro::formato(format!("caminho de cena inválido: {rel:?}")));
            };
            let path = self.origem.join(&seguro);
            if !path.is_file() {
                return Err(Erro::formato(format!(
                    "cena listada em scenes não existe: {rel}"
                )));
            }
            let cena: CenaAnima = crate::nativo::ler_cena(&path)?;
            let meta_cena: MetaCenaGodot = meta_godot(&cena.meta);
            let cena_res = resolver_res_cena(&rel, &meta_cena.path, &mut |msg| self.avisar(msg));
            self.cena_res_por_anima.insert(rel.clone(), cena_res);
            self.cenas.push((rel, cena));
        }
        Ok(())
    }

    fn carregar_materiais(&mut self) -> Resultado<()> {
        let (arquivos, _) = caminhar_arquivos(&self.origem)?;
        let cenas_res: HashSet<String> = self.cena_res_por_anima.values().cloned().collect();
        for rel in arquivos {
            if !rel.to_ascii_lowercase().ends_with(".tmat") {
                continue;
            }
            let Some(seguro) = relativa_segura(&rel) else {
                return Err(Erro::formato(format!(
                    "caminho de material inválido: {rel:?}"
                )));
            };
            let path = self.origem.join(&seguro);
            let material: MaterialAnima = crate::nativo::ler_material(&path)?;
            let meta_mat: MetaMaterialGodot = meta_godot(&material.meta);
            let inline_valido = match (&meta_mat.inline_scene, &meta_mat.inline_id) {
                (Some(cena), Some(_)) if meta_mat.path.is_none() && cenas_res.contains(cena) => {
                    Some(cena.clone())
                }
                _ => None,
            };
            if let Some(cena_res) = inline_valido {
                self.inline_por_cena
                    .entry(cena_res)
                    .or_default()
                    .push(rel.clone());
            } else {
                if meta_mat.inline_scene.is_some() && meta_mat.path.is_none() {
                    self.avisar(format!(
                        "{rel}: material inline de cena ausente do projeto; exportado como .tres externo"
                    ));
                }
                let res = match &meta_mat.path {
                    Some(p) if res_para_relativa(p).is_some() => p.clone(),
                    Some(p) => {
                        self.avisar(format!(
                            "{rel}: caminho meta.godot.path inválido {p:?}; usando derivado"
                        ));
                        res_path_material_externo(&rel)
                    }
                    None => res_path_material_externo(&rel),
                };
                self.caminhos_externos.insert(rel.clone(), res);
            }
            self.metas_materiais.insert(rel.clone(), meta_mat);
            self.materiais.insert(rel, material);
        }
        Ok(())
    }

    fn copiar_assets_referenciados(&mut self) -> Resultado<()> {
        let mut texturas = Vec::new();
        for m in self.materiais.values() {
            for tex in [
                &m.albedo_texture,
                &m.normal_texture,
                &m.roughness_texture,
                &m.ao_texture,
                &m.height_texture,
            ]
            .into_iter()
            .flatten()
            {
                texturas.push(tex.clone());
            }
        }
        for tex in texturas {
            let res = self.resolver_ativo(&tex);
            self.copiar_ativo(&tex, &res)?;
        }
        let mut referencias = Vec::new();
        for (_, cena) in &self.cenas {
            for no in &cena.nodes {
                if let Some(script) = &no.script {
                    referencias.push(script.clone());
                }
                if let Some(mesh) = &no.mesh {
                    referencias.push(mesh.clone());
                }
            }
        }
        for anima in referencias {
            let res = self.resolver_ativo(&anima);
            self.copiar_ativo(&anima, &res)?;
        }
        Ok(())
    }

    fn escrever_materiais_externos(&mut self) -> Resultado<()> {
        let lista: Vec<(String, String)> = self
            .caminhos_externos
            .iter()
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect();
        let mut destinos_usados: HashMap<String, String> = HashMap::new();
        for (rel, res) in lista {
            let Some(mat) = self.materiais.get(&rel).cloned() else {
                continue;
            };
            let meta_mat = self.metas_materiais.get(&rel).cloned().unwrap_or_default();
            let Some(dst_rel) = res_para_relativa(&res) else {
                self.avisar(format!("{rel}: destino inválido {res:?}"));
                continue;
            };
            let dst_chave = dst_rel.to_string_lossy().replace('\\', "/");
            if let Some(outro) = destinos_usados.insert(dst_chave.clone(), rel.clone()) {
                self.avisar(format!(
                    "materiais {outro} e {rel} apontam para o mesmo arquivo {res}; o último vence"
                ));
            }
            let mut pool = PoolExt::novo(meta_mat.ext_resources.clone());
            let props = {
                let resolver = |anima: &str| {
                    self.res_por_anima
                        .get(anima)
                        .cloned()
                        .unwrap_or_else(|| format!("res://{anima}"))
                };
                campos_material(&mat, &meta_mat, &mut pool, &resolver)
            };
            let doc = montar_documento_material(&meta_mat, &pool, props);
            escrever_texto(&self.destino.join(&dst_rel), &doc.escrever())?;
            self.materiais_exportados.insert(rel);
        }
        Ok(())
    }

    fn escrever_cenas(&mut self) -> Resultado<()> {
        let cenas = self.cenas.clone();
        for (rel, cena) in &cenas {
            let Some(cena_res) = self.cena_res_por_anima.get(rel).cloned() else {
                continue;
            };
            let Some(dst_rel) = res_para_relativa(&cena_res) else {
                return Err(Erro::formato(format!(
                    "caminho de cena inválido para exportação: {cena_res:?}"
                )));
            };
            let texto = {
                let mut ctx = CtxCena {
                    materiais: &self.materiais,
                    metas_materiais: &self.metas_materiais,
                    caminhos_externos: &self.caminhos_externos,
                    inline_por_cena: &self.inline_por_cena,
                    res_por_anima: &self.res_por_anima,
                    materiais_exportados: &mut self.materiais_exportados,
                    relatorio: &mut self.relatorio,
                };
                escrever_cena(rel, cena, &cena_res, &mut ctx)?
            };
            escrever_texto(&self.destino.join(&dst_rel), &texto)?;
            self.relatorio.cenas += 1;
            self.relatorio.nos += cena.nodes.len();
        }
        Ok(())
    }

    fn escrever_projeto_godot(&mut self) -> Resultado<()> {
        let mut projeto_godot = if self.meta_projeto.projeto_godot.secoes.is_empty() {
            ProjetoGodot::padrao()
        } else {
            self.meta_projeto.projeto_godot.clone()
        };
        projeto_godot.definir_nome(&self.projeto.name);
        let main_res = if self.projeto.main_scene.trim().is_empty() {
            None
        } else {
            match self.cena_res_por_anima.get(&self.projeto.main_scene) {
                Some(res) => Some(res.clone()),
                None => {
                    self.avisar(format!(
                        "cena principal {:?} não está na lista de cenas exportadas",
                        self.projeto.main_scene
                    ));
                    Some(res_path_cena_derivado(&self.projeto.main_scene))
                }
            }
        };
        match main_res {
            Some(res) => projeto_godot.definir_cena_principal(&res),
            None => {
                projeto_godot.remover("application", "run/main_scene");
            }
        }
        projeto_godot.definir_bruto(
            "physics",
            "3d/default_gravity",
            &formatar_f32(self.projeto.physics.gravity),
        );
        escrever_texto(
            &self.destino.join("project.godot"),
            &projeto_godot.escrever(),
        )?;
        Ok(())
    }
}

fn resolver_res_cena(anima_rel: &str, meta_path: &str, avisar: &mut dyn FnMut(String)) -> String {
    if !meta_path.is_empty() {
        if res_para_relativa(meta_path).is_some() {
            return meta_path.to_string();
        }
        avisar(format!(
            "{anima_rel}: meta.godot.path inválido {meta_path:?}; usando caminho derivado"
        ));
    }
    res_path_cena_derivado(anima_rel)
}

fn res_path_cena_derivado(anima_rel: &str) -> String {
    let rel = anima_rel.strip_prefix("cenas/").unwrap_or(anima_rel);
    let rel = rel
        .strip_suffix(".tcena")
        .map(|s| format!("{s}.tscn"))
        .unwrap_or_else(|| rel.to_string());
    format!("res://{rel}")
}

fn res_path_material_externo(anima_rel: &str) -> String {
    let rel = anima_rel
        .strip_suffix(".tmat")
        .map(|s| format!("{s}.tres"))
        .unwrap_or_else(|| format!("{anima_rel}.tres"));
    format!("res://{rel}")
}

struct PoolExt {
    itens: Vec<ExtResourceGodot>,
}

impl PoolExt {
    fn novo(itens: Vec<ExtResourceGodot>) -> Self {
        PoolExt { itens }
    }

    fn id_para(&mut self, tipo: &str, path: &str) -> String {
        if let Some(existente) = self.itens.iter().find(|e| e.path == path) {
            return existente.id.clone();
        }
        let mut n = 1usize;
        let id = loop {
            let candidato = n.to_string();
            if !self.itens.iter().any(|e| e.id == candidato) {
                break candidato;
            }
            n += 1;
        };
        self.itens.push(ExtResourceGodot {
            tipo: tipo.to_string(),
            path: path.to_string(),
            id: id.clone(),
            extras: Vec::new(),
        });
        id
    }

    fn tipo_para(&self, path: &str) -> Option<&str> {
        self.itens
            .iter()
            .find(|e| e.path == path)
            .map(|e| e.tipo.as_str())
    }

    fn blocos(&self) -> Vec<Bloco> {
        self.itens
            .iter()
            .map(|e| {
                let mut attrs = vec![
                    Campo::novo("type", Variant::String(e.tipo.clone())),
                    Campo::novo("path", Variant::String(e.path.clone())),
                    Campo::novo("id", Variant::String(e.id.clone())),
                ];
                for extra in &e.extras {
                    attrs.push(Campo::com_bruto(extra.key.clone(), extra.raw.clone()));
                }
                Bloco {
                    tag: "ext_resource".to_string(),
                    atributos: attrs,
                    propriedades: Vec::new(),
                }
            })
            .collect()
    }
}

fn bloco_sub_resource(sub: &SubResourceGodot) -> Bloco {
    let mut attrs = vec![
        Campo::novo("type", Variant::String(sub.tipo.clone())),
        Campo::novo("id", Variant::String(sub.id.clone())),
    ];
    for extra in &sub.extras {
        attrs.push(Campo::com_bruto(extra.key.clone(), extra.raw.clone()));
    }
    let props = sub
        .properties
        .iter()
        .map(|p| Campo::com_bruto(p.key.clone(), p.raw.clone()))
        .collect();
    Bloco {
        tag: "sub_resource".to_string(),
        atributos: attrs,
        propriedades: props,
    }
}

fn montar_documento_material(
    meta: &MetaMaterialGodot,
    pool: &PoolExt,
    props: Vec<CampoRaw>,
) -> Documento {
    let tipo = if meta.resource_type.is_empty() {
        "StandardMaterial3D"
    } else {
        meta.resource_type.as_str()
    };
    let mut attrs = vec![Campo::novo("type", Variant::String(tipo.to_string()))];
    if !pool.itens.is_empty() {
        let load_steps = 1 + pool.itens.len();
        attrs.push(Campo::novo("load_steps", Variant::Int(load_steps as i64)));
    }
    attrs.push(Campo::novo("format", Variant::Int(3)));
    for extra in &meta.header_extra {
        if !matches!(extra.key.as_str(), "type" | "format" | "load_steps") {
            attrs.push(Campo::com_bruto(extra.key.clone(), extra.raw.clone()));
        }
    }
    let mut blocos = vec![Bloco {
        tag: "gd_resource".into(),
        atributos: attrs,
        propriedades: Vec::new(),
    }];
    blocos.extend(pool.blocos());
    blocos.push(Bloco {
        tag: "resource".into(),
        atributos: Vec::new(),
        propriedades: props
            .iter()
            .map(|p| Campo::com_bruto(p.key.clone(), p.raw.clone()))
            .collect(),
    });
    Documento {
        preambulo: Vec::new(),
        blocos,
    }
}

struct CtxCena<'a> {
    materiais: &'a BTreeMap<String, MaterialAnima>,
    metas_materiais: &'a HashMap<String, MetaMaterialGodot>,
    caminhos_externos: &'a HashMap<String, String>,
    inline_por_cena: &'a HashMap<String, Vec<String>>,
    res_por_anima: &'a HashMap<String, String>,
    materiais_exportados: &'a mut HashSet<String>,
    relatorio: &'a mut Relatorio,
}

impl CtxCena<'_> {
    fn res_de_anima(&self, anima: &str) -> String {
        self.res_por_anima
            .get(anima)
            .cloned()
            .unwrap_or_else(|| format!("res://{anima}"))
    }

    fn avisar(&mut self, msg: impl Into<String>) {
        let texto = msg.into();
        if !self.relatorio.avisos.contains(&texto) {
            self.relatorio.avisos.push(texto);
        }
    }
}

fn escrever_cena(
    cena_rel: &str,
    cena: &CenaAnima,
    cena_res: &str,
    ctx: &mut CtxCena<'_>,
) -> Resultado<String> {
    let meta_cena: MetaCenaGodot = meta_godot(&cena.meta);
    let mut pool = PoolExt::novo(meta_cena.ext_resources.clone());
    let mut sub_saida = meta_cena.sub_resources.clone();

    // Materiais inline que pertencem a esta cena viram [sub_resource].
    if let Some(lista) = ctx.inline_por_cena.get(cena_res) {
        let lista = lista.clone();
        for tmat_rel in lista {
            let Some(mat) = ctx.materiais.get(&tmat_rel).cloned() else {
                continue;
            };
            let meta_mat = ctx
                .metas_materiais
                .get(&tmat_rel)
                .cloned()
                .unwrap_or_default();
            let id = meta_mat.inline_id.clone().unwrap_or_else(|| {
                let stem = tmat_rel.rsplit('/').next().unwrap_or(&tmat_rel);
                sanitizar_nome(stem)
            });
            let resolucao = {
                let res_por_anima = ctx.res_por_anima;
                move |anima: &str| {
                    res_por_anima
                        .get(anima)
                        .cloned()
                        .unwrap_or_else(|| format!("res://{anima}"))
                }
            };
            let props = campos_material(&mat, &meta_mat, &mut pool, &resolucao);
            if let Some(entry) = sub_saida.iter_mut().find(|s| s.id == id) {
                entry.tipo = if meta_mat.resource_type.is_empty() {
                    "StandardMaterial3D".to_string()
                } else {
                    meta_mat.resource_type.clone()
                };
                entry.properties = props;
            } else {
                sub_saida.push(SubResourceGodot {
                    tipo: if meta_mat.resource_type.is_empty() {
                        "StandardMaterial3D".to_string()
                    } else {
                        meta_mat.resource_type.clone()
                    },
                    id,
                    properties: props,
                    extras: Vec::new(),
                });
            }
            ctx.materiais_exportados.insert(tmat_rel);
        }
    }

    // Ordena os nós (pais antes dos filhos) e calcula caminhos relativos.
    let n = cena.nodes.len();
    let mut id_para_idx: HashMap<&str, usize> = HashMap::new();
    for (i, no) in cena.nodes.iter().enumerate() {
        id_para_idx.entry(no.id.as_str()).or_insert(i);
    }
    let root_idx = cena
        .nodes
        .iter()
        .position(|no| no.parent.is_none())
        .or(if n > 0 { Some(0) } else { None });
    let mut eff_parent: Vec<Option<usize>> = vec![None; n];
    if let Some(root) = root_idx {
        let root_id = cena.nodes[root].id.clone();
        let mut outras_raizes = 0usize;
        for (i, no) in cena.nodes.iter().enumerate() {
            if i == root {
                eff_parent[i] = None;
                continue;
            }
            match &no.parent {
                Some(pid) => match id_para_idx.get(pid.as_str()).copied() {
                    Some(p) if p != i => eff_parent[i] = Some(p),
                    _ => {
                        ctx.avisar(format!(
                            "{cena_rel}: nó {:?} aponta para pai inexistente {pid:?}; ligado à raiz",
                            no.id
                        ));
                        eff_parent[i] = Some(root);
                    }
                },
                None => {
                    outras_raizes += 1;
                    eff_parent[i] = Some(root);
                }
            }
        }
        let _ = root_id;
        if outras_raizes > 0 {
            ctx.avisar(format!(
                "{cena_rel}: {outras_raizes} nó(s) sem pai além da raiz; ligados à primeira raiz"
            ));
        }
    }

    let mut ordem: Vec<usize> = Vec::with_capacity(n);
    let mut visitados: Vec<bool> = vec![false; n];
    if let Some(root) = root_idx {
        let mut progresso = true;
        while progresso && ordem.len() < n {
            progresso = false;
            for i in 0..n {
                if visitados[i] {
                    continue;
                }
                let pronto = match eff_parent[i] {
                    None => i == root,
                    Some(p) => visitados[p],
                };
                if pronto {
                    visitados[i] = true;
                    ordem.push(i);
                    progresso = true;
                }
            }
            if !progresso && ordem.len() < n {
                if let Some(i) = (0..n).find(|&i| !visitados[i]) {
                    ctx.avisar(format!(
                        "{cena_rel}: hierarquia com ciclo; nó {:?} ligado à raiz",
                        cena.nodes[i].id
                    ));
                    eff_parent[i] = Some(root);
                    visitados[i] = true;
                    ordem.push(i);
                    progresso = true;
                }
            }
        }
    }
    let mut caminho_no: Vec<String> = vec![String::new(); n];
    if let Some(root) = root_idx {
        for &i in &ordem {
            if i == root {
                caminho_no[i] = String::new();
            } else if let Some(p) = eff_parent[i] {
                let base = &caminho_no[p];
                let nome = &cena.nodes[i].name;
                caminho_no[i] = if base.is_empty() {
                    nome.clone()
                } else {
                    format!("{base}/{nome}")
                };
            } else {
                caminho_no[i] = cena.nodes[i].name.clone();
            }
        }
    }

    let mut blocos_nos: Vec<Bloco> = Vec::with_capacity(n);
    for &i in &ordem {
        let no = &cena.nodes[i];
        let meta_no: MetaNoGodot = meta_godot(&no.meta);
        let mut props = meta_no.properties.clone();
        let tem_instance = meta_no.header_extra.iter().any(|c| c.key == "instance");
        // Extensões que o Godot importa como cena/modelo (`PackedScene`) ou que
        // o motor lê. `.tmodel` e `.obj` não são exportáveis como recurso de
        // malha no Godot: são omitidos com aviso (o nó/transform permanece).
        let mesh_res = no.mesh.as_ref().map(|m| ctx.res_de_anima(m));
        let mesh_ext = mesh_res.as_deref().map(extensao_godot).unwrap_or_default();
        let mesh_exportavel = match mesh_res.as_deref() {
            None => true,
            Some(res) => mesh_exportavel_para_godot(
                &mesh_ext,
                meta_no.mesh_ref.is_some(),
                pool.tipo_para(res).is_some(),
            ),
        };
        if !mesh_exportavel {
            let mesh_rel = no.mesh.as_deref().unwrap_or("");
            ctx.avisar(format!(
                "{cena_rel}: malha {mesh_rel:?} do nó {:?} tem extensão .{mesh_ext} não exportável para Godot; malha omitida (nó e transform mantidos)",
                no.id
            ));
        }
        // Nó `mesh_instance` escrito à mão no Anima apontando para um modelo que
        // o Godot importa como cena (`.glb`, `.gltf`, ...): exporta como
        // instância `PackedScene` (`instance=ExtResource(...)`), não como
        // `mesh = ExtResource(...)` (um `.glb` não é `ArrayMesh`).
        let mesh_como_instancia: Option<String> = if mesh_exportavel
            && meta_no.mesh_ref.is_none()
            && meta_no.tipo.is_none()
            && no.kind == "mesh_instance"
            && no.primitive.is_none()
            && no.script.is_none()
        {
            no.mesh.as_ref().and_then(|mesh_rel| {
                let res = ctx.res_de_anima(mesh_rel);
                let ext = extensao_godot(&res);
                matches!(
                    ext.as_str(),
                    "glb" | "gltf" | "scn" | "tscn" | "fbx" | "dae" | "blend"
                )
                .then_some(res)
            })
        } else {
            None
        };
        let tipo_godot: Option<String> = if let Some(t) = &meta_no.tipo {
            if t.is_empty() {
                None
            } else {
                Some(t.clone())
            }
        } else if tem_instance || mesh_como_instancia.is_some() {
            None
        } else {
            if !KINDS.contains(&no.kind.as_str()) {
                ctx.avisar(format!(
                    "{cena_rel}: kind {:?} desconhecido no nó {:?}; usando Node3D",
                    no.kind, no.id
                ));
            }
            Some(tipo_godot_do_kind(&no.kind).to_string())
        };
        let eh_3d = match &tipo_godot {
            Some(t) => t == "Node3D" || t.contains("3D"),
            None => false,
        };
        let tem_instance_attr = tem_instance || mesh_como_instancia.is_some();

        // Transform
        let emitir_transform = if eh_3d {
            true
        } else if tem_instance_attr {
            !no.transform.identidade() || prop_raw(&props, "transform").is_some()
        } else {
            false
        };
        if emitir_transform {
            let t = compor_transform3d(
                no.transform.translation,
                no.transform.rotation,
                no.transform.scale,
            );
            let mut partes = Vec::with_capacity(12);
            for v in t {
                partes.push(formatar_f32(v));
            }
            set_prop(
                &mut props,
                "transform",
                format!("Transform3D({})", partes.join(", ")),
            );
        }

        // Visible
        let pode_visible = match &tipo_godot {
            Some(t) => !matches!(t.as_str(), "Node" | "WorldEnvironment" | "Environment"),
            None => prop_raw(&props, "visible").is_some() || !no.visible,
        };
        if pode_visible && (!no.visible || prop_raw(&props, "visible").is_some()) {
            set_prop(
                &mut props,
                "visible",
                if no.visible { "true" } else { "false" }.to_string(),
            );
        }

        // Script
        if let Some(script_rel) = &no.script {
            let res = ctx.res_de_anima(script_rel);
            let id = pool.id_para("Script", &res);
            set_prop(&mut props, "script", Variant::ExtResource(id).to_godot());
        } else if meta_no.script_ext.is_some() {
            remove_prop(&mut props, "script");
        }

        // Malha / primitiva
        if mesh_como_instancia.is_some() {
            // A cena instanciada já traz a malha; não emite `mesh = ...`.
        } else if let Some(mesh_rel) = &no.mesh {
            if !mesh_exportavel {
                remove_prop(&mut props, "mesh");
            } else {
                let res = ctx.res_de_anima(mesh_rel);
                let tipo_hint = pool
                    .tipo_para(&res)
                    .unwrap_or_else(|| tipo_ext_mesh(&res))
                    .to_string();
                let id = pool.id_para(&tipo_hint, &res);
                set_prop(&mut props, "mesh", Variant::ExtResource(id).to_godot());
            }
        } else if let Some(prim) = &no.primitive {
            let tipo_existente = meta_no
                .primitive_id
                .as_ref()
                .and_then(|pid| sub_saida.iter().find(|s| &s.id == pid))
                .map(|s| s.tipo.clone());
            let tipo_mesh = if !prim.tipo.is_empty() {
                prim.tipo.clone()
            } else {
                tipo_existente.unwrap_or_else(|| "BoxMesh".to_string())
            };
            let id = match &meta_no.primitive_id {
                Some(pid) if sub_saida.iter().any(|s| &s.id == pid) => pid.clone(),
                _ => id_sub_unico(&sub_saida, &tipo_mesh),
            };
            if let Some(entry) = sub_saida.iter_mut().find(|s| s.id == id) {
                if entry.tipo != tipo_mesh {
                    entry.tipo = tipo_mesh.clone();
                    entry.properties.clear();
                }
                for (k, v) in &prim.properties {
                    set_prop(&mut entry.properties, k, v.clone());
                }
            } else {
                let properties = prim
                    .properties
                    .iter()
                    .map(|(k, v)| CampoRaw::novo(k.clone(), v.clone()))
                    .collect();
                sub_saida.push(SubResourceGodot {
                    tipo: tipo_mesh.clone(),
                    id: id.clone(),
                    properties,
                    extras: Vec::new(),
                });
            }
            set_prop(&mut props, "mesh", Variant::SubResource(id).to_godot());
        } else if meta_no.mesh_ref.is_some() {
            remove_prop(&mut props, "mesh");
        }

        // Materiais
        let mut refs = meta_no.materials.clone();
        let chave_primaria = meta_no
            .primary_material_property
            .clone()
            .unwrap_or_else(|| "material_override".to_string());
        match &no.material {
            Some(tmat) => {
                if let Some(entry) = refs.iter_mut().find(|r| r.property == chave_primaria) {
                    entry.tmat = tmat.clone();
                } else {
                    refs.push(MaterialRefGodot {
                        property: chave_primaria.clone(),
                        tmat: tmat.clone(),
                    });
                }
            }
            None => {
                if meta_no.primary_material_property.is_some() {
                    refs.retain(|r| r.property != chave_primaria);
                }
            }
        }
        for mref in &refs {
            if let Some(res_ext) = ctx.caminhos_externos.get(&mref.tmat).cloned() {
                let meta_mat = ctx.metas_materiais.get(&mref.tmat);
                let tipo = meta_mat
                    .map(|m| {
                        if m.resource_type.is_empty() {
                            "Material"
                        } else {
                            m.resource_type.as_str()
                        }
                    })
                    .unwrap_or("Material");
                let id = pool.id_para(tipo, &res_ext);
                set_prop(
                    &mut props,
                    &mref.property,
                    Variant::ExtResource(id).to_godot(),
                );
            } else if let Some(meta_mat) = ctx.metas_materiais.get(&mref.tmat) {
                if meta_mat.inline_scene.as_deref() == Some(cena_res) {
                    if let Some(id) = &meta_mat.inline_id {
                        set_prop(
                            &mut props,
                            &mref.property,
                            Variant::SubResource(id.clone()).to_godot(),
                        );
                    }
                }
            } else {
                ctx.avisar(format!(
                    "{cena_rel}: nó {:?} referencia material inexistente {:?}",
                    no.id, mref.tmat
                ));
            }
        }

        // Câmera
        if let Some(cam) = &no.camera {
            set_prop(
                &mut props,
                "projection",
                codigo_projecao(&cam.projection).to_string(),
            );
            set_prop(&mut props, "fov", formatar_f32(cam.fov));
            set_prop(&mut props, "near", formatar_f32(cam.near));
            set_prop(&mut props, "far", formatar_f32(cam.far));
            set_prop(
                &mut props,
                "current",
                if cam.current { "true" } else { "false" }.to_string(),
            );
            set_prop(&mut props, "size", formatar_f32(cam.size));
        }

        // Luz
        if let Some(luz) = &no.light {
            set_prop(
                &mut props,
                "light_color",
                format!(
                    "Color({}, {}, {}, 1.0)",
                    formatar_f32(luz.color[0]),
                    formatar_f32(luz.color[1]),
                    formatar_f32(luz.color[2])
                ),
            );
            set_prop(&mut props, "light_energy", formatar_f32(luz.energy));
            set_prop(
                &mut props,
                "shadow_enabled",
                if luz.shadow_enabled { "true" } else { "false" }.to_string(),
            );
            match no.kind.as_str() {
                "omni_light" => {
                    if let Some(v) = luz.range {
                        set_prop(&mut props, "omni_range", formatar_f32(v));
                    }
                    if let Some(v) = luz.attenuation {
                        set_prop(&mut props, "omni_attenuation", formatar_f32(v));
                    }
                }
                "spot_light" => {
                    if let Some(v) = luz.range {
                        set_prop(&mut props, "spot_range", formatar_f32(v));
                    }
                    if let Some(v) = luz.attenuation {
                        set_prop(&mut props, "spot_attenuation", formatar_f32(v));
                    }
                    if let Some(v) = luz.spot_angle {
                        set_prop(&mut props, "spot_angle", formatar_f32(v));
                    }
                    if let Some(v) = luz.spot_angle_attenuation {
                        set_prop(&mut props, "spot_angle_attenuation", formatar_f32(v));
                    }
                }
                _ => {}
            }
        }

        // Corpo
        if let Some(corpo) = &no.body {
            if let Some(v) = corpo.mass {
                set_prop(&mut props, "mass", formatar_f32(v));
            }
            if let Some(v) = corpo.gravity_scale {
                set_prop(&mut props, "gravity_scale", formatar_f32(v));
            }
            if let Some(v) = corpo.freeze {
                set_prop(&mut props, "freeze", bool_raw(v));
            }
            if let Some(v) = corpo.freeze_mode {
                set_prop(&mut props, "freeze_mode", v.to_string());
            }
            if let Some(v) = corpo.lock_rotation {
                set_prop(&mut props, "lock_rotation", bool_raw(v));
            }
            if let Some(v) = corpo.linear_damp {
                set_prop(&mut props, "linear_damp", formatar_f32(v));
            }
            if let Some(v) = corpo.angular_damp {
                set_prop(&mut props, "angular_damp", formatar_f32(v));
            }
            if let Some(v) = corpo.motion_mode {
                set_prop(&mut props, "motion_mode", v.to_string());
            }
            if let Some(v) = corpo.up_direction {
                set_prop(&mut props, "up_direction", vec3_raw(v));
            }
            if let Some(v) = corpo.floor_snap_length {
                set_prop(&mut props, "floor_snap_length", formatar_f32(v));
            }
            if let Some(v) = corpo.max_slides {
                set_prop(&mut props, "max_slides", v.to_string());
            }
            if let Some(v) = corpo.monitoring {
                set_prop(&mut props, "monitoring", bool_raw(v));
            }
            if let Some(v) = corpo.monitorable {
                set_prop(&mut props, "monitorable", bool_raw(v));
            }
            if let Some(v) = corpo.priority {
                set_prop(&mut props, "priority", v.to_string());
            }
            if let Some(v) = corpo.gravity {
                set_prop(&mut props, "gravity", formatar_f32(v));
            }
        }

        // Colisão
        if let Some(colisao) = &no.collision {
            if tipo_godot.as_deref() == Some("CollisionShape3D") {
                let shape_ext = prop_raw(&props, "shape")
                    .is_some_and(|r| r.trim_start().starts_with("ExtResource"));
                if !shape_ext {
                    let tipo_shape = if colisao.shape == "unknown" {
                        meta_no
                            .collision_shape_type
                            .clone()
                            .filter(|t| !t.trim().is_empty())
                            .unwrap_or_else(|| "BoxShape3D".to_string())
                    } else {
                        tipo_shape_godot(&colisao.shape).to_string()
                    };
                    let id_existente = meta_no
                        .collision_sub_id
                        .clone()
                        .filter(|id| sub_saida.iter().any(|s| &s.id == id))
                        .or_else(|| {
                            prop_raw(&props, "shape")
                                .and_then(|r| Variant::analisar(r).ok())
                                .and_then(|v| v.as_sub_id().map(|s| s.to_string()))
                                .filter(|id| sub_saida.iter().any(|s| &s.id == id))
                        });
                    let id = match id_existente {
                        Some(id) => id,
                        None => id_sub_unico(&sub_saida, &tipo_shape),
                    };
                    if let Some(entry) = sub_saida.iter_mut().find(|s| s.id == id) {
                        if entry.tipo != tipo_shape {
                            entry.tipo = tipo_shape.clone();
                            entry.properties.clear();
                        }
                        aplicar_props_colisao(&mut entry.properties, colisao);
                    } else {
                        let mut properties = Vec::new();
                        aplicar_props_colisao(&mut properties, colisao);
                        sub_saida.push(SubResourceGodot {
                            tipo: tipo_shape,
                            id: id.clone(),
                            properties,
                            extras: Vec::new(),
                        });
                    }
                    set_prop(&mut props, "shape", Variant::SubResource(id).to_godot());
                }
            }
        }

        // Cabeçalho do nó
        let mut attrs = vec![Campo::novo("name", Variant::String(no.name.clone()))];
        if let Some(t) = &tipo_godot {
            attrs.push(Campo::novo("type", Variant::String(t.clone())));
        }
        if Some(i) != root_idx {
            if let Some(p) = eff_parent[i] {
                let parent_attr = if Some(p) == root_idx {
                    ".".to_string()
                } else {
                    caminho_no[p].clone()
                };
                attrs.push(Campo::novo("parent", Variant::String(parent_attr)));
            }
        }
        if let Some(res) = &mesh_como_instancia {
            let id = pool.id_para("PackedScene", res);
            attrs.push(Campo::com_bruto(
                "instance",
                Variant::ExtResource(id).to_godot(),
            ));
        }
        for extra in &meta_no.header_extra {
            if matches!(extra.key.as_str(), "name" | "type" | "parent") {
                continue;
            }
            if mesh_como_instancia.is_some() && extra.key == "instance" {
                continue;
            }
            attrs.push(Campo::com_bruto(extra.key.clone(), extra.raw.clone()));
        }
        let propriedades = props
            .iter()
            .map(|p| Campo::com_bruto(p.key.clone(), p.raw.clone()))
            .collect();
        blocos_nos.push(Bloco {
            tag: "node".into(),
            atributos: attrs,
            propriedades,
        });
    }

    // Blocos finais
    let mut blocos: Vec<Bloco> = Vec::new();
    let load_steps = 1 + pool.itens.len() + sub_saida.len();
    let mut attrs_cena = vec![
        Campo::novo("load_steps", Variant::Int(load_steps as i64)),
        Campo::novo("format", Variant::Int(3)),
    ];
    for extra in &meta_cena.header_attrs {
        if matches!(extra.key.as_str(), "format" | "load_steps") {
            continue;
        }
        attrs_cena.push(Campo::com_bruto(extra.key.clone(), extra.raw.clone()));
    }
    blocos.push(Bloco {
        tag: "gd_scene".into(),
        atributos: attrs_cena,
        propriedades: Vec::new(),
    });
    blocos.extend(pool.blocos());
    for sub in &sub_saida {
        blocos.push(bloco_sub_resource(sub));
    }
    blocos.extend(blocos_nos);
    for extra in &meta_cena.extra_blocks {
        match Documento::analisar(extra) {
            Ok(doc) => blocos.extend(doc.blocos),
            Err(e) => ctx.avisar(format!("{cena_rel}: bloco extra inválido ignorado: {e}")),
        }
    }
    Ok(Documento {
        preambulo: meta_cena.preamble.clone(),
        blocos,
    }
    .escrever())
}

fn campos_material(
    mat: &MaterialAnima,
    meta: &MetaMaterialGodot,
    pool: &mut PoolExt,
    resolver: &dyn Fn(&str) -> String,
) -> Vec<CampoRaw> {
    let mut props = meta.properties.clone();
    set_prop(
        &mut props,
        "albedo_color",
        format!(
            "Color({}, {}, {}, {})",
            formatar_f32(mat.albedo[0]),
            formatar_f32(mat.albedo[1]),
            formatar_f32(mat.albedo[2]),
            formatar_f32(mat.albedo[3])
        ),
    );
    if let Some(tex) = &mat.albedo_texture {
        let res = resolver(tex);
        let id = pool.id_para("Texture2D", &res);
        set_prop(
            &mut props,
            "albedo_texture",
            Variant::ExtResource(id).to_godot(),
        );
    } else {
        remove_prop(&mut props, "albedo_texture");
    }
    for (nome, valor, flag) in [
        (
            "normal_texture",
            &mat.normal_texture,
            Some("normal_enabled"),
        ),
        ("roughness_texture", &mat.roughness_texture, None),
        ("ao_texture", &mat.ao_texture, Some("ao_enabled")),
        ("height_texture", &mat.height_texture, None),
    ] {
        if let Some(tex) = valor {
            let res = resolver(tex);
            let id = pool.id_para("Texture2D", &res);
            set_prop(&mut props, nome, Variant::ExtResource(id).to_godot());
            if let Some(flag) = flag {
                set_prop(&mut props, flag, "true".to_string());
            }
        } else {
            remove_prop(&mut props, nome);
            if let Some(flag) = flag {
                remove_prop(&mut props, flag);
            }
        }
    }
    set_prop(&mut props, "metallic", formatar_f32(mat.metallic));
    set_prop(&mut props, "roughness", formatar_f32(mat.roughness));
    if mat.emission.iter().any(|v| v.abs() > 1e-9) {
        set_prop(&mut props, "emission_enabled", "true".to_string());
        set_prop(
            &mut props,
            "emission",
            format!(
                "Color({}, {}, {}, 1.0)",
                formatar_f32(mat.emission[0]),
                formatar_f32(mat.emission[1]),
                formatar_f32(mat.emission[2])
            ),
        );
    } else {
        set_prop(&mut props, "emission_enabled", "false".to_string());
    }
    props
}

fn extensao_godot(res: &str) -> String {
    res.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
}

/// Diz se uma referência de malha pode virar recurso Godot válido.
///
/// `.tmodel`/`.obj` não são exportáveis pela ponte (o motor lê `.glb` e
/// `.tmodel`, não `.obj`; `.tmodel` não existe no Godot). Formatos nativos
/// `.res`/`.tres` só são mantidos quando vieram de um `ExtResource` Godot
/// conhecido no manifesto.
fn mesh_exportavel_para_godot(
    ext: &str,
    veio_de_ext_resource: bool,
    tipo_original_conhecido: bool,
) -> bool {
    if matches!(ext, "tmodel" | "obj") {
        return false;
    }
    if matches!(
        ext,
        "glb" | "gltf" | "scn" | "tscn" | "fbx" | "dae" | "blend"
    ) {
        return true;
    }
    matches!(ext, "res" | "tres") && veio_de_ext_resource && tipo_original_conhecido
}

fn tipo_ext_mesh(res: &str) -> &'static str {
    let ext = extensao_godot(res);
    match ext.as_str() {
        "tscn" | "scn" => "PackedScene",
        "obj" | "glb" | "gltf" | "fbx" | "dae" | "blend" => "ArrayMesh",
        _ => "Mesh",
    }
}

fn tipo_shape_godot(shape: &str) -> &'static str {
    match shape {
        "box" => "BoxShape3D",
        "sphere" => "SphereShape3D",
        "capsule" => "CapsuleShape3D",
        "cylinder" => "CylinderShape3D",
        "world_boundary" => "WorldBoundaryShape3D",
        "convex_polygon" => "ConvexPolygonShape3D",
        "concave_polygon" => "ConcavePolygonShape3D",
        _ => "BoxShape3D",
    }
}

fn aplicar_props_colisao(props: &mut Vec<CampoRaw>, colisao: &CollisionAnima) {
    match colisao.shape.as_str() {
        "box" => {
            if let Some(s) = colisao.size {
                set_prop(props, "size", vec3_raw(s));
            }
        }
        "sphere" => {
            if let Some(r) = colisao.radius {
                set_prop(props, "radius", formatar_f32(r));
            }
        }
        "capsule" | "cylinder" => {
            if let Some(r) = colisao.radius {
                set_prop(props, "radius", formatar_f32(r));
            }
            if let Some(h) = colisao.height {
                set_prop(props, "height", formatar_f32(h));
            }
        }
        _ => {}
    }
    if let Some(m) = colisao.margin {
        set_prop(props, "margin", formatar_f32(m));
    }
}

fn codigo_projecao(projecao: &str) -> i64 {
    match projecao {
        "orthogonal" => 1,
        "frustum" => 2,
        _ => 0,
    }
}

fn id_sub_unico(sub_saida: &[SubResourceGodot], base: &str) -> String {
    let base = if base.is_empty() { "Recurso" } else { base };
    let mut n = 1usize;
    loop {
        let candidato = format!("{base}_{n}");
        if !sub_saida.iter().any(|s| s.id == candidato) {
            return candidato;
        }
        n += 1;
    }
}

fn set_prop(props: &mut Vec<CampoRaw>, chave: &str, bruto: String) {
    if let Some(existente) = props.iter_mut().find(|p| p.key == chave) {
        existente.raw = bruto;
    } else {
        props.push(CampoRaw::novo(chave, bruto));
    }
}

fn remove_prop(props: &mut Vec<CampoRaw>, chave: &str) {
    props.retain(|p| p.key != chave);
}

fn prop_raw<'a>(props: &'a [CampoRaw], chave: &str) -> Option<&'a str> {
    props
        .iter()
        .find(|p| p.key == chave)
        .map(|p| p.raw.as_str())
}

fn bool_raw(v: bool) -> String {
    if v { "true" } else { "false" }.to_string()
}

fn vec3_raw(v: [f32; 3]) -> String {
    format!(
        "Vector3({}, {}, {})",
        formatar_f32(v[0]),
        formatar_f32(v[1]),
        formatar_f32(v[2])
    )
}
