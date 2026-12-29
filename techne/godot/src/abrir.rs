//! Abertura de `.tscn` individuais do Godot.
//!
//! - [`localizar_raiz_godot`] sobe a partir do `.tscn` até achar `project.godot`;
//! - [`resolver_tscn`] devolve a raiz `res://` (projeto ancestral ou inferida
//!   pelas referências `res://` da própria cena) e o caminho `res://...tscn`;
//! - [`importar_cena_isolada`] importa um `.tscn` mesmo sem `project.godot`
//!   ancestral, copiando a cena e os recursos referenciados para um projeto
//!   temporário mínimo antes de chamar [`crate::importar_godot`];
//! - [`encontrar_cena_por_res`] e [`procurar_projeto_importado_com_cena`]
//!   localizam o `.tcena` correspondente num projeto Anima já importado,
//!   permitindo reabrir um `.tscn` sem sobrescrever o trabalho no cofre.

use crate::documento::Documento;
use crate::erro::{Erro, Resultado};
use crate::formato::{
    definir_meta_godot, meta_godot, MetaCenaGodot, MetaProjetoGodot, ProjetoAnima, Relatorio,
};
use crate::fs_util::{
    caminhar_arquivos, copiar_arquivo, escrever_texto, ler_texto, relativa_segura,
    res_para_relativa,
};
use crate::importar::importar_godot;
use crate::projeto_godot::ProjetoGodot;
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Resolução de um arquivo `.tscn`: raiz `res://`, se ela tem `project.godot`
/// e o caminho `res://...tscn` da cena.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolucaoTscn {
    pub raiz: PathBuf,
    pub tem_projeto: bool,
    pub cena_res: String,
}

/// Projeto Anima já importado de uma pasta Godot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjetoImportado {
    /// Caminho do `.tanima` importado.
    pub projeto: PathBuf,
    /// Pasta do projeto Godot original (canônica quando ainda existe).
    pub origem: PathBuf,
}

struct TempCena {
    path: PathBuf,
}

