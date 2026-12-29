//! film: pré-produção de um filme, num projeto só.
//!
//! O modelo cobre o que os hábitos de pré-produção pedem: ficha do filme,
//! lista de planos (cenas, numeração 1A/1B, totais), locações (scouting com
//! avaliação e custo), visão/lookbook (direção, paleta, cartões), cronograma
//! (diárias e strips, carga por dia, call sheet) e fontes/pesquisa (catálogo
//! dos sete sites e links do projeto).
//!
//! Persistência: `Filme/<slug>/filme.json` no cofre, JSON versionado e
//! determinístico, gravado com `vault::write_atomic`. O slug é validado e
//! nunca contém separador, `..` ou nome reservado do Windows; arquivo
//! corrompido vira `Err` legível, nunca pânico. Exportações vão para
//! `Filme/<slug>/exports/<arquivo>` e são strings puras (Markdown/CSV), sem
//! depender de relógio nem de ordem de hash.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// Versão do schema gravado no JSON.
pub const SCHEMA: u32 = 1;
/// Pasta dos filmes dentro do cofre.
pub const FOLDER: &str = "Filme";
/// Nome do arquivo de cada filme.
pub const FILE_NAME: &str = "filme.json";
/// Subpasta de exportações de cada filme.
pub const EXPORTS: &str = "exports";

/// Tipos de plano sugeridos (texto livre no modelo).
pub const SHOT_SIZES: &[&str] = &[
    "geral",
    "plano americano",
    "médio",
    "médio-close",
    "close",
    "close extremo",
    "detalhe",
    "dois",
    "subjetivo (POV)",
    "OTS",
];
/// Movimentos de câmera sugeridos (texto livre no modelo).
pub const CAMERA_MOVES: &[&str] = &[
    "fixa",
    "panorâmica",
    "travelling",
    "dolly in",
    "dolly out",
    "handheld",
    "steadicam",
    "grua",
    "zoom",
    "drone",
    "rack focus",
];
/// Categorias sugeridas para os cartões do lookbook.
pub const LOOK_CATEGORIES: &[&str] = &[
    "filme",
    "shotdeck",
    "luz",
    "cor",
    "lente",
    "locação",
    "figurino",
    "textura",
];

/// Grupos sugeridos do orçamento (top sheet).
pub const BUDGET_CATEGORIES: &[&str] = &[
    "acima da linha",
    "produção",
    "pós-produção",
    "outros",
    "contingência",
];

/// Categorias sugeridas para a lista de equipamentos.
pub const EQUIPMENT_CATEGORIES: &[&str] = &[
    "câmera",
    "lentes",
    "luz",
    "maquinaria",
    "som",
    "arte",
    "figurino",
    "transporte",
    "consumíveis",
];

/// Termos padrão de um memorando de equipe (usados quando o campo está vazio).
pub const CREW_TERMS_DEFAULT: &str = "O membro da equipe concorda em prestar os serviços descritos neste memorando nas datas e pelo valor combinados. O material e os direitos do trabalho realizado para a produção pertencem à produção, que pode usar o nome do membro nos créditos e em material de divulgação. O membro pode incluir o trabalho em portfólio após a estreia. Equipamento próprio, quando indicado, é de responsabilidade do membro, salvo acordo em contrário.";

/// Termos padrão de uma autorização de imagem (talent release).
pub const TALENT_TERMS_DEFAULT: &str = "A pessoa autoriza a produção a registrar e usar sua imagem, voz, nome e atuação neste filme e em material de divulgação (festivais, trailers, cartazes e redes sociais), em qualquer mídia e território, sem prazo determinado, podendo editar, cortar ou não usar a gravação. Se menor de idade, a autorização é assinada pelo responsável legal.";

/// Termos padrão de um acordo de locação (location agreement).
pub const LOCATION_TERMS_DEFAULT: &str = "O proprietário autoriza a produção a entrar e filmar no imóvel nas datas e horários indicados, usando apenas as áreas relacionadas. A produção pode mover objetos e vestir o espaço, devolvendo tudo em condição semelhante à encontrada e arcando com danos causados pela equipe. A produção fornece seguro quando indicado e pode exibir o imóvel no filme e em material de divulgação, sem obrigação de mostrar o endereço ou nome no filme.";

fn default_schema() -> u32 {
    SCHEMA
}

fn one_u32() -> u32 {
    1
}

/// Status do projeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FilmStatus {
    #[default]
    Development,
    PreProduction,
    Production,
    PostProduction,
}

impl FilmStatus {
    pub const ALL: [FilmStatus; 4] = [
        FilmStatus::Development,
        FilmStatus::PreProduction,
        FilmStatus::Production,
        FilmStatus::PostProduction,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FilmStatus::Development => "desenvolvimento",
            FilmStatus::PreProduction => "pré-produção",
            FilmStatus::Production => "produção",
            FilmStatus::PostProduction => "pós-produção",
        }
    }

    pub fn next(self) -> FilmStatus {
        match self {
            FilmStatus::Development => FilmStatus::PreProduction,
            FilmStatus::PreProduction => FilmStatus::Production,
            FilmStatus::Production => FilmStatus::PostProduction,
            FilmStatus::PostProduction => FilmStatus::Development,
        }
    }

    pub fn parse(text: &str) -> FilmStatus {
        match fold(text).as_str() {
            "desenvolvimento" | "development" => FilmStatus::Development,
            "producao" | "production" => FilmStatus::Production,
            "pos-producao" | "post" | "post-production" => FilmStatus::PostProduction,
            _ => FilmStatus::PreProduction,
        }
    }
}

/// Interior / exterior de um plano.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum IntExt {
    #[default]
    Int,
    Ext,
    #[serde(rename = "int-ext")]
    Both,
}

impl IntExt {
    pub const ALL: [IntExt; 3] = [IntExt::Int, IntExt::Ext, IntExt::Both];

    pub fn label(self) -> &'static str {
        match self {
            IntExt::Int => "INT",
            IntExt::Ext => "EXT",
            IntExt::Both => "INT/EXT",
        }
    }
}

/// Dia ou noite.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DayNight {
    #[default]
    Day,
    Night,
}

impl DayNight {
    pub const ALL: [DayNight; 2] = [DayNight::Day, DayNight::Night];

    pub fn label(self) -> &'static str {
        match self {
            DayNight::Day => "DIA",
            DayNight::Night => "NOITE",
        }
    }
}

/// Prioridade de um plano.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

impl Priority {
    pub const ALL: [Priority; 3] = [Priority::Low, Priority::Normal, Priority::High];

    pub fn label(self) -> &'static str {
        match self {
            Priority::Low => "baixa",
            Priority::Normal => "normal",
            Priority::High => "alta",
        }
    }
}

/// Estado de um plano na produção.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ShotStatus {
    #[default]
    Pending,
    Ready,
    Filmed,
    Cut,
}

impl ShotStatus {
    pub const ALL: [ShotStatus; 4] = [
        ShotStatus::Pending,
        ShotStatus::Ready,
        ShotStatus::Filmed,
        ShotStatus::Cut,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ShotStatus::Pending => "pendente",
            ShotStatus::Ready => "pronto",
            ShotStatus::Filmed => "filmado",
            ShotStatus::Cut => "cortado",
        }
    }
}

/// Estado de uma locação no scouting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LocationStatus {
    #[default]
    Candidate,
    Approved,
    Rejected,
}

impl LocationStatus {
    pub const ALL: [LocationStatus; 3] = [
        LocationStatus::Candidate,
        LocationStatus::Approved,
        LocationStatus::Rejected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LocationStatus::Candidate => "candidata",
            LocationStatus::Approved => "aprovada",
            LocationStatus::Rejected => "descartada",
        }
    }
}

/// Ordenação da comparação de locações.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LocationSort {
    #[default]
    Rating,
    Cost,
    Name,
}

impl LocationSort {
    pub const ALL: [LocationSort; 3] =
        [LocationSort::Rating, LocationSort::Cost, LocationSort::Name];

    pub fn label(self) -> &'static str {
        match self {
            LocationSort::Rating => "avaliação",
            LocationSort::Cost => "custo",
            LocationSort::Name => "nome",
        }
    }
}

/// Gravidade de um alerta de validação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertLevel {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub level: AlertLevel,
    pub text: String,
}

/// Um passo do checklist de pré-produção, com progresso derivado dos dados.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckStep {
    pub id: &'static str,
    pub title: &'static str,
    pub detail: String,
    pub progress: f32,
    pub done: bool,
}

/// Resumo de um filme para o seletor de projetos.
#[derive(Clone, Debug, PartialEq)]
pub struct FilmSummary {
    pub id: String,
    pub title: String,
    pub status: FilmStatus,
    pub shots: usize,
    pub days: usize,
    /// 0..=100
    pub progress: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CrewMember {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub contact: String,
    /// Cachê/valor combinado (por dia ou total, conforme `days`).
    #[serde(default)]
    pub rate: f64,
    #[serde(default)]
    pub days: u32,
    #[serde(default)]
    pub start_date: String,
    #[serde(default)]
    pub end_date: String,
    #[serde(default)]
    pub duties: String,
    #[serde(default)]
    pub credit: String,
    /// Equipamento próprio trazido pelo membro (texto livre).
    #[serde(default)]
    pub kit: String,
    #[serde(default)]
    pub signed: bool,
    #[serde(default)]
    pub signed_date: String,
    #[serde(default)]
    pub notes: String,
}

/// Um integrante do elenco e a autorização de imagem (talent release).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CastMember {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub fee: f64,
    /// Números de cena em que o personagem aparece.
    #[serde(default)]
    pub scenes: Vec<u32>,
    /// Ids das diárias em que foi convocado.
    #[serde(default)]
    pub days: Vec<String>,
    #[serde(default)]
    pub minor: bool,
    #[serde(default)]
    pub guardian: String,
    #[serde(default)]
    pub release_signed: bool,
    #[serde(default)]
    pub release_date: String,
    /// Termos específicos; vazio usa o texto padrão da autorização.
    #[serde(default)]
    pub terms: String,
    #[serde(default)]
    pub notes: String,
}

/// O acordo de locação (location agreement) de uma locação do scouting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct LocationAgreement {
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub start_date: String,
    #[serde(default)]
    pub end_date: String,
    #[serde(default)]
    pub hours: String,
    #[serde(default)]
    pub fee: f64,
    #[serde(default)]
    pub deposit: f64,
    #[serde(default)]
    pub areas: String,
    #[serde(default)]
    pub restrictions: String,
    #[serde(default)]
    pub insurance: String,
    #[serde(default)]
    pub restoration: String,
    #[serde(default)]
    pub signage: String,
    #[serde(default)]
    pub terms: String,
    #[serde(default)]
    pub signed: bool,
    #[serde(default)]
    pub signed_date: String,
}

/// Campos extras do call sheet de uma diária.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CallSheetInfo {
    #[serde(default)]
    pub version: String,
    /// Chamada de filmagem (o `call` do ShootDay é a chamada geral).
    #[serde(default)]
    pub shooting_call: String,
    #[serde(default)]
    pub lunch: String,
    #[serde(default)]
    pub wrap: String,
    #[serde(default)]
    pub weather: String,
    #[serde(default)]
    pub sunrise: String,
    #[serde(default)]
    pub sunset: String,
    #[serde(default)]
    pub hospital_name: String,
    #[serde(default)]
    pub hospital_address: String,
    #[serde(default)]
    pub hospital_phone: String,
    #[serde(default)]
    pub emergency: String,
    #[serde(default)]
    pub parking: String,
    #[serde(default)]
    pub basecamp: String,
    #[serde(default)]
    pub safety: String,
    /// Contatos-chave (direção, produção, 1º AD…) em texto livre.
    #[serde(default)]
    pub contacts: String,
    #[serde(default)]
    pub notes: String,
}

impl CallSheetInfo {
    pub fn has_content(&self) -> bool {
        [
            &self.version,
            &self.shooting_call,
            &self.lunch,
            &self.wrap,
            &self.weather,
            &self.sunrise,
            &self.sunset,
            &self.hospital_name,
            &self.hospital_address,
            &self.hospital_phone,
            &self.emergency,
            &self.parking,
            &self.basecamp,
            &self.safety,
            &self.contacts,
            &self.notes,
        ]
        .iter()
        .any(|s| !s.trim().is_empty())
    }
}

/// Uma cena do roteiro, com a decupagem (script breakdown) embutida.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct SceneBreakdown {
    #[serde(default)]
    pub cast: Vec<String>,
    #[serde(default)]
    pub props: Vec<String>,
    #[serde(default)]
    pub wardrobe: Vec<String>,
    #[serde(default)]
    pub makeup: Vec<String>,
    #[serde(default)]
    pub extras: Vec<String>,
    #[serde(default)]
    pub stunts: Vec<String>,
    #[serde(default)]
    pub vehicles: Vec<String>,
    #[serde(default)]
    pub animals: Vec<String>,
    #[serde(default)]
    pub sound: Vec<String>,
    #[serde(default)]
    pub equipment: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub done: bool,
}

impl SceneBreakdown {
    /// Algum elemento ou nota preenchido? (marca a cena como iniciada)
    pub fn has_content(&self) -> bool {
        self.done
            || !self.notes.trim().is_empty()
            || [
                &self.cast,
                &self.props,
                &self.wardrobe,
                &self.makeup,
                &self.extras,
                &self.stunts,
                &self.vehicles,
                &self.animals,
                &self.sound,
                &self.equipment,
            ]
            .iter()
            .any(|v| !v.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScriptScene {
    #[serde(default)]
    pub id: String,
    #[serde(default = "one_u32")]
    pub number: u32,
    /// Cabeçalho da cena: `INT. COZINHA - NOITE`.
    #[serde(default)]
    pub heading: String,
    #[serde(default)]
    pub int_ext: IntExt,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub day_night: DayNight,
    #[serde(default)]
    pub synopsis: String,
    /// Texto da cena (ação e diálogo, livre).
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub pages: f32,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub breakdown: SceneBreakdown,
}

impl ScriptScene {
    pub fn new(id: impl Into<String>, number: u32) -> ScriptScene {
        ScriptScene {
            id: id.into(),
            number: number.max(1),
            heading: String::new(),
            int_ext: IntExt::Int,
            location: String::new(),
            day_night: DayNight::Day,
            synopsis: String::new(),
            body: String::new(),
            pages: 0.0,
            notes: String::new(),
            breakdown: SceneBreakdown::default(),
        }
    }
}

/// Roteiro: página de roteiro (texto livre) e cenas estruturadas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct ScriptDoc {
    #[serde(default)]
    pub draft: String,
    #[serde(default)]
    pub author: String,
    /// Roteiro integral em texto livre (opcional; as cenas ficam abaixo).
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub scenes: Vec<ScriptScene>,
}

/// Uma linha do orçamento (budget detail).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct BudgetItem {
    #[serde(default)]
    pub id: String,
    /// Conta/grupo: acima da linha, produção, pós, outros…
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub qty: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub rate: f64,
    /// Duração em dias/semanas da linha (multiplica qty × rate).
    #[serde(default)]
    pub days: f64,
    /// Gasto real (actual).
    #[serde(default)]
    pub actual: f64,
    #[serde(default)]
    pub paid: bool,
    #[serde(default)]
    pub notes: String,
}

impl BudgetItem {
    /// Estimativa da linha: quantidade × dias × valor unitário.
    pub fn planned(&self) -> f64 {
        let q = if self.qty.is_finite() { self.qty.max(0.0) } else { 0.0 };
        let d = if self.days.is_finite() { self.days.max(0.0) } else { 0.0 };
        let r = if self.rate.is_finite() { self.rate.max(0.0) } else { 0.0 };
        q * d * r
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct BudgetDoc {
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub items: Vec<BudgetItem>,
    /// Reserva de contingência em porcentagem (0..=100).
    #[serde(default)]
    pub contingency_pct: f64,
    #[serde(default)]
    pub notes: String,
}

impl BudgetDoc {
    pub fn total_planned(&self) -> f64 {
        self.items.iter().map(BudgetItem::planned).sum()
    }
    pub fn total_actual(&self) -> f64 {
        self.items
            .iter()
            .map(|i| if i.actual.is_finite() { i.actual.max(0.0) } else { 0.0 })
            .sum()
    }
    pub fn contingency(&self) -> f64 {
        let pct = if self.contingency_pct.is_finite() {
            self.contingency_pct.clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.total_planned() * pct / 100.0
    }
    pub fn grand_total(&self) -> f64 {
        self.total_planned() + self.contingency()
    }
}

/// Um item da lista de equipamentos (equipment list).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct EquipmentItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default = "one_u32")]
    pub qty: u32,
    /// Próprio, alugado, fornecedor ou responsável.
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub rate: f64,
    #[serde(default)]
    pub days: f64,
    #[serde(default)]
    pub pickup: String,
    #[serde(default)]
    pub return_date: String,
    #[serde(default)]
    pub responsible: String,
    #[serde(default)]
    pub packed: bool,
    #[serde(default)]
    pub notes: String,
}

impl EquipmentItem {
    pub fn cost(&self) -> f64 {
        let r = if self.rate.is_finite() { self.rate.max(0.0) } else { 0.0 };
        let d = if self.days.is_finite() { self.days.max(0.0) } else { 0.0 };
        self.qty as f64 * d * r
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct EquipmentDoc {
    #[serde(default)]
    pub items: Vec<EquipmentItem>,
    #[serde(default)]
    pub notes: String,
}

/// Um quadro do storyboard vindo do Techne (ou desenhado no próprio filme).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct StoryboardFrame {
    #[serde(default)]
    pub id: String,
    #[serde(default = "one_u32")]
    pub scene: u32,
    #[serde(default = "one_u32")]
    pub number: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub shot_size: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub dialogue: String,
    #[serde(default)]
    pub camera: String,
    #[serde(default)]
    pub sound: String,
    #[serde(default)]
    pub duration_sec: f32,
    /// PNG renderizado do quadro, relativo à raiz do cofre.
    #[serde(default)]
    pub image: String,
    /// Caminho do `.storyboard` de origem no cofre.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub source_frame_id: String,
    /// Plano da lista de planos ligado a este quadro.
    #[serde(default)]
    pub shot_id: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct StoryboardDoc {
    #[serde(default)]
    pub project_name: String,
    /// Último `.storyboard` importado (caminho no cofre).
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub source_mtime: u64,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub frames: Vec<StoryboardFrame>,
}

/// Resultado de importar um `.storyboard` do Techne.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StoryboardImport {
    pub frames: usize,
    pub images: usize,
    pub source: String,
    pub folder: String,
}

/// Os doze documentos de produção (mais visão geral e fontes, que são apoio).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocKind {
    Script,
    Breakdown,
    Budget,
    Lookbook,
    Shots,
    Storyboard,
    Schedule,
    CallSheet,
    Equipment,
    Locations,
    Talent,
    Crew,
}

impl DocKind {
    pub const ALL: [DocKind; 12] = [
        DocKind::Script,
        DocKind::Breakdown,
        DocKind::Lookbook,
        DocKind::Budget,
        DocKind::Shots,
        DocKind::Storyboard,
        DocKind::Schedule,
        DocKind::Equipment,
        DocKind::Locations,
        DocKind::CallSheet,
        DocKind::Talent,
        DocKind::Crew,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DocKind::Script => "roteiro",
            DocKind::Breakdown => "decupagem",
            DocKind::Budget => "orçamento",
            DocKind::Lookbook => "referências",
            DocKind::Shots => "lista de planos",
            DocKind::Storyboard => "storyboard",
            DocKind::Schedule => "cronograma",
            DocKind::CallSheet => "call sheet",
            DocKind::Equipment => "equipamentos",
            DocKind::Locations => "locações & acordos",
            DocKind::Talent => "autorizações de imagem",
            DocKind::Crew => "memorandos de equipe",
        }
    }

    pub fn phase(self) -> &'static str {
        match self {
            DocKind::Script | DocKind::Breakdown | DocKind::Lookbook => "desenvolvimento",
            DocKind::Budget
            | DocKind::Shots
            | DocKind::Storyboard
            | DocKind::Schedule
            | DocKind::Equipment
            | DocKind::Locations => "pré-produção",
            DocKind::CallSheet => "produção",
            DocKind::Talent | DocKind::Crew => "elenco & jurídico",
        }
    }
}

/// Andamento derivado de um documento, para o índice lateral e o checklist.
#[derive(Clone, Debug, PartialEq)]
pub struct DocProgress {
    pub kind: DocKind,
    pub detail: String,
    pub filled: usize,
    pub total: usize,
    /// Documento com conteúdo suficiente para seguir no fluxo.
    pub ready: bool,
}

/// Um plano da lista de planos. A numeração (1A, 1B…) é derivada da cena e
/// da posição do plano dentro dela; não é gravada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    #[serde(default)]
    pub id: String,
    #[serde(default = "one_u32")]
    pub scene: u32,
    #[serde(default)]
    pub size: String,
    #[serde(default)]
    pub lens: String,
    #[serde(default)]
    pub movement: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sound: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub int_ext: IntExt,
    #[serde(default)]
    pub day_night: DayNight,
    /// Páginas em decimais (0.125 = 1/8 de página).
    #[serde(default)]
    pub pages: f32,
    /// Tempo estimado em minutos.
    #[serde(default)]
    pub minutes: f32,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub status: ShotStatus,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub notes: String,
}

impl Shot {
    pub fn new(id: impl Into<String>, scene: u32) -> Shot {
        Shot {
            id: id.into(),
            scene: scene.max(1),
            size: String::new(),
            lens: String::new(),
            movement: String::new(),
            description: String::new(),
            sound: String::new(),
            location: String::new(),
            int_ext: IntExt::Int,
            day_night: DayNight::Day,
            pages: 0.0,
            minutes: 0.0,
            priority: Priority::Normal,
            status: ShotStatus::Pending,
            reference: String::new(),
            notes: String::new(),
        }
    }

    pub fn pages_label(&self) -> String {
        pages_label(self.pages)
    }
}

/// Uma locação do scouting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilmLocation {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub coordinates: String,
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub cost: f64,
    #[serde(default)]
    pub permits: String,
    #[serde(default)]
    pub parking: String,
    #[serde(default)]
    pub power: String,
    #[serde(default)]
    pub light_window: String,
    #[serde(default)]
    pub noise: String,
    #[serde(default)]
    pub accessibility: String,
    #[serde(default)]
    pub notes: String,
    /// 0..=5
    #[serde(default)]
    pub rating: u8,
    #[serde(default)]
    pub status: LocationStatus,
    /// Caminhos do cofre ou URLs de referência.
    #[serde(default)]
    pub refs: Vec<String>,
    /// Acordo de uso da locação (location agreement).
    #[serde(default)]
    pub agreement: LocationAgreement,
}

