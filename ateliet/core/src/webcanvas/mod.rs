//! webcanvas: o modelo sem janela de um canvas de páginas web.
//!
//! Um canvas é um documento nomeado: quadros (páginas), trilhas entre eles,
//! zonas nomeadas, a vista (pan/zoom) e a pilha de fechados. O arquivo é um
//! JSON versionado em `.anima/ateliet/webcanvas/<nome>.json`, gravado de
//! forma atômica pela interface. Este módulo não conhece egui nem WKWebView:
//! só dados, geometria (reusando `crate::canvas::Rect`), regras de
//! navegação, vivacidade, tidy e exportação. Tudo aqui é testável sem janela.
//!
//! Regras que o modelo garante:
//! - só `http:`, `https:` e `about:blank` entram num quadro;
//! - fechar um quadro guarda-o na pilha de fechados e reparenta os filhos
//!   para o avô (a trilha do pai fechado sai; as dos filhos sobem);
//! - uma trilha nunca liga um quadro a ele mesmo nem duplica o par;
//! - JSON desconhecido é preservado (`extra`), JSON corrompido vira erro
//!   tratável, nunca pânico.

use crate::canvas::Rect;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Versão do schema gravado. Leitores aceitam versões menores ou iguais e
/// preservam campos que não conhecem; versão maior é erro explícito.
pub const SCHEMA: u32 = 1;

/// Tamanho padrão de um quadro novo, em unidades do mundo (1 = 1 pt a zoom 1).
pub const FRAME_W: f64 = 720.0;
pub const FRAME_H: f64 = 520.0;
pub const FRAME_MIN_W: f64 = 240.0;
pub const FRAME_MIN_H: f64 = 160.0;
/// Folga entre um pai e o filho que nasce ao lado dele.
pub const CHILD_GAP: f64 = 48.0;
/// Abaixo deste zoom nenhum quadro fica vivo (vira miniatura/placeholder).
pub const LIVE_MIN_ZOOM: f64 = 0.45;
/// Máximo de views vivas ao mesmo tempo e de views aquecidas de fundo.
pub const MAX_LIVE: usize = 8;
pub const MAX_WARM: usize = 14;
/// Quantos fechados a pilha guarda.
pub const MAX_CLOSED: usize = 50;

pub type Id = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameState {
    /// Ainda não carregou nesta sessão (não disparar rede só por existir).
    Dormant,
    Loading,
    Ready,
    Error,
}