impl Drop for TempCena {
    fn drop(&mut self) {
        let base = std::env::temp_dir().join("opencode");
        if self.path.starts_with(&base) && self.path != base {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn criar_temp(nome: &str) -> Resultado<TempCena> {
    let base = std::env::temp_dir().join("opencode");
    fs::create_dir_all(&base)
        .map_err(|e| Erro::io(format!("não consegui criar {}", base.display()), e))?;
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for _ in 0..1000 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::SeqCst);
        let p = base.join(format!("anima-cena-{nome}-{pid}-{nanos}-{seq}"));
        if fs::create_dir(&p).is_ok() {
            return Ok(TempCena { path: p });
        }
    }
    Err(Erro::formato(
        "não consegui criar diretório temporário para a cena .tscn",
    ))
}

fn absoluto(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

/// Sobe a partir de `caminho` (arquivo ou pasta) até achar `project.godot`.
/// Devolve a pasta canônica do projeto Godot, se existir.
pub fn localizar_raiz_godot(caminho: &Path) -> Option<PathBuf> {
    let abs = absoluto(caminho);
    let inicio = if abs.is_dir() {
        abs
    } else {
        abs.parent()?.to_path_buf()
    };
    let mut atual = Some(inicio.as_path());
    while let Some(dir) = atual {
        if dir.join("project.godot").is_file() {
            return Some(fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()));
        }
        atual = dir.parent();
    }
    None
}

/// Caminho `res://relativo` de `arquivo` dentro de `raiz_godot`.
pub fn res_do_arquivo(raiz_godot: &Path, arquivo: &Path) -> Resultado<String> {
    let raiz = fs::canonicalize(raiz_godot)
        .map_err(|e| Erro::io(format!("não consegui resolver {}", raiz_godot.display()), e))?;
    let arq = fs::canonicalize(arquivo)
        .map_err(|e| Erro::io(format!("não consegui resolver {}", arquivo.display()), e))?;
    let rel = arq.strip_prefix(&raiz).map_err(|_| {
        Erro::formato(format!(
            "o arquivo {} não está dentro da raiz Godot {}",
            arquivo.display(),
            raiz_godot.display()
        ))
    })?;
    let rel_txt = rel.to_string_lossy().replace('\\', "/");
    if relativa_segura(&rel_txt).is_none() {
        return Err(Erro::formato(format!(
            "caminho relativo inválido para res://: {rel_txt:?}"
        )));
    }
    Ok(format!("res://{rel_txt}"))
}

fn refs_res_do_documento(texto: &str) -> Vec<String> {
    let Ok(doc) = Documento::analisar(texto) else {
        return Vec::new();
    };
    let mut refs = Vec::new();
    let mut vistos = HashSet::new();
    for bloco in &doc.blocos {
        if bloco.tag != "ext_resource" {
            continue;
        }
        let Some(path) = bloco.atributo_texto("path") else {
            continue;
        };
        if !path.starts_with("res://") || res_para_relativa(path).is_none() {
            continue;
        }
        if vistos.insert(path.to_string()) {
            refs.push(path.to_string());
        }
    }
    refs
}

fn refs_res_do_arquivo(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .map(|texto| refs_res_do_documento(&texto))
        .unwrap_or_default()
}

/// Escolhe a pasta que faz mais sentido como raiz `res://` de uma cena sem
/// `project.godot`: sobe a partir da pasta do `.tscn` e fica com o primeiro
/// ancestral onde todas as referências `res://` diretas existem (ou, se
/// nenhum resolver tudo, o que resolver mais referências).
fn inferir_raiz_res(cena: &Path, refs: &[String]) -> PathBuf {
    let cena_abs = absoluto(cena);
    let cena_can = fs::canonicalize(&cena_abs).unwrap_or(cena_abs);
    let Some(parent) = cena_can.parent() else {
        return PathBuf::from(".");
    };
    let parent = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    if refs.is_empty() {
        return parent;
    }
    let rels: Vec<PathBuf> = refs
        .iter()
        .filter_map(|res| res_para_relativa(res))
        .collect();
    if rels.is_empty() {
        return parent;
    }
    let mut melhor = parent.clone();
    let mut melhor_qtd = 0usize;
    for candidato in parent.ancestors() {
        let qtd = rels
            .iter()
            .filter(|rel| candidato.join(rel).is_file())
            .count();
        if qtd == rels.len() {
            return candidato.to_path_buf();
        }
        if qtd > melhor_qtd {
            melhor_qtd = qtd;
            melhor = candidato.to_path_buf();
        }
    }
    melhor
}

/// Resolve um `.tscn`: encontra o `project.godot` ancestral ou infere a raiz
/// `res://` pelas referências da cena (importação isolada).
pub fn resolver_tscn(tscn: &Path) -> Resultado<ResolucaoTscn> {
    let ext = tscn
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "tscn" {
        return Err(Erro::formato(format!(
            "não é uma cena Godot (.tscn): {}",
            tscn.display()
        )));
    }
    if !tscn.is_file() {
        return Err(Erro::formato(format!(
            "cena Godot não encontrada: {}",
            tscn.display()
        )));
    }
    if let Some(raiz) = localizar_raiz_godot(tscn) {
        let cena_res = res_do_arquivo(&raiz, tscn)?;
        return Ok(ResolucaoTscn {
            raiz,
            tem_projeto: true,
            cena_res,
        });
    }
    let texto = ler_texto(tscn)?;
    let refs = refs_res_do_documento(&texto);
    let raiz = inferir_raiz_res(tscn, &refs);
    let cena_res = res_do_arquivo(&raiz, tscn)?;
    Ok(ResolucaoTscn {
        raiz,
        tem_projeto: false,
        cena_res,
    })
}

fn copiar_sidecar(raiz: &Path, temp: &Path, rel: &str, sufixo: &str) {
    let origem = raiz.join(format!("{rel}{sufixo}"));
    if !origem.is_file() {
        return;
    }
    let destino = temp.join(format!("{rel}{sufixo}"));
    let _ = copiar_arquivo(&origem, &destino);
}

/// Importa um `.tscn` sozinho (sem `project.godot` ancestral) para
/// `destino_anima`. Copia a cena e os recursos `res://` referenciados
/// (recursivamente para `.tscn`/`.tres`) para um projeto Godot temporário
/// mínimo, roda [`importar_godot`] e apaga o temporário no fim.
///
/// Se houver `project.godot` ancestral, importa o projeto inteiro com
/// [`importar_godot`], como [`resolver_tscn`] indicaria.
pub fn importar_cena_isolada(tscn: &Path, destino_anima: &Path) -> Resultado<Relatorio> {
    let resolucao = resolver_tscn(tscn)?;
    if resolucao.tem_projeto {
        return importar_godot(&resolucao.raiz, destino_anima);
    }
    let texto_cena = ler_texto(tscn)?;
    let temp = criar_temp("isolada")?;
    let raiz = &resolucao.raiz;

    let rel_cena = res_para_relativa(&resolucao.cena_res)
        .ok_or_else(|| Erro::formato(format!("caminho res:// inválido: {}", resolucao.cena_res)))?;
    copiar_arquivo(tscn, &temp.path.join(&rel_cena))?;

    let mut fila: VecDeque<String> = VecDeque::new();
    let mut vistos: HashSet<String> = HashSet::new();
    for res in refs_res_do_documento(&texto_cena) {
        if vistos.insert(res.clone()) {
            fila.push_back(res);
        }
    }
    while let Some(res) = fila.pop_front() {
        let Some(rel) = res_para_relativa(&res) else {
            continue;
        };
        let origem = raiz.join(&rel);
        if !origem.is_file() {
            continue;
        }
        copiar_arquivo(&origem, &temp.path.join(&rel))?;
        let rel_txt = rel.to_string_lossy().replace('\\', "/");
        copiar_sidecar(raiz, &temp.path, &rel_txt, ".uid");
        copiar_sidecar(raiz, &temp.path, &rel_txt, ".import");
        copiar_sidecar(raiz, &temp.path, &rel_txt, ".gd.uid");
        let lower = rel_txt.to_ascii_lowercase();
        if lower.ends_with(".tscn") || lower.ends_with(".tres") {
            for novo in refs_res_do_arquivo(&origem) {
                if vistos.insert(novo.clone()) {
                    fila.push_back(novo);
                }
            }
        }
    }

    let nome = tscn
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("cena");
    let mut pg = ProjetoGodot::padrao();
    pg.definir_nome(nome);
    pg.definir_cena_principal(&resolucao.cena_res);
    pg.definir_bruto("physics", "3d/default_gravity", "9.8");
    escrever_texto(&temp.path.join("project.godot"), &pg.escrever())?;

    let mut relatorio = importar_godot(&temp.path, destino_anima)?;
    // O manifesto guarda a raiz inferida (não o temporário) para permitir
    // reutilizar este projeto importado ao reabrir o mesmo `.tscn`.
    let projeto_path = destino_anima.join("projeto.tanima");
    let mut projeto: ProjetoAnima = crate::nativo::ler_projeto(&projeto_path)?;
    let mut meta: MetaProjetoGodot = meta_godot(&projeto.meta);
    meta.origem = Some(raiz.to_string_lossy().into_owned());
    definir_meta_godot(&mut projeto.meta, &meta);
    crate::nativo::escrever_projeto(&projeto_path, &projeto)?;
    relatorio.avisos.push(format!(
        "cena .tscn isolada (sem project.godot): raiz res:// inferida em {}",
        raiz.display()
    ));
    Ok(relatorio)
}

/// Pasta do projeto Godot original registrada em `meta.godot.origem` de um
/// `.tanima` importado, se existir.
pub fn origem_do_projeto(projeto_tanima: &Path) -> Option<PathBuf> {
    let projeto: ProjetoAnima = crate::nativo::ler_projeto(projeto_tanima).ok()?;
    let meta: MetaProjetoGodot = meta_godot(&projeto.meta);
    let origem = meta.origem?;
    if origem.trim().is_empty() {
        return None;
    }
    let path = PathBuf::from(origem);
    Some(fs::canonicalize(&path).unwrap_or(path))
}

/// Procura, num projeto Anima importado, o `.tcena` cujo `meta.godot.path`
/// é `cena_res` (ex.: `res://cenas/casa.tscn`). Devolve o caminho relativo
/// listado em `scenes` (ou encontrado em `cenas/`).
pub fn encontrar_cena_por_res(projeto_tanima: &Path, cena_res: &str) -> Resultado<Option<String>> {
    let projeto: ProjetoAnima = crate::nativo::ler_projeto(projeto_tanima)?;
    let Some(root) = projeto_tanima.parent() else {
        return Ok(None);
    };
    let mut candidatos = Vec::new();
    let mut vistos = HashSet::new();
    for rel in &projeto.scenes {
        if vistos.insert(rel.clone()) {
            candidatos.push(rel.clone());
        }
    }
    if let Ok((arquivos, _)) = caminhar_arquivos(root) {
        for rel in arquivos {
            if rel.starts_with("cenas/") && rel.to_ascii_lowercase().ends_with(".tcena") {
                if vistos.insert(rel.clone()) {
                    candidatos.push(rel);
                }
            }
        }
    }
    let alvo = cena_res.trim().replace('\\', "/");
    for rel in candidatos {
        let Some(seguro) = relativa_segura(&rel) else {
            continue;
        };
        let path = root.join(seguro);
        let Ok(cena) = crate::nativo::ler_cena(&path) else {
            continue;
        };
        let meta: MetaCenaGodot = meta_godot(&cena.meta);
        if meta.path.trim().replace('\\', "/") == alvo {
            return Ok(Some(rel));
        }
    }
    Ok(None)
}

/// Lista os projetos `.tanima` com manifesto Godot dentro de `base`
/// (ex.: `<cofre>/Dev/godot`), em ordem determinística.
pub fn projetos_importados_em(base: &Path) -> Vec<ProjetoImportado> {
    if !base.is_dir() {
        return Vec::new();
    }
    let Ok((arquivos, _)) = caminhar_arquivos(base) else {
        return Vec::new();
    };
    let mut saida = Vec::new();
    for rel in arquivos {
        let nome = rel.rsplit('/').next().unwrap_or(&rel);
        if nome != "projeto.tanima" {
            continue;
        }
        let projeto = base.join(&rel);
        if let Some(origem) = origem_do_projeto(&projeto) {
            saida.push(ProjetoImportado { projeto, origem });
        }
    }
    saida
}

/// Procura em `base` um projeto já importado de `origem_godot` que contenha a
/// cena `cena_res`. Devolve `(caminho do .tanima, caminho relativo do .tcena)`.
pub fn procurar_projeto_importado_com_cena(
    base: &Path,
    origem_godot: &Path,
    cena_res: &str,
) -> Option<(PathBuf, String)> {
    let origem_can = fs::canonicalize(origem_godot).unwrap_or_else(|_| origem_godot.to_path_buf());
    for projeto in projetos_importados_em(base) {
        if projeto.origem != origem_can {
            continue;
        }
        if let Ok(Some(rel)) = encontrar_cena_por_res(&projeto.projeto, cena_res) {
            return Some((projeto.projeto, rel));
        }
    }
    None
}

/// Importa o projeto (ou cena isolada) de um `.tscn` para `destino_anima` e
/// devolve o relatório, a resolução e o `.tcena` correspondente.
/// Atalho para a CLI `godot-ponte abrir`.
pub fn abrir_tscn(
    tscn: &Path,
    destino_anima: &Path,
) -> Resultado<(Relatorio, ResolucaoTscn, Option<String>)> {
    let resolucao = resolver_tscn(tscn)?;
    let relatorio = if resolucao.tem_projeto {
        importar_godot(&resolucao.raiz, destino_anima)?
    } else {
        importar_cena_isolada(tscn, destino_anima)?
    };
    let projeto = destino_anima.join("projeto.tanima");
    let tcena = encontrar_cena_por_res(&projeto, &resolucao.cena_res)?;
    Ok((relatorio, resolucao, tcena))
}