impl FilmLocation {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> FilmLocation {
        FilmLocation {
            id: id.into(),
            name: name.into(),
            address: String::new(),
            coordinates: String::new(),
            contact: String::new(),
            cost: 0.0,
            permits: String::new(),
            parking: String::new(),
            power: String::new(),
            light_window: String::new(),
            noise: String::new(),
            accessibility: String::new(),
            notes: String::new(),
            rating: 0,
            status: LocationStatus::Candidate,
            refs: Vec::new(),
            agreement: LocationAgreement::default(),
        }
    }
}

/// Um cartão do moodboard/lookbook.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct LookCard {
    #[serde(default)]
    pub id: String,
    /// Legenda.
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub category: String,
    /// Fonte: URL, filme, referência textual ou caminho do cofre.
    #[serde(default)]
    pub source: String,
    /// Caminho de imagem do cofre associada (opcional).
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub note: String,
}

/// Direção visual do filme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Lookbook {
    #[serde(default)]
    pub direction: String,
    /// Cores em `#rrggbb`.
    #[serde(default)]
    pub palette: Vec<String>,
    #[serde(default)]
    pub cards: Vec<LookCard>,
}

/// Um dia de filmagem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShootDay {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// Data ISO `AAAA-MM-DD` (opcional).
    #[serde(default)]
    pub date: String,
    /// Horário de chamada (texto livre, ex.: `07:00`).
    #[serde(default)]
    pub call: String,
    #[serde(default)]
    pub location: String,
    /// Equipe/convocados.
    #[serde(default)]
    pub crew: Vec<String>,
    #[serde(default)]
    pub notes: String,
    /// Dados do call sheet desta diária.
    #[serde(default)]
    pub call_info: CallSheetInfo,
}

impl ShootDay {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> ShootDay {
        ShootDay {
            id: id.into(),
            label: label.into(),
            date: String::new(),
            call: String::new(),
            location: String::new(),
            crew: Vec::new(),
            notes: String::new(),
            call_info: CallSheetInfo::default(),
        }
    }
}

/// Um strip: liga um plano a um dia, na ordem do dia.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strip {
    pub shot_id: String,
    pub day_id: String,
    #[serde(default)]
    pub order: u32,
}

/// Carga de um dia de filmagem, derivada dos planos ligados a ele.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DayLoad {
    pub shots: usize,
    pub minutes: f32,
    pub pages: f32,
    pub over_eight: bool,
    pub over_ten: bool,
}

/// Um link extra de pesquisa do projeto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct ResearchLink {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub note: String,
}

/// Pesquisa do projeto: links extras (o catálogo dos sete sites é embutido).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Research {
    #[serde(default)]
    pub links: Vec<ResearchLink>,
}

/// Um dos sete sites recomendados para cineastas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub what_for: &'static str,
    pub category: &'static str,
}

/// Catálogo embutido dos sete sites do vídeo 2.
pub const SOURCES: &[Source] = &[
    Source {
        id: "studiobinder",
        name: "StudioBinder",
        url: "https://www.studiobinder.com/",
        what_for: "lista de planos, stripboard, call sheets e cronograma de produção",
        category: "pré-produção",
    },
    Source {
        id: "shotdeck",
        name: "ShotDeck",
        url: "https://shotdeck.com/",
        what_for:
            "referências visuais de cenas de filmes, filtráveis por luz, lente, enquadramento e cor",
        category: "referência visual",
    },
    Source {
        id: "imdb",
        name: "IMDb",
        url: "https://www.imdb.com/",
        what_for: "equipe, elenco, filmografias e dados de produção para pesquisa",
        category: "indústria",
    },
    Source {
        id: "blacklist",
        name: "The Black List",
        url: "https://blcklst.com/",
        what_for: "roteiros avaliados, lista anual e oportunidades da indústria",
        category: "roteiro e indústria",
    },
    Source {
        id: "filmfreeway",
        name: "FilmFreeway",
        url: "https://filmfreeway.com/",
        what_for: "inscrições, prazos e regulamentos de festivais de cinema",
        category: "festivais",
    },
    Source {
        id: "nofilmschool",
        name: "No Film School",
        url: "https://nofilmschool.com/",
        what_for: "notícias, guias práticos e técnicas de produção",
        category: "notícias",
    },
    Source {
        id: "filmmaker",
        name: "Filmmaker Magazine",
        url: "https://filmmakermagazine.com/",
        what_for: "reportagens sobre cinema independente, festivais e ofício",
        category: "notícias",
    },
];

/// Filtro da lista de planos.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShotFilter {
    pub scene: Option<u32>,
    pub status: Option<ShotStatus>,
    pub int_ext: Option<IntExt>,
    pub day_night: Option<DayNight>,
    pub location: Option<String>,
    pub query: String,
}

/// Totais da lista de planos.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShotTotals {
    pub count: usize,
    pub scenes: usize,
    pub minutes: f32,
    pub pages: f32,
    pub pending: usize,
    pub ready: usize,
    pub filmed: usize,
    pub cut: usize,
}

/// Projeto de filme completo, serializado em `Filme/<slug>/filme.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilmProject {
    #[serde(default = "default_schema")]
    pub schema: u32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub logline: String,
    #[serde(default)]
    pub genre: String,
    /// Formato de captura/exibição (ex.: `digital 4K · 24 fps`).
    #[serde(default)]
    pub format: String,
    /// Aspecto (ex.: `2.39:1`).
    #[serde(default)]
    pub aspect: String,
    /// Duração alvo em minutos.
    #[serde(default)]
    pub target_runtime_min: u32,
    #[serde(default)]
    pub status: FilmStatus,
    #[serde(default)]
    pub crew: Vec<CrewMember>,
    #[serde(default)]
    pub budget: f64,
    #[serde(default)]
    pub budget_notes: String,
    /// Datas ISO `AAAA-MM-DD` (opcionais).
    #[serde(default)]
    pub start_date: String,
    #[serde(default)]
    pub shoot_start: String,
    #[serde(default)]
    pub shoot_end: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub shots: Vec<Shot>,
    #[serde(default)]
    pub locations: Vec<FilmLocation>,
    #[serde(default)]
    pub look: Lookbook,
    #[serde(default)]
    pub days: Vec<ShootDay>,
    #[serde(default)]
    pub strips: Vec<Strip>,
    #[serde(default)]
    pub research: Research,
    /// Roteiro e cenas (a decupagem fica em cada cena).
    #[serde(default)]
    pub script: ScriptDoc,
    /// Orçamento detalhado (a ficha guarda o teto em `budget`).
    #[serde(default)]
    pub budget_doc: BudgetDoc,
    #[serde(default)]
    pub equipment: EquipmentDoc,
    #[serde(default)]
    pub cast: Vec<CastMember>,
    #[serde(default)]
    pub storyboard: StoryboardDoc,
}

impl FilmProject {
    pub fn new(title: &str) -> FilmProject {
        let title = title.trim();
        let title = if title.is_empty() {
            "Novo filme"
        } else {
            title
        };
        let id = sanitize_slug(title);
        FilmProject {
            schema: SCHEMA,
            id,
            title: title.to_string(),
            logline: String::new(),
            genre: String::new(),
            format: String::new(),
            aspect: String::new(),
            target_runtime_min: 0,
            status: FilmStatus::Development,
            crew: Vec::new(),
            budget: 0.0,
            budget_notes: String::new(),
            start_date: String::new(),
            shoot_start: String::new(),
            shoot_end: String::new(),
            notes: String::new(),
            shots: Vec::new(),
            locations: Vec::new(),
            look: Lookbook::default(),
            days: Vec::new(),
            strips: Vec::new(),
            research: Research::default(),
            script: ScriptDoc::default(),
            budget_doc: BudgetDoc {
                currency: "R$".into(),
                ..BudgetDoc::default()
            },
            equipment: EquipmentDoc::default(),
            cast: Vec::new(),
            storyboard: StoryboardDoc::default(),
        }
    }

