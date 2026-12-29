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
use std::collections::BTreeSet;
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
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub contact: String,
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
        for shot in &mut self.shots {
            shot.scene = shot.scene.max(1);
            shot.pages = clean_f32(shot.pages);
            shot.minutes = clean_f32(shot.minutes);
            let id = shot.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("s{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("s{next}");
                }
                next += 1;
                used.insert(cand.clone());
                shot.id = cand;
            } else {
                shot.id = id;
            }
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
        for (i, day) in self.days.iter_mut().enumerate() {
            let id = day.id.trim().to_string();
            if id.is_empty() || !used.insert(id.clone()) {
                let mut cand = format!("d{next}");
                while all.contains(&cand) || used.contains(&cand) {
                    next += 1;
                    cand = format!("d{next}");
                }
                next += 1;
                used.insert(cand.clone());
                day.id = cand;
            } else {
                day.id = id;
            }
            day.label = day.label.trim().to_string();
            if day.label.is_empty() {
                day.label = format!("Dia {}", i + 1);
            }
            day.crew = day
                .crew
                .iter()
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
        }

        // strips: só pares válidos, um strip por plano
        let shot_ids: BTreeSet<String> = self.shots.iter().map(|s| s.id.clone()).collect();
        let day_ids: BTreeSet<String> = self.days.iter().map(|d| d.id.clone()).collect();
        let mut seen_shots: BTreeSet<String> = BTreeSet::new();
        self.strips.retain(|s| {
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
        if !dir.is_dir() {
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
        let slug = sanitize_slug(&self.id);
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
        let mut n = self
            .days
            .iter()
            .filter_map(|d| {
                d.label
                    .trim()
                    .strip_prefix("Dia ")
                    .and_then(|x| x.trim().parse::<u32>().ok())
            })
            .max()
            .unwrap_or(0)
            .max(self.days.len() as u32)
            + 1;
        let mut label = format!("Dia {n}");
        while self.days.iter().any(|d| fold(&d.label) == fold(&label)) {
            n += 1;
            label = format!("Dia {n}");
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
            .map(|s| s.order + 1)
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
                !d.date.trim().is_empty() && !d.location.trim().is_empty() && !d.crew.is_empty()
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
        for day in &self.days {
            let name = if day.label.trim().is_empty() {
                day.id.as_str()
            } else {
                day.label.as_str()
            };
            if !day.date.trim().is_empty() && !parse_iso_date(&day.date) {
                push(
                    AlertLevel::Warn,
                    format!("{name} com data inválida ({}); use AAAA-MM-DD.", day.date),
                );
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
        for shot in self.ordered_shots() {
            let row = [
                self.shot_label(&shot.id),
                shot.scene.to_string(),
                shot.scene.to_string(),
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
                    format!("R$ {}", fmt_decimal(loc.cost as f32))
                } else {
                    "—".into()
                },
                loc.address.clone(),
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
            s.push_str(&format!("## {name}\n\n"));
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
        let mut s = format!(
            "# Call sheet — {name}\n\n**Filme:** {}\n\n",
            self.title.trim()
        );
        s.push_str(&self.day_body_md(day));
        Some(s)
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
                    s.push_str(&format!(" ({})", link.category.trim()));
                }
                if !link.url.trim().is_empty() {
                    s.push_str(&format!(" · {}", link.url.trim()));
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
    s.replace('\r', "")
        .replace('\n', " / ")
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

/// Normaliza para comparação: minúsculas, sem acentos, espaços nas pontas.
fn fold(s: &str) -> String {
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
}
