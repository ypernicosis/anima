//! Bake de cenas Godot em runtime para o formato nativo do Anima.
//!
//! O importador normal (`importar_godot`) converte só o que está escrito no
//! `.tscn`/`.tres`. Projetos cujo mundo nasce em GDScript (como a ilha do Lady
//! of Steel) têm `.tscn` shells de um nó só; para abrir o mundo de verdade no
//! dev studio é preciso executar o projeto uma vez e assar a árvore resultante.
//!
//! `assar_cena_godot` faz isso sempre em uma **cópia temporária** do projeto
//! Godot (nunca toca no original):
//! 1. copia o projeto (clonefile no APFS quando possível) para um temp;
//! 2. roda `Godot --headless` com [`BAKE_GD`] (`src/bake_anima.gd`), que
//!    instancia a cena, espera `_ready()`/módulos e despeja a árvore em JSON,
//!    exportando malhas procedurais em GLB e texturas de runtime em PNG;
//! 3. converte o JSON para `.tcena` (`anima.cena`) + `.tmat` (albedo, normal,
//!    rugosidade, oclusão, altura) e copia os recursos assados para
//!    `<assets_dir>/assados/<cena>/`;
//! 4. registra a cena nova em `projeto.tanima` (sem mexer na cena original).
//!
//! Limites: MultiMesh/LOD, HUD/2D, shaders (`ShaderMaterial` vira `.tmat` de
//! fallback com a cor do uniforme), animação/skinning e a lógica GDScript não
//! rodam no motor; o bake preserva a geometria, hierarquia, materiais PBR,
//! câmera, luzes e colisões suportadas pelo `.tcena`.