    /// Resumo para o seletor de projetos.
    pub fn summary(&self) -> FilmSummary {
        FilmSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            status: self.status,
            shots: self.shots.len(),
            days: self.days.len(),
            progress: (self.checklist_progress() * 100.0).round() as u32,
        }
    }

    /// Corrige dados vindos de arquivo ou edição: ids vazios/repetidos,
    /// valores não finitos ou fora da faixa, strips órfãos. Nunca remove
    /// planos, locações ou dias; só descarta strips sem plano ou dia.
    pub fn sanitize(&mut self) {
        self.schema = if self.schema == 0 {
            SCHEMA
        } else {
            self.schema
        };
        self.title = self.title.trim().to_string();
        if self.title.is_empty() {
            self.title = "Sem título".into();
        }
        let raw_id = self.id.trim().to_string();
        self.id = if valid_slug(&raw_id) {
            raw_id
        } else if raw_id.is_empty() {
            sanitize_slug(&self.title)
        } else {
            sanitize_slug(&raw_id)
        };
        self.budget = clean_f64(self.budget);
        self.target_runtime_min = self.target_runtime_min.min(100_000);

        // planos
        let all: BTreeSet<String> = self
            .shots
            .iter()
            .map(|s| s.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        let mut shot_map: HashMap<String, String> = HashMap::new();
        for shot in &mut self.shots {
            shot.scene = shot.scene.max(1);
            shot.pages = clean_f32(shot.pages);
            shot.minutes = clean_f32(shot.minutes);
            let orig = shot.id.clone();
            let id = orig.trim().to_string();
            let new_id = if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("s{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("s{next}");
                }
                next += 1;
                used.insert(cand.clone());
                cand
            } else {
                id
            };
            shot.id = new_id.clone();
            shot_map.entry(orig.clone()).or_insert_with(|| new_id.clone());
            shot_map.entry(orig.trim().to_string()).or_insert(new_id);
        }

        // locações
        let all: BTreeSet<String> = self
            .locations
            .iter()
            .map(|l| l.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for loc in &mut self.locations {
            loc.cost = clean_f64(loc.cost);
            loc.rating = loc.rating.min(5);
            let id = loc.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("l{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("l{next}");
                }
                next += 1;
                used.insert(cand.clone());
                loc.id = cand;
            } else {
                loc.id = id;
            }
            loc.refs = loc
                .refs
                .iter()
                .map(|r| r.trim().to_string())
                .filter(|r| !r.is_empty())
                .collect();
        }

        // lookbook
        self.look.palette = self
            .look
            .palette
            .iter()
            .filter_map(|c| normalize_hex(c))
            .collect();
        let all: BTreeSet<String> = self
            .look
            .cards
            .iter()
            .map(|c| c.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for card in &mut self.look.cards {
            let id = card.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("c{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("c{next}");
                }
                next += 1;
                used.insert(cand.clone());
                card.id = cand;
            } else {
                card.id = id;
            }
        }

        // diárias
        let all: BTreeSet<String> = self
            .days
            .iter()
            .map(|d| d.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        let mut day_map: HashMap<String, String> = HashMap::new();
        let mut seen_labels: BTreeSet<String> = BTreeSet::new();
        for (i, day) in self.days.iter_mut().enumerate() {
            let orig = day.id.clone();
            let id = orig.trim().to_string();
            let new_id = if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("d{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("d{next}");
                }
                next += 1;
                used.insert(cand.clone());
                cand
            } else {
                id
            };
            day.id = new_id.clone();
            day_map.entry(orig.clone()).or_insert_with(|| new_id.clone());
            day_map.entry(orig.trim().to_string()).or_insert(new_id);
            day.label = day.label.trim().to_string();
            if day.label.is_empty() {
                day.label = format!("Dia {}", i + 1);
            }
            let base_label = day.label.clone();
            let mut label = base_label.clone();
            let mut k = 2usize;
            while !seen_labels.insert(fold(&label)) {
                label = format!("{base_label} ({k})");
                k += 1;
            }
            day.label = label;
            day.crew = day
                .crew
                .iter()
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
        }

        // strips: só pares válidos, um strip por plano; os ids são remapeados
        // quando o sanitize apara espaços ou resolve duplicatas.
        let shot_ids: BTreeSet<String> = self.shots.iter().map(|s| s.id.clone()).collect();
        let day_ids: BTreeSet<String> = self.days.iter().map(|d| d.id.clone()).collect();
        let mut seen_shots: BTreeSet<String> = BTreeSet::new();
        self.strips.retain_mut(|s| {
            let raw_shot = s.shot_id.clone();
            let raw_day = s.day_id.clone();
            s.shot_id = shot_map
                .get(&raw_shot)
                .or_else(|| shot_map.get(raw_shot.trim()))
                .cloned()
                .unwrap_or_else(|| raw_shot.trim().to_string());
            s.day_id = day_map
                .get(&raw_day)
                .or_else(|| day_map.get(raw_day.trim()))
                .cloned()
                .unwrap_or_else(|| raw_day.trim().to_string());
            shot_ids.contains(&s.shot_id)
                && day_ids.contains(&s.day_id)
                && seen_shots.insert(s.shot_id.clone())
        });
        self.normalize_strip_orders();

        // links
        let all: BTreeSet<String> = self
            .research
            .links
            .iter()
            .map(|l| l.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for link in &mut self.research.links {
            let id = link.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("k{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("k{next}");
                }
                next += 1;
                used.insert(cand.clone());
                link.id = cand;
            } else {
                link.id = id;
            }
            link.title = link.title.trim().to_string();
            link.url = link.url.trim().to_string();
        }

        // equipe: ids estáveis para os memorandos (crew deal memos)
        let all: BTreeSet<String> = self
            .crew
            .iter()
            .map(|m| m.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for member in &mut self.crew {
            let id = member.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("m{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("m{next}");
                }
                next += 1;
                used.insert(cand.clone());
                member.id = cand;
            } else {
                member.id = id;
            }
            member.name = member.name.trim().to_string();
            member.role = member.role.trim().to_string();
            member.contact = member.contact.trim().to_string();
            member.rate = clean_f64(member.rate);
            member.start_date = member.start_date.trim().to_string();
            member.end_date = member.end_date.trim().to_string();
            member.signed_date = member.signed_date.trim().to_string();
            member.duties = member.duties.trim().to_string();
            member.credit = member.credit.trim().to_string();
            member.kit = member.kit.trim().to_string();
            member.notes = member.notes.trim().to_string();
        }

        // roteiro e decupagem por cena
        let all: BTreeSet<String> = self
            .script
            .scenes
            .iter()
            .map(|s| s.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for (i, scene) in self.script.scenes.iter_mut().enumerate() {
            let id = scene.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("sc{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("sc{next}");
                }
                next += 1;
                used.insert(cand.clone());
                scene.id = cand;
            } else {
                scene.id = id;
            }
            if scene.number == 0 {
                scene.number = (i + 1) as u32;
            }
            scene.heading = scene.heading.trim().to_string();
            scene.location = scene.location.trim().to_string();
            scene.synopsis = scene.synopsis.trim().to_string();
            scene.notes = scene.notes.trim().to_string();
            scene.pages = clean_f32(scene.pages);
            let b = &mut scene.breakdown;
            b.cast = dedup_trim(&b.cast);
            b.props = dedup_trim(&b.props);
            b.wardrobe = dedup_trim(&b.wardrobe);
            b.makeup = dedup_trim(&b.makeup);
            b.extras = dedup_trim(&b.extras);
            b.stunts = dedup_trim(&b.stunts);
            b.vehicles = dedup_trim(&b.vehicles);
            b.animals = dedup_trim(&b.animals);
            b.sound = dedup_trim(&b.sound);
            b.equipment = dedup_trim(&b.equipment);
            b.notes = b.notes.trim().to_string();
        }
        self.script.draft = self.script.draft.trim().to_string();
        self.script.author = self.script.author.trim().to_string();
        self.script.text = self.script.text.trim().to_string();

        // orçamento
        self.budget_doc.currency = self.budget_doc.currency.trim().to_string();
        if self.budget_doc.currency.is_empty() {
            self.budget_doc.currency = "R$".into();
        }
        self.budget_doc.contingency_pct = if self.budget_doc.contingency_pct.is_finite() {
            self.budget_doc.contingency_pct.clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.budget_doc.notes = self.budget_doc.notes.trim().to_string();
        let all: BTreeSet<String> = self
            .budget_doc
            .items
            .iter()
            .map(|i| i.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for item in &mut self.budget_doc.items {
            let id = item.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("b{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("b{next}");
                }
                next += 1;
                used.insert(cand.clone());
                item.id = cand;
            } else {
                item.id = id;
            }
            item.category = item.category.trim().to_string();
            item.description = item.description.trim().to_string();
            item.unit = item.unit.trim().to_string();
            item.notes = item.notes.trim().to_string();
            item.qty = clean_f64(item.qty);
            item.rate = clean_f64(item.rate);
            item.days = clean_f64(item.days);
            item.actual = clean_f64(item.actual);
        }

        // equipamentos
        self.equipment.notes = self.equipment.notes.trim().to_string();
        let all: BTreeSet<String> = self
            .equipment
            .items
            .iter()
            .map(|i| i.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for item in &mut self.equipment.items {
            let id = item.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("e{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("e{next}");
                }
                next += 1;
                used.insert(cand.clone());
                item.id = cand;
            } else {
                item.id = id;
            }
            item.name = item.name.trim().to_string();
            item.category = item.category.trim().to_string();
            item.owner = item.owner.trim().to_string();
            item.pickup = item.pickup.trim().to_string();
            item.return_date = item.return_date.trim().to_string();
            item.responsible = item.responsible.trim().to_string();
            item.notes = item.notes.trim().to_string();
            item.qty = item.qty.min(1_000_000);
            item.rate = clean_f64(item.rate);
            item.days = clean_f64(item.days);
        }

        // elenco e autorizações
        let scene_nums: BTreeSet<u32> = self
            .script
            .scenes
            .iter()
            .map(|s| s.number)
            .chain(self.shots.iter().map(|s| s.scene))
            .collect();
        let day_ids: BTreeSet<String> = self.days.iter().map(|d| d.id.clone()).collect();
        let all: BTreeSet<String> = self
            .cast
            .iter()
            .map(|c| c.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for member in &mut self.cast {
            let id = member.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("a{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("a{next}");
                }
                next += 1;
                used.insert(cand.clone());
                member.id = cand;
            } else {
                member.id = id;
            }
            member.name = member.name.trim().to_string();
            member.character = member.character.trim().to_string();
            member.contact = member.contact.trim().to_string();
            member.agent = member.agent.trim().to_string();
            member.fee = clean_f64(member.fee);
            member.guardian = member.guardian.trim().to_string();
            member.release_date = member.release_date.trim().to_string();
            member.terms = member.terms.trim().to_string();
            member.notes = member.notes.trim().to_string();
            member.scenes.sort_unstable();
            member.scenes.dedup();
            if !scene_nums.is_empty() {
                member.scenes.retain(|n| scene_nums.contains(n));
            }
            member.days = member
                .days
                .iter()
                .filter_map(|d| {
                    day_map
                        .get(d)
                        .or_else(|| day_map.get(d.trim()))
                        .cloned()
                        .or_else(|| {
                            let t = d.trim().to_string();
                            day_ids.contains(&t).then_some(t)
                        })
                })
                .collect();
            member.days.sort();
            member.days.dedup();
        }

        // call sheet (diárias)
        for day in &mut self.days {
            let c = &mut day.call_info;
            for field in [
                &mut c.version,
                &mut c.shooting_call,
                &mut c.lunch,
                &mut c.wrap,
                &mut c.weather,
                &mut c.sunrise,
                &mut c.sunset,
                &mut c.hospital_name,
                &mut c.hospital_address,
                &mut c.hospital_phone,
                &mut c.emergency,
                &mut c.parking,
                &mut c.basecamp,
                &mut c.safety,
                &mut c.contacts,
                &mut c.notes,
            ] {
                *field = field.trim().to_string();
            }
        }

        // acordos de locação
        for loc in &mut self.locations {
            let a = &mut loc.agreement;
            a.owner = a.owner.trim().to_string();
            a.start_date = a.start_date.trim().to_string();
            a.end_date = a.end_date.trim().to_string();
            a.hours = a.hours.trim().to_string();
            a.areas = a.areas.trim().to_string();
            a.restrictions = a.restrictions.trim().to_string();
            a.insurance = a.insurance.trim().to_string();
            a.restoration = a.restoration.trim().to_string();
            a.signage = a.signage.trim().to_string();
            a.terms = a.terms.trim().to_string();
            a.signed_date = a.signed_date.trim().to_string();
            a.fee = clean_f64(a.fee);
            a.deposit = clean_f64(a.deposit);
        }

        // storyboard
        let shot_ids: BTreeSet<String> = self.shots.iter().map(|s| s.id.clone()).collect();
        self.storyboard.project_name = self.storyboard.project_name.trim().to_string();
        self.storyboard.source = self.storyboard.source.trim().to_string();
        self.storyboard.updated = self.storyboard.updated.trim().to_string();
        let all: BTreeSet<String> = self
            .storyboard
            .frames
            .iter()
            .map(|f| f.id.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut next = 1usize;
        for (i, frame) in self.storyboard.frames.iter_mut().enumerate() {
            let id = frame.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("sb{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("sb{next}");
                }
                next += 1;
                used.insert(cand.clone());
                frame.id = cand;
            } else {
                frame.id = id;
            }
            frame.scene = frame.scene.max(1);
            if frame.number == 0 {
                frame.number = (i + 1) as u32;
            }
            frame.name = frame.name.trim().to_string();
            frame.shot_size = frame.shot_size.trim().to_string();
            frame.description = frame.description.trim().to_string();
            frame.dialogue = frame.dialogue.trim().to_string();
            frame.camera = frame.camera.trim().to_string();
            frame.sound = frame.sound.trim().to_string();
            frame.notes = frame.notes.trim().to_string();
            frame.duration_sec = clean_f32(frame.duration_sec);
            frame.image = frame.image.trim().to_string();
            if !safe_rel_path(&frame.image) {
                frame.image.clear();
            }
            frame.source = frame.source.trim().to_string();
            if !safe_rel_path(&frame.source) {
                frame.source.clear();
            }
            frame.source_frame_id = frame.source_frame_id.trim().to_string();
            let raw_shot = frame.shot_id.clone();
            frame.shot_id = shot_map
                .get(&raw_shot)
                .or_else(|| shot_map.get(raw_shot.trim()))
                .cloned()
                .unwrap_or_else(|| raw_shot.trim().to_string());
            if !frame.shot_id.is_empty() && !shot_ids.contains(&frame.shot_id) {
                frame.shot_id.clear();
            }
        }
    }

    // ── persistência ───────────────────────────────────────────────────────

    pub fn rel_path(&self) -> Result<String, String> {
        project_rel(&self.id)
    }

    /// JSON versionado, determinístico (clone saneado; nunca falha).
    pub fn to_json(&self) -> String {
        let mut copy = self.clone();
        copy.sanitize();
        serde_json::to_string_pretty(&copy).unwrap_or_else(|_| "{}".into())
    }

    /// Lê um projeto de JSON. Arquivo corrompido ou versão futura vira `Err`.
    pub fn from_json(text: &str) -> Result<FilmProject, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("JSON inválido: {e}"))?;
        let schema = value
            .get("schema")
            .and_then(|v| v.as_u64())
            .unwrap_or(SCHEMA as u64);
        if schema > SCHEMA as u64 {
            return Err(format!(
                "versão do arquivo ({schema}) é mais nova que a suportada ({SCHEMA})"
            ));
        }
        let mut project: FilmProject =
            serde_json::from_value(value).map_err(|e| format!("campos inválidos: {e}"))?;
        project.schema = SCHEMA;
        project.sanitize();
        Ok(project)
    }

    /// Grava no cofre com `write_atomic`, dentro de `Filme/<slug>/filme.json`.
    /// Devolve o caminho relativo do arquivo.
    pub fn save(&self, root: &Path) -> Result<String, String> {
        let mut copy = self.clone();
        copy.sanitize();
        let rel = project_rel(&copy.id)?;
        let abs = root.join(&rel);
        let json = copy.to_json();
        crate::vault::write_atomic(&abs, &json).map_err(|e| e.to_string())?;
        Ok(rel)
    }

    /// Carrega um filme pelo slug; o slug precisa ser válido.
    pub fn load(root: &Path, slug: &str) -> Result<FilmProject, String> {
        let rel = project_rel(slug)?;
        let text = fs::read_to_string(root.join(&rel))
            .map_err(|e| format!("não foi possível ler {rel}: {e}"))?;
        let mut project = FilmProject::from_json(&text).map_err(|e| format!("{rel}: {e}"))?;
        // a pasta é a identidade no disco
        project.id = slug.to_string();
        Ok(project)
    }

    /// Lista os filmes do cofre, cada um com o id da sua pasta.
    pub fn list(root: &Path) -> Vec<FilmProject> {
        Self::scan(root).0
    }

    /// Lista os filmes e devolve os erros dos arquivos/pastas ilegíveis sem
    /// interromper os demais (arquivo corrompido não derruba a lista).
    pub fn scan(root: &Path) -> (Vec<FilmProject>, Vec<String>) {
        let dir = root.join(FOLDER);
        let mut projects = Vec::new();
        let mut errors = Vec::new();
        let Ok(rd) = fs::read_dir(&dir) else {
            return (projects, errors);
        };
        let mut entries: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if !valid_slug(&name) {
                errors.push(format!("{FOLDER}/{name}: nome de pasta inválido."));
                continue;
            }
            let file = entry.path().join(FILE_NAME);
            if !file.is_file() {
                continue;
            }
            match fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|t| FilmProject::from_json(&t))
            {
                Ok(mut p) => {
                    p.id = name;
                    projects.push(p);
                }
                Err(e) => errors.push(format!("{FOLDER}/{name}/{FILE_NAME}: {e}")),
            }
        }
        projects.sort_by(|a, b| fold(&a.title).cmp(&fold(&b.title)).then(a.id.cmp(&b.id)));
        (projects, errors)
    }

    /// Copia o filme para um slug novo no cofre. Sem título novo, usa
    /// "Título (cópia)"; o slug ganha sufixo numérico se já existir.
    pub fn duplicate(&self, root: &Path, new_title: Option<&str>) -> Result<FilmProject, String> {
        let title = new_title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} (cópia)", self.title));
        let base = sanitize_slug(&title);
        let film_dir = root.join(FOLDER);
        let mut id = base.clone();
        let mut n = 2u32;
        while film_dir.join(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        let mut copy = self.clone();
        copy.title = title;
        copy.id = id;
        copy.sanitize();
        // A cópia leva a própria pasta de imagens do storyboard: apagar ou
        // reimportar o filme original não pode quebrar os quadros da cópia.
        let old_slug = if valid_slug(&self.id) {
            self.id.clone()
        } else {
            sanitize_slug(&self.id)
        };
        let old_prefix = format!("{FOLDER}/{old_slug}/storyboard/");
        let new_prefix = format!("{FOLDER}/{}/storyboard/", copy.id);
        let src_dir = root.join(format!("{FOLDER}/{old_slug}/storyboard"));
        if src_dir.is_dir() && !copy.storyboard.frames.is_empty() {
            let dst_dir = root.join(format!("{FOLDER}/{}/storyboard", copy.id));
            fs::create_dir_all(&dst_dir).map_err(|e| {
                format!("não foi possível criar a pasta de storyboard da cópia: {e}")
            })?;
            for frame in &mut copy.storyboard.frames {
                if let Some(rest) = frame.image.strip_prefix(&old_prefix) {
                    if safe_rel_path(rest) {
                        let src = src_dir.join(rest);
                        if src.is_file() {
                            let dst = dst_dir.join(rest);
                            if let Some(parent) = dst.parent() {
                                fs::create_dir_all(parent).map_err(|e| {
                                    format!("não foi possível criar a subpasta de imagens: {e}")
                                })?;
                            }
                            fs::copy(&src, &dst).map_err(|e| {
                                format!("não foi possível copiar a imagem {rest}: {e}")
                            })?;
                            frame.image = format!("{new_prefix}{rest}");
                        }
                    }
                }
            }
        }
        copy.save(root)?;
        Ok(copy)
    }

    /// Apaga a pasta do filme; só aceita slug válido e nunca sai de `Filme/`.
    pub fn delete(root: &Path, slug: &str) -> Result<(), String> {
        if !valid_slug(slug) {
            return Err(format!("slug inválido: {slug:?}"));
        }
        let film_dir = root.join(FOLDER);
        let dir = film_dir.join(slug);
        if !dir.starts_with(&film_dir) {
            return Err("caminho fora do cofre".into());
        }
        if !dir.is_dir() || !dir.join(FILE_NAME).is_file() {
            return Err(format!("filme não encontrado: {slug}"));
        }
        fs::remove_dir_all(&dir).map_err(|e| format!("não foi possível apagar {slug}: {e}"))
    }

    /// Grava uma exportação em `Filme/<slug>/exports/<arquivo>` e devolve o
    /// caminho relativo. O nome do arquivo é sanitizado (sem separadores).
    pub fn write_export(
        &self,
        root: &Path,
        file_name: &str,
        content: &str,
    ) -> Result<String, String> {
        let slug = if valid_slug(&self.id) {
            self.id.clone()
        } else {
            sanitize_slug(&self.id)
        };
        let rel = project_rel(&slug)?;
        let dir = rel.rsplit_once('/').map(|(d, _)| d).unwrap_or(FOLDER);
        let name = sanitize_file_name(file_name);
        let rel = format!("{dir}/{EXPORTS}/{name}");
        crate::vault::write_atomic(&root.join(&rel), content).map_err(|e| e.to_string())?;
        Ok(rel)
    }

    fn normalize_strip_orders(&mut self) {
        let day_ids: Vec<String> = self.days.iter().map(|d| d.id.clone()).collect();
        for day in day_ids {
            let mut idxs: Vec<usize> = self
                .strips
                .iter()
                .enumerate()
                .filter(|(_, s)| s.day_id == day)
                .map(|(i, _)| i)
                .collect();
            idxs.sort_by_key(|&i| (self.strips[i].order, i));
            for (pos, idx) in idxs.into_iter().enumerate() {
                self.strips[idx].order = pos as u32;
            }
        }
        // strips de dias inexistentes não devem sobrar
        let valid_days: BTreeSet<String> = self.days.iter().map(|d| d.id.clone()).collect();
        self.strips.retain(|s| valid_days.contains(&s.day_id));
    }

    // ── lista de planos ────────────────────────────────────────────────────

    pub fn shot(&self, id: &str) -> Option<&Shot> {
        self.shots.iter().find(|s| s.id == id)
    }

    pub fn shot_mut(&mut self, id: &str) -> Option<&mut Shot> {
        self.shots.iter_mut().find(|s| s.id == id)
    }

    pub fn next_scene_number(&self) -> u32 {
        self.shots
            .iter()
            .map(|s| s.scene)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1)
    }

    pub fn scene_numbers(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.shots.iter().map(|s| s.scene).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Cenas em ordem crescente, com os planos de cada uma na ordem atual.
    pub fn grouped_shots(&self) -> Vec<(u32, Vec<&Shot>)> {
        self.scene_numbers()
            .into_iter()
            .map(|scene| {
                (
                    scene,
                    self.shots.iter().filter(|s| s.scene == scene).collect(),
                )
            })
            .collect()
    }

    /// Planos em ordem estável: cena crescente, ordem atual dentro da cena.
    pub fn ordered_shots(&self) -> Vec<&Shot> {
        self.grouped_shots()
            .into_iter()
            .flat_map(|(_, shots)| shots)
            .collect()
    }

    /// Numeração derivada `1A`, `1B`, `2A`… (cena + letra da posição na cena).
    pub fn shot_label(&self, id: &str) -> String {
        let Some(shot) = self.shot(id) else {
            return String::new();
        };
        let pos = self
            .shots
            .iter()
            .filter(|s| s.scene == shot.scene)
            .position(|s| s.id == id)
            .unwrap_or(0);
        format!("{}{}", shot.scene, shot_letters(pos))
    }

    /// Adiciona um plano vazio na cena (garante pelo menos 1) e devolve o id.
    pub fn add_shot(&mut self, scene: u32) -> String {
        let scene = scene.max(1);
        let all: BTreeSet<String> = self.shots.iter().map(|s| s.id.clone()).collect();
        let id = unique_id("s", &all, &BTreeSet::new());
        let shot = Shot::new(id.clone(), scene);
        let pos = self
            .shots
            .iter()
            .rposition(|s| s.scene <= scene)
            .map(|i| i + 1)
            .unwrap_or(0);
        self.shots.insert(pos, shot);
        id
    }

    /// Remove o plano (e o strip dele, se houver); os demais renumeram sozinhos.
    pub fn remove_shot(&mut self, id: &str) -> Option<Shot> {
        let idx = self.shots.iter().position(|s| s.id == id)?;
        let shot = self.shots.remove(idx);
        self.strips.retain(|s| s.shot_id != id);
        self.normalize_strip_orders();
        Some(shot)
    }

    /// Move um plano para outra cena, opcionalmente numa posição (0…n).
    /// A posição `None` acrescenta ao fim da cena. Nunca perde os dados nem
    /// o strip (o vínculo é pelo id do plano).
    pub fn move_shot_to_scene(&mut self, id: &str, scene: u32, position: Option<usize>) -> bool {
        let scene = scene.max(1);
        let Some(idx) = self.shots.iter().position(|s| s.id == id) else {
            return false;
        };
        let mut shot = self.shots.remove(idx);
        shot.scene = scene;
        let target: Vec<usize> = self
            .shots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.scene == scene)
            .map(|(i, _)| i)
            .collect();
        let insert_at = match (position, target.last()) {
            (Some(p), Some(_)) if p < target.len() => target[p],
            (Some(_), Some(&last)) => last + 1,
            (None, Some(&last)) => last + 1,
            (_, None) => self
                .shots
                .iter()
                .position(|s| s.scene > scene)
                .unwrap_or(self.shots.len()),
        };
        self.shots.insert(insert_at, shot);
        true
    }

    /// Move o plano `delta` posições dentro da mesma cena (ordem estável).
    pub fn reorder_shot(&mut self, id: &str, delta: i32) -> bool {
        let Some(idx) = self.shots.iter().position(|s| s.id == id) else {
            return false;
        };
        let scene = self.shots[idx].scene;
        let indices: Vec<usize> = self
            .shots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.scene == scene)
            .map(|(i, _)| i)
            .collect();
        let Some(cur) = indices.iter().position(|&i| i == idx) else {
            return false;
        };
        let next = cur as i32 + delta;
        if next < 0 || next >= indices.len() as i32 {
            return false;
        }
        let dest = indices[next as usize];
        let shot = self.shots.remove(idx);
        self.shots.insert(dest, shot);
        true
    }

    /// Filtra planos (cena, status, INT/EXT, DIA/NOITE, locação e busca),
    /// mantendo a ordem estável de cena e posição.
    pub fn filter_shots<'a>(&'a self, filter: &ShotFilter) -> Vec<&'a Shot> {
        let q = fold(&filter.query);
        let loc = filter.location.as_ref().map(|l| fold(l));
        let mut out = Vec::new();
        for (scene, group) in self.grouped_shots() {
            if filter.scene.is_some_and(|s| s != scene) {
                continue;
            }
            for shot in group {
                if filter.status.is_some_and(|st| shot.status != st) {
                    continue;
                }
                if filter.int_ext.is_some_and(|ie| shot.int_ext != ie) {
                    continue;
                }
                if filter.day_night.is_some_and(|dn| shot.day_night != dn) {
                    continue;
                }
                if let Some(l) = &loc {
                    if fold(&shot.location) != *l {
                        continue;
                    }
                }
                if !q.is_empty() {
                    let hay = fold(&format!(
                        "{} {} {} {} {} {} {} {}",
                        self.shot_label(&shot.id),
                        shot.description,
                        shot.sound,
                        shot.location,
                        shot.size,
                        shot.lens,
                        shot.movement,
                        shot.notes
                    ));
                    if !hay.contains(&q) {
                        continue;
                    }
                }
                out.push(shot);
            }
        }
        out
    }

    pub fn shot_totals(&self) -> ShotTotals {
        let mut t = ShotTotals {
            count: self.shots.len(),
            scenes: self.scene_numbers().len(),
            ..ShotTotals::default()
        };
        for s in &self.shots {
            t.minutes += s.minutes.max(0.0);
            t.pages += s.pages.max(0.0);
            match s.status {
                ShotStatus::Pending => t.pending += 1,
                ShotStatus::Ready => t.ready += 1,
                ShotStatus::Filmed => t.filmed += 1,
                ShotStatus::Cut => t.cut += 1,
            }
        }
        t
    }

    // ── locações ───────────────────────────────────────────────────────────

    pub fn location(&self, id: &str) -> Option<&FilmLocation> {
        self.locations.iter().find(|l| l.id == id)
    }

    pub fn location_mut(&mut self, id: &str) -> Option<&mut FilmLocation> {
        self.locations.iter_mut().find(|l| l.id == id)
    }

    pub fn add_location(&mut self, name: &str) -> String {
        let all: BTreeSet<String> = self.locations.iter().map(|l| l.id.clone()).collect();
        let id = unique_id("l", &all, &BTreeSet::new());
        let name = name.trim();
        let name = if name.is_empty() {
            "Nova locação"
        } else {
            name
        };
        self.locations.push(FilmLocation::new(id.clone(), name));
        id
    }

    pub fn remove_location(&mut self, id: &str) -> Option<FilmLocation> {
        let idx = self.locations.iter().position(|l| l.id == id)?;
        Some(self.locations.remove(idx))
    }

    /// Locações ordenadas para comparação; empate desempata por nome.
    pub fn sorted_locations(&self, sort: LocationSort) -> Vec<&FilmLocation> {
        let mut out: Vec<&FilmLocation> = self.locations.iter().collect();
        out.sort_by(|a, b| {
            let by_name = fold(&a.name).cmp(&fold(&b.name)).then(a.id.cmp(&b.id));
            match sort {
                LocationSort::Rating => b
                    .rating
                    .cmp(&a.rating)
                    .then(a.cost.total_cmp(&b.cost))
                    .then(by_name),
                LocationSort::Cost => a
                    .cost
                    .total_cmp(&b.cost)
                    .then(b.rating.cmp(&a.rating))
                    .then(by_name),
                LocationSort::Name => by_name,
            }
        });
        out
    }

    // ── visão / referências ────────────────────────────────────────────────

    /// Adiciona uma cor normalizada; recusa inválida ou repetida.
    pub fn add_swatch(&mut self, hex: &str) -> Option<String> {
        let c = normalize_hex(hex)?;
        if self.look.palette.iter().any(|x| x == &c) {
            return None;
        }
        self.look.palette.push(c.clone());
        Some(c)
    }

    pub fn remove_swatch(&mut self, index: usize) -> bool {
        if index < self.look.palette.len() {
            self.look.palette.remove(index);
            true
        } else {
            false
        }
    }

    pub fn add_card(&mut self) -> String {
        let all: BTreeSet<String> = self.look.cards.iter().map(|c| c.id.clone()).collect();
        let id = unique_id("c", &all, &BTreeSet::new());
        self.look.cards.push(LookCard {
            id: id.clone(),
            ..LookCard::default()
        });
        id
    }

    pub fn remove_card(&mut self, id: &str) -> Option<LookCard> {
        let idx = self.look.cards.iter().position(|c| c.id == id)?;
        Some(self.look.cards.remove(idx))
    }

    pub fn card_mut(&mut self, id: &str) -> Option<&mut LookCard> {
        self.look.cards.iter_mut().find(|c| c.id == id)
    }

    // ── diárias e stripboard ───────────────────────────────────────────────

    pub fn day(&self, id: &str) -> Option<&ShootDay> {
        self.days.iter().find(|d| d.id == id)
    }

    pub fn day_mut(&mut self, id: &str) -> Option<&mut ShootDay> {
        self.days.iter_mut().find(|d| d.id == id)
    }

    /// Nova diária "Dia N"; devolve o id.
    pub fn add_day(&mut self) -> String {
        let all: BTreeSet<String> = self.days.iter().map(|d| d.id.clone()).collect();
        let id = unique_id("d", &all, &BTreeSet::new());
        let max_label = self
            .days
            .iter()
            .filter_map(|d| {
                d.label
                    .trim()
                    .strip_prefix("Dia ")
                    .and_then(|x| x.trim().parse::<u32>().ok())
            })
            .max()
            .unwrap_or(0);
        let mut n = max_label
            .max(self.days.len().min(u32::MAX as usize) as u32)
            .saturating_add(1);
        if n == u32::MAX {
            n = self.days.len().saturating_add(1) as u32;
        }
        let mut label = format!("Dia {n}");
        let mut guard = 0usize;
        while self.days.iter().any(|d| fold(&d.label) == fold(&label)) && guard < 1_000_000 {
            n = n.saturating_add(1);
            if n == u32::MAX {
                n = 1;
            }
            label = format!("Dia {n}");
            guard += 1;
        }
        self.days.push(ShootDay::new(id.clone(), label));
        id
    }

    /// Remove a diária e os strips dela; os planos continuam na lista de planos.
    pub fn remove_day(&mut self, day_id: &str) -> Option<ShootDay> {
        let idx = self.days.iter().position(|d| d.id == day_id)?;
        let day = self.days.remove(idx);
        self.strips.retain(|s| s.day_id != day_id);
        self.normalize_strip_orders();
        Some(day)
    }

    pub fn strip_for_shot(&self, shot_id: &str) -> Option<&Strip> {
        self.strips.iter().find(|s| s.shot_id == shot_id)
    }

    pub fn assigned_day(&self, shot_id: &str) -> Option<&str> {
        self.strip_for_shot(shot_id).map(|s| s.day_id.as_str())
    }

    /// Strips de um dia, na ordem gravada.
    pub fn day_strips(&self, day_id: &str) -> Vec<&Strip> {
        let mut v: Vec<(usize, &Strip)> = self
            .strips
            .iter()
            .enumerate()
            .filter(|(_, s)| s.day_id == day_id)
            .collect();
        v.sort_by_key(|(i, s)| (s.order, *i));
        v.into_iter().map(|(_, s)| s).collect()
    }

    /// Põe o plano no dia; se já estava em outro dia, move (não duplica) e
    /// preserva todos os dados do plano.
    pub fn assign_shot_to_day(&mut self, shot_id: &str, day_id: &str) -> bool {
        if !self.shots.iter().any(|s| s.id == shot_id) || !self.days.iter().any(|d| d.id == day_id)
        {
            return false;
        }
        if self
            .strips
            .iter()
            .any(|s| s.shot_id == shot_id && s.day_id == day_id)
        {
            return true;
        }
        self.strips.retain(|s| s.shot_id != shot_id);
        let order = self
            .strips
            .iter()
            .filter(|s| s.day_id == day_id)
            .map(|s| s.order.saturating_add(1))
            .max()
            .unwrap_or(0);
        self.strips.push(Strip {
            shot_id: shot_id.to_string(),
            day_id: day_id.to_string(),
            order,
        });
        self.normalize_strip_orders();
        true
    }

    /// Tira o plano do dia (o plano continua existindo).
    pub fn unassign_shot(&mut self, shot_id: &str) -> Option<Strip> {
        let idx = self.strips.iter().position(|s| s.shot_id == shot_id)?;
        let strip = self.strips.remove(idx);
        self.normalize_strip_orders();
        Some(strip)
    }

    /// Move o strip `delta` posições dentro do mesmo dia.
    pub fn reorder_strip(&mut self, shot_id: &str, delta: i32) -> bool {
        let Some(day_id) = self.strip_for_shot(shot_id).map(|s| s.day_id.clone()) else {
            return false;
        };
        let mut pairs: Vec<(u32, usize, String)> = self
            .strips
            .iter()
            .enumerate()
            .filter(|(_, s)| s.day_id == day_id)
            .map(|(i, s)| (s.order, i, s.shot_id.clone()))
            .collect();
        pairs.sort();
        let mut ids: Vec<String> = pairs.into_iter().map(|(_, _, id)| id).collect();
        let Some(pos) = ids.iter().position(|id| id == shot_id) else {
            return false;
        };
        let next = pos as i32 + delta;
        if next < 0 || next >= ids.len() as i32 {
            return false;
        }
        ids.swap(pos, next as usize);
        for (order, id) in ids.iter().enumerate() {
            if let Some(strip) = self
                .strips
                .iter_mut()
                .find(|s| s.day_id == day_id && &s.shot_id == id)
            {
                strip.order = order as u32;
            }
        }
        true
    }

    pub fn day_minutes(&self, day_id: &str) -> f32 {
        self.day_strips(day_id)
            .into_iter()
            .filter_map(|s| self.shot(&s.shot_id))
            .map(|s| s.minutes.max(0.0))
            .sum()
    }

    /// Carga do dia: planos, tempo, páginas e os limiares de 8 h e 10 h.
    pub fn day_load(&self, day_id: &str) -> DayLoad {
        let mut load = DayLoad::default();
        for strip in self.day_strips(day_id) {
            if let Some(shot) = self.shot(&strip.shot_id) {
                load.shots += 1;
                load.minutes += shot.minutes.max(0.0);
                load.pages += shot.pages.max(0.0);
            }
        }
        load.over_eight = load.minutes > 480.0 + 1e-3;
        load.over_ten = load.minutes > 600.0 + 1e-3;
        load
    }

    /// Planos ainda sem dia de filmagem.
    pub fn unscheduled_shots(&self) -> Vec<&Shot> {
        let scheduled: BTreeSet<&str> = self.strips.iter().map(|s| s.shot_id.as_str()).collect();
        self.ordered_shots()
            .into_iter()
            .filter(|s| !scheduled.contains(s.id.as_str()))
            .collect()
    }

    // ── pesquisa ───────────────────────────────────────────────────────────

    pub fn add_link(&mut self) -> String {
        let all: BTreeSet<String> = self.research.links.iter().map(|l| l.id.clone()).collect();
        let id = unique_id("k", &all, &BTreeSet::new());
        self.research.links.push(ResearchLink {
            id: id.clone(),
            ..ResearchLink::default()
        });
        id
    }

    pub fn remove_link(&mut self, id: &str) -> Option<ResearchLink> {
        let idx = self.research.links.iter().position(|l| l.id == id)?;
        Some(self.research.links.remove(idx))
    }

    pub fn link_mut(&mut self, id: &str) -> Option<&mut ResearchLink> {
        self.research.links.iter_mut().find(|l| l.id == id)
    }

    // ── roteiro, decupagem, orçamento, equipamentos, elenco e equipe ───────

    pub fn add_scene(&mut self) -> String {
        let all: BTreeSet<String> = self.script.scenes.iter().map(|s| s.id.clone()).collect();
        let id = unique_id("sc", &all, &BTreeSet::new());
        let number = self
            .script
            .scenes
            .iter()
            .map(|s| s.number)
            .chain(self.shots.iter().map(|s| s.scene))
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        self.script.scenes.push(ScriptScene::new(id.clone(), number));
        id
    }

    pub fn scene_mut(&mut self, id: &str) -> Option<&mut ScriptScene> {
        self.script.scenes.iter_mut().find(|s| s.id == id)
    }

    pub fn scene(&self, id: &str) -> Option<&ScriptScene> {
        self.script.scenes.iter().find(|s| s.id == id)
    }

    pub fn remove_scene(&mut self, id: &str) -> Option<ScriptScene> {
        let idx = self.script.scenes.iter().position(|s| s.id == id)?;
        Some(self.script.scenes.remove(idx))
    }

    pub fn add_budget_item(&mut self) -> String {
        let all: BTreeSet<String> = self.budget_doc.items.iter().map(|i| i.id.clone()).collect();
        let id = unique_id("b", &all, &BTreeSet::new());
        self.budget_doc.items.push(BudgetItem {
            id: id.clone(),
            qty: 1.0,
            days: 1.0,
            unit: "dia".into(),
            ..BudgetItem::default()
        });
        id
    }

    pub fn budget_item_mut(&mut self, id: &str) -> Option<&mut BudgetItem> {
        self.budget_doc.items.iter_mut().find(|i| i.id == id)
    }

    pub fn remove_budget_item(&mut self, id: &str) -> Option<BudgetItem> {
        let idx = self.budget_doc.items.iter().position(|i| i.id == id)?;
        Some(self.budget_doc.items.remove(idx))
    }

    pub fn add_equipment(&mut self) -> String {
        let all: BTreeSet<String> = self.equipment.items.iter().map(|i| i.id.clone()).collect();
        let id = unique_id("e", &all, &BTreeSet::new());
        self.equipment.items.push(EquipmentItem {
            id: id.clone(),
            qty: 1,
            days: 1.0,
            ..EquipmentItem::default()
        });
        id
    }

    pub fn equipment_mut(&mut self, id: &str) -> Option<&mut EquipmentItem> {
        self.equipment.items.iter_mut().find(|i| i.id == id)
    }

    pub fn remove_equipment(&mut self, id: &str) -> Option<EquipmentItem> {
        let idx = self.equipment.items.iter().position(|i| i.id == id)?;
        Some(self.equipment.items.remove(idx))
    }

    pub fn add_cast(&mut self) -> String {
        let all: BTreeSet<String> = self.cast.iter().map(|c| c.id.clone()).collect();
        let id = unique_id("a", &all, &BTreeSet::new());
        self.cast.push(CastMember {
            id: id.clone(),
            ..CastMember::default()
        });
        id
    }

    pub fn cast_mut(&mut self, id: &str) -> Option<&mut CastMember> {
        self.cast.iter_mut().find(|c| c.id == id)
    }

    pub fn remove_cast(&mut self, id: &str) -> Option<CastMember> {
        let idx = self.cast.iter().position(|c| c.id == id)?;
        Some(self.cast.remove(idx))
    }

    pub fn add_crew(&mut self) -> String {
        let all: BTreeSet<String> = self.crew.iter().map(|m| m.id.clone()).collect();
        let id = unique_id("m", &all, &BTreeSet::new());
        self.crew.push(CrewMember {
            id: id.clone(),
            ..CrewMember::default()
        });
        id
    }

    pub fn crew_mut(&mut self, id: &str) -> Option<&mut CrewMember> {
        self.crew.iter_mut().find(|m| m.id == id)
    }

    pub fn remove_crew(&mut self, id: &str) -> Option<CrewMember> {
        let idx = self.crew.iter().position(|m| m.id == id)?;
        Some(self.crew.remove(idx))
    }

    /// Diárias com data, locação, chamada e hospital preenchidos (prontas
    /// para o call sheet sair).
    pub fn days_ready(&self) -> usize {
        self.days
            .iter()
            .filter(|d| {
                !d.date.trim().is_empty()
                    && !d.location.trim().is_empty()
                    && !d.call.trim().is_empty()
                    && !d.call_info.hospital_name.trim().is_empty()
            })
            .count()
    }

    /// Progresso de cada um dos doze documentos de produção.
    pub fn doc_progress(&self, kind: DocKind) -> DocProgress {
        let mut p = DocProgress {
            kind,
            detail: String::new(),
            filled: 0,
            total: 0,
            ready: false,
        };
        match kind {
            DocKind::Script => {
                let total = self.script.scenes.len();
                let filled = self
                    .script
                    .scenes
                    .iter()
                    .filter(|s| {
                        !s.heading.trim().is_empty()
                            || !s.body.trim().is_empty()
                            || !s.synopsis.trim().is_empty()
                    })
                    .count();
                p.total = total;
                p.filled = filled;
                p.ready = filled > 0 || !self.script.text.trim().is_empty();
                p.detail = if total == 0 {
                    if p.ready {
                        "roteiro em texto livre".into()
                    } else {
                        "sem cenas ainda".into()
                    }
                } else {
                    format!("{filled}/{total} cenas escritas")
                };
            }
            DocKind::Breakdown => {
                let total = self.script.scenes.len();
                let done = self
                    .script
                    .scenes
                    .iter()
                    .filter(|s| s.breakdown.done)
                    .count();
                let started = self
                    .script
                    .scenes
                    .iter()
                    .filter(|s| s.breakdown.has_content())
                    .count();
                p.total = total;
                p.filled = started;
                p.ready = total > 0 && done == total;
                p.detail = if total == 0 {
                    "crie cenas no roteiro primeiro".into()
                } else {
                    format!("{started} iniciada(s) · {done}/{total} concluída(s)")
                };
            }
            DocKind::Budget => {
                let total = self.budget_doc.items.len();
                let filled = self
                    .budget_doc
                    .items
                    .iter()
                    .filter(|i| !i.description.trim().is_empty())
                    .count();
                p.total = total;
                p.filled = filled;
                p.ready = filled > 0;
                let cur = self.budget_doc.currency.trim();
                p.detail = if total == 0 {
                    "sem linhas ainda".into()
                } else {
                    format!(
                        "{filled} linha(s) · previsto {}",
                        money_label(cur, self.budget_doc.grand_total())
                    )
                };
            }
            DocKind::Lookbook => {
                let parts = [
                    !self.look.direction.trim().is_empty(),
                    !self.look.palette.is_empty(),
                    !self.look.cards.is_empty(),
                ];
                let filled = parts.iter().filter(|b| **b).count();
                p.total = 3;
                p.filled = filled;
                p.ready = filled == 3;
                p.detail = format!("{filled} de 3: direção, paleta e cartões");
            }
            DocKind::Shots => {
                let total = self.shots.len();
                let done = self
                    .shots
                    .iter()
                    .filter(|s| {
                        !s.description.trim().is_empty()
                            && !s.location.trim().is_empty()
                            && s.minutes > 0.0
                    })
                    .count();
                p.total = total;
                p.filled = done;
                p.ready = total > 0 && done == total;
                p.detail = if total == 0 {
                    "sem planos ainda".into()
                } else {
                    format!("{done}/{total} planos completos")
                };
            }
            DocKind::Storyboard => {
                let total = self.storyboard.frames.len();
                let with_image = self
                    .storyboard
                    .frames
                    .iter()
                    .filter(|f| !f.image.trim().is_empty())
                    .count();
                let written = self
                    .storyboard
                    .frames
                    .iter()
                    .filter(|f| {
                        !f.description.trim().is_empty()
                            || !f.dialogue.trim().is_empty()
                            || !f.shot_size.trim().is_empty()
                    })
                    .count();
                p.total = total;
                p.filled = written.max(with_image);
                p.ready = total > 0 && written > 0;
                p.detail = if total == 0 {
                    "importe um storyboard do Techne".into()
                } else {
                    format!("{total} quadro(s) · {written} com texto")
                };
            }
            DocKind::Schedule => {
                let total = self.shots.len();
                let scheduled: BTreeSet<&str> =
                    self.strips.iter().map(|s| s.shot_id.as_str()).collect();
                let assigned = self
                    .shots
                    .iter()
                    .filter(|s| scheduled.contains(s.id.as_str()))
                    .count();
                p.total = total;
                p.filled = assigned;
                p.ready = total > 0 && assigned == total && !self.days.is_empty();
                p.detail = format!(
                    "{assigned}/{total} planos em {} diária(s)",
                    self.days.len()
                );
            }
            DocKind::CallSheet => {
                let total = self.days.len();
                let filled = self
                    .days
                    .iter()
                    .filter(|d| d.call_info.has_content() || !d.call.trim().is_empty())
                    .count();
                let ready = self.days_ready();
                p.total = total;
                p.filled = filled;
                p.ready = total > 0 && ready == total;
                p.detail = if total == 0 {
                    "crie uma diária no cronograma".into()
                } else {
                    format!("{ready}/{total} diária(s) prontas")
                };
            }
            DocKind::Equipment => {
                let total = self.equipment.items.len();
                let filled = self
                    .equipment
                    .items
                    .iter()
                    .filter(|i| !i.name.trim().is_empty())
                    .count();
                let cost: f64 = self.equipment.items.iter().map(EquipmentItem::cost).sum();
                p.total = total;
                p.filled = filled;
                p.ready = filled > 0;
                p.detail = if total == 0 {
                    "sem equipamentos ainda".into()
                } else {
                    format!(
                        "{filled} item(ns) · {}",
                        money_label(self.budget_doc.currency.trim(), cost)
                    )
                };
            }
            DocKind::Locations => {
                let total = self.locations.len();
                let approved = self
                    .locations
                    .iter()
                    .filter(|l| l.status == LocationStatus::Approved)
                    .count();
                let signed = self
                    .locations
                    .iter()
                    .filter(|l| l.agreement.signed)
                    .count();
                p.total = total;
                p.filled = signed;
                p.ready = self
                    .locations
                    .iter()
                    .any(|l| l.status == LocationStatus::Approved && l.agreement.signed);
                p.detail = format!("{approved} aprovada(s) · {signed} acordo(s) assinado(s)");
            }
            DocKind::Talent => {
                let total = self.cast.len();
                let signed = self.cast.iter().filter(|c| c.release_signed).count();
                let named = self.cast.iter().filter(|c| !c.name.trim().is_empty()).count();
                p.total = total;
                p.filled = named;
                p.ready = total > 0 && signed == total;
                p.detail = if total == 0 {
                    "sem elenco ainda".into()
                } else {
                    format!("{signed}/{total} autorizações assinadas")
                };
            }
            DocKind::Crew => {
                let total = self.crew.len();
                let signed = self.crew.iter().filter(|m| m.signed).count();
                let named = self
                    .crew
                    .iter()
                    .filter(|m| !m.name.trim().is_empty() && !m.role.trim().is_empty())
                    .count();
                p.total = total;
                p.filled = named;
                p.ready = total > 0 && signed == total;
                p.detail = if total == 0 {
                    "sem equipe ainda".into()
                } else {
                    format!("{signed}/{total} memorandos assinados")
                };
            }
        }
        p
    }

    /// Importa (ou atualiza) um `.storyboard` do Techne: lê os quadros, seus
    /// textos e renderiza cada quadro em PNG dentro de
    /// `Filme/<slug>/storyboard/`. Campos escritos no filme (cena, tamanho,
    /// descrição…) são preservados quando já preenchidos.
    pub fn import_storyboard(
        &mut self,
        root: &Path,
        vault_rel: &str,
    ) -> Result<StoryboardImport, String> {
        let rel = vault_rel.trim().trim_start_matches("./").replace('\\', "/");
        if !safe_rel_path(&rel) || !rel.to_lowercase().ends_with(".storyboard") {
            return Err(format!("caminho de storyboard inválido: {vault_rel:?}"));
        }
        let abs = root.join(&rel);
        let meta = fs::metadata(&abs)
            .map_err(|e| format!("não foi possível abrir {rel}: {e}"))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut doc = crate::board::doc::BoardDoc::open(&abs)?;
        let n = doc.frame_count();
        if n == 0 {
            return Err("o storyboard não tem quadros.".into());
        }
        let slug = if valid_slug(&self.id) {
            self.id.clone()
        } else {
            sanitize_slug(&self.id)
        };
        let folder = format!("{FOLDER}/{slug}/storyboard");
        let dir = root.join(&folder);
        fs::create_dir_all(&dir).map_err(|e| format!("não foi possível criar {folder}: {e}"))?;
        let stem = rel
            .rsplit('/')
            .next()
            .unwrap_or(&rel)
            .trim_end_matches(".storyboard")
            .trim_end_matches(".STORYBOARD");
        let base = sanitize_file_name(stem);
        let base: String = base.chars().take(40).collect();
        let tag = fnv1a(rel.as_bytes()) as u32;
        let fps = doc.fps().max(1) as f32;
        let side = doc.width().max(doc.height()).max(1) as f32;
        let scale = (960.0 / side).min(1.0);
        let mut out_frames: Vec<StoryboardFrame> = Vec::with_capacity(n);
        let mut images = 0usize;
        for i in 0..n {
            let f = doc.frame(i).clone();
            let fid = doc.frame_id(i);
            let notes = &f["notes"];
            let tech_name = f["name"].as_str().unwrap_or("").trim().to_string();
            let text = |k: &str| {
                notes[k]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            let tech_scene = parse_scene_hint(&notes["scene"], &tech_name);
            let duration = f["duration"]
                .as_f64()
                .unwrap_or(24.0)
                .clamp(1.0, 1_000_000.0) as f32
                / fps;
            let (w, h, px) = crate::board::export::frame_rgba(
                &mut doc,
                &mut crate::board::compose::Pictures::default(),
                i,
                scale,
                false,
                false,
            );
            let img = image::RgbaImage::from_raw(w, h, px)
                .ok_or_else(|| format!("quadro {} com dimensões inválidas", i + 1))?;
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(img)
                .write_to(
                    &mut std::io::Cursor::new(&mut png),
                    image::ImageFormat::Png,
                )
                .map_err(|e| format!("não foi possível codificar o quadro {}: {e}", i + 1))?;
            let file = format!("{base}-{tag:08x}-{mtime}-{:03}.png", i + 1);
            let dst = dir.join(&file);
            let tmp = dir.join(format!(".tmp-{}-{i}.png", std::process::id()));
            fs::write(&tmp, &png).map_err(|e| format!("não foi possível gravar {}: {e}", file))?;
            fs::rename(&tmp, &dst).map_err(|e| {
                let _ = fs::remove_file(&tmp);
                format!("não foi possível gravar {}: {e}", file)
            })?;
            images += 1;
            let image_rel = format!("{folder}/{file}");
            let existing = self
                .storyboard
                .frames
                .iter()
                .find(|fr| {
                    !fid.is_empty()
                        && fr.source_frame_id == fid
                        && (fr.source == rel || fr.source.is_empty())
                })
                .cloned()
                .or_else(|| {
                    // arquivos antigos/sem id: casa pela posição enquanto a fonte for a mesma
                    if fid.is_empty() {
                        self.storyboard
                            .frames
                            .get(i)
                            .filter(|fr| fr.source == rel || fr.source.is_empty())
                            .cloned()
                    } else {
                        None
                    }
                });
            let was_existing = existing.is_some();
            let mut frame = existing.unwrap_or_else(|| StoryboardFrame {
                id: {
                    let all: BTreeSet<String> =
                        self.storyboard.frames.iter().map(|x| x.id.clone()).collect();
                    let prefix = if fid.is_empty() {
                        format!("sb{}", i + 1)
                    } else {
                        format!("sb-{fid}")
                    };
                    if !all.contains(&prefix) {
                        prefix
                    } else {
                        unique_id("sb", &all, &BTreeSet::new())
                    }
                },
                ..StoryboardFrame::default()
            });
            if !was_existing {
                frame.scene = tech_scene.max(1);
                frame.duration_sec = duration;
            } else {
                // Reimportar atualiza a imagem e só preenche o que está vazio:
                // cena, duração e textos escritos no filme são preservados.
                if frame.scene == 0 {
                    frame.scene = tech_scene.max(1);
                }
                if frame.duration_sec <= 0.0 {
                    frame.duration_sec = duration;
                }
            }
            frame.scene = frame.scene.max(1);
            frame.number = (i + 1) as u32;
            if frame.name.trim().is_empty() {
                frame.name = tech_name;
            }
            if frame.shot_size.trim().is_empty() {
                frame.shot_size = text("shot");
            }
            if frame.description.trim().is_empty() {
                frame.description = text("action");
            }
            if frame.dialogue.trim().is_empty() {
                frame.dialogue = text("dialogue");
            }
            if frame.camera.trim().is_empty() {
                frame.camera = text("camera");
            }
            if frame.sound.trim().is_empty() {
                frame.sound = text("sound");
            }
            frame.image = image_rel;
            frame.source = rel.clone();
            frame.source_frame_id = fid;
            out_frames.push(frame);
        }
        // Não apaga imagens antigas: o undo pode restaurar quadros que ainda
        // apontam para elas (e reimportar de outro storyboard não quebra o anterior).
        self.storyboard.frames = out_frames;
        self.storyboard.source = rel.clone();
        self.storyboard.source_mtime = mtime;
        self.storyboard.updated = crate::datefmt::today().date().to_string();
        if self.storyboard.project_name.trim().is_empty() {
            self.storyboard.project_name = self.title.clone();
        }
        Ok(StoryboardImport {
            frames: n,
            images,
            source: rel,
            folder,
        })
    }

    /// Cria planos para os quadros ainda sem plano e aplica o texto do
    /// storyboard aos planos vinculados. Devolve (criados, atualizados).
    pub fn sync_storyboard_to_shots(&mut self) -> (usize, usize) {
        let mut created = 0usize;
        let mut updated = 0usize;
        let n = self.storyboard.frames.len();
        for i in 0..n {
            let f = self.storyboard.frames[i].clone();
            let idx = if !f.shot_id.is_empty() {
                self.shots.iter().position(|s| s.id == f.shot_id)
            } else {
                None
            };
            let shot_id = if let Some(idx) = idx {
                let shot = &mut self.shots[idx];
                shot.scene = f.scene.max(1);
                if !f.shot_size.trim().is_empty() {
                    shot.size = f.shot_size.trim().to_string();
                }
                if !f.description.trim().is_empty() {
                    shot.description = f.description.trim().to_string();
                }
                if !f.sound.trim().is_empty() {
                    shot.sound = f.sound.trim().to_string();
                }
                if !f.image.trim().is_empty() {
                    shot.reference = f.image.clone();
                }
                if shot.notes.trim().is_empty() && !f.notes.trim().is_empty() {
                    shot.notes = f.notes.trim().to_string();
                }
                shot.id.clone()
            } else {
                let id = self.add_shot(f.scene.max(1));
                if let Some(shot) = self.shot_mut(&id) {
                    shot.size = f.shot_size.trim().to_string();
                    shot.description = if f.description.trim().is_empty() {
                        f.name.trim().to_string()
                    } else {
                        f.description.trim().to_string()
                    };
                    shot.sound = f.sound.trim().to_string();
                    shot.reference = f.image.clone();
                    shot.notes = f.notes.trim().to_string();
                }
                created += 1;
                id
            };
            self.storyboard.frames[i].shot_id = shot_id;
            updated += 1;
        }
        (created, updated)
    }

    // ── checklist de pré-produção (progresso real) ─────────────────────────

    /// Os quatro hábitos do vídeo 1, com progresso derivado dos dados do
    /// projeto: lista de planos, locações, visão e cronograma.
    pub fn checklist(&self) -> Vec<CheckStep> {
        // 1. lista de planos
        let shots = self.shots.len();
        let complete = self
            .shots
            .iter()
            .filter(|s| {
                !s.description.trim().is_empty() && !s.location.trim().is_empty() && s.minutes > 0.0
            })
            .count();
        let shots_step = if shots == 0 {
            CheckStep {
                id: "shots",
                title: "lista de planos",
                detail: "nenhum plano ainda".into(),
                progress: 0.0,
                done: false,
            }
        } else {
            let p = complete as f32 / shots as f32;
            CheckStep {
                id: "shots",
                title: "lista de planos",
                detail: format!("{complete} de {shots} planos com descrição, locação e tempo"),
                progress: p.clamp(0.0, 1.0),
                done: complete == shots,
            }
        };

        // 2. locações
        let locs = self.locations.len();
        let approved = self
            .locations
            .iter()
            .filter(|l| l.status == LocationStatus::Approved)
            .count();
        let rated = self.locations.iter().filter(|l| l.rating > 0).count();
        let locs_done = approved > 0;
        let locs_step = if locs == 0 {
            CheckStep {
                id: "locations",
                title: "locações",
                detail: "nenhuma locação ainda".into(),
                progress: 0.0,
                done: false,
            }
        } else {
            CheckStep {
                id: "locations",
                title: "locações",
                detail: format!("{approved} aprovada(s) de {locs} · {rated} avaliada(s)"),
                progress: if locs_done {
                    1.0
                } else {
                    0.7 * rated as f32 / locs as f32
                },
                done: locs_done,
            }
        };

        // 3. visão e referências
        let has_dir = !self.look.direction.trim().is_empty();
        let has_pal = !self.look.palette.is_empty();
        let has_cards = !self.look.cards.is_empty();
        let look_parts = [has_dir, has_pal, has_cards].iter().filter(|b| **b).count();
        let look_step = CheckStep {
            id: "look",
            title: "visão e referências",
            detail: format!("{look_parts} de 3: direção, paleta e cartões"),
            progress: look_parts as f32 / 3.0,
            done: look_parts == 3,
        };

        // 4. cronograma e diárias
        let days = self.days.len();
        let total = self.shots.len();
        let scheduled: BTreeSet<&str> = self.strips.iter().map(|s| s.shot_id.as_str()).collect();
        let assigned = self
            .shots
            .iter()
            .filter(|s| scheduled.contains(s.id.as_str()))
            .count();
        let ready = self
            .days
            .iter()
            .filter(|d| {
                parse_iso_date(&d.date)
                    && !d.location.trim().is_empty()
                    && !d.crew.is_empty()
            })
            .count();
        let over = self
            .days
            .iter()
            .any(|d| self.day_minutes(&d.id) > 600.0 + 1e-3);
        let sched_done = total > 0 && assigned == total && days > 0 && ready == days && !over;
        let mut sched_progress = 0.0f32;
        if total > 0 {
            sched_progress += 0.6 * assigned as f32 / total as f32;
        } else if days > 0 {
            sched_progress += 0.3;
        }
        if days > 0 {
            sched_progress += 0.4 * ready as f32 / days as f32;
        }
        if sched_done {
            sched_progress = 1.0;
        } else if sched_progress > 0.95 {
            sched_progress = 0.95;
        }
        let sched_detail = if total == 0 && days == 0 {
            "sem planos e sem diárias".to_string()
        } else {
            format!("{assigned} de {total} planos em {days} diária(s) · {ready} pronta(s)")
        };
        let sched_step = CheckStep {
            id: "schedule",
            title: "cronograma e diárias",
            detail: sched_detail,
            progress: sched_progress.clamp(0.0, 1.0),
            done: sched_done,
        };

        vec![shots_step, locs_step, look_step, sched_step]
    }

    /// Média dos quatro passos (0..=1).
    pub fn checklist_progress(&self) -> f32 {
        let steps = self.checklist();
        if steps.is_empty() {
            return 0.0;
        }
        let sum: f32 = steps
            .iter()
            .map(|s| {
                if s.progress.is_finite() {
                    s.progress.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .sum();
        (sum / steps.len() as f32).clamp(0.0, 1.0)
    }

    /// Alertas de dados e de carga (determinísticos, em ordem de leitura).
    pub fn validate(&self) -> Vec<Alert> {
        let mut out = Vec::new();
        let mut push = |level: AlertLevel, text: String| out.push(Alert { level, text });
        if self.title.trim().is_empty() {
            push(AlertLevel::Error, "o projeto está sem título.".into());
        }
        if fold(&self.title) == "sem titulo" && self.title != "Sem título" {
            push(AlertLevel::Warn, "o projeto ainda está sem título.".into());
        }
        if !self.budget.is_finite() || self.budget < 0.0 {
            push(AlertLevel::Error, "orçamento inválido (use um número finito e não negativo).".into());
        }
        for (field, text) in [
            ("início", &self.start_date),
            ("gravação", &self.shoot_start),
            ("fim da gravação", &self.shoot_end),
        ] {
            if !text.trim().is_empty() && !parse_iso_date(text) {
                push(
                    AlertLevel::Warn,
                    format!("data de {field} inválida ({text}); use AAAA-MM-DD."),
                );
            }
        }
        if parse_iso_date(&self.shoot_start)
            && parse_iso_date(&self.shoot_end)
            && self.shoot_end.trim() < self.shoot_start.trim()
        {
            push(
                AlertLevel::Warn,
                format!(
                    "fim da gravação ({}) é anterior ao início ({}).",
                    self.shoot_end.trim(),
                    self.shoot_start.trim()
                ),
            );
        }

        // planos
        let mut ids = BTreeSet::new();
        for shot in &self.shots {
            let label = self.shot_label(&shot.id);
            let label = if label.is_empty() {
                shot.id.clone()
            } else {
                label
            };
            if shot.id.trim().is_empty() {
                push(AlertLevel::Error, "há plano sem id.".into());
            } else if !ids.insert(shot.id.clone()) {
                push(
                    AlertLevel::Error,
                    format!("há planos repetidos com o id {}.", shot.id),
                );
            }
            if shot.scene == 0 {
                push(
                    AlertLevel::Error,
                    format!("plano {label} está fora de uma cena."),
                );
            }
            if shot.description.trim().is_empty() {
                push(AlertLevel::Warn, format!("plano {label} sem descrição."));
            }
            if !shot.minutes.is_finite() || shot.minutes < 0.0 {
                push(
                    AlertLevel::Error,
                    format!("plano {label} com tempo inválido."),
                );
            } else if shot.minutes == 0.0 {
                push(
                    AlertLevel::Warn,
                    format!("plano {label} sem tempo estimado."),
                );
            }
            if !shot.pages.is_finite() || shot.pages < 0.0 {
                push(
                    AlertLevel::Error,
                    format!("plano {label} com páginas inválidas."),
                );
            }
            let loc = shot.location.trim();
            if loc.is_empty() {
                push(AlertLevel::Warn, format!("plano {label} sem locação."));
            } else if !self.locations.is_empty()
                && !self.locations.iter().any(|l| fold(&l.name) == fold(loc))
            {
                push(
                    AlertLevel::Warn,
                    format!("plano {label}: locação \"{loc}\" não está cadastrada."),
                );
            }
        }

        // strips
        let shot_ids: BTreeSet<&str> = self.shots.iter().map(|s| s.id.as_str()).collect();
        let day_ids: BTreeSet<&str> = self.days.iter().map(|d| d.id.as_str()).collect();
        let mut seen_shot = BTreeSet::new();
        for strip in &self.strips {
            if !shot_ids.contains(strip.shot_id.as_str()) {
                push(
                    AlertLevel::Error,
                    format!(
                        "strip aponta para um plano inexistente ({}).",
                        strip.shot_id
                    ),
                );
            } else if !day_ids.contains(strip.day_id.as_str()) {
                push(
                    AlertLevel::Error,
                    format!("strip aponta para um dia inexistente ({}).", strip.day_id),
                );
            } else if !seen_shot.insert(strip.shot_id.as_str()) {
                push(
                    AlertLevel::Warn,
                    format!(
                        "plano {} aparece em mais de um dia.",
                        self.shot_label(&strip.shot_id)
                    ),
                );
            }
        }

        // diárias
        let mut day_ids_seen = BTreeSet::new();
        let mut day_labels_seen = BTreeSet::new();
        let shoot_start = parse_iso_date(&self.shoot_start).then(|| self.shoot_start.trim());
        let shoot_end = parse_iso_date(&self.shoot_end).then(|| self.shoot_end.trim());
        for day in &self.days {
            let name = if day.label.trim().is_empty() {
                day.id.as_str()
            } else {
                day.label.as_str()
            };
            if day.id.trim().is_empty() {
                push(AlertLevel::Error, "há diária sem id.".into());
            } else if !day_ids_seen.insert(day.id.clone()) {
                push(
                    AlertLevel::Error,
                    format!("há diárias repetidas com o id {}.", day.id),
                );
            }
            if !day.label.trim().is_empty()
                && !day_labels_seen.insert(fold(&day.label))
            {
                push(
                    AlertLevel::Warn,
                    format!("há diárias com o mesmo rótulo \"{}\".", day.label.trim()),
                );
            }
            if !day.date.trim().is_empty() && !parse_iso_date(&day.date) {
                push(
                    AlertLevel::Warn,
                    format!("{name} com data inválida ({}); use AAAA-MM-DD.", day.date),
                );
            } else if parse_iso_date(&day.date) {
                let date = day.date.trim();
                if shoot_start.is_some_and(|s| date < s) || shoot_end.is_some_and(|e| date > e) {
                    push(
                        AlertLevel::Warn,
                        format!("{name} está fora do período de gravação."),
                    );
                }
            }
            let load = self.day_load(&day.id);
            if load.over_ten {
                push(
                    AlertLevel::Error,
                    format!(
                        "{name}: {} de planos — acima de 10 h (limite de jornada).",
                        minutes_label(load.minutes)
                    ),
                );
            } else if load.over_eight {
                push(
                    AlertLevel::Warn,
                    format!(
                        "{name}: {} de planos — jornada acima de 8 h.",
                        minutes_label(load.minutes)
                    ),
                );
            }
            if load.shots == 0 && !self.shots.is_empty() {
                push(AlertLevel::Info, format!("{name} ainda sem planos."));
            }
            if day.location.trim().is_empty() {
                push(AlertLevel::Warn, format!("{name} sem locação."));
            }
            if day.crew.is_empty() {
                push(AlertLevel::Warn, format!("{name} sem equipe convocada."));
            }
        }
        let unscheduled = self.unscheduled_shots().len();
        if unscheduled > 0 {
            push(
                AlertLevel::Warn,
                format!("{unscheduled} plano(s) ainda sem dia de filmagem."),
            );
        }
        if !self.shots.is_empty() && self.days.is_empty() {
            push(AlertLevel::Info, "nenhuma diária marcada ainda.".into());
        }

        // locações
        let mut loc_ids = BTreeSet::new();
        for loc in &self.locations {
            if loc.id.trim().is_empty() {
                push(AlertLevel::Error, "há locação sem id.".into());
            } else if !loc_ids.insert(loc.id.clone()) {
                push(
                    AlertLevel::Error,
                    format!("há locações repetidas com o id {}.", loc.id),
                );
            }
            if loc.name.trim().is_empty() {
                push(AlertLevel::Warn, "há locação sem nome.".into());
            }
            if !loc.cost.is_finite() || loc.cost < 0.0 {
                push(
                    AlertLevel::Error,
                    format!("locação {} com custo inválido.", loc.name),
                );
            }
            if loc.rating > 5 {
                push(
                    AlertLevel::Warn,
                    format!("locação {} com avaliação acima de 5.", loc.name),
                );
            }
            if !loc.agreement.fee.is_finite() || !loc.agreement.deposit.is_finite() {
                push(
                    AlertLevel::Error,
                    format!("acordo de locação {} com valor inválido.", loc.name),
                );
            }
            if loc.status == LocationStatus::Approved && !loc.agreement.signed {
                push(
                    AlertLevel::Warn,
                    format!(
                        "locação {} aprovada mas o acordo ainda não foi assinado.",
                        loc.name
                    ),
                );
            }
        }

        // roteiro e decupagem
        let mut scene_nums = BTreeSet::new();
        for scene in &self.script.scenes {
            if scene.number == 0 {
                push(AlertLevel::Error, "há cena do roteiro sem número.".into());
            } else if !scene_nums.insert(scene.number) {
                push(
                    AlertLevel::Warn,
                    format!("há cenas repetidas com o número {}.", scene.number),
                );
            }
            if scene.heading.trim().is_empty() && scene.body.trim().is_empty() {
                push(
                    AlertLevel::Warn,
                    format!("cena {} sem cabeçalho nem texto.", scene.number),
                );
            }
            if !scene.pages.is_finite() || scene.pages < 0.0 {
                push(
                    AlertLevel::Error,
                    format!("cena {} com páginas inválidas.", scene.number),
                );
            }
            if !scene.breakdown.done
                && !scene.breakdown.has_content()
                && (!scene.body.trim().is_empty() || !scene.heading.trim().is_empty())
            {
                push(
                    AlertLevel::Info,
                    format!("cena {} ainda sem decupagem.", scene.number),
                );
            }
        }

        // orçamento
        for item in &self.budget_doc.items {
            if !item.qty.is_finite()
                || !item.rate.is_finite()
                || !item.days.is_finite()
                || !item.actual.is_finite()
                || item.qty < 0.0
                || item.rate < 0.0
                || item.days < 0.0
                || item.actual < 0.0
            {
                push(
                    AlertLevel::Error,
                    format!(
                        "orçamento: linha \"{}\" com valor inválido.",
                        item.description.trim()
                    ),
                );
            }
        }
        if self.budget > 0.0 && self.budget_doc.grand_total() > self.budget + 0.005 {
            push(
                AlertLevel::Warn,
                format!(
                    "orçamento detalhado ({}) excede o teto do projeto ({}).",
                    money_label(&self.budget_doc.currency, self.budget_doc.grand_total()),
                    money_label(&self.budget_doc.currency, self.budget)
                ),
            );
        }

        // equipamentos
        for item in &self.equipment.items {
            if !item.rate.is_finite() || !item.days.is_finite() || item.rate < 0.0 || item.days < 0.0 {
                push(
                    AlertLevel::Error,
                    format!("equipamento \"{}\" com custo inválido.", item.name.trim()),
                );
            }
        }

        // elenco e autorizações
        let mut unsigned_cast = 0usize;
        for member in &self.cast {
            if member.name.trim().is_empty() {
                push(AlertLevel::Warn, "há integrante do elenco sem nome.".into());
            }
            if member.minor && member.guardian.trim().is_empty() {
                push(
                    AlertLevel::Warn,
                    format!(
                        "{} é menor de idade e está sem responsável na autorização.",
                        member.name.trim()
                    ),
                );
            }
            if !member.fee.is_finite() || member.fee < 0.0 {
                push(
                    AlertLevel::Error,
                    format!("{} com cachê inválido.", member.name.trim()),
                );
            }
            if !member.release_signed {
                unsigned_cast += 1;
            }
        }
        if unsigned_cast > 0 {
            push(
                AlertLevel::Warn,
                format!("{unsigned_cast} autorização(ões) de imagem ainda não assinada(s)."),
            );
        }

        // equipe e memorandos
        let mut unsigned_crew = 0usize;
        let mut crew_ids = BTreeSet::new();
        for member in &self.crew {
            if member.id.trim().is_empty() || !crew_ids.insert(member.id.clone()) {
                push(
                    AlertLevel::Error,
                    "há membro da equipe sem id ou com id repetido.".into(),
                );
            }
            if !member.rate.is_finite() || member.rate < 0.0 {
                push(
                    AlertLevel::Error,
                    format!("{} com cachê inválido.", member.name.trim()),
                );
            }
            if !member.signed {
                unsigned_crew += 1;
            }
        }
        if unsigned_crew > 0 {
            push(
                AlertLevel::Info,
                format!("{unsigned_crew} memorando(s) de equipe ainda não assinado(s)."),
            );
        }

        // storyboard
        for frame in &self.storyboard.frames {
            if frame.scene == 0 {
                push(AlertLevel::Error, "há quadro de storyboard sem cena.".into());
            }
            if !frame.duration_sec.is_finite() || frame.duration_sec < 0.0 {
                push(AlertLevel::Error, "há quadro de storyboard com duração inválida.".into());
            }
        }

        // call sheet (diárias)
        for day in &self.days {
            if day.call_info.has_content()
                && day.call_info.hospital_name.trim().is_empty()
                && day.call_info.emergency.trim().is_empty()
            {
                push(
                    AlertLevel::Warn,
                    format!(
                        "{}: call sheet sem hospital nem contato de emergência.",
                        if day.label.trim().is_empty() {
                            day.id.as_str()
                        } else {
                            day.label.as_str()
                        }
                    ),
                );
            }
        }

        // lookbook
        for c in &self.look.palette {
            if normalize_hex(c).is_none() {
                push(AlertLevel::Warn, format!("cor inválida na paleta: {c}."));
            }
        }
        for card in &self.look.cards {
            if card.caption.trim().is_empty() && card.source.trim().is_empty() {
                push(
                    AlertLevel::Warn,
                    "cartão de referência sem legenda nem fonte.".into(),
                );
            }
        }

        // links de pesquisa
        let mut link_ids = BTreeSet::new();
        for link in &self.research.links {
            if link.id.trim().is_empty() {
                push(AlertLevel::Error, "há link de pesquisa sem id.".into());
            } else if !link_ids.insert(link.id.clone()) {
                push(
                    AlertLevel::Error,
                    format!("há links repetidos com o id {}.", link.id),
                );
            }
            if link.title.trim().is_empty() && link.url.trim().is_empty() {
                push(AlertLevel::Warn, "há link de pesquisa sem título nem URL.".into());
            }
        }
        out
    }

    // ── exportações (strings determinísticas) ──────────────────────────────

    fn header_line(&self) -> String {
        let mut meta: Vec<String> = Vec::new();
        if !self.genre.trim().is_empty() {
            meta.push(format!("gênero: {}", self.genre.trim()));
        }
        let mut fmt = self.format.trim().to_string();
        if !self.aspect.trim().is_empty() {
            if !fmt.is_empty() {
                fmt.push_str(" · ");
            }
            fmt.push_str(self.aspect.trim());
        }
        if !fmt.is_empty() {
            meta.push(format!("formato: {fmt}"));
        }
        if self.target_runtime_min > 0 {
            meta.push(format!("duração alvo: {} min", self.target_runtime_min));
        }
        meta.push(format!("status: {}", self.status.label()));
        meta.join(" · ")
    }

    /// Lista de planos em Markdown, agrupada por cena e com totais.
    pub fn export_shot_list_md(&self) -> String {
        let t = self.shot_totals();
        let mut s = format!("# Lista de planos — {}\n\n", self.title.trim());
        let meta = self.header_line();
        if !meta.is_empty() {
            s.push_str(&format!("{meta}\n\n"));
        }
        s.push_str(&format!(
            "**{} planos** · {} cenas · tempo estimado {} · páginas {}\n\n",
            t.count,
            t.scenes,
            minutes_label(t.minutes),
            pages_label(t.pages)
        ));
        if self.shots.is_empty() {
            s.push_str("_Nenhum plano ainda._\n");
            return s;
        }

        for (scene, group) in self.grouped_shots() {
            s.push_str(&format!("## Cena {scene}\n\n"));
            s.push_str(&md_header(SHOT_MD_COLS));
            for shot in group {
                s.push_str(&shot_md_row(self, shot));
            }
            s.push('\n');
        }
        s
    }

    /// Lista de planos em CSV (RFC 4180), na ordem estável de cena e posição.
    pub fn export_shot_list_csv(&self) -> String {
        let mut s = String::from("numero,cena,plano,tipo,lente,movimento,descricao,som,locacao,int_ext,dia_noite,paginas,paginas_oitavos,minutos,prioridade,status,referencia,notas\n");
        let mut scene_pos: HashMap<u32, usize> = HashMap::new();
        for shot in self.ordered_shots() {
            let pos = scene_pos.entry(shot.scene).or_insert(0);
            *pos += 1;
            let row = [
                self.shot_label(&shot.id),
                shot.scene.to_string(),
                pos.to_string(),
                shot.size.clone(),
                shot.lens.clone(),
                shot.movement.clone(),
                shot.description.clone(),
                shot.sound.clone(),
                shot.location.clone(),
                shot.int_ext.label().to_string(),
                shot.day_night.label().to_string(),
                fmt_decimal(shot.pages),
                eighths(shot.pages).to_string(),
                fmt_decimal(shot.minutes),
                shot.priority.label().to_string(),
                shot.status.label().to_string(),
                shot.reference.clone(),
                shot.notes.clone(),
            ];
            s.push_str(
                &row.iter()
                    .map(|c| csv_cell(c))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            s.push('\n');
        }
        s
    }

    /// Locações em Markdown, ordenadas por avaliação e custo.
    pub fn export_locations_md(&self) -> String {
        let mut s = format!("# Locações — {}\n\n", self.title.trim());
        let meta = self.header_line();
        if !meta.is_empty() {
            s.push_str(&format!("{meta}\n\n"));
        }
        if self.locations.is_empty() {
            s.push_str("_Nenhuma locação ainda._\n");
            return s;
        }
        let cols = [
            "nome",
            "status",
            "avaliação",
            "custo",
            "endereço",
            "coordenadas",
            "contato",
            "permissões",
            "estacionamento",
            "energia",
            "luz",
            "ruído",
            "acessibilidade",
            "referências",
            "notas",
        ];
        s.push_str(&md_header(&cols));
        for loc in self.sorted_locations(LocationSort::Rating) {
            let row = [
                loc.name.clone(),
                loc.status.label().to_string(),
                format!("{}/5", loc.rating.min(5)),
                if loc.cost > 0.0 {
                    format!("R$ {}", fmt_decimal_f64(loc.cost))
                } else {
                    "—".into()
                },
                loc.address.clone(),
                loc.coordinates.clone(),
                loc.contact.clone(),
                loc.permits.clone(),
                loc.parking.clone(),
                loc.power.clone(),
                loc.light_window.clone(),
                loc.noise.clone(),
                loc.accessibility.clone(),
                loc.refs.join(" · "),
                loc.notes.clone(),
            ];
            s.push_str(&md_row(&row.iter().map(|c| md_cell(c)).collect::<Vec<_>>()));
        }
        s
    }

    /// Visão, paleta e cartões de referência em Markdown.
    pub fn export_lookbook_md(&self) -> String {
        let mut s = format!("# Visão e referências — {}\n\n", self.title.trim());
        s.push_str("## Direção\n\n");
        if self.look.direction.trim().is_empty() {
            s.push_str("_Sem notas de direção ainda._\n\n");
        } else {
            s.push_str(self.look.direction.trim());
            s.push_str("\n\n");
        }
        s.push_str("## Paleta\n\n");
        if self.look.palette.is_empty() {
            s.push_str("_Sem cores ainda._\n\n");
        } else {
            s.push_str(
                &self
                    .look
                    .palette
                    .iter()
                    .map(|c| format!("`{c}`"))
                    .collect::<Vec<_>>()
                    .join(" · "),
            );
            s.push_str("\n\n");
        }
        s.push_str("## Referências\n\n");
        if self.look.cards.is_empty() {
            s.push_str("_Nenhum cartão ainda._\n");
            return s;
        }
        let cols = ["legenda", "categoria", "fonte", "imagem", "nota"];
        s.push_str(&md_header(&cols));
        for card in &self.look.cards {
            let row = [
                card.caption.clone(),
                card.category.clone(),
                card.source.clone(),
                card.image.clone(),
                card.note.clone(),
            ];
            s.push_str(&md_row(&row.iter().map(|c| md_cell(c)).collect::<Vec<_>>()));
        }
        s
    }

    fn day_body_md(&self, day: &ShootDay) -> String {
        let mut s = String::new();
        let mut info: Vec<String> = Vec::new();
        if !day.date.trim().is_empty() {
            info.push(format!("data: {}", day.date.trim()));
        }
        if !day.call.trim().is_empty() {
            info.push(format!("chamada: {}", day.call.trim()));
        }
        if !day.location.trim().is_empty() {
            info.push(format!("locação: {}", day.location.trim()));
        }
        if !info.is_empty() {
            s.push_str(&format!("{}\n\n", info.join(" · ")));
        }
        if !day.crew.is_empty() {
            s.push_str(&format!(
                "**Equipe convocada:** {}\n\n",
                day.crew.join(", ")
            ));
        }
        let load = self.day_load(&day.id);
        s.push_str(&format!(
            "**Carga:** {} planos · {} · {} páginas{}\n\n",
            load.shots,
            minutes_label(load.minutes),
            pages_label(load.pages),
            if load.over_ten {
                " · acima de 10 h"
            } else if load.over_eight {
                " · acima de 8 h"
            } else {
                ""
            }
        ));
        let strips = self.day_strips(&day.id);
        if strips.is_empty() {
            s.push_str("_Nenhum plano neste dia._\n\n");
            if !day.notes.trim().is_empty() {
                s.push_str(&format!("**Notas:** {}\n\n", day.notes.trim()));
            }
            return s;
        }
        let cols = [
            "ordem",
            "nº",
            "INT/EXT",
            "D/N",
            "locação",
            "páginas",
            "min",
            "plano",
            "som",
            "notas",
        ];
        s.push_str(&md_header(&cols));
        for (i, strip) in strips.iter().enumerate() {
            let Some(shot) = self.shot(&strip.shot_id) else {
                continue;
            };
            let row = [
                (i + 1).to_string(),
                self.shot_label(&shot.id),
                shot.int_ext.label().to_string(),
                shot.day_night.label().to_string(),
                shot.location.clone(),
                pages_label(shot.pages),
                fmt_decimal(shot.minutes),
                shot.description.clone(),
                shot.sound.clone(),
                shot.notes.clone(),
            ];
            s.push_str(&md_row(&row.iter().map(|c| md_cell(c)).collect::<Vec<_>>()));
        }
        s.push('\n');
        if !day.notes.trim().is_empty() {
            s.push_str(&format!("**Notas:** {}\n\n", day.notes.trim()));
        }
        s
    }

    /// Cronograma completo (stripboard) em Markdown.
    pub fn export_schedule_md(&self) -> String {
        let mut s = format!("# Cronograma — {}\n\n", self.title.trim());
        let meta = self.header_line();
        if !meta.is_empty() {
            s.push_str(&format!("{meta}\n\n"));
        }
        let t = self.shot_totals();
        let scheduled = self.shots.len() - self.unscheduled_shots().len();
        s.push_str(&format!(
            "**{} diárias** · {} de {} planos marcados · {} · {} páginas\n\n",
            self.days.len(),
            scheduled,
            t.count,
            minutes_label(t.minutes),
            pages_label(t.pages)
        ));
        if self.days.is_empty() {
            s.push_str("_Nenhuma diária ainda._\n\n");
        }
        for day in &self.days {
            let name = if day.label.trim().is_empty() {
                &day.id
            } else {
                &day.label
            };
            s.push_str(&format!("## {}\n\n", md_cell(name)));
            s.push_str(&self.day_body_md(day));
        }
        let unscheduled = self.unscheduled_shots();
        if !unscheduled.is_empty() {
            s.push_str("## Planos sem dia\n\n");
            for shot in unscheduled {
                let desc = if shot.description.trim().is_empty() {
                    "(sem descrição)"
                } else {
                    shot.description.trim()
                };
                s.push_str(&format!(
                    "- **{}** {} — {} · {} · {} min\n",
                    self.shot_label(&shot.id),
                    shot.int_ext.label(),
                    desc,
                    if shot.location.trim().is_empty() {
                        "sem locação"
                    } else {
                        shot.location.trim()
                    },
                    fmt_decimal(shot.minutes)
                ));
            }
            s.push('\n');
        }
        s
    }

    /// Call sheet de um dia em Markdown, ou `None` se o dia não existe.
    pub fn export_call_sheet_md(&self, day_id: &str) -> Option<String> {
        let day = self.day(day_id)?;
        let name = if day.label.trim().is_empty() {
            &day.id
        } else {
            &day.label
        };
        let day_no = self.days.iter().position(|d| d.id == day.id).map(|i| i + 1).unwrap_or(1);
        let mut s = format!(
            "# Call sheet — {}\n\n**Filme:** {}\n\n",
            md_cell(name),
            md_cell(self.title.trim())
        );
        let mut head: Vec<String> = Vec::new();
        if !day.date.trim().is_empty() {
            head.push(format!("data: {}", day.date.trim()));
        }
        head.push(format!("diária {} de {}", day_no, self.days.len()));
        if !day.call_info.version.trim().is_empty() {
            head.push(format!("versão: {}", day.call_info.version.trim()));
        }
        if !day.call.trim().is_empty() {
            head.push(format!("chamada geral: {}", day.call.trim()));
        }
        for (label, value) in [
            ("chamada de filmagem", &day.call_info.shooting_call),
            ("almoço", &day.call_info.lunch),
            ("encerramento previsto", &day.call_info.wrap),
        ] {
            if !value.trim().is_empty() {
                head.push(format!("{label}: {}", value.trim()));
            }
        }
        s.push_str(&format!("{}\n\n", head.join(" · ")));
        if !day.location.trim().is_empty() {
            s.push_str(&format!("## Locação\n\n{}\n\n", md_cell(&day.location)));
        }
        for (label, value) in [
            ("Base", &day.call_info.basecamp),
            ("Estacionamento", &day.call_info.parking),
        ] {
            if !value.trim().is_empty() {
                s.push_str(&format!("- **{label}:** {}\n", md_cell(value)));
            }
        }
        if !day.call_info.contacts.trim().is_empty() {
            s.push_str(&format!(
                "- **Contatos-chave:** {}\n",
                md_cell(&day.call_info.contacts)
            ));
        }
        let mut wx: Vec<String> = Vec::new();
        for (label, value) in [
            ("previsão", &day.call_info.weather),
            ("nascer", &day.call_info.sunrise),
            ("pôr", &day.call_info.sunset),
        ] {
            if !value.trim().is_empty() {
                wx.push(format!("{label} {}", value.trim()));
            }
        }
        if !wx.is_empty() {
            s.push_str(&format!("\n## Luz e tempo\n\n{}\n\n", wx.join(" · ")));
        }
        let mut safety: Vec<String> = Vec::new();
        if !day.call_info.hospital_name.trim().is_empty() {
            let mut h = day.call_info.hospital_name.trim().to_string();
            if !day.call_info.hospital_address.trim().is_empty() {
                h.push_str(&format!(" — {}", day.call_info.hospital_address.trim()));
            }
            if !day.call_info.hospital_phone.trim().is_empty() {
                h.push_str(&format!(" · {}", day.call_info.hospital_phone.trim()));
            }
            safety.push(format!("hospital: {h}"));
        }
        if !day.call_info.emergency.trim().is_empty() {
            safety.push(format!("emergência: {}", day.call_info.emergency.trim()));
        }
        if !day.call_info.safety.trim().is_empty() {
            safety.push(format!("cuidados: {}", day.call_info.safety.trim()));
        }
        if !safety.is_empty() {
            s.push_str(&format!("## Segurança\n\n{}\n\n", safety.join(" · ")));
        }
        s.push_str(&self.day_body_md(day));
        // elenco convocado neste dia (por diária marcada ou por cena dos planos)
        let scenes_today: BTreeSet<u32> = self
            .day_strips(&day.id)
            .iter()
            .filter_map(|st| self.shot(&st.shot_id))
            .map(|sh| sh.scene)
            .collect();
        let called: Vec<&CastMember> = self
            .cast
            .iter()
            .filter(|c| {
                c.days.iter().any(|d| d == &day.id)
                    || c.scenes.iter().any(|n| scenes_today.contains(n))
            })
            .collect();
        if !called.is_empty() {
            s.push_str("\n## Elenco\n\n");
            s.push_str(&md_header(&[
                "personagem",
                "intérprete",
                "contato",
                "cenas",
                "autorização",
            ]));
            for c in called {
                let scenes: Vec<String> = c.scenes.iter().map(|n| n.to_string()).collect();
                let row = [
                    c.character.clone(),
                    c.name.clone(),
                    c.contact.clone(),
                    scenes.join(", "),
                    if c.release_signed {
                        format!("assinada{}", if c.release_date.trim().is_empty() { String::new() } else { format!(" em {}", c.release_date.trim()) })
                    } else {
                        "pendente".into()
                    },
                ];
                s.push_str(&md_row(&row.iter().map(|x| md_cell(x)).collect::<Vec<_>>()));
            }
            s.push('\n');
        }
        if !self.equipment.items.is_empty() {
            s.push_str("\n## Equipamentos\n\n");
            for item in &self.equipment.items {
                let mut line = format!("- {}× {}", item.qty, md_cell(&item.name));
                if !item.category.trim().is_empty() {
                    line.push_str(&format!(" ({})", md_cell(&item.category)));
                }
                if !item.owner.trim().is_empty() {
                    line.push_str(&format!(" · {}", md_cell(&item.owner)));
                }
                if !item.responsible.trim().is_empty() {
                    line.push_str(&format!(" · resp. {}", md_cell(&item.responsible)));
                }
                if item.packed {
                    line.push_str(" · ✓ conferido");
                }
                s.push_str(&line);
                s.push('\n');
            }
            s.push('\n');
        }
        if !day.call_info.notes.trim().is_empty() {
            s.push_str(&format!(
                "## Notas do call sheet\n\n{}\n",
                day.call_info.notes.trim()
            ));
        }
        Some(s)
    }

    /// Roteiro (texto livre e cenas) em Markdown.
    pub fn export_script_md(&self) -> String {
        let mut s = format!("# Roteiro — {}\n\n", self.title.trim());
        let mut meta: Vec<String> = Vec::new();
        if !self.script.draft.trim().is_empty() {
            meta.push(format!("rascunho: {}", self.script.draft.trim()));
        }
        if !self.script.author.trim().is_empty() {
            meta.push(format!("autoria: {}", self.script.author.trim()));
        }
        if !meta.is_empty() {
            s.push_str(&format!("{}\n\n", meta.join(" · ")));
        }
        if !self.script.text.trim().is_empty() {
            s.push_str("## Texto\n\n");
            s.push_str(self.script.text.trim());
            s.push_str("\n\n");
        }
        if self.script.scenes.is_empty() {
            if self.script.text.trim().is_empty() {
                s.push_str("_Nenhuma cena escrita ainda._\n");
            }
            return s;
        }
        s.push_str("## Cenas\n\n");
        for scene in &self.script.scenes {
            let head = if scene.heading.trim().is_empty() {
                format!("Cena {}", scene.number)
            } else {
                format!("Cena {} — {}", scene.number, scene.heading.trim())
            };
            s.push_str(&format!("### {}\n\n", md_cell(&head)));
            let mut info: Vec<String> = Vec::new();
            info.push(scene.int_ext.label().to_string());
            if !scene.location.trim().is_empty() {
                info.push(scene.location.trim().to_string());
            }
            info.push(scene.day_night.label().to_string());
            if scene.pages > 0.0 {
                info.push(pages_label(scene.pages));
            }
            s.push_str(&format!("_{}_\n\n", info.join(" · ")));
            if !scene.synopsis.trim().is_empty() {
                s.push_str(&format!("**Sinopse:** {}\n\n", scene.synopsis.trim()));
            }
            if !scene.body.trim().is_empty() {
                s.push_str(scene.body.trim());
                s.push_str("\n\n");
            }
            if !scene.notes.trim().is_empty() {
                s.push_str(&format!("**Notas:** {}\n\n", scene.notes.trim()));
            }
        }
        s
    }

    /// Decupagem (script breakdown) cena a cena em Markdown.
    pub fn export_breakdown_md(&self) -> String {
        let mut s = format!("# Decupagem — {}\n\n", self.title.trim());
        if self.script.scenes.is_empty() {
            s.push_str("_Nenhuma cena no roteiro ainda._\n");
            return s;
        }
        let done = self
            .script
            .scenes
            .iter()
            .filter(|sc| sc.breakdown.done)
            .count();
        s.push_str(&format!(
            "{} cenas · {} concluída(s)\n\n",
            self.script.scenes.len(),
            done
        ));
        for scene in &self.script.scenes {
            let head = if scene.heading.trim().is_empty() {
                format!("Cena {}", scene.number)
            } else {
                format!("Cena {} — {}", scene.number, scene.heading.trim())
            };
            s.push_str(&format!("## {}\n\n", md_cell(&head)));
            let b = &scene.breakdown;
            for (label, items) in [
                ("Elenco", &b.cast),
                ("Figurino", &b.wardrobe),
                ("Maquiagem/cabelo", &b.makeup),
                ("Extras", &b.extras),
                ("Stunts", &b.stunts),
                ("Veículos", &b.vehicles),
                ("Animais", &b.animals),
                ("Som", &b.sound),
                ("Equipamento extra", &b.equipment),
                ("Objetos de cena", &b.props),
            ] {
                if !items.is_empty() {
                    let joined = items
                        .iter()
                        .map(|x| md_cell(x))
                        .collect::<Vec<_>>()
                        .join(", ");
                    s.push_str(&format!("- **{label}:** {joined}\n"));
                }
            }
            if !b.notes.trim().is_empty() {
                s.push_str(&format!("- **Notas:** {}\n", md_cell(&b.notes)));
            }
            s.push_str(&format!(
                "- **Status:** {}\n\n",
                if b.done { "concluída" } else { "pendente" }
            ));
        }
        s
    }

    /// Orçamento em Markdown com top sheet por grupo e detalhe linha a linha.
    pub fn export_budget_md(&self) -> String {
        let cur = self.budget_doc.currency.trim();
        let mut s = format!("# Orçamento — {}\n\n", self.title.trim());
        let total_planned = self.budget_doc.total_planned();
        let total_actual = self.budget_doc.total_actual();
        let contingency = self.budget_doc.contingency();
        let grand = self.budget_doc.grand_total();
        let mut summary: Vec<String> = Vec::new();
        summary.push(format!("previsto: {}", money_label(cur, total_planned)));
        summary.push(format!(
            "contingência ({:.1}%): {}",
            self.budget_doc.contingency_pct.clamp(0.0, 100.0),
            money_label(cur, contingency)
        ));
        summary.push(format!("total previsto: {}", money_label(cur, grand)));
        summary.push(format!("gasto real: {}", money_label(cur, total_actual)));
        if self.budget > 0.0 {
            summary.push(format!("teto do projeto: {}", money_label(cur, self.budget)));
        }
        s.push_str(&format!("{}\n\n", summary.join(" · ")));
        if self.budget_doc.items.is_empty() {
            s.push_str("_Nenhuma linha de orçamento ainda._\n");
            return s;
        }
        let mut groups: Vec<(String, Vec<&BudgetItem>)> = Vec::new();
        for item in &self.budget_doc.items {
            let cat = if item.category.trim().is_empty() {
                "sem grupo".to_string()
            } else {
                item.category.trim().to_string()
            };
            if let Some(g) = groups.iter_mut().find(|(c, _)| *c == cat) {
                g.1.push(item);
            } else {
                groups.push((cat, vec![item]));
            }
        }
        s.push_str("## Top sheet\n\n");
        s.push_str(&md_header(&["grupo", "previsto", "real"]));
        for (cat, items) in &groups {
            let planned: f64 = items.iter().map(|i| i.planned()).sum();
            let actual: f64 = items
                .iter()
                .map(|i| if i.actual.is_finite() { i.actual.max(0.0) } else { 0.0 })
                .sum();
            let row = [
                cat.clone(),
                money_label(cur, planned),
                money_label(cur, actual),
            ];
            s.push_str(&md_row(&row.iter().map(|x| md_cell(x)).collect::<Vec<_>>()));
        }
        s.push('\n');
        s.push_str("## Detalhe\n\n");
        for (cat, items) in &groups {
            s.push_str(&format!("### {}\n\n", md_cell(cat)));
            s.push_str(&md_header(&[
                "descrição", "qtd", "unidade", "dias", "valor", "previsto", "real", "pago", "notas",
            ]));
            for item in items {
                let row = [
                    item.description.clone(),
                    fmt_decimal(item.qty as f32),
                    item.unit.clone(),
                    fmt_decimal(item.days as f32),
                    money_label(cur, item.rate),
                    money_label(cur, item.planned()),
                    money_label(cur, item.actual),
                    if item.paid { "sim".into() } else { "não".into() },
                    item.notes.clone(),
                ];
                s.push_str(&md_row(&row.iter().map(|x| md_cell(x)).collect::<Vec<_>>()));
            }
            s.push('\n');
        }
        if !self.budget_doc.notes.trim().is_empty() {
            s.push_str(&format!("**Notas:** {}\n", self.budget_doc.notes.trim()));
        }
        s
    }

    /// Lista de equipamentos em Markdown.
    pub fn export_equipment_md(&self) -> String {
        let cur = self.budget_doc.currency.trim();
        let mut s = format!("# Equipamentos — {}\n\n", self.title.trim());
        if self.equipment.items.is_empty() {
            s.push_str("_Nenhum equipamento na lista ainda._\n");
            return s;
        }
        let total: f64 = self.equipment.items.iter().map(EquipmentItem::cost).sum();
        let packed = self.equipment.items.iter().filter(|i| i.packed).count();
        s.push_str(&format!(
            "{} item(ns) · {} conferido(s) · custo estimado {}\n\n",
            self.equipment.items.len(),
            packed,
            money_label(cur, total)
        ));
        let mut groups: Vec<(String, Vec<&EquipmentItem>)> = Vec::new();
        for item in &self.equipment.items {
            let cat = if item.category.trim().is_empty() {
                "sem categoria".to_string()
            } else {
                item.category.trim().to_string()
            };
            if let Some(g) = groups.iter_mut().find(|(c, _)| *c == cat) {
                g.1.push(item);
            } else {
                groups.push((cat, vec![item]));
            }
        }
        for (cat, items) in &groups {
            s.push_str(&format!("## {}\n\n", md_cell(cat)));
            s.push_str(&md_header(&[
                "item", "qtd", "origem", "diária", "dias", "custo", "retirada", "devolução", "responsável", "ok", "notas",
            ]));
            for item in items {
                let row = [
                    item.name.clone(),
                    item.qty.to_string(),
                    item.owner.clone(),
                    money_label(cur, item.rate),
                    fmt_decimal(item.days as f32),
                    money_label(cur, item.cost()),
                    item.pickup.clone(),
                    item.return_date.clone(),
                    item.responsible.clone(),
                    if item.packed { "sim".into() } else { "não".into() },
                    item.notes.clone(),
                ];
                s.push_str(&md_row(&row.iter().map(|x| md_cell(x)).collect::<Vec<_>>()));
            }
            s.push('\n');
        }
        if !self.equipment.notes.trim().is_empty() {
            s.push_str(&format!("**Notas:** {}\n", self.equipment.notes.trim()));
        }
        s
    }

    /// Prancha do storyboard (quadros importados do Techne) em Markdown.
    pub fn export_storyboard_md(&self) -> String {
        let mut s = format!("# Storyboard — {}\n\n", self.title.trim());
        if self.storyboard.frames.is_empty() {
            s.push_str("_Nenhum quadro ainda — importe um storyboard do Techne._\n");
            return s;
        }
        let mut meta: Vec<String> = Vec::new();
        if !self.storyboard.project_name.trim().is_empty() {
            meta.push(format!("projeto: {}", self.storyboard.project_name.trim()));
        }
        if !self.storyboard.source.trim().is_empty() {
            meta.push(format!("fonte: {}", self.storyboard.source.trim()));
        }
        if !self.storyboard.updated.trim().is_empty() {
            meta.push(format!("atualizado: {}", self.storyboard.updated.trim()));
        }
        meta.push(format!("{} quadros", self.storyboard.frames.len()));
        s.push_str(&format!("{}\n\n", meta.join(" · ")));
        for frame in &self.storyboard.frames {
            let title = if frame.name.trim().is_empty() {
                format!("Quadro {}", frame.number)
            } else {
                format!("Quadro {} — {}", frame.number, frame.name.trim())
            };
            let mut head = format!("## {}", md_cell(&title));
            let mut sub: Vec<String> = vec![format!("cena {}", frame.scene)];
            if !frame.shot_size.trim().is_empty() {
                sub.push(format!("plano: {}", frame.shot_size.trim()));
            }
            if frame.duration_sec > 0.0 {
                sub.push(format!("{:.1} s", frame.duration_sec));
            }
            if !frame.shot_id.trim().is_empty() {
                let label = self.shot_label(&frame.shot_id);
                if !label.is_empty() {
                    sub.push(format!("plano {label}"));
                }
            }
            head.push_str(&format!(" — {}", sub.join(" · ")));
            s.push_str(&head);
            s.push_str("\n\n");
            if !frame.description.trim().is_empty() {
                s.push_str(&format!("{}\n\n", frame.description.trim()));
            }
            if !frame.dialogue.trim().is_empty() {
                s.push_str(&format!("**Diálogo:** {}\n\n", frame.dialogue.trim()));
            }
            for (label, value) in [
                ("Câmera", &frame.camera),
                ("Som", &frame.sound),
                ("Notas", &frame.notes),
                ("Imagem", &frame.image),
            ] {
                if !value.trim().is_empty() {
                    s.push_str(&format!("- **{label}:** {}\n", md_cell(value)));
                }
            }
            s.push('\n');
        }
        s
    }

    /// Acordos de locação (location agreements) em Markdown.
    pub fn export_location_agreements_md(&self) -> String {
        let mut s = format!("# Acordos de locação — {}\n\n", self.title.trim());
        if self.locations.is_empty() {
            s.push_str("_Nenhuma locação cadastrada ainda._\n");
            return s;
        }
        let cur = self.budget_doc.currency.trim();
        for loc in &self.locations {
            let name = if loc.name.trim().is_empty() {
                loc.id.as_str()
            } else {
                loc.name.trim()
            };
            s.push_str(&format!("## {}\n\n", md_cell(name)));
            let a = &loc.agreement;
            let mut info: Vec<String> = vec![format!("status: {}", loc.status.label())];
            if a.signed {
                info.push(format!(
                    "assinado{}",
                    if a.signed_date.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" em {}", a.signed_date.trim())
                    }
                ));
            } else {
                info.push("acordo pendente".into());
            }
            s.push_str(&format!("{}\n\n", info.join(" · ")));
            for (label, value) in [
                ("Endereço", loc.address.as_str()),
                ("Proprietário/responsável", a.owner.as_str()),
                ("Contato", loc.contact.as_str()),
                ("Datas", a.start_date.as_str()),
                ("Até", a.end_date.as_str()),
                ("Horários", a.hours.as_str()),
                ("Áreas permitidas", a.areas.as_str()),
                ("Restrições", a.restrictions.as_str()),
                ("Sinalização/nome no filme", a.signage.as_str()),
                ("Seguro", a.insurance.as_str()),
                ("Restauração/danos", a.restoration.as_str()),
                ("Termos especiais", a.terms.as_str()),
            ] {
                if !value.trim().is_empty() {
                    s.push_str(&format!("- **{label}:** {}\n", md_cell(value.trim())));
                }
            }
            if a.fee > 0.0 {
                s.push_str(&format!("- **Valor:** {}\n", money_label(cur, a.fee)));
            }
            if a.deposit > 0.0 {
                s.push_str(&format!("- **Caução:** {}\n", money_label(cur, a.deposit)));
            }
            let terms = if a.terms.trim().is_empty() {
                LOCATION_TERMS_DEFAULT
            } else {
                a.terms.trim()
            };
            s.push_str(&format!("\n{}\n\n", terms));
            s.push_str("Assinatura do proprietário: ____________________  Data: __________\n\n");
            s.push_str("Assinatura da produção: ______________________  Data: __________\n\n");
        }
        s
    }

    /// Autorizações de imagem (talent releases) em Markdown.
    pub fn export_talent_md(&self) -> String {
        let mut s = format!("# Autorizações de imagem — {}\n\n", self.title.trim());
        if self.cast.is_empty() {
            s.push_str("_Nenhum integrante do elenco ainda._\n");
            return s;
        }
        let signed = self.cast.iter().filter(|c| c.release_signed).count();
        let cur = self.budget_doc.currency.trim();
        s.push_str(&format!(
            "{} integrante(s) · {signed} autorização(ões) assinada(s)\n\n",
            self.cast.len()
        ));
        for member in &self.cast {
            let name = if member.name.trim().is_empty() {
                "sem nome".to_string()
            } else {
                member.name.trim().to_string()
            };
            s.push_str(&format!("## {}\n\n", md_cell(&name)));
            let mut info: Vec<String> = Vec::new();
            if !member.character.trim().is_empty() {
                info.push(format!("personagem: {}", member.character.trim()));
            }
            info.push(if member.release_signed {
                format!(
                    "autorização assinada{}",
                    if member.release_date.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" em {}", member.release_date.trim())
                    }
                )
            } else {
                "autorização pendente".into()
            });
            if member.minor {
                info.push(format!(
                    "menor de idade · responsável: {}",
                    if member.guardian.trim().is_empty() {
                        "(preencher)"
                    } else {
                        member.guardian.trim()
                    }
                ));
            }
            s.push_str(&format!("{}\n\n", info.join(" · ")));
            for (label, value) in [
                ("Contato", member.contact.as_str()),
                ("Agente/representante", member.agent.as_str()),
                ("Notas", member.notes.as_str()),
            ] {
                if !value.trim().is_empty() {
                    s.push_str(&format!("- **{label}:** {}\n", md_cell(value.trim())));
                }
            }
            if member.fee > 0.0 {
                s.push_str(&format!("- **Cachê:** {}\n", money_label(cur, member.fee)));
            }
            if !member.scenes.is_empty() {
                let scenes: Vec<String> = member.scenes.iter().map(|n| n.to_string()).collect();
                s.push_str(&format!("- **Cenas:** {}\n", scenes.join(", ")));
            }
            let terms = if member.terms.trim().is_empty() {
                TALENT_TERMS_DEFAULT
            } else {
                member.terms.trim()
            };
            s.push_str(&format!("\n{}\n\n", terms));
            s.push_str("Assinatura do intérprete: ____________________  Data: __________\n\n");
            if member.minor {
                s.push_str("Assinatura do responsável: _________________  Data: __________\n\n");
            }
        }
        s
    }

    /// Memorandos de equipe (crew deal memos) em Markdown.
    pub fn export_crew_md(&self) -> String {
        let mut s = format!("# Memorandos de equipe — {}\n\n", self.title.trim());
        if self.crew.is_empty() {
            s.push_str("_Nenhum membro da equipe ainda._\n");
            return s;
        }
        let signed = self.crew.iter().filter(|m| m.signed).count();
        let cur = self.budget_doc.currency.trim();
        s.push_str(&format!(
            "{} membro(s) · {signed} memorando(s) assinado(s)\n\n",
            self.crew.len()
        ));
        for member in &self.crew {
            let name = if member.name.trim().is_empty() {
                "sem nome".to_string()
            } else {
                member.name.trim().to_string()
            };
            let role = if member.role.trim().is_empty() {
                "função a definir".to_string()
            } else {
                member.role.trim().to_string()
            };
            s.push_str(&format!("## {} — {}\n\n", md_cell(&name), md_cell(&role)));
            let mut info: Vec<String> = Vec::new();
            info.push(if member.signed {
                format!(
                    "memorando assinado{}",
                    if member.signed_date.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" em {}", member.signed_date.trim())
                    }
                )
            } else {
                "memorando pendente".into()
            });
            if member.days > 0 {
                info.push(format!("{} dia(s)", member.days));
            }
            if member.rate > 0.0 {
                info.push(format!("valor {}", money_label(cur, member.rate)));
            }
            s.push_str(&format!("{}\n\n", info.join(" · ")));
            for (label, value) in [
                ("Contato", member.contact.as_str()),
                ("Início", member.start_date.as_str()),
                ("Fim", member.end_date.as_str()),
                ("Atribuições", member.duties.as_str()),
                ("Crédito", member.credit.as_str()),
                ("Equipamento próprio", member.kit.as_str()),
                ("Notas", member.notes.as_str()),
            ] {
                if !value.trim().is_empty() {
                    s.push_str(&format!("- **{label}:** {}\n", md_cell(value.trim())));
                }
            }
            s.push_str(&format!("\n{}\n\n", CREW_TERMS_DEFAULT));
            s.push_str("Assinatura do membro: ______________________  Data: __________\n\n");
            s.push_str("Assinatura da produção: ____________________  Data: __________\n\n");
        }
        s
    }


    /// Catálogo dos sete sites, links do projeto e checklist em Markdown.
    pub fn export_sources_md(&self) -> String {
        let mut s = format!("# Fontes e pesquisa — {}\n\n", self.title.trim());
        s.push_str("## Sete sites para ter à mão\n\n");
        for src in SOURCES {
            s.push_str(&format!(
                "- **{}** ({}) — {} · {}\n",
                src.name, src.category, src.what_for, src.url
            ));
        }
        s.push_str("\n## Links do projeto\n\n");
        if self.research.links.is_empty() {
            s.push_str("_Nenhum link extra ainda._\n");
        } else {
            for link in &self.research.links {
                let title = if link.title.trim().is_empty() {
                    &link.url
                } else {
                    link.title.trim()
                };
                s.push_str(&format!("- **{}**", md_cell(title)));
                if !link.category.trim().is_empty() {
                    s.push_str(&format!(" ({})", md_cell(link.category.trim())));
                }
                if !link.url.trim().is_empty() {
                    s.push_str(&format!(" · {}", md_cell(link.url.trim())));
                }
                if !link.note.trim().is_empty() {
                    s.push_str(&format!(" — {}", md_cell(&link.note)));
                }
                s.push('\n');
            }
        }
        s.push_str("\n## Checklist de pré-produção\n\n");
        for step in self.checklist() {
            let mark = if step.done { "x" } else { " " };
            s.push_str(&format!(
                "- [{mark}] **{}** — {} ({}%)\n",
                step.title,
                step.detail,
                (step.progress * 100.0).round() as u32
            ));
        }
        s
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Letras de numeração de planos: 0 → A, 25 → Z, 26 → AA.
pub fn shot_letters(mut n: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    chars.reverse();
    String::from_utf8(chars).unwrap_or_default()
}

fn md_cell(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "")
        .replace('\n', " / ")
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .trim()
        .to_string()
}