impl Default for FrameState {
    fn default() -> Self {
        FrameState::Dormant
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub id: Id,
    pub url: String,
    #[serde(default)]
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// De onde este quadro veio (o pai da bifurcação), se veio de algum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// Estado de carregamento; é da sessão, mas gravar não faz mal: ao
    /// reabrir, tudo volta a `Dormant` (ver `Canvas::wake`).
    #[serde(default)]
    pub state: FrameState,
    /// Último uso (contador monotônico do canvas), para o LRU de vivacidade.
    #[serde(default)]
    pub used: u64,
    /// Campos de versões futuras, preservados na ida e volta.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Frame {
    pub fn rect(&self) -> Rect {
        Rect { x: self.x, y: self.y, w: self.w, h: self.h }
    }
    pub fn host(&self) -> String {
        host_of(&self.url)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Trail {
    pub from: Id,
    pub to: Id,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub id: Id,
    pub name: String,
    /// Cor como `#rrggbb` (a interface traduz para o tema).
    pub color: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Zone {
    pub fn rect(&self) -> Rect {
        Rect { x: self.x, y: self.y, w: self.w, h: self.h }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewState {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for ViewState {
    fn default() -> Self {
        ViewState { x: 0.0, y: 0.0, zoom: 1.0 }
    }
}

/// Um quadro fechado, reabrível com posição e pai.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Closed {
    pub frame: Frame,
    #[serde(default)]
    pub trails: Vec<Trail>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub schema: u32,
    pub name: String,
    #[serde(default)]
    pub frames: Vec<Frame>,
    #[serde(default)]
    pub trails: Vec<Trail>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub view: ViewState,
    #[serde(default)]
    pub closed: Vec<Closed>,
    #[serde(default)]
    pub next_id: Id,
    #[serde(default)]
    pub clock: u64,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Canvas {
    pub fn new(name: &str) -> Canvas {
        Canvas {
            schema: SCHEMA,
            name: name.to_string(),
            frames: Vec::new(),
            trails: Vec::new(),
            zones: Vec::new(),
            view: ViewState::default(),
            closed: Vec::new(),
            next_id: 1,
            clock: 0,
            extra: Default::default(),
        }
    }

    fn alloc(&mut self) -> Id {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    pub fn frame(&self, id: Id) -> Option<&Frame> {
        self.frames.iter().find(|f| f.id == id)
    }
    pub fn frame_mut(&mut self, id: Id) -> Option<&mut Frame> {
        self.frames.iter_mut().find(|f| f.id == id)
    }

    /// Cria um quadro. `url` já deve vir normalizada por `normalize_url`;
    /// URL fora da política devolve `None` e nada muda.
    pub fn add_frame(&mut self, url: &str, at: (f64, f64), parent: Option<Id>) -> Option<Id> {
        let url = normalize_url(url)?;
        let id = self.alloc();
        let used = self.tick();
        self.frames.push(Frame {
            id,
            url,
            title: String::new(),
            x: at.0,
            y: at.1,
            w: FRAME_W,
            h: FRAME_H,
            parent: parent.filter(|p| self.frame(*p).is_some()),
            state: FrameState::Dormant,
            used,
            extra: Default::default(),
        });
        if let Some(p) = parent {
            self.connect(p, id);
        }
        Some(id)
    }

    /// Bifurca: o filho nasce à direita do pai, sem sobrepor o pai nem os
    /// irmãos que já ocupam aquela faixa (desce até achar lugar livre).
    pub fn fork(&mut self, parent: Id, url: &str) -> Option<Id> {
        let p = self.frame(parent)?.rect();
        let mut x = p.x + p.w + CHILD_GAP;
        let mut y = p.y;
        let mut placed = false;
        // procura uma vaga na coluna à direita; se a coluna encher, avança
        // outra coluna. Limite generoso: canvas de pesquisa, não planilha.
        'place: for _ in 0..64 {
            let cand = Rect { x, y, w: FRAME_W, h: FRAME_H };
            if !self.frames.iter().any(|f| f.rect().intersects(&cand)) {
                placed = true;
                break 'place;
            }
            y += FRAME_H + CHILD_GAP;
            if y > p.y + 6.0 * (FRAME_H + CHILD_GAP) {
                x += FRAME_W + CHILD_GAP;
                y = p.y;
            }
        }
        // Nenhuma vaga livre nas 64 tentativas: abre uma coluna nova em vez de
        // empilhar o filho sobre o que já existe.
        if !placed {
            let right = self.frames.iter().map(|f| f.x + f.w).fold(f64::NEG_INFINITY, f64::max);
            x = right + CHILD_GAP;
            y = p.y;
        }
        self.add_frame(url, (x, y), Some(parent))
    }

    /// O quadro que já mostra esta URL (comparação normalizada), se houver:
    /// a interface oferece pular para ele em vez de duplicar.
    pub fn find_by_url(&self, url: &str) -> Option<Id> {
        let want = normalize_url(url)?;
        self.frames.iter().find(|f| normalize_url(&f.url).as_deref() == Some(&want)).map(|f| f.id)
    }

    pub fn move_frame(&mut self, id: Id, x: f64, y: f64) {
        if let Some(f) = self.frame_mut(id) {
            f.x = x;
            f.y = y;
        }
    }

    pub fn resize_frame(&mut self, id: Id, w: f64, h: f64) {
        if let Some(f) = self.frame_mut(id) {
            f.w = w.max(FRAME_MIN_W);
            f.h = h.max(FRAME_MIN_H);
        }
    }

    pub fn touch(&mut self, id: Id) {
        let used = self.tick();
        if let Some(f) = self.frame_mut(id) {
            f.used = used;
        }
    }

    pub fn set_url(&mut self, id: Id, url: &str) -> bool {
        let Some(url) = normalize_url(url) else { return false };
        match self.frame_mut(id) {
            Some(f) => {
                f.url = url;
                f.state = FrameState::Loading;
                true
            }
            None => false,
        }
    }

    pub fn set_title(&mut self, id: Id, title: &str) {
        if let Some(f) = self.frame_mut(id) {
            let t = title.trim();
            if !t.is_empty() {
                f.title = t.chars().take(300).collect();
            }
        }
    }

    /// Fecha um quadro: vai para a pilha de fechados, os filhos sobem para
    /// o avô (ou ficam soltos) e as trilhas acompanham.
    pub fn close_frame(&mut self, id: Id) -> bool {
        let Some(pos) = self.frames.iter().position(|f| f.id == id) else { return false };
        let frame = self.frames.remove(pos);
        let grandparent = frame.parent.filter(|g| self.frame(*g).is_some());
        let mut kept_trails = Vec::new();
        for t in std::mem::take(&mut self.trails) {
            if t.to == id {
                kept_trails.push(t); // a de entrada, para reabrir igual
            } else if t.from == id {
                if let Some(g) = grandparent {
                    if g != t.to {
                        self.trails.push(Trail { from: g, to: t.to });
                    }
                }
                kept_trails.push(t);
            } else {
                self.trails.push(t);
            }
        }
        self.dedupe_trails();
        for f in &mut self.frames {
            if f.parent == Some(id) {
                f.parent = grandparent;
            }
        }
        self.closed.push(Closed { frame, trails: kept_trails });
        if self.closed.len() > MAX_CLOSED {
            self.closed.remove(0);
        }
        true
    }

    /// Reabre o último fechado (ou o de `id`), restaurando trilhas cujas
    /// pontas ainda existem.
    pub fn reopen_closed(&mut self, id: Option<Id>) -> Option<Id> {
        let pos = match id {
            Some(id) => self.closed.iter().position(|c| c.frame.id == id)?,
            None => self.closed.len().checked_sub(1)?,
        };
        let closed = self.closed.remove(pos);
        let fid = closed.frame.id;
        if self.frame(fid).is_some() {
            return Some(fid);
        }
        let mut frame = closed.frame;
        frame.state = FrameState::Dormant;
        if frame.parent.is_some_and(|p| self.frame(p).is_none()) {
            frame.parent = None;
        }
        self.frames.push(frame);
        for t in closed.trails {
            self.connect(t.from, t.to);
        }
        Some(fid)
    }

    pub fn connect(&mut self, from: Id, to: Id) -> bool {
        if from == to || self.frame(from).is_none() || self.frame(to).is_none() {
            return false;
        }
        if self.trails.contains(&Trail { from, to }) {
            return false;
        }
        self.trails.push(Trail { from, to });
        true
    }

    pub fn disconnect(&mut self, from: Id, to: Id) -> bool {
        let before = self.trails.len();
        self.trails.retain(|t| !(t.from == from && t.to == to));
        self.trails.len() != before
    }

    fn dedupe_trails(&mut self) {
        let mut seen = HashSet::new();
        self.trails.retain(|t| t.from != t.to && seen.insert(*t));
    }

    // ── zonas ────────────────────────────────────────────────────────────

    pub fn add_zone(&mut self, name: &str, color: &str, rect: Rect) -> Id {
        let id = self.alloc();
        self.zones.push(Zone {
            id,
            name: name.to_string(),
            color: color.to_string(),
            x: rect.x,
            y: rect.y,
            w: rect.w.max(80.0),
            h: rect.h.max(80.0),
            extra: Default::default(),
        });
        id
    }

    /// Quadros cujo centro está dentro da zona: são os que ela carrega.
    pub fn zone_members(&self, zone: Id) -> Vec<Id> {
        let Some(z) = self.zones.iter().find(|z| z.id == zone) else { return Vec::new() };
        let r = z.rect();
        self.frames
            .iter()
            .filter(|f| {
                let (cx, cy) = (f.x + f.w / 2.0, f.y + f.h / 2.0);
                cx >= r.x && cx <= r.x + r.w && cy >= r.y && cy <= r.y + r.h
            })
            .map(|f| f.id)
            .collect()
    }

    /// Arrasta a zona e carrega os quadros contidos junto.
    pub fn move_zone(&mut self, zone: Id, dx: f64, dy: f64) {
        let members = self.zone_members(zone);
        if let Some(z) = self.zones.iter_mut().find(|z| z.id == zone) {
            z.x += dx;
            z.y += dy;
        }
        for id in members {
            if let Some(f) = self.frame_mut(id) {
                f.x += dx;
                f.y += dy;
            }
        }
    }

    pub fn remove_zone(&mut self, zone: Id) -> bool {
        let before = self.zones.len();
        self.zones.retain(|z| z.id != zone);
        self.zones.len() != before
    }

    // ── vista e vivacidade ───────────────────────────────────────────────

    /// A caixa que contém todos os quadros (e zonas), para enquadrar tudo.
    pub fn bounds(&self) -> Option<Rect> {
        let mut it = self.frames.iter().map(|f| f.rect()).chain(self.zones.iter().map(|z| z.rect()));
        let first = it.next()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x + first.w, first.y + first.h);
        for r in it {
            x0 = x0.min(r.x);
            y0 = y0.min(r.y);
            x1 = x1.max(r.x + r.w);
            y1 = y1.max(r.y + r.h);
        }
        Some(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
    }

    /// Quais quadros merecem view viva agora: intersectam a viewport (em
    /// coordenadas do mundo), o zoom passa do limiar, não estão cobertos
    /// por diálogo (`covered`) e cabem no teto — os mais recentemente
    /// usados primeiro, o foco sempre dentro.
    pub fn live_set(&self, viewport: Rect, zoom: f64, covered: bool, focus: Option<Id>) -> Vec<Id> {
        if covered {
            return Vec::new();
        }
        if zoom < LIVE_MIN_ZOOM && focus.is_none() {
            return Vec::new();
        }
        let mut cand: Vec<&Frame> = self
            .frames
            .iter()
            .filter(|f| f.rect().intersects(&viewport) || Some(f.id) == focus)
            .collect();
        cand.sort_by(|a, b| {
            let fa = Some(a.id) == focus;
            let fb = Some(b.id) == focus;
            fb.cmp(&fa).then(b.used.cmp(&a.used)).then(a.id.cmp(&b.id))
        });
        cand.truncate(MAX_LIVE);
        cand.iter().map(|f| f.id).collect()
    }

    /// Ordem de despejo LRU das views aquecidas: ids vivos/aquecidos fora
    /// do conjunto vivo, do menos usado para o mais, até caber em MAX_WARM.
    pub fn evict(&self, warm: &[Id], live: &[Id]) -> Vec<Id> {
        if warm.len() <= MAX_WARM {
            return Vec::new();
        }
        let live: HashSet<Id> = live.iter().copied().collect();
        let mut rest: Vec<Id> = warm.iter().copied().filter(|id| !live.contains(id)).collect();
        rest.sort_by_key(|id| self.frame(*id).map(|f| f.used).unwrap_or(0));
        rest.truncate(warm.len() - MAX_WARM);
        rest
    }

    /// Ao reabrir: nada carrega sozinho; estados voltam a dormentes.
    pub fn wake(&mut self) {
        for f in &mut self.frames {
            f.state = FrameState::Dormant;
        }
    }

    // ── tidy e exportação ────────────────────────────────────────────────

    /// Arruma cada trilha em árvore: raízes à esquerda, filhos em coluna à
    /// direita do pai, sem sobreposição dentro da árvore. Quadros soltos
    /// (sem trilha) ficam onde estão. Devolve quantos quadros se moveram.
    pub fn tidy(&mut self) -> usize {
        let children = self.children_map();
        let has_parent: HashSet<Id> = self.trails.iter().map(|t| t.to).collect();
        let mut roots: Vec<Id> = self
            .frames
            .iter()
            .filter(|f| !has_parent.contains(&f.id) && children.contains_key(&f.id))
            .map(|f| f.id)
            .collect();
        roots.sort_by(|a, b| {
            let (fa, fb) = (self.frame(*a), self.frame(*b));
            match (fa, fb) {
                (Some(fa), Some(fb)) => fa.y.total_cmp(&fb.y).then(fa.x.total_cmp(&fb.x)),
                _ => a.cmp(b),
            }
        });
        let mut moved = 0;
        let mut cursor_y = roots.iter().filter_map(|id| self.frame(*id)).map(|f| f.y).fold(f64::INFINITY, f64::min);
        if !cursor_y.is_finite() {
            return 0;
        }
        for root in roots {
            let (rx, _) = self.frame(root).map(|f| (f.x, f.y)).unwrap_or((0.0, 0.0));
            let height = self.tidy_subtree(root, rx, cursor_y, &children, &mut HashSet::new(), &mut moved);
            cursor_y += height + CHILD_GAP * 2.0;
        }
        moved
    }

    fn children_map(&self) -> HashMap<Id, Vec<Id>> {
        let mut map: HashMap<Id, Vec<Id>> = HashMap::new();
        for t in &self.trails {
            if self.frame(t.from).is_some() && self.frame(t.to).is_some() {
                map.entry(t.from).or_default().push(t.to);
            }
        }
        for kids in map.values_mut() {
            kids.sort_by(|a, b| {
                let (fa, fb) = (self.frame(*a), self.frame(*b));
                match (fa, fb) {
                    (Some(fa), Some(fb)) => fa.y.total_cmp(&fb.y).then(a.cmp(b)),
                    _ => a.cmp(b),
                }
            });
            kids.dedup();
        }
        map
    }

    /// Posiciona a subárvore com o topo em `y`; devolve a altura ocupada.
    /// `seen` corta ciclos (trilha desenhada à mão pode fechar um laço).
    fn tidy_subtree(
        &mut self,
        id: Id,
        x: f64,
        y: f64,
        children: &HashMap<Id, Vec<Id>>,
        seen: &mut HashSet<Id>,
        moved: &mut usize,
    ) -> f64 {
        if !seen.insert(id) {
            return 0.0;
        }
        let (w, h) = self.frame(id).map(|f| (f.w, f.h)).unwrap_or((FRAME_W, FRAME_H));
        if let Some(f) = self.frame_mut(id) {
            if (f.x - x).abs() > 0.5 || (f.y - y).abs() > 0.5 {
                *moved += 1;
            }
            f.x = x;
            f.y = y;
        }
        let kids = children.get(&id).cloned().unwrap_or_default();
        if kids.is_empty() {
            return h;
        }
        let mut cy = y;
        for kid in kids {
            let kh = self.tidy_subtree(kid, x + w + CHILD_GAP, cy, children, seen, moved);
            if kh > 0.0 {
                cy += kh + CHILD_GAP;
            }
        }
        (cy - CHILD_GAP - y).max(h)
    }

    /// A trilha como lista Markdown aninhada: raízes e, recuados, os filhos.
    /// Soltos entram no fim, sem recuo. Ciclos são cortados na revisita.
    pub fn export_markdown(&self) -> String {
        let children = self.children_map();
        let has_parent: HashSet<Id> = self.trails.iter().map(|t| t.to).collect();
        let mut out = String::new();
        let mut seen = HashSet::new();
        let mut roots: Vec<&Frame> = self.frames.iter().filter(|f| !has_parent.contains(&f.id)).collect();
        roots.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        for root in roots {
            self.export_node(root.id, 0, &children, &mut seen, &mut out);
        }
        // o que sobrou está num ciclo: entra solto, uma vez cada
        let rest: Vec<Id> = self.frames.iter().map(|f| f.id).filter(|id| !seen.contains(id)).collect();
        for id in rest {
            self.export_node(id, 0, &children, &mut seen, &mut out);
        }
        out
    }

    fn export_node(
        &self,
        id: Id,
        depth: usize,
        children: &HashMap<Id, Vec<Id>>,
        seen: &mut HashSet<Id>,
        out: &mut String,
    ) {
        if !seen.insert(id) {
            return;
        }
        let Some(f) = self.frame(id) else { return };
        let label = if f.title.trim().is_empty() { host_of(&f.url) } else { f.title.trim().to_string() };
        let label = label.replace('[', "\\[").replace(']', "\\]");
        out.push_str(&format!("{}- [{}]({})\n", "  ".repeat(depth), label, f.url));
        if let Some(kids) = children.get(&id) {
            for kid in kids.clone() {
                self.export_node(kid, depth + 1, children, seen, out);
            }
        }
    }

    /// Busca no canvas por título ou URL (sem caixa): ids em ordem de uso.
    pub fn search(&self, query: &str) -> Vec<Id> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<&Frame> = self
            .frames
            .iter()
            .filter(|f| f.title.to_lowercase().contains(&q) || f.url.to_lowercase().contains(&q))
            .collect();
        hits.sort_by(|a, b| b.used.cmp(&a.used));
        hits.iter().map(|f| f.id).collect()
    }

    // ── arquivo ──────────────────────────────────────────────────────────

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// Lê um canvas. Erro é texto para a interface mostrar; nunca pânico.
    /// Campos desconhecidos sobrevivem em `extra`; quadros com URL fora da
    /// política são descartados (o arquivo pode ter sido editado à mão).
    pub fn from_json(text: &str) -> Result<Canvas, String> {
        let mut canvas: Canvas =
            serde_json::from_str(text).map_err(|e| format!("webcanvas ilegível: {e}"))?;
        if canvas.schema > SCHEMA {
            return Err(format!(
                "webcanvas de uma versão mais nova (schema {} > {SCHEMA})",
                canvas.schema
            ));
        }
        canvas.frames.retain(|f| normalize_url(&f.url).is_some() && f.w > 0.0 && f.h > 0.0);
        let ids: HashSet<Id> = canvas.frames.iter().map(|f| f.id).collect();
        canvas.trails.retain(|t| ids.contains(&t.from) && ids.contains(&t.to));
        canvas.dedupe_trails();
        for f in &mut canvas.frames {
            f.w = f.w.max(FRAME_MIN_W);
            f.h = f.h.max(FRAME_MIN_H);
            if f.parent.is_some_and(|p| !ids.contains(&p)) {
                f.parent = None;
            }
        }
        let max_id = canvas
            .frames
            .iter()
            .map(|f| f.id)
            .chain(canvas.zones.iter().map(|z| z.id))
            .chain(canvas.closed.iter().map(|c| c.frame.id))
            .max()
            .unwrap_or(0);
        canvas.next_id = canvas.next_id.max(max_id + 1).max(1);
        if !canvas.view.zoom.is_finite() || canvas.view.zoom <= 0.0 {
            canvas.view.zoom = 1.0;
        }
        canvas.view.zoom = canvas.view.zoom.clamp(0.05, 4.0);
        canvas.wake();
        Ok(canvas)
    }
}

/// A política de navegação, num lugar só: `http`, `https` e `about:blank`.
/// Devolve a URL normalizada (o que o usuário digitou sem esquema ganha
/// `https://` se parecer um domínio; texto com espaços vira busca? Não:
/// sem busca embutida — devolve `None` e a interface explica).
pub fn normalize_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if s == "about:blank" {
        return Some(s.to_string());
    }
    let candidate = if s.contains("://") {
        s.to_string()
    } else if !s.contains(char::is_whitespace) && s.contains('.') {
        format!("https://{s}")
    } else {
        return None;
    };
    let url = url::Url::parse(&candidate).ok()?;
    match url.scheme() {
        "http" | "https" => {
            url.host_str()?;
            Some(url.to_string())
        }
        _ => None,
    }
}

/// `true` se a navegação pode acontecer dentro do quadro. É a mesma regra
/// que o lado nativo aplica em `decidePolicy` (defesa em profundidade).
pub fn navigation_allowed(url: &str) -> bool {
    if url == "about:blank" {
        return true;
    }
    match url::Url::parse(url) {
        Ok(u) => matches!(u.scheme(), "http" | "https") && u.host_str().is_some(),
        Err(_) => false,
    }
}

pub fn host_of(url: &str) -> String {
    if url == "about:blank" {
        return "em branco".into();
    }
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string())
}

/// Nome de arquivo seguro para um canvas: sem separadores nem pontos
/// iniciais, com teto de tamanho. `None` se não sobrar nada.
pub fn file_stem(name: &str) -> Option<String> {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') { c } else { '-' })
        .collect();
    let cleaned = cleaned.trim_matches(['-', ' ', '.']).to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.chars().take(80).collect())
    }
}

/// O caminho da aba na sessão: `webcanvas:<nome>`, como `leitor:estante`.
pub fn tab_path(name: &str) -> String {
    format!("webcanvas:{name}")
}
pub fn tab_name(path: &str) -> Option<&str> {
    path.strip_prefix("webcanvas:").filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas_with(urls: &[&str]) -> (Canvas, Vec<Id>) {
        let mut c = Canvas::new("pesquisa");
        let ids = urls
            .iter()
            .enumerate()
            .map(|(i, u)| c.add_frame(u, (i as f64 * 800.0, 0.0), None).unwrap())
            .collect();
        (c, ids)
    }

    #[test]
    fn politica_de_url() {
        assert_eq!(normalize_url("example.com").as_deref(), Some("https://example.com/"));
        assert_eq!(normalize_url(" http://a.b/c ").as_deref(), Some("http://a.b/c"));
        assert_eq!(normalize_url("about:blank").as_deref(), Some("about:blank"));
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "data:text/html,x", "ftp://a.b", "duas palavras", ""] {
            assert_eq!(normalize_url(bad), None, "{bad}");
            assert!(!navigation_allowed(bad), "{bad}");
        }
        assert!(navigation_allowed("https://example.com/x?y=1"));
    }

    #[test]
    fn bifurcar_ao_lado_sem_sobrepor() {
        let (mut c, ids) = canvas_with(&["https://a.example/"]);
        let filho = c.fork(ids[0], "https://b.example/").unwrap();
        let (p, f) = (c.frame(ids[0]).unwrap().rect(), c.frame(filho).unwrap().rect());
        assert!(f.x >= p.x + p.w, "filho à direita do pai");
        assert!(!p.intersects(&f));
        assert_eq!(c.frame(filho).unwrap().parent, Some(ids[0]));
        assert!(c.trails.contains(&Trail { from: ids[0], to: filho }));
        // segundo filho desce, não empilha sobre o primeiro
        let filho2 = c.fork(ids[0], "https://c.example/").unwrap();
        assert!(!c.frame(filho).unwrap().rect().intersects(&c.frame(filho2).unwrap().rect()));
    }

    #[test]
    fn bifurcar_sem_vaga_abre_coluna_nova() {
        let (mut c, ids) = canvas_with(&["https://a.example/"]);
        let p = c.frame(ids[0]).unwrap().rect();
        // um quadro gigante ocupa toda a área de busca: as 64 tentativas falham
        let muralha = c.add_frame("https://muralha.example/", (p.x + p.w + CHILD_GAP, p.y), None).unwrap();
        c.resize_frame(muralha, 20_000.0, 20_000.0);
        let filho = c.fork(ids[0], "https://b.example/").unwrap();
        let r = c.frame(filho).unwrap().rect();
        assert!(r.x >= p.x + p.w, "continua à direita do pai: {r:?}");
        for f in &c.frames {
            if f.id != filho {
                assert!(!f.rect().intersects(&r), "nasceu sobre {}", f.id);
            }
        }
    }

    #[test]
    fn fechar_reparenta_e_reabre() {
        let mut c = Canvas::new("x");
        let a = c.add_frame("https://a.example/", (0.0, 0.0), None).unwrap();
        let b = c.fork(a, "https://b.example/").unwrap();
        let d = c.fork(b, "https://d.example/").unwrap();
        assert!(c.close_frame(b));
        assert_eq!(c.frame(d).unwrap().parent, Some(a), "filho sobe para o avô");
        assert!(c.trails.contains(&Trail { from: a, to: d }));
        assert!(c.frame(b).is_none());
        let back = c.reopen_closed(None).unwrap();
        assert_eq!(back, b);
        assert_eq!(c.frame(b).unwrap().parent, Some(a));
        assert!(c.trails.contains(&Trail { from: a, to: b }));
    }

    #[test]
    fn trilhas_sem_duplicar_nem_laco() {
        let (mut c, ids) = canvas_with(&["https://a.example/", "https://b.example/"]);
        assert!(c.connect(ids[0], ids[1]));
        assert!(!c.connect(ids[0], ids[1]));
        assert!(!c.connect(ids[0], ids[0]));
        assert!(c.disconnect(ids[0], ids[1]));
        assert!(!c.disconnect(ids[0], ids[1]));
    }

    #[test]
    fn zona_carrega_contidos() {
        let (mut c, ids) = canvas_with(&["https://a.example/", "https://b.example/"]);
        let z = c.add_zone("tema", "#7a9e7e", Rect { x: -10.0, y: -10.0, w: 900.0, h: 700.0 });
        assert_eq!(c.zone_members(z), vec![ids[0]]);
        c.move_zone(z, 100.0, 50.0);
        assert_eq!(c.frame(ids[0]).unwrap().x, 100.0);
        assert_eq!(c.frame(ids[1]).unwrap().x, 800.0, "fora da zona não anda");
    }

    #[test]
    fn vivacidade_respeita_zoom_teto_e_dialogo() {
        let mut c = Canvas::new("x");
        let mut ids = Vec::new();
        for i in 0..12 {
            ids.push(c.add_frame("https://a.example/", (i as f64 * 10.0, 0.0), None).unwrap());
        }
        let vp = Rect { x: -100.0, y: -100.0, w: 4000.0, h: 1000.0 };
        assert!(c.live_set(vp, 0.2, false, None).is_empty(), "longe, nada vivo");
        assert!(c.live_set(vp, 1.0, true, None).is_empty(), "diálogo por cima esconde tudo");
        let live = c.live_set(vp, 1.0, false, Some(ids[0]));
        assert_eq!(live.len(), MAX_LIVE);
        assert_eq!(live[0], ids[0], "foco primeiro");
        // fora da viewport não vive
        let longe = Rect { x: 100_000.0, y: 0.0, w: 100.0, h: 100.0 };
        assert!(c.live_set(longe, 1.0, false, None).is_empty());
        // LRU: despeja os menos usados além do teto de aquecidas
        let evict = c.evict(&ids, &live);
        assert_eq!(ids.len() - evict.len(), MAX_WARM.min(ids.len()));
    }

    #[test]
    fn tidy_em_arvore_sem_sobrepor() {
        let mut c = Canvas::new("x");
        let a = c.add_frame("https://a.example/", (0.0, 500.0), None).unwrap();
        let b = c.add_frame("https://b.example/", (50.0, 520.0), None).unwrap();
        let d = c.add_frame("https://d.example/", (90.0, 540.0), None).unwrap();
        let e = c.add_frame("https://e.example/", (3000.0, 3000.0), None).unwrap();
        c.connect(a, b);
        c.connect(a, d);
        c.tidy();
        let (ra, rb, rd) = (c.frame(a).unwrap().rect(), c.frame(b).unwrap().rect(), c.frame(d).unwrap().rect());
        assert!(rb.x > ra.x + ra.w - 1.0 && rd.x > ra.x + ra.w - 1.0);
        assert!(!rb.intersects(&rd), "irmãos empilhados sem sobrepor");
        assert_eq!(c.frame(e).unwrap().x, 3000.0, "solto fica onde estava");
    }

    #[test]
    fn exporta_markdown_aninhado() {
        let mut c = Canvas::new("x");
        let a = c.add_frame("https://a.example/", (0.0, 0.0), None).unwrap();
        c.set_title(a, "origem");
        let b = c.fork(a, "https://b.example/pagina").unwrap();
        c.set_title(b, "filho [nota]");
        let _solto = c.add_frame("https://c.example/", (0.0, 900.0), None).unwrap();
        let md = c.export_markdown();
        assert!(md.contains("- [origem](https://a.example/)"), "{md}");
        assert!(md.contains("  - [filho \\[nota\\]](https://b.example/pagina)"), "{md}");
        assert!(md.contains("- [c.example](https://c.example/)"), "{md}");
    }

    #[test]
    fn ida_e_volta_preserva_desconhecido() {
        let (mut c, ids) = canvas_with(&["https://a.example/"]);
        c.extra.insert("futuro".into(), serde_json::json!({"x": 1}));
        c.frame_mut(ids[0]).unwrap().extra.insert("cor".into(), serde_json::json!("azul"));
        c.view = ViewState { x: -40.0, y: 12.0, zoom: 0.8 };
        let back = Canvas::from_json(&c.to_json()).unwrap();
        assert_eq!(back.extra["futuro"]["x"], 1);
        assert_eq!(back.frame(ids[0]).unwrap().extra["cor"], "azul");
        assert_eq!(back.view.zoom, 0.8);
        assert_eq!(back.frame(ids[0]).unwrap().state, FrameState::Dormant, "reabrir não carrega");
    }

    #[test]
    fn arquivo_corrompido_e_versao_futura() {
        assert!(Canvas::from_json("{não é json").is_err());
        assert!(Canvas::from_json(r#"{"schema":99,"name":"x"}"#).is_err());
        // quadro com esquema proibido é descartado, o resto sobrevive
        let c = Canvas::from_json(
            r#"{"schema":1,"name":"x","frames":[
                {"id":1,"url":"file:///etc/passwd","x":0,"y":0,"w":720,"h":520},
                {"id":2,"url":"https://a.example/","x":0,"y":0,"w":720,"h":520}],
               "trails":[{"from":1,"to":2}]}"#,
        )
        .unwrap();
        assert_eq!(c.frames.len(), 1);
        assert!(c.trails.is_empty());
        assert!(c.next_id > 2);
    }

    #[test]
    fn busca_e_duplicado() {
        let (mut c, ids) = canvas_with(&["https://a.example/artigo", "https://b.example/"]);
        c.set_title(ids[0], "Buraco de Coelho");
        assert_eq!(c.search("coelho"), vec![ids[0]]);
        assert_eq!(c.search("B.EXAMPLE"), vec![ids[1]]);
        assert_eq!(c.find_by_url("a.example/artigo"), Some(ids[0]));
        assert_eq!(c.find_by_url("https://z.example/"), None);
    }

    #[test]
    fn nome_de_arquivo_e_aba() {
        assert_eq!(file_stem("pesquisa / ia").as_deref(), Some("pesquisa - ia"));
        assert_eq!(file_stem("///"), None);
        assert_eq!(tab_name(&tab_path("pesquisa")), Some("pesquisa"));
        assert_eq!(tab_name("nota.md"), None);
    }

    /// Mede o custo de `live_set` e `search` com 1000 quadros em grade
    /// 40x25 (passo 900x650). Rode com `cargo test -- --ignored bench_`.
    #[test]
    #[ignore]
    fn bench_virtualizacao() {
        let mut c = Canvas::new("bench");
        for i in 0..1000 {
            let x = (i % 40) as f64 * 900.0;
            let y = (i / 40) as f64 * 650.0;
            let url = format!("https://exemplo{i}.com/pagina");
            assert!(c.add_frame(&url, (x, y), None).is_some(), "quadro {i}");
        }
        let viewport = Rect { x: 0.0, y: 0.0, w: 1600.0, h: 1000.0 };
        let reps = 200u32;

        let t0 = std::time::Instant::now();
        let mut vivos: Vec<Id> = Vec::new();
        for _ in 0..reps {
            vivos = c.live_set(viewport, 1.0, false, None);
        }
        let live_us = t0.elapsed().as_micros() as f64 / reps as f64;

        let t1 = std::time::Instant::now();
        let mut acertos: Vec<Id> = Vec::new();
        for _ in 0..reps {
            acertos = c.search("exemplo42");
        }
        let search_us = t1.elapsed().as_micros() as f64 / reps as f64;

        println!(
            "bench_virtualizacao: quadros={} vivos_na_viewport={} ({:.1}us/chamada) acertos={} ({:.1}us/chamada)",
            c.frames.len(),
            vivos.len(),
            live_us,
            acertos.len(),
            search_us
        );
        assert!(vivos.len() <= 12, "vivos na viewport: {}", vivos.len());
        assert!(acertos.len() >= 1, "acertos: {}", acertos.len());
    }
}