use crate::erro::{Erro, Resultado};
use crate::formato::*;
use crate::fs_util::{caminho_asset_anima, escrever_json};
use crate::transform::QUATERNION_IDENTIDADE;
use serde::Deserialize;
use serde_json::{json, Map as JsonMap, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Script GDScript que roda dentro do Godot headless (em cópia temporária).
pub const BAKE_GD: &str = include_str!("bake_anima.gd");

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Relatório do bake de uma cena de runtime.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelatorioAssado {
    /// Caminho relativo da cena `.tcena` criada dentro do projeto Anima.
    pub cena: String,
    /// Nome da cena (nó raiz).
    pub nome: String,
    pub nos: usize,
    pub malhas: usize,
    pub materiais: usize,
    pub glbs: usize,
    pub texturas: usize,
    pub multimesh: usize,
    pub ui_ignorados: usize,
    pub avisos: Vec<String>,
}

impl RelatorioAssado {
    pub fn resumo(&self) -> String {
        format!(
            "cena assada: {} · {} nó(s), {} malha(s), {} material(is), {} GLB(s), {} textura(s) · {} MultiMesh/LOD fora do preview",
            self.cena, self.nos, self.malhas, self.materiais, self.glbs, self.texturas, self.multimesh
        )
    }
}

/// Procura o binário do Godot: `GODOT`, caminhos padrão do macOS e PATH.
pub fn detectar_godot() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("GODOT") {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    for p in [
        "/Applications/Godot_mono.app/Contents/MacOS/Godot",
        "/Applications/Godot.app/Contents/MacOS/Godot",
    ] {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for nome in ["godot", "godot4", "Godot"] {
                let p = dir.join(nome);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

struct TempLimpo {
    path: PathBuf,
}

impl Drop for TempLimpo {
    fn drop(&mut self) {
        let base = std::env::temp_dir().join("opencode");
        if self.path.starts_with(&base) && self.path != base {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn criar_temp(nome: &str) -> Resultado<TempLimpo> {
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
        let p = base.join(format!("anima-assar-{nome}-{pid}-{nanos}-{seq}"));
        if fs::create_dir(&p).is_ok() {
            return Ok(TempLimpo { path: p });
        }
    }
    Err(Erro::formato(
        "não consegui criar diretório temporário para o bake",
    ))
}

fn copiar_dir(origem: &Path, destino: &Path) -> Resultado<()> {
    fs::create_dir_all(destino)
        .map_err(|e| Erro::io(format!("não consegui criar {}", destino.display()), e))?;
    let leitura = fs::read_dir(origem)
        .map_err(|e| Erro::io(format!("não consegui listar {}", origem.display()), e))?;
    for entrada in leitura.filter_map(Result::ok) {
        let nome = entrada.file_name();
        let nome_s = nome.to_string_lossy();
        if nome_s == ".godot" || nome_s == ".git" || nome_s == ".DS_Store" {
            continue;
        }
        let de = entrada.path();
        let para = destino.join(&nome);
        let tipo = entrada
            .file_type()
            .map_err(|e| Erro::io(format!("não consegui ler {}", de.display()), e))?;
        if tipo.is_dir() {
            copiar_dir(&de, &para)?;
        } else if tipo.is_file() {
            fs::copy(&de, &para)
                .map_err(|e| Erro::io(format!("não consegui copiar {}", de.display()), e))?;
        }
    }
    Ok(())
}

/// Copia o projeto Godot para o temp. No macOS tenta `cp -Rc` (clonefile do
/// APFS, instantâneo e sem duplicar espaço); se falhar, copia sem `.godot`.
fn copiar_projeto(origem: &Path, destino: &Path) -> Resultado<bool> {
    if cfg!(target_os = "macos") {
        let ok = Command::new("/bin/cp")
            .arg("-Rc")
            .arg(origem)
            .arg(destino)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && destino.join("project.godot").is_file() {
            return Ok(destino.join(".godot").is_dir());
        }
        let _ = fs::remove_dir_all(destino);
    }
    copiar_dir(origem, destino)?;
    Ok(false)
}

fn ler_log(path: &Path) -> String {
    let mut s = String::new();
    if let Ok(mut f) = fs::File::open(path) {
        let _ = f.read_to_string(&mut s);
    }
    let linhas: Vec<&str> = s.lines().collect();
    let inicio = linhas.len().saturating_sub(20);
    linhas[inicio..].join("\n")
}

fn rodar_com_timeout(
    cmd: &mut Command,
    timeout: Duration,
    log: &Path,
) -> Resultado<std::process::ExitStatus> {
    let arquivo = fs::File::create(log)
        .map_err(|e| Erro::io(format!("não consegui criar {}", log.display()), e))?;
    let erro_arquivo = arquivo
        .try_clone()
        .map_err(|e| Erro::io("não consegui duplicar o log do Godot", e))?;
    cmd.stdout(Stdio::from(arquivo))
        .stderr(Stdio::from(erro_arquivo));
    let mut filho = cmd
        .spawn()
        .map_err(|e| Erro::io("não consegui executar o Godot", e))?;
    let inicio = Instant::now();
    loop {
        if let Some(status) = filho
            .try_wait()
            .map_err(|e| Erro::io("não consegui esperar o Godot", e))?
        {
            return Ok(status);
        }
        if inicio.elapsed() > timeout {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err(Erro::formato(format!(
                "o Godot excedeu {} s e foi encerrado",
                timeout.as_secs()
            )));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[derive(Debug, Deserialize)]
struct BakeDoc {
    #[serde(default)]
    scene_name: String,
    #[serde(default)]
    nodes: Vec<BakeNode>,
    #[serde(default)]
    materials: Vec<BakeMat>,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    ui_ignored: usize,
}

#[derive(Debug, Deserialize)]
struct BakeNode {
    #[serde(default)]
    name: String,
    #[serde(rename = "class", default)]
    class: String,
    #[serde(default)]
    parent: i64,
    #[serde(default)]
    transform: Vec<f32>,
    #[serde(default = "default_true")]
    visible: bool,
    #[serde(default)]
    script: String,
    #[serde(default)]
    glb: String,
    #[serde(default)]
    mesh: Option<BakeMesh>,
    #[serde(default)]
    material: i64,
    #[serde(default)]
    materials: Vec<i64>,
    #[serde(default)]
    camera: Option<BakeCamera>,
    #[serde(default)]
    light: Option<BakeLight>,
    #[serde(default)]
    collision: Option<BakeCollision>,
    #[serde(default)]
    multimesh: Option<Value>,
    #[serde(default)]
    extra: Option<Value>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct BakeMesh {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    prim: Option<BakePrim>,
    #[serde(default)]
    file: String,
}

#[derive(Debug, Deserialize)]
struct BakePrim {
    #[serde(rename = "type", default)]
    tipo: String,
    #[serde(default)]
    size: Vec<f32>,
    #[serde(default)]
    radius: f32,
    #[serde(default)]
    height: f32,
}

#[derive(Debug, Deserialize)]
struct BakeCamera {
    #[serde(default = "default_fov")]
    fov: f32,
    #[serde(default = "default_near")]
    near: f32,
    #[serde(default = "default_far")]
    far: f32,
    #[serde(default)]
    current: bool,
    #[serde(default = "default_proj")]
    projection: String,
    #[serde(default = "default_size")]
    size: f32,
}

fn default_fov() -> f32 {
    75.0
}
fn default_near() -> f32 {
    0.05
}
fn default_far() -> f32 {
    1000.0
}
fn default_proj() -> String {
    "perspective".into()
}
fn default_size() -> f32 {
    1.0
}

#[derive(Debug, Deserialize)]
struct BakeLight {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    color: Vec<f32>,
    #[serde(default)]
    energy: f32,
    #[serde(default)]
    shadow: bool,
    #[serde(default)]
    range: f32,
    #[serde(default)]
    angle: f32,
}

#[derive(Debug, Deserialize)]
struct BakeCollision {
    #[serde(default)]
    shape: String,
    #[serde(default)]
    size: Vec<f32>,
    #[serde(default)]
    radius: f32,
    #[serde(default)]
    height: f32,
}

#[derive(Debug, Deserialize, Clone, Default)]
struct BakeMat {
    #[serde(rename = "class", default)]
    class: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    resource_path: String,
    #[serde(default)]
    albedo: Vec<f32>,
    #[serde(default)]
    metallic: f32,
    #[serde(default)]
    roughness: f32,
    #[serde(default)]
    emission: Vec<f32>,
    #[serde(default)]
    albedo_tex: String,
    #[serde(default)]
    normal_tex: String,
    #[serde(default)]
    roughness_tex: String,
    #[serde(default)]
    metallic_tex: String,
    #[serde(default)]
    ao_tex: String,
    #[serde(default)]
    shader: String,
    #[serde(default)]
    params: BTreeMap<String, Value>,
    #[serde(default)]
    triplanar: bool,
    #[serde(default)]
    vertex_color: bool,
    #[serde(default)]
    transparent: bool,
}

fn slug(texto: &str) -> String {
    let mut out = String::new();
    let mut ultimo = '-';
    for ch in texto.chars() {
        let c = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            outro => outro.to_ascii_lowercase(),
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
            ultimo = c;
        } else if ultimo != '-' {
            out.push('-');
            ultimo = '-';
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "cena".into()
    } else {
        out
    }
}

fn texto(v: &[f32]) -> String {
    crate::variant::formatar_f32(v.first().copied().unwrap_or_default())
}

fn primitiva(p: &BakePrim) -> Option<PrimitiveAnima> {
    let mut props = BTreeMap::new();
    let tipo = match p.tipo.as_str() {
        "BoxMesh" => {
            let s = if p.size.len() >= 3 {
                [p.size[0], p.size[1], p.size[2]]
            } else {
                [1.0, 1.0, 1.0]
            };
            props.insert(
                "size".into(),
                format!(
                    "Vector3({}, {}, {})",
                    texto(&[s[0]]),
                    texto(&[s[1]]),
                    texto(&[s[2]])
                ),
            );
            "BoxMesh"
        }
        "SphereMesh" => {
            props.insert("radius".into(), texto(&[p.radius]));
            props.insert("height".into(), texto(&[p.height]));
            "SphereMesh"
        }
        "PlaneMesh" => {
            let s = if p.size.len() >= 2 {
                [p.size[0], p.size[1]]
            } else {
                [1.0, 1.0]
            };
            props.insert(
                "size".into(),
                format!("Vector2({}, {})", texto(&[s[0]]), texto(&[s[1]])),
            );
            "PlaneMesh"
        }
        "CapsuleMesh" => {
            props.insert("radius".into(), texto(&[p.radius]));
            props.insert("height".into(), texto(&[p.height]));
            "CapsuleMesh"
        }
        _ => return None,
    };
    Some(PrimitiveAnima {
        tipo: tipo.to_string(),
        properties: props,
    })
}

struct Recursos {
    projeto_dir: PathBuf,
    res_para_anima: HashMap<String, String>,
    base_rel: String,
    base_abs: PathBuf,
    glbs: usize,
    texturas: usize,
    avisos: Vec<String>,
}

impl Recursos {
    /// Resolve um caminho de asset Godot (`res://...`) ou assado (`baked:...`)
    /// para um caminho relativo à raiz do projeto Anima.
    fn resolver(&mut self, referencia: &str) -> Option<String> {
        if referencia.is_empty() {
            return None;
        }
        if let Some(rel) = referencia.strip_prefix("baked:") {
            let rel = rel.trim_start_matches('/');
            crate::fs_util::relativa_segura(rel)?;
            let alvo_rel = format!("{}/{}", self.base_rel, rel);
            return Some(alvo_rel);
        }
        let res = referencia.strip_prefix("res:").unwrap_or(referencia);
        if let Some(anima) = self.res_para_anima.get(res) {
            return Some(anima.clone());
        }
        let rel = res.strip_prefix("res://")?;
        let candidato = caminho_asset_anima(rel);
        if self.projeto_dir.join(&candidato).is_file() {
            return Some(candidato);
        }
        if self.projeto_dir.join(rel).is_file() && crate::fs_util::relativa_segura(rel).is_some() {
            return Some(rel.to_string());
        }
        self.aviso(format!("asset não encontrado no projeto Anima: {res}"));
        None
    }

    fn aviso(&mut self, msg: String) {
        if !self.avisos.contains(&msg) {
            self.avisos.push(msg);
        }
    }

    fn copiar_assados(&mut self, copia_godot: &Path) -> Resultado<()> {
        let origem = copia_godot.join(".anima_bake");
        fs::create_dir_all(&self.base_abs)
            .map_err(|e| Erro::io(format!("não consegui criar {}", self.base_abs.display()), e))?;
        for pasta in ["glb", "tex"] {
            let dir_orig = origem.join(pasta);
            if !dir_orig.is_dir() {
                continue;
            }
            let dir_dest = self.base_abs.join(pasta);
            fs::create_dir_all(&dir_dest)
                .map_err(|e| Erro::io(format!("não consegui criar {}", dir_dest.display()), e))?;
            let leitura = fs::read_dir(&dir_orig)
                .map_err(|e| Erro::io(format!("não consegui listar {}", dir_orig.display()), e))?;
            for entrada in leitura.filter_map(Result::ok) {
                let nome = entrada.file_name();
                let nome_s = nome.to_string_lossy().to_string();
                let de = entrada.path();
                if !de.is_file() {
                    continue;
                }
                if crate::fs_util::relativa_segura(&nome_s).is_none() {
                    continue;
                }
                let para = dir_dest.join(&nome);
                fs::copy(&de, &para)
                    .map_err(|e| Erro::io(format!("não consegui copiar {}", de.display()), e))?;
                if pasta == "glb" {
                    self.glbs += 1;
                } else {
                    self.texturas += 1;
                }
            }
        }
        Ok(())
    }
}

/// Executa o projeto Godot em cópia temporária, assa uma cena em runtime e
/// grava a cena nativa (`<stem>_assado.tcena`) + `.tmat` + GLBs/texturas em
/// `<destino_anima>`. O projeto de destino deve ter sido importado antes por
/// `importar_godot` (para ter `projeto.tanima` e o manifesto de assets).
pub fn assar_cena_godot(
    origem_godot: &Path,
    destino_anima: &Path,
    cena_res: &str,
) -> Resultado<RelatorioAssado> {
    if !origem_godot.join("project.godot").is_file() {
        return Err(Erro::formato(format!(
            "project.godot não encontrado em {}",
            origem_godot.display()
        )));
    }
    let projeto_path = destino_anima.join("projeto.tanima");
    if !projeto_path.is_file() {
        return Err(Erro::formato(format!(
            "projeto Anima não encontrado em {} (importe o projeto Godot antes de assar)",
            destino_anima.display()
        )));
    }
    let godot = detectar_godot().ok_or_else(|| {
        Erro::formato("Godot não encontrado (instale o Godot 4 ou defina GODOT=/caminho/do/Godot)")
    })?;
    let texto_projeto = fs::read_to_string(&projeto_path)
        .map_err(|e| Erro::io(format!("não consegui ler {}", projeto_path.display()), e))?;
    let mut projeto: ProjetoAnima = serde_json::from_str(&texto_projeto)
        .map_err(|e| Erro::json(format!("projeto inválido em {}", projeto_path.display()), e))?;
    let assets_dir = crate::fs_util::relativa_segura(&projeto.assets_dir)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "assets".into());
    let meta: MetaProjetoGodot = meta_godot(&projeto.meta);
    let mut res_para_anima = HashMap::new();
    for asset in &meta.assets {
        res_para_anima.insert(asset.godot.clone(), asset.anima.clone());
    }

    let temp = criar_temp("godot")?;
    let copia = temp.path.join("godot");
    let tinha_cache = copiar_projeto(origem_godot, &copia)?;
    let log_import = temp.path.join("import.log");
    if !tinha_cache {
        let mut cmd = Command::new(&godot);
        cmd.arg("--headless")
            .arg("--path")
            .arg(&copia)
            .arg("--import");
        let status = rodar_com_timeout(&mut cmd, Duration::from_secs(360), &log_import)?;
        if !status.success() {
            return Err(Erro::formato(format!(
                "Godot --import falhou ({}):\n{}",
                status,
                ler_log(&log_import)
            )));
        }
    }

    let _ = fs::remove_dir_all(copia.join(".anima_bake"));
    fs::write(copia.join(".anima_bake.gd"), BAKE_GD).map_err(|e| {
        Erro::io(
            "não consegui gravar o script de bake na cópia temporária",
            e,
        )
    })?;
    let log_bake = temp.path.join("bake.log");
    let mut cmd = Command::new(&godot);
    cmd.arg("--headless")
        .arg("--path")
        .arg(&copia)
        .arg("-s")
        .arg("res://.anima_bake.gd")
        .arg("--")
        .arg(cena_res);
    let status = rodar_com_timeout(&mut cmd, Duration::from_secs(300), &log_bake)?;
    let log = ler_log(&log_bake);
    if !status.success() {
        return Err(Erro::formato(format!(
            "o bake da cena {cena_res} falhou ({}):\n{log}",
            status
        )));
    }
    let json_path = copia.join(".anima_bake").join("out.json");
    let json_texto = fs::read_to_string(&json_path).map_err(|e| {
        Erro::io(
            format!(
                "o Godot terminou sem gerar {} (log: {log})",
                json_path.display()
            ),
            e,
        )
    })?;
    let doc: BakeDoc =
        serde_json::from_str(&json_texto).map_err(|e| Erro::json("JSON do bake inválido", e))?;
    if doc.nodes.is_empty() {
        return Err(Erro::formato(format!(
            "o bake de {cena_res} não produziu nós (log: {log})"
        )));
    }

    let cena_stem = Path::new(cena_res)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(slug)
        .unwrap_or_else(|| "cena".into());
    let nome_cena = if doc.scene_name.trim().is_empty() {
        "cena".to_string()
    } else {
        doc.scene_name.trim().to_string()
    };
    let base_rel = format!("{assets_dir}/assados/{cena_stem}");
    let base_abs = destino_anima.join(&base_rel);
    let _ = fs::remove_dir_all(&base_abs);
    let mut rec = Recursos {
        projeto_dir: destino_anima.to_path_buf(),
        res_para_anima,
        base_rel,
        base_abs,
        glbs: 0,
        texturas: 0,
        avisos: Vec::new(),
    };
    rec.copiar_assados(&copia)?;

    // Materiais: grava um .tmat por material referenciado como principal.
    let materiais_dir_rel = format!("{assets_dir}/materiais/assados");
    let materiais_dir = destino_anima.join(&materiais_dir_rel);
    fs::create_dir_all(&materiais_dir)
        .map_err(|e| Erro::io(format!("não consegui criar {}", materiais_dir.display()), e))?;
    let mut tmat_por_id: HashMap<usize, Option<String>> = HashMap::new();
    let mut referenciados: Vec<usize> = Vec::new();
    for n in &doc.nodes {
        if n.material >= 0 {
            let idx = n.material as usize;
            if idx < doc.materials.len() && !referenciados.contains(&idx) {
                referenciados.push(idx);
            }
        }
    }
    referenciados.sort_unstable();
    let avisos = doc.warnings.clone();
    let mut total_mat = 0usize;
    let mut shader_fallback = 0usize;
    for idx in referenciados {
        let mat = &doc.materials[idx];
        let mut mapa: JsonMap<String, Value> = JsonMap::new();
        mapa.insert("format".into(), json!(FORMATO_MATERIAL));
        mapa.insert("version".into(), json!(VERSAO));
        let nome_mat = if mat.name.trim().is_empty() {
            format!("assado_{cena_stem}_{idx}")
        } else {
            mat.name.trim().to_string()
        };
        mapa.insert("name".into(), json!(nome_mat));
        let albedo = if mat.albedo.len() >= 4 {
            [mat.albedo[0], mat.albedo[1], mat.albedo[2], mat.albedo[3]]
        } else if mat.albedo.len() >= 3 {
            [mat.albedo[0], mat.albedo[1], mat.albedo[2], 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };
        mapa.insert("albedo".into(), json!(albedo));
        let alb = rec.resolver(&mat.albedo_tex);
        if let Some(a) = &alb {
            mapa.insert("albedo_texture".into(), json!(a));
        } else {
            mapa.insert("albedo_texture".into(), Value::Null);
        }
        let nrm = rec.resolver(&mat.normal_tex);
        if let Some(a) = &nrm {
            mapa.insert("normal_texture".into(), json!(a));
        } else {
            mapa.insert("normal_texture".into(), Value::Null);
        }
        let rgh = rec.resolver(&mat.roughness_tex);
        if let Some(a) = &rgh {
            mapa.insert("roughness_texture".into(), json!(a));
        } else {
            mapa.insert("roughness_texture".into(), Value::Null);
        }
        let ao = rec.resolver(&mat.ao_tex);
        if let Some(a) = &ao {
            mapa.insert("ao_texture".into(), json!(a));
        } else {
            mapa.insert("ao_texture".into(), Value::Null);
        }
        mapa.insert("height_texture".into(), Value::Null);
        mapa.insert("metallic".into(), json!(mat.metallic));
        mapa.insert("roughness".into(), json!(mat.roughness));
        let emission = if mat.emission.len() >= 3 {
            [
                mat.emission[0].clamp(0.0, 8.0),
                mat.emission[1].clamp(0.0, 8.0),
                mat.emission[2].clamp(0.0, 8.0),
            ]
        } else {
            [0.0, 0.0, 0.0]
        };
        mapa.insert("emission".into(), json!(emission));
        let meta_mat = json!({
            "godot_assado": {
                "class": mat.class,
                "resource_path": mat.resource_path,
                "shader": mat.shader,
                "triplanar": mat.triplanar,
                "vertex_color": mat.vertex_color,
                "transparent": mat.transparent,
                "metallic_texture": if mat.metallic_tex.is_empty() { Value::Null } else { json!(mat.metallic_tex) },
                "params": mat.params,
            }
        });
        mapa.insert("meta".into(), meta_mat);
        let rel = format!("{materiais_dir_rel}/{cena_stem}_{idx}.tmat");
        let abs = destino_anima.join(&rel);
        escrever_json(&abs, &Value::Object(mapa))?;
        tmat_por_id.insert(idx, Some(rel.clone()));
        total_mat += 1;
        if mat.class == "ShaderMaterial" {
            shader_fallback += 1;
        }
    }
    if shader_fallback > 0 {
        rec.aviso(format!(
            "{shader_fallback} material(is) ShaderMaterial viraram .tmat de fallback (shader e parâmetros preservados em meta.godot_assado)"
        ));
    }

    // Nós.
    let mut nos = Vec::with_capacity(doc.nodes.len());
    let mut ids = Vec::with_capacity(doc.nodes.len());
    let mut malhas = 0usize;
    let mut multimesh = 0usize;
    let mut usados_glb: BTreeSet<String> = BTreeSet::new();
    for (i, n) in doc.nodes.iter().enumerate() {
        let id = format!("n{i}");
        ids.push(id.clone());
        let parent = if n.parent >= 0 && (n.parent as usize) < i {
            Some(ids[n.parent as usize].clone())
        } else {
            None
        };
        let mut no = NoAnima::novo(id, n.name.clone(), "node3d", parent);
        if n.transform.len() >= 10 {
            let q = [
                n.transform[3],
                n.transform[4],
                n.transform[5],
                n.transform[6],
            ];
            let qn = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            no.transform = TransformAnima {
                translation: [n.transform[0], n.transform[1], n.transform[2]],
                rotation: if qn > 1e-7 {
                    [q[0] / qn, q[1] / qn, q[2] / qn, q[3] / qn]
                } else {
                    QUATERNION_IDENTIDADE
                },
                scale: [n.transform[7], n.transform[8], n.transform[9]],
            };
        }
        no.visible = n.visible;
        if !n.script.is_empty() {
            if let Some(s) = rec.resolver(&format!("res:{}", n.script)) {
                no.script = Some(s);
            } else if let Some(s) = rec.resolver(&n.script) {
                no.script = Some(s);
            }
        }
        let meta_no = MetaNoGodot {
            tipo: Some(n.class.clone()),
            ..MetaNoGodot::default()
        };
        let mut assado_meta = JsonMap::new();
        if let Some(mm) = &n.multimesh {
            multimesh += 1;
            assado_meta.insert("multimesh".into(), mm.clone());
        }
        if let Some(extra) = &n.extra {
            assado_meta.insert("extra".into(), extra.clone());
        }
        if !n.materials.is_empty() {
            assado_meta.insert("surface_materials".into(), json!(n.materials));
        }
        if !n.glb.is_empty() {
            no.kind = "mesh_instance".into();
            if let Some(rel) = rec.resolver(&format!("res:{}", n.glb)) {
                if usados_glb.insert(rel.clone()) {
                    rec.glbs += 1;
                }
                no.mesh = Some(rel);
            } else {
                assado_meta.insert("glb_nao_resolvido".into(), json!(n.glb));
            }
            malhas += 1;
        } else if let Some(mesh) = &n.mesh {
            no.kind = "mesh_instance".into();
            match mesh.kind.as_str() {
                "primitive" => {
                    if let Some(p) = &mesh.prim {
                        if let Some(prim) = primitiva(p) {
                            no.primitive = Some(prim);
                        }
                    }
                }
                "baked" => {
                    if let Some(rel) = rec.resolver(&format!("baked:{}", mesh.file)) {
                        no.mesh = Some(rel);
                    }
                }
                _ => {}
            }
            if n.material >= 0 {
                if let Some(Some(tmat)) = tmat_por_id.get(&(n.material as usize)) {
                    no.material = Some(tmat.clone());
                }
            }
            malhas += 1;
        } else {
            match n.class.as_str() {
                "Camera3D" => {
                    no.kind = "camera".into();
                    let cam = n.camera.as_ref();
                    no.camera = Some(CameraAnima {
                        fov: cam.map(|c| c.fov).unwrap_or(75.0),
                        near: cam.map(|c| c.near).unwrap_or(0.05),
                        far: cam.map(|c| c.far).unwrap_or(1000.0),
                        current: cam.map(|c| c.current).unwrap_or(false),
                        projection: cam
                            .map(|c| c.projection.clone())
                            .unwrap_or_else(|| "perspective".into()),
                        size: cam.map(|c| c.size).unwrap_or(1.0),
                    });
                }
                "DirectionalLight3D" | "OmniLight3D" | "SpotLight3D" => {
                    no.kind = match n.class.as_str() {
                        "DirectionalLight3D" => "directional_light",
                        "OmniLight3D" => "omni_light",
                        _ => "spot_light",
                    }
                    .into();
                    let l = n.light.as_ref();
                    let cor = l
                        .map(|l| {
                            if l.color.len() >= 3 {
                                [l.color[0], l.color[1], l.color[2]]
                            } else {
                                [1.0, 1.0, 1.0]
                            }
                        })
                        .unwrap_or([1.0, 1.0, 1.0]);
                    let (range, angle) = match l {
                        Some(l) if l.kind == "omni" => (Some(l.range), None),
                        Some(l) if l.kind == "spot" => (Some(l.range), Some(l.angle)),
                        _ => (None, None),
                    };
                    no.light = Some(LightAnima {
                        color: cor,
                        energy: l.map(|l| l.energy).unwrap_or(1.0),
                        shadow_enabled: l.map(|l| l.shadow).unwrap_or(false),
                        range,
                        attenuation: None,
                        spot_angle: angle,
                        spot_angle_attenuation: None,
                    });
                }
                "CollisionShape3D" => {
                    no.kind = "collision_shape".into();
                    if let Some(c) = &n.collision {
                        let shape = match c.shape.as_str() {
                            "box" => "box",
                            "sphere" => "sphere",
                            "capsule" => "capsule",
                            "cylinder" => "cylinder",
                            "world_boundary" => "world_boundary",
                            "convex_polygon" => "convex_polygon",
                            "concave_polygon" => "concave_polygon",
                            _ => "unknown",
                        };
                        no.collision = Some(CollisionAnima {
                            shape: shape.into(),
                            size: if c.shape == "box" && c.size.len() >= 3 {
                                Some([c.size[0], c.size[1], c.size[2]])
                            } else {
                                None
                            },
                            radius: if matches!(c.shape.as_str(), "sphere" | "capsule" | "cylinder")
                            {
                                Some(c.radius)
                            } else {
                                None
                            },
                            height: if matches!(c.shape.as_str(), "capsule" | "cylinder") {
                                Some(c.height)
                            } else {
                                None
                            },
                            margin: None,
                        });
                    }
                }
                "StaticBody3D" => {
                    no.kind = "static_body".into();
                    no.body = Some(BodyAnima::default());
                }
                "CharacterBody3D" => {
                    no.kind = "character_body".into();
                    no.body = Some(BodyAnima::default());
                }
                "RigidBody3D" => {
                    no.kind = "rigid_body".into();
                    no.body = Some(BodyAnima::default());
                }
                "Area3D" => {
                    no.kind = "area".into();
                    no.body = Some(BodyAnima::default());
                }
                "WorldEnvironment" => {
                    no.kind = "environment".into();
                }
                "Marker3D" | "Label3D" => {
                    no.kind = "marker".into();
                }
                _ => {
                    no.kind = "node3d".into();
                }
            }
        }
        if !assado_meta.is_empty() {
            no.meta
                .insert("godot_assado".into(), Value::Object(assado_meta));
        }
        definir_meta_godot(&mut no.meta, &meta_no);
        nos.push(no);
    }

    // Cena.
    let cena_rel = unique_scene_rel(destino_anima, &projeto, &cena_stem);
    let cena_godot_path = format!(
        "res://{}.tscn",
        cena_rel
            .trim_start_matches("cenas/")
            .trim_end_matches(".tcena")
    );
    let mut cena = CenaAnima::nova(nome_cena.clone());
    cena.nodes = nos;
    let meta_cena_godot = MetaCenaGodot {
        path: cena_godot_path,
        ..MetaCenaGodot::default()
    };
    definir_meta_godot(&mut cena.meta, &meta_cena_godot);
    cena.meta.insert(
        "godot_assado".into(),
        json!({
            "origem": cena_res,
            "ui_ignorados": doc.ui_ignored,
            "multimesh": multimesh,
            "avisos": avisos.clone(),
        }),
    );

    let cena_abs = destino_anima.join(&cena_rel);
    escrever_json(&cena_abs, &cena)?;
    if !projeto.scenes.contains(&cena_rel) {
        projeto.scenes.push(cena_rel.clone());
        projeto.scenes.sort();
    }
    escrever_json(&projeto_path, &projeto)?;

    let mut todos_avisos = avisos;
    todos_avisos.extend(rec.avisos);
    Ok(RelatorioAssado {
        cena: cena_rel,
        nome: nome_cena,
        nos: cena.nodes.len(),
        malhas,
        materiais: total_mat,
        glbs: rec.glbs,
        texturas: rec.texturas,
        multimesh,
        ui_ignorados: doc.ui_ignored,
        avisos: todos_avisos,
    })
}

fn unique_scene_rel(destino: &Path, projeto: &ProjetoAnima, stem: &str) -> String {
    let base = format!("cenas/{stem}_assado.tcena");
    if !destino.join(&base).exists() && !projeto.scenes.contains(&base) {
        return base;
    }
    for n in 2..1000 {
        let rel = format!("cenas/{stem}_assado_{n}.tcena");
        if !destino.join(&rel).exists() && !projeto.scenes.contains(&rel) {
            return rel;
        }
    }
    format!("cenas/{stem}_assado_novo.tcena")
}