fn md_header(cols: &[&str]) -> String {
    format!(
        "| {} |\n| {} |\n",
        cols.join(" | "),
        cols.iter().map(|_| "---").collect::<Vec<_>>().join(" | ")
    )
}

fn md_row(cells: &[String]) -> String {
    format!("| {} |\n", cells.join(" | "))
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn shot_md_row(project: &FilmProject, shot: &Shot) -> String {
    md_row(&[
        project.shot_label(&shot.id),
        md_cell(&shot.size),
        md_cell(&shot.lens),
        md_cell(&shot.movement),
        shot.int_ext.label().to_string(),
        shot.day_night.label().to_string(),
        md_cell(&shot.location),
        pages_label(shot.pages),
        fmt_decimal(shot.minutes),
        shot.priority.label().to_string(),
        shot.status.label().to_string(),
        md_cell(&shot.description),
        md_cell(&shot.sound),
        md_cell(&shot.reference),
        md_cell(&shot.notes),
    ])
}

const SHOT_MD_COLS: &[&str] = &[
    "nº",
    "tipo",
    "lente",
    "mov.",
    "INT/EXT",
    "D/N",
    "locação",
    "pág.",
    "min",
    "prior.",
    "status",
    "descrição",
    "som",
    "ref.",
    "notas",
];

fn clean_f32(v: f32) -> f32 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        0.0
    }
}

fn clean_f64(v: f64) -> f64 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        0.0
    }
}

/// Apara, descarta vazios e remove repetidos (sem diferenciar caixa/acento).
fn dedup_trim(items: &[String]) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for item in items {
        let s = item.trim();
        if s.is_empty() {
            continue;
        }
        let key = fold(s);
        if seen.insert(key) {
            out.push(s.to_string());
        }
    }
    out
}

/// Caminho relativo seguro dentro do cofre (sem `..`, raiz ou absolutos).
fn safe_rel_path(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') || path.starts_with('\\') {
        return false;
    }
    if path.contains('\\') || path.contains(':') {
        return false;
    }
    !path.split('/').any(|p| p == ".." || p.is_empty())
}

/// Dica de número de cena vinda do storyboard do Techne (`notes.scene`,
/// ou o primeiro número do nome do quadro).
fn parse_scene_hint(value: &serde_json::Value, name: &str) -> u32 {
    if let Some(s) = value.as_str() {
        if let Ok(n) = s.trim().parse::<u32>() {
            if n > 0 {
                return n;
            }
        }
    }
    if let Some(n) = value.as_u64() {
        if n > 0 && n <= u32::MAX as u64 {
            return n as u32;
        }
    }
    let digits: String = name
        .trim()
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok().filter(|n| *n > 0).unwrap_or(0)
}

/// Normaliza para comparação: minúsculas, sem acentos, espaços nas pontas.
pub fn fold(s: &str) -> String {
    s.trim()
        .nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn is_reserved_name(s: &str) -> bool {
    let up = s.to_ascii_uppercase();
    matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((up.starts_with("COM") || up.starts_with("LPT"))
            && up.len() == 4
            && up.as_bytes()[3].is_ascii_digit())
}

/// Slug seguro para pasta: `[a-z0-9-]`, sem acento, sem separador, nunca
/// vazio, nunca reservado do Windows, até 48 caracteres.
pub fn sanitize_slug(text: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in fold(text).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let mut s = out.trim_matches('-').to_string();
    if s.len() > 48 {
        s.truncate(48);
        s = s.trim_matches('-').to_string();
    }
    if s.is_empty() {
        s = "filme".into();
    }
    if is_reserved_name(&s) {
        s = format!("filme-{s}");
    }
    s
}

/// Um slug é válido se só tem `[a-z0-9-]`, não começa/termina com hífen,
/// tem até 64 caracteres e não é nome reservado.
pub fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !is_reserved_name(slug)
}

/// Caminho relativo de um filme no cofre; recusa slug inválido.
pub fn project_rel(slug: &str) -> Result<String, String> {
    if !valid_slug(slug) {
        return Err(format!("slug inválido: {slug:?}"));
    }
    Ok(format!("{FOLDER}/{slug}/{FILE_NAME}"))
}

fn sanitize_file_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') && !out.ends_with('.') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches(|c: char| c == '-' || c == '.').to_string();
    if trimmed.is_empty() {
        "export".into()
    } else if trimmed.len() > 80 {
        trimmed[..80]
            .trim_end_matches(|c: char| c == '-' || c == '.')
            .to_string()
    } else {
        trimmed
    }
}

/// `#rgb` ou `#rrggbb` → `#rrggbb` minúsculo.
pub fn normalize_hex(text: &str) -> Option<String> {
    let h = text.trim().trim_start_matches('#');
    let hex = if h.len() == 3 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!(
            "{}{}{}{}{}{}",
            &h[0..1],
            &h[0..1],
            &h[1..2],
            &h[1..2],
            &h[2..3],
            &h[2..3]
        )
    } else if h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
        h.to_string()
    } else {
        return None;
    };
    Some(format!("#{}", hex.to_ascii_lowercase()))
}

/// `#rrggbb` → componentes RGB.
pub fn hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let n = normalize_hex(hex)?;
    let p = |a: usize, b: usize| u8::from_str_radix(&n[a..b], 16).ok();
    Some([p(1, 3)?, p(3, 5)?, p(5, 7)?])
}

/// Páginas em oitavos (arredonda para o oitavo mais próximo).
pub fn eighths(pages: f32) -> u32 {
    if !pages.is_finite() || pages <= 0.0 {
        0
    } else {
        (pages * 8.0).round() as u32
    }
}

/// Fração de página no padrão de roteiro: `3/8`, `1`, `1 2/8`.
pub fn pages_label(pages: f32) -> String {
    let e = eighths(pages);
    if e == 0 {
        return "0".into();
    }
    let whole = e / 8;
    let frac = e % 8;
    match (whole, frac) {
        (0, f) => format!("{f}/8"),
        (w, 0) => format!("{w}"),
        (w, f) => format!("{w} {f}/8"),
    }
}

/// Minutos em texto curto: `45 min`, `1h`, `1h30`.
pub fn minutes_label(minutes: f32) -> String {
    if !minutes.is_finite() || minutes <= 0.0 {
        return "0 min".into();
    }
    let total = minutes.round() as i64;
    let h = total / 60;
    let m = total % 60;
    match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h{m:02}"),
    }
}

/// Valor monetário determinístico no estilo brasileiro (`R$ 1.234,56`).
pub fn money_label(currency: &str, value: f64) -> String {
    let v = if value.is_finite() { value } else { 0.0 };
    let neg = v < 0.0;
    let cents = (v.abs() * 100.0).round() as i64;
    let whole = cents / 100;
    let frac = cents % 100;
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    if frac > 0 {
        grouped.push_str(&format!(",{frac:02}"));
    }
    let cur = currency.trim();
    let sign = if neg { "-" } else { "" };
    match cur {
        "" => format!("{sign}{grouped}"),
        "R$" => format!("{sign}R$ {grouped}"),
        _ => format!("{sign}{cur} {grouped}"),
    }
}

fn fmt_decimal(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    if (v - v.round()).abs() < 0.0005 {
        format!("{}", v.round() as i64)
    } else {
        let mut s = format!("{v:.3}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

fn fmt_decimal_f64(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = v.round();
    if (v - r).abs() < 0.0005 {
        format!("{r:.0}")
    } else {
        let mut s = format!("{v:.3}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

fn parse_iso_date(text: &str) -> bool {
    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").is_ok()
}

fn unique_id(prefix: &str, all: &BTreeSet<String>, used: &BTreeSet<String>) -> String {
    let mut n = 1usize;
    loop {
        let cand = format!("{prefix}{n}");
        if !all.contains(&cand) && !used.contains(&cand) {
            return cand;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> FilmProject {
        let mut p = FilmProject::new("Cidade Submersa");
        p.logline = "Uma cidade que some à noite.".into();
        p.genre = "drama".into();
        p.format = "digital 4K".into();
        p.aspect = "2.39:1".into();
        p.target_runtime_min = 15;
        p.status = FilmStatus::PreProduction;
        p.crew.push(CrewMember {
            name: "Ana".into(),
            role: "direção".into(),
            contact: "ana@ex.com".into(),
            ..CrewMember::default()
        });
        p.budget = 12000.0;
        let s1 = p.add_shot(1);
        {
            let s = p.shot_mut(&s1).unwrap();
            s.description = "Travessia da ponte, \"chuva\", de dia".into();
            s.size = "geral".into();
            s.lens = "24mm".into();
            s.movement = "travelling".into();
            s.location = "Ponte Velha".into();
            s.int_ext = IntExt::Ext;
            s.day_night = DayNight::Day;
            s.pages = 0.375;
            s.minutes = 45.0;
            s.priority = Priority::High;
            s.status = ShotStatus::Ready;
            s.sound = "som de água".into();
        }
        let s2 = p.add_shot(1);
        {
            let s = p.shot_mut(&s2).unwrap();
            s.description = "Close no olhar".into();
            s.location = "Ponte Velha".into();
            s.minutes = 20.0;
            s.pages = 0.125;
        }
        let s3 = p.add_shot(2);
        {
            let s = p.shot_mut(&s3).unwrap();
            s.description = "Corredor vazio".into();
            s.location = "Casa Azul".into();
            s.int_ext = IntExt::Int;
            s.day_night = DayNight::Night;
            s.minutes = 30.0;
            s.pages = 1.0;
            s.status = ShotStatus::Pending;
        }
        let l1 = p.add_location("Casa Azul");
        {
            let l = p.location_mut(&l1).unwrap();
            l.rating = 4;
            l.cost = 800.0;
            l.status = LocationStatus::Approved;
            l.refs.push("https://exemplo.com/casa".into());
        }
        let l2 = p.add_location("Ponte Velha");
        {
            let l = p.location_mut(&l2).unwrap();
            l.rating = 5;
            l.cost = 1500.0;
        }
        p.look.direction = "azul lavado e concreto".into();
        p.add_swatch("#9BD3EA");
        let c = p.add_card();
        {
            let card = p.card_mut(&c).unwrap();
            card.caption = "luz de fim de tarde".into();
            card.category = "luz".into();
            card.source = "https://shotdeck.com/".into();
        }
        let d1 = p.add_day();
        {
            let d = p.day_mut(&d1).unwrap();
            d.date = "2027-03-10".into();
            d.call = "06:30".into();
            d.location = "Ponte Velha".into();
            d.crew.push("Ana".into());
        }
        p.assign_shot_to_day(&s1, &d1);
        p.assign_shot_to_day(&s2, &d1);
        p.sanitize();
        p
    }

    #[test]
    fn slug_is_safe_for_folders() {
        assert_eq!(sanitize_slug("Cidade Submersa!"), "cidade-submersa");
        assert_eq!(sanitize_slug("Ação / Ação"), "acao-acao");
        assert_eq!(sanitize_slug("  ../etc/passwd "), "etc-passwd");
        assert_eq!(sanitize_slug("CON"), "filme-con");
        assert_eq!(sanitize_slug(""), "filme");
        assert_eq!(sanitize_slug("///"), "filme");
        assert!(valid_slug(&sanitize_slug("Amélie")));
        assert!(!valid_slug("../fora"));
        assert!(!valid_slug("Filme/Outro"));
        assert!(!valid_slug(""));
        assert!(project_rel("../fora").is_err());
        assert!(project_rel("a/b").is_err());
        assert!(project_rel("cidade-submersa").is_ok());
        let mut p = FilmProject::new("x");
        p.id = "../../fora".into();
        p.sanitize();
        assert!(valid_slug(&p.id));
        assert!(!p.id.contains(".."));
        assert_eq!(sanitize_file_name("../../call sheet.md"), "call-sheet.md");
    }

    #[test]
    fn json_roundtrip_is_versioned_and_deterministic() {
        let p = sample();
        let a = p.to_json();
        let b = p.to_json();
        assert_eq!(a, b);
        assert!(a.contains("\"schema\": 1"));
        let back = FilmProject::from_json(&a).unwrap();
        assert_eq!(back, p);
        assert_eq!(back.to_json(), a);
    }

    #[test]
    fn corrupted_and_future_files_are_errors_not_panics() {
        assert!(FilmProject::from_json("{").is_err());
        assert!(FilmProject::from_json("[1,2,3]").is_err());
        assert!(FilmProject::from_json("{\"title\": 42}").is_err());
        assert!(FilmProject::from_json("{\"schema\": 999}")
            .unwrap_err()
            .contains("999"));
        let mut p = FilmProject::from_json("{").unwrap_or_else(|_| FilmProject::new("ok"));
        assert_eq!(p.title, "ok");
        let dir = tempfile::tempdir().unwrap();
        let film = dir.path().join(FOLDER).join("quebrado");
        std::fs::create_dir_all(&film).unwrap();
        std::fs::write(film.join(FILE_NAME), "{ nao e json").unwrap();
        let (list, errors) = FilmProject::scan(dir.path());
        assert!(list.is_empty());
        assert_eq!(errors.len(), 1);
        let good = sample();
        good.save(dir.path()).unwrap();
        let (list, errors) = FilmProject::scan(dir.path());
        assert_eq!(list.len(), 1);
        assert_eq!(errors.len(), 1);
        assert_eq!(list[0].id, "cidade-submersa");
        p.sanitize();
    }

    #[test]
    fn save_load_list_duplicate_delete_in_vault() {
        let dir = tempfile::tempdir().unwrap();
        let p = sample();
        let rel = p.save(dir.path()).unwrap();
        assert_eq!(rel, "Filme/cidade-submersa/filme.json");
        assert!(dir.path().join(&rel).is_file());
        let loaded = FilmProject::load(dir.path(), "cidade-submersa").unwrap();
        assert_eq!(loaded, p);
        let other = FilmProject::new("Outro filme");
        other.save(dir.path()).unwrap();
        let list = FilmProject::list(dir.path());
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "Cidade Submersa");
        let dup = p.duplicate(dir.path(), Some("Cidade Submersa")).unwrap();
        assert_ne!(dup.id, p.id);
        assert_eq!(dup.title, "Cidade Submersa");
        assert!(dir
            .path()
            .join(format!("Filme/{}/filme.json", dup.id))
            .is_file());
        let dup2 = p.duplicate(dir.path(), None).unwrap();
        assert!(dup2.title.contains("cópia"));
        FilmProject::delete(dir.path(), &dup.id).unwrap();
        assert!(FilmProject::load(dir.path(), &dup.id).is_err());
        assert!(FilmProject::delete(dir.path(), "../fora").is_err());
        assert!(FilmProject::load(dir.path(), "../fora").is_err());
    }

    #[test]
    fn labels_follow_scene_and_position() {
        let mut p = FilmProject::new("Numeração");
        let a = p.add_shot(1);
        let b = p.add_shot(1);
        let c = p.add_shot(2);
        let d = p.add_shot(1);
        assert_eq!(p.shot_label(&a), "1A");
        assert_eq!(p.shot_label(&b), "1B");
        assert_eq!(p.shot_label(&c), "2A");
        assert_eq!(p.shot_label(&d), "1C");
        assert!(p.reorder_shot(&d, -1));
        assert_eq!(p.shot_label(&d), "1B");
        assert_eq!(p.shot_label(&b), "1C");
        assert!(!p.reorder_shot(&a, -1));
        assert!(p.move_shot_to_scene(&b, 2, Some(0)));
        assert_eq!(p.shot_label(&b), "2A");
        assert_eq!(p.shot_label(&c), "2B");
        assert_eq!(p.shot_label(&d), "1B");
        let groups = p.grouped_shots();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(groups[1].1.len(), 2);
        let removed = p.remove_shot(&d).unwrap();
        assert_eq!(removed.id, d);
        assert_eq!(p.shots.len(), 3);
        assert_eq!(shot_letters(26), "AA");
    }

    #[test]
    fn totals_pages_and_filters_are_stable() {
        let mut p = sample();
        let t = p.shot_totals();
        assert_eq!(t.count, 3);
        assert_eq!(t.scenes, 2);
        assert!((t.minutes - 95.0).abs() < 1e-4);
        assert!((t.pages - 1.5).abs() < 1e-4);
        assert_eq!((t.pending, t.ready, t.filmed, t.cut), (2, 1, 0, 0));
        assert_eq!(pages_label(0.375), "3/8");
        assert_eq!(pages_label(1.25), "1 2/8");
        assert_eq!(pages_label(0.0), "0");
        assert_eq!(minutes_label(95.0), "1h35");
        assert_eq!(minutes_label(30.0), "30 min");
        let a = p.shot("s1").unwrap();
        assert_eq!(a.pages_label(), "3/8");
        let f = ShotFilter {
            status: Some(ShotStatus::Ready),
            ..ShotFilter::default()
        };
        assert_eq!(p.filter_shots(&f).len(), 1);
        let f = ShotFilter {
            query: "CORREDOR".into(),
            ..ShotFilter::default()
        };
        assert_eq!(p.filter_shots(&f).len(), 1);
        let f = ShotFilter {
            scene: Some(2),
            ..ShotFilter::default()
        };
        assert_eq!(p.filter_shots(&f)[0].id, "s3");
        let f = ShotFilter {
            query: "nada".into(),
            ..ShotFilter::default()
        };
        assert!(p.filter_shots(&f).is_empty());
        p.add_shot(3);
        assert_eq!(p.shot_label("s4"), "3A");
    }

    #[test]
    fn checklist_progress_is_real() {
        let mut p = FilmProject::new("Checklist");
        let steps = p.checklist();
        assert_eq!(steps.len(), 4);
        assert_eq!(
            steps.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec!["shots", "locations", "look", "schedule"]
        );
        assert_eq!(p.checklist_progress(), 0.0);
        p = sample();
        let steps = p.checklist();
        assert!(steps[0].done, "planejados completos");
        assert!(steps[1].done, "locação aprovada");
        assert_eq!(steps[2].progress, 1.0);
        assert!(!steps[3].done, "s3 ainda sem dia");
        let before = p.checklist_progress();
        let d1 = p.days[0].id.clone();
        let s3 = p.shots.iter().find(|s| s.id == "s3").unwrap().id.clone();
        assert!(p.assign_shot_to_day(&s3, &d1));
        let after = p.checklist_progress();
        assert!(after > before);
        assert!(p.checklist()[3].done);
        assert_eq!(p.checklist_progress(), 1.0);
        assert_eq!(p.summary().progress, 100);
    }

    #[test]
    fn strips_move_between_days_without_losing_shot_data() {
        let mut p = sample();
        let d1 = p.days[0].id.clone();
        let d2 = p.add_day();
        assert_eq!(p.days[1].label, "Dia 2");
        assert_eq!(p.day_load(&d1).shots, 2);
        assert!((p.day_minutes(&d1) - 65.0).abs() < 1e-4);
        let before = p.shot("s1").unwrap().clone();
        assert!(p.assign_shot_to_day("s1", &d2));
        assert_eq!(p.shot("s1").unwrap(), &before);
        assert_eq!(p.strips.iter().filter(|s| s.shot_id == "s1").count(), 1);
        assert_eq!(p.assigned_day("s1"), Some(d2.as_str()));
        assert_eq!(p.day_load(&d1).shots, 1);
        assert_eq!(p.day_load(&d2).shots, 1);
        assert!(p.reorder_strip("s1", 1) == false);
        assert!(p.assign_shot_to_day("s3", &d2));
        assert!(p.reorder_strip("s3", -1));
        let order: Vec<String> = p
            .day_strips(&d2)
            .iter()
            .map(|s| s.shot_id.clone())
            .collect();
        assert_eq!(order, vec!["s3".to_string(), "s1".to_string()]);
        assert!(p.unassign_shot("s1").is_some());
        assert_eq!(p.assigned_day("s1"), None);
        assert_eq!(p.unscheduled_shots().len(), 1);
        p.assign_shot_to_day("s1", &d2);
        let day = p.remove_day(&d2).unwrap();
        assert_eq!(day.id, d2);
        assert!(p.strips.iter().all(|s| s.day_id != d2));
        assert_eq!(p.shots.len(), 3, "planos continuam após remover diária");
        assert!(p.shots.iter().all(|s| p.shot(&s.id).is_some()));
    }

    #[test]
    fn day_load_alerts_at_eight_and_ten_hours() {
        let mut p = FilmProject::new("Carga");
        let a = p.add_shot(1);
        let _b = p.add_shot(1);
        let d = p.add_day();
        p.assign_shot_to_day(&a, &d);
        p.shot_mut(&a).unwrap().minutes = 500.0;
        let load = p.day_load(&d);
        assert!(load.over_eight && !load.over_ten);
        let alerts = p.validate();
        assert!(alerts
            .iter()
            .any(|x| x.level == AlertLevel::Warn && x.text.contains("acima de 8 h")));
        p.shot_mut(&a).unwrap().minutes = 620.0;
        let load = p.day_load(&d);
        assert!(load.over_eight && load.over_ten);
        let alerts = p.validate();
        assert!(alerts
            .iter()
            .any(|x| x.level == AlertLevel::Error && x.text.contains("acima de 10 h")));
        assert!(alerts.iter().any(|x| x.text.contains("sem dia")));
    }

    #[test]
    fn locations_compare_by_rating_cost_and_name() {
        let p = sample();
        let ids = |v: Vec<&FilmLocation>| v.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
        let by_rating = p.sorted_locations(LocationSort::Rating);
        assert_eq!(by_rating[0].name, "Ponte Velha");
        assert_eq!(by_rating[1].name, "Casa Azul");
        let by_cost = p.sorted_locations(LocationSort::Cost);
        assert_eq!(by_cost[0].name, "Casa Azul");
        assert_eq!(by_cost[1].name, "Ponte Velha");
        let by_name = p.sorted_locations(LocationSort::Name);
        assert_eq!(by_name[0].name, "Casa Azul");
        assert_eq!(ids(by_name).len(), 2);
        let mut q = p.clone();
        let id = q.locations[0].id.clone();
        let removed = q.remove_location(&id).unwrap();
        assert_eq!(removed.id, id);
        assert_eq!(q.locations.len(), 1);
        q.locations[0].rating = 9;
        q.locations[0].cost = f64::NAN;
        q.sanitize();
        assert_eq!(q.locations[0].rating, 5);
        assert_eq!(q.locations[0].cost, 0.0);
    }

    #[test]
    fn lookbook_palette_hex_and_operations() {
        assert_eq!(normalize_hex("#ABC"), Some("#aabbcc".into()));
        assert_eq!(normalize_hex("9bd3ea"), Some("#9bd3ea".into()));
        assert_eq!(normalize_hex("nope"), None);
        assert_eq!(hex_rgb("#9BD3EA"), Some([0x9b, 0xd3, 0xea]));
        let mut p = FilmProject::new("Look");
        let c = p.add_swatch("#fff").unwrap();
        assert_eq!(c, "#ffffff");
        assert!(p.add_swatch("#fff").is_none());
        assert!(p.add_swatch("zzz").is_none());
        assert_eq!(p.look.palette.len(), 1);
        let id = p.add_card();
        p.card_mut(&id).unwrap().caption = "x".into();
        assert_eq!(p.look.cards.len(), 1);
        assert!(p.remove_card(&id).is_some());
        assert!(p.remove_swatch(0));
        assert!(!p.remove_swatch(0));
        p.look.cards.push(LookCard::default());
        p.sanitize();
        assert!(!p.look.cards[0].id.is_empty());
    }

    #[test]
    fn sources_catalog_has_the_seven_sites() {
        assert_eq!(SOURCES.len(), 7);
        let mut ids = BTreeSet::new();
        for s in SOURCES {
            assert!(ids.insert(s.id), "id único");
            assert!(s.url.starts_with("https://"));
            assert!(!s.what_for.is_empty() && !s.category.is_empty());
        }
        let names: Vec<&str> = SOURCES.iter().map(|s| s.name).collect();
        for expected in [
            "StudioBinder",
            "ShotDeck",
            "IMDb",
            "The Black List",
            "FilmFreeway",
            "No Film School",
            "Filmmaker Magazine",
        ] {
            assert!(names.contains(&expected), "{expected}");
        }
        let mut p = sample();
        let id = p.add_link();
        {
            let l = p.link_mut(&id).unwrap();
            l.title = "Roteiro aberto".into();
            l.url = "https://exemplo.com/roteiro".into();
            l.note = "ler depois".into();
        }
        let md = p.export_sources_md();
        for s in SOURCES {
            assert!(md.contains(s.name));
        }
        assert!(md.contains("Roteiro aberto"));
        assert!(p.remove_link(&id).is_some());
    }

    #[test]
    fn exports_are_deterministic_and_escape_fields() {
        let mut p = sample();
        let md = p.export_shot_list_md();
        assert_eq!(md, p.export_shot_list_md());
        assert!(md.contains("# Lista de planos — Cidade Submersa"));
        assert!(md.contains("## Cena 1"));
        assert!(md.contains("1A"));
        assert!(md.contains("Travessia da ponte, \"chuva\", de dia"));
        assert!(md.contains("3/8"));
        assert!(md.contains("95 min") || md.contains("1h35"));
        let csv = p.export_shot_list_csv();
        assert_eq!(csv, p.export_shot_list_csv());
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[0].starts_with("numero,cena,plano,"));
        assert_eq!(lines.len(), 4);
        assert!(lines[1].starts_with("1A,1,1,"));
        assert!(lines[1].contains("\"Travessia da ponte, \"\"chuva\"\", de dia\""));
        assert!(lines[2].contains(",0.125,1,20,"));
        let loc = p.export_locations_md();
        assert!(loc.contains("Ponte Velha"));
        assert!(loc.contains("Casa Azul"));
        assert!(loc.contains("5/5"));
        let look = p.export_lookbook_md();
        assert!(look.contains("#9bd3ea"));
        assert!(look.contains("luz de fim de tarde"));
        let sched = p.export_schedule_md();
        assert!(sched.contains("# Cronograma — Cidade Submersa"));
        assert!(sched.contains("## Dia 1"));
        assert!(sched.contains("Corredor vazio"));
        let call = p.export_call_sheet_md(&p.days[0].id).unwrap();
        assert!(call.contains("# Call sheet — Dia 1"));
        assert!(call.contains("06:30"));
        assert!(p.export_call_sheet_md("nao-existe").is_none());
        let dir = tempfile::tempdir().unwrap();
        let rel = p.write_export(dir.path(), "../fora/lista.md", &md).unwrap();
        assert!(rel.starts_with("Filme/cidade-submersa/exports/"));
        assert!(!rel.contains(".."));
        assert_eq!(std::fs::read_to_string(dir.path().join(&rel)).unwrap(), md);
    }

    #[test]
    fn validation_and_sanitize_catch_problems() {
        let mut p = sample();
        p.title = "  ".into();
        p.shots[0].minutes = -5.0;
        p.shots[0].description.clear();
        p.shots[0].location.clear();
        p.strips.push(Strip {
            shot_id: "fantasma".into(),
            day_id: p.days[0].id.clone(),
            order: 99,
        });
        p.shots.push(Shot::new("s1", 0));
        p.look.palette.push("roxo".into());
        let alerts = p.validate();
        assert!(alerts.iter().any(
            |a| a.level == AlertLevel::Error && a.text.contains("sem id")
                || a.text.contains("repetidos")
        ));
        assert!(alerts.iter().any(|a| a.text.contains("sem descrição")));
        assert!(alerts.iter().any(|a| a.text.contains("sem locação")));
        assert!(alerts.iter().any(|a| a.text.contains("fantasma")));
        assert!(alerts.iter().any(|a| a.text.contains("cor inválida")));
        assert!(alerts.iter().any(|a| a.text.contains("tempo inválido")));
        p.sanitize();
        assert_eq!(p.title, "Sem título");
        assert_eq!(p.shots[0].minutes, 0.0);
        assert!(p.strips.iter().all(|s| s.shot_id != "fantasma"));
        assert_eq!(p.look.palette, vec!["#9bd3ea".to_string()]);
        assert!(p.shots.iter().all(|s| s.scene >= 1));
        let ids: BTreeSet<&str> = p.shots.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), p.shots.len());
        let one = FilmProject::from_json("{\"title\":\"x\",\"schema\":0}").unwrap();
        assert_eq!(one.schema, SCHEMA);
        assert_eq!(one.id, "x");
    }

    #[test]
    fn documents_progress_and_exports_are_derived_from_data() {
        let mut p = sample();
        assert!(!p.doc_progress(DocKind::Script).ready);
        let sc = p.add_scene();
        {
            let scene = p.scene_mut(&sc).unwrap();
            scene.heading = "INT. COZINHA - NOITE".into();
            scene.location = "Casa".into();
            scene.synopsis = "Ela encontra a carta.".into();
            scene.body = "A porta range.".into();
            scene.pages = 0.25;
            scene.breakdown.cast.push("Ana".into());
            scene.breakdown.props.push("carta".into());
            scene.breakdown.props.push("carta".into());
            scene.breakdown.done = true;
        }
        assert!(p.doc_progress(DocKind::Script).ready);
        assert!(p.doc_progress(DocKind::Breakdown).ready);
        let bi = p.add_budget_item();
        if let Some(item) = p.budget_item_mut(&bi) {
            item.category = "produção".into();
            item.description = "Câmera".into();
            item.qty = 1.0;
            item.days = 2.0;
            item.rate = 500.0;
            item.actual = 400.0;
        }
        assert!((p.budget_doc.total_planned() - 1000.0).abs() < 1e-6);
        p.budget_doc.contingency_pct = 10.0;
        assert!((p.budget_doc.grand_total() - 1100.0).abs() < 1e-6);
        assert!(p.doc_progress(DocKind::Budget).ready);
        let eq = p.add_equipment();
        if let Some(item) = p.equipment_mut(&eq) {
            item.name = "Lente 35mm".into();
            item.qty = 2;
            item.rate = 100.0;
            item.days = 2.0;
            item.packed = true;
        }
        assert!((p.equipment.items[0].cost() - 400.0).abs() < 1e-6);
        assert!(p.doc_progress(DocKind::Equipment).ready);
        let cast = p.add_cast();
        if let Some(c) = p.cast_mut(&cast) {
            c.name = "Bia".into();
            c.character = "Ela".into();
            c.scenes.push(1);
            c.release_signed = true;
        }
        assert!(p.doc_progress(DocKind::Talent).ready);
        let crew = p.add_crew();
        if let Some(m) = p.crew_mut(&crew) {
            m.name = "Caio".into();
            m.role = "som".into();
            m.signed = true;
        }
        for m in &mut p.crew {
            m.signed = true;
            m.rate = 100.0;
            m.days = 1;
        }
        assert!(p.doc_progress(DocKind::Crew).ready);
        // sanitize dá ids e elimina duplicatas da decupagem
        p.crew[0].id.clear();
        p.cast[0].id.clear();
        p.budget_doc.items[0].id.clear();
        p.equipment.items[0].id.clear();
        p.scene_mut(&sc).unwrap().id.clear();
        p.sanitize();
        assert!(!p.crew[0].id.is_empty());
        assert!(!p.cast[0].id.is_empty());
        assert!(!p.budget_doc.items[0].id.is_empty());
        assert!(!p.equipment.items[0].id.is_empty());
        assert!(!p.script.scenes[0].id.is_empty());
        assert_eq!(p.script.scenes[0].breakdown.props, vec!["carta".to_string()]);
        let script_md = p.export_script_md();
        assert_eq!(script_md, p.export_script_md());
        assert!(script_md.contains("INT. COZINHA - NOITE"));
        let b_md = p.export_breakdown_md();
        assert!(b_md.contains("**Objetos de cena:** carta"));
        let budget_md = p.export_budget_md();
        assert!(budget_md.contains("Top sheet"));
        assert!(budget_md.contains("Câmera"));
        assert!(budget_md.contains("1.100"));
        let eq_md = p.export_equipment_md();
        assert!(eq_md.contains("Lente 35mm"));
        let talent_md = p.export_talent_md();
        assert!(talent_md.contains("Bia"));
        assert!(talent_md.contains("assinada"));
        let crew_md = p.export_crew_md();
        assert!(crew_md.contains("Caio"));
        assert!(crew_md.contains("som"));
        let loc_md = p.export_location_agreements_md();
        assert!(loc_md.contains("Acordos de locação"));
        assert!(loc_md.contains("Assinatura do proprietário"));
    }

    #[test]
    fn call_sheet_export_brings_safety_cast_and_equipment() {
        let mut p = sample();
        let day_id = p.days[0].id.clone();
        {
            let day = p.day_mut(&day_id).unwrap();
            day.call = "07:00".into();
            day.call_info.shooting_call = "08:00".into();
            day.call_info.hospital_name = "Hospital Central".into();
            day.call_info.hospital_address = "Rua A, 1".into();
            day.call_info.hospital_phone = "192".into();
            day.call_info.emergency = "192".into();
            day.call_info.weather = "sol".into();
            day.call_info.version = "v2".into();
        }
        let cast = p.add_cast();
        if let Some(c) = p.cast_mut(&cast) {
            c.name = "Dora".into();
            c.character = "Ela".into();
            c.contact = "dora@ex.com".into();
            c.days.push(day_id.clone());
            c.release_signed = true;
        }
        let eq = p.add_equipment();
        if let Some(i) = p.equipment_mut(&eq) {
            i.name = "Rebelde".into();
            i.owner = "próprio".into();
            i.packed = true;
        }
        let md = p.export_call_sheet_md(&day_id).unwrap();
        assert!(md.contains("# Call sheet — Dia 1"));
        assert!(md.contains("chamada de filmagem: 08:00"));
        assert!(md.contains("Hospital Central"));
        assert!(md.contains("Dora"));
        assert!(md.contains("Rebelde"));
        assert!(p.doc_progress(DocKind::CallSheet).detail.contains("1/1"));
    }

    #[test]
    fn storyboard_imports_from_techne_and_syncs_shots() {
        let dir = tempfile::tempdir().unwrap();
        let sb_dir = dir.path().join("Storyboards");
        std::fs::create_dir_all(&sb_dir).unwrap();
        let path = sb_dir.join("Cena.storyboard");
        let mut doc = crate::board::doc::BoardDoc::new("animatic", 320, 180, "#ffffff", 12);
        doc.board["frames"][0]["name"] = serde_json::json!("Abertura");
        doc.board["frames"][0]["notes"]["scene"] = serde_json::json!("3");
        doc.board["frames"][0]["notes"]["shot"] = serde_json::json!("wide shot");
        doc.board["frames"][0]["notes"]["action"] = serde_json::json!("Ela entra na cozinha.");
        doc.board["frames"][0]["notes"]["camera"] = serde_json::json!("fixa");
        doc.board["frames"][0]["notes"]["sound"] = serde_json::json!("chuva");
        doc.add_frame(1);
        doc.board["frames"][1]["notes"]["shot"] = serde_json::json!("close-up");
        doc.board["frames"][1]["notes"]["action"] = serde_json::json!("Ela olha a carta.");
        doc.save(&path, |_, _| None).unwrap();

        let mut p = FilmProject::new("Filme Teste");
        let info = p
            .import_storyboard(dir.path(), "Storyboards/Cena.storyboard")
            .unwrap();
        assert_eq!(info.frames, 2);
        assert_eq!(info.images, 2);
        assert_eq!(p.storyboard.frames.len(), 2);
        assert_eq!(p.storyboard.frames[0].scene, 3);
        assert_eq!(p.storyboard.frames[0].shot_size, "wide shot");
        assert_eq!(p.storyboard.frames[0].description, "Ela entra na cozinha.");
        assert_eq!(p.storyboard.frames[1].shot_size, "close-up");
        assert_eq!(p.storyboard.frames[1].scene, 1);
        assert_eq!(p.storyboard.project_name, "Filme Teste");
        assert!(p.storyboard.frames[0].image.starts_with("Filme/filme-teste/storyboard/"));
        assert!(dir.path().join(&p.storyboard.frames[0].image).is_file());
        assert!(p.import_storyboard(dir.path(), "../fora.storyboard").is_err());

        // escrever no filme e sincronizar com a lista de planos
        p.storyboard.frames[0].shot_size = "close shot".into();
        p.storyboard.frames[0].description = "Texto escrito no filme.".into();
        let (created, updated) = p.sync_storyboard_to_shots();
        assert_eq!(created, 2);
        assert_eq!(updated, 2);
        assert_eq!(p.shots.len(), 2);
        let id0 = p.storyboard.frames[0].shot_id.clone();
        let shot0 = p.shot(&id0).unwrap();
        assert_eq!(shot0.scene, 3);
        assert_eq!(shot0.size, "close shot");
        assert_eq!(shot0.description, "Texto escrito no filme.");
        assert_eq!(shot0.sound, "chuva");
        assert_eq!(p.storyboard.frames[0].shot_id, id0);
        let (created2, _) = p.sync_storyboard_to_shots();
        assert_eq!(created2, 0, "não duplica planos já ligados");
        assert_eq!(p.shots.len(), 2);
        let md = p.export_storyboard_md();
        assert!(md.contains("close shot"));
        assert!(md.contains("Ela olha a carta."));

        // reimportar preserva o texto escrito no filme e atualiza a imagem
        p.storyboard.frames[0].scene = 1;
        p.storyboard.frames[0].duration_sec = 9.0;
        let info2 = p
            .import_storyboard(dir.path(), "Storyboards/Cena.storyboard")
            .unwrap();
        assert_eq!(info2.frames, 2);
        assert_eq!(p.storyboard.frames[0].description, "Texto escrito no filme.");
        assert_eq!(p.storyboard.frames[0].shot_size, "close shot");
        assert_eq!(p.storyboard.frames[0].shot_id, id0);
        assert_eq!(p.storyboard.frames[0].scene, 1, "cena editada no filme é preservada");
        assert_eq!(p.storyboard.frames[0].duration_sec, 9.0, "duração editada é preservada");
    }

    #[test]
    fn duplicar_filme_copia_as_imagens_do_storyboard() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = sample();
        let folder = dir.path().join("Filme/cidade-submersa/storyboard");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("quadro.png"), b"png-falso").unwrap();
        p.storyboard.frames.push(StoryboardFrame {
            id: "sb1".into(),
            scene: 1,
            number: 1,
            image: "Filme/cidade-submersa/storyboard/quadro.png".into(),
            source: "Storyboards/Cena.storyboard".into(),
            ..StoryboardFrame::default()
        });
        p.save(dir.path()).unwrap();
        let copy = p.duplicate(dir.path(), Some("Cópia")).unwrap();
        assert_ne!(copy.id, p.id);
        assert!(copy.storyboard.frames[0].image.starts_with(&format!("Filme/{}/storyboard/", copy.id)));
        assert!(dir.path().join(&copy.storyboard.frames[0].image).is_file());
        assert_eq!(dir.path().join(&copy.storyboard.frames[0].image).file_name().unwrap(), "quadro.png");
        // apagar o original não quebra a imagem da cópia
        FilmProject::delete(dir.path(), &p.id).unwrap();
        assert!(dir.path().join(&copy.storyboard.frames[0].image).is_file());
    }
}
