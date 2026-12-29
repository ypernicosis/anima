//! Dock arrastável dos estúdios.
//!
//! Um modelo de layout pequeno e serializável — cada folha é um grupo de abas
//! (`tabs` + aba `active`), cada nó interno é uma divisão com `ratio` (lado a
//! lado ou empilhado), e o layout guarda o `focus` (o painel ativo do grupo em
//! foco). Em cima dele vem a persistência do workspace por estúdio no cofre
//! (`.anima/techne/workspaces/<estúdio>.json`, com fallback seguro quando o
//! arquivo está corrompido) e o desenho/interação em egui: arrastar aba para
//! reordenar, soltar sobre outro grupo ou sobre a borda de um painel para
//! dividir, arrastar o divisor para redimensionar e fechar a aba.
//!
//! O cromo compartilhado (`studio_ui` → `App::dock_shell`) desenha este dock
//! na base de todo estúdio; os estúdios não precisam saber que ele existe.

use crate::studios::Kind;
use crate::theme::{mix, Palette};
use eframe::egui::{self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Ui};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Menor proporção que um lado de uma divisão pode ter.
pub const MIN_RATIO: f32 = 0.08;
/// Maior proporção que um lado de uma divisão pode ter.
pub const MAX_RATIO: f32 = 0.92;
/// Altura da faixa de abas de um grupo, em pontos.
pub const TAB_H: f32 = 26.0;
/// Largura da área de pega do divisor, em pontos.
pub const DIVIDER: f32 = 6.0;
/// Altura mínima do dock inteiro.
pub const MIN_HEIGHT: f32 = 96.0;
/// Altura máxima do dock inteiro.
pub const MAX_HEIGHT: f32 = 520.0;
/// Altura inicial do dock, quando o workspace ainda não tem uma salva.
pub const DEFAULT_HEIGHT: f32 = 176.0;

// ── painéis disponíveis ──────────────────────────────────────────────────────

/// Um painel que o dock pode hospedar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub glyph: &'static str,
}

/// Os painéis compartilhados por todos os estúdios.
pub const PANELS: [PanelInfo; 4] = [
    PanelInfo {
        id: "obras",
        title: "obras",
        glyph: crate::icons::LIBRARY,
    },
    PanelInfo {
        id: "notas",
        title: "notas",
        glyph: crate::icons::FILE_TEXT,
    },
    PanelInfo {
        id: "cofre",
        title: "cofre",
        glyph: crate::icons::VAULT,
    },
    PanelInfo {
        id: "atalhos",
        title: "atalhos",
        glyph: crate::icons::COMMAND,
    },
];

/// Os ids válidos, na ordem de `PANELS`.
pub const PANEL_IDS: [&str; 4] = ["obras", "notas", "cofre", "atalhos"];

pub fn panel_info(id: &str) -> Option<&'static PanelInfo> {
    PANELS.iter().find(|p| p.id == id)
}

pub fn panel_title(id: &str) -> &str {
    panel_info(id).map(|p| p.title).unwrap_or(id)
}

// ── modelo ───────────────────────────────────────────────────────────────────

/// A direção de uma divisão. `Row`: um ao lado do outro (divisor vertical);
/// `Column`: um acima do outro (divisor horizontal).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    Row,
    Column,
}

/// Onde um painel solto cai sobre outro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
    /// No mesmo grupo, como aba.
    Center,
}

impl Side {
    pub fn axis(self) -> Axis {
        match self {
            Side::Top | Side::Bottom => Axis::Column,
            _ => Axis::Row,
        }
    }

    pub fn after(self) -> bool {
        matches!(self, Side::Right | Side::Bottom)
    }

    /// A borda de `rect` mais próxima do ponteiro, ou `Center` quando ele está
    /// na região central (fora da faixa de borda).
    pub fn at(rect: Rect, pos: Pos2) -> Side {
        const EDGE: f32 = 0.27;
        let u = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        let v = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        let d = [
            (u, Side::Left),
            (1.0 - u, Side::Right),
            (v, Side::Top),
            (1.0 - v, Side::Bottom),
        ];
        let (dist, side) = d
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((1.0, Side::Center));
        if dist <= EDGE {
            side
        } else {
            Side::Center
        }
    }

    /// A metade de `rect` que um painel solto aqui ocuparia.
    pub fn preview(self, rect: Rect) -> Rect {
        let (w, h) = (rect.width() / 2.0, rect.height() / 2.0);
        match self {
            Side::Left => Rect::from_min_size(rect.min, egui::vec2(w, rect.height())),
            Side::Right => Rect::from_min_max(egui::pos2(rect.right() - w, rect.top()), rect.max),
            Side::Top => Rect::from_min_size(rect.min, egui::vec2(rect.width(), h)),
            Side::Bottom => {
                Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - h), rect.max)
            }
            Side::Center => rect,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Side::Left => "à esquerda",
            Side::Right => "à direita",
            Side::Top => "acima",
            Side::Bottom => "abaixo",
            Side::Center => "neste painel",
        }
    }
}

/// Um grupo de abas: a folha do layout. Sempre tem ao menos uma aba e
/// `active` é uma delas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub tabs: Vec<String>,
    pub active: String,
}

impl Group {
    pub fn new(tabs: &[&str], active: &str) -> Group {
        let tabs: Vec<String> = tabs.iter().map(|s| s.to_string()).collect();
        let active = if tabs.iter().any(|t| t == active) {
            active.to_string()
        } else {
            tabs.first().cloned().unwrap_or_default()
        };
        Group { tabs, active }
    }
}

/// A árvore do layout: folha com abas ou divisão com proporção.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Node {
    Panel(Group),
    Split {
        axis: Axis,
        ratio: f32,
        first: Box<Node>,
        second: Box<Node>,
    },
}

impl Node {
    pub fn contains(&self, panel: &str) -> bool {
        match self {
            Node::Panel(g) => g.tabs.iter().any(|t| t == panel),
            Node::Split { first, second, .. } => first.contains(panel) || second.contains(panel),
        }
    }

    pub fn group(&self, panel: &str) -> Option<&Group> {
        match self {
            Node::Panel(g) => g.tabs.iter().any(|t| t == panel).then_some(g),
            Node::Split { first, second, .. } => first.group(panel).or_else(|| second.group(panel)),
        }
    }

    pub fn group_mut(&mut self, panel: &str) -> Option<&mut Group> {
        match self {
            Node::Panel(g) => g.tabs.iter().any(|t| t == panel).then_some(g),
            Node::Split { first, second, .. } => {
                if first.contains(panel) {
                    first.group_mut(panel)
                } else {
                    second.group_mut(panel)
                }
            }
        }
    }

    #[allow(dead_code)]
    fn collect_tabs(&self, out: &mut Vec<String>) {
        match self {
            Node::Panel(g) => out.extend(g.tabs.iter().cloned()),
            Node::Split { first, second, .. } => {
                first.collect_tabs(out);
                second.collect_tabs(out);
            }
        }
    }

    /// O painel ativo do primeiro grupo (ordem de leitura).
    fn first_active(&self) -> String {
        match self {
            Node::Panel(g) => g.active.clone(),
            Node::Split { first, .. } => first.first_active(),
        }
    }
}

/// Remove uma aba da árvore; devolve a subárvore restante (`None` quando o
/// grupo ficou vazio) e se algo foi removido.
fn remove_from(node: Node, panel: &str) -> (Option<Node>, bool) {
    match node {
        Node::Panel(mut g) => {
            if let Some(i) = g.tabs.iter().position(|t| t == panel) {
                g.tabs.remove(i);
                if g.tabs.is_empty() {
                    return (None, true);
                }
                if g.active == panel {
                    let next = i.min(g.tabs.len() - 1);
                    g.active = g.tabs[next].clone();
                }
                (Some(Node::Panel(g)), true)
            } else {
                (Some(Node::Panel(g)), false)
            }
        }
        Node::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            if first.contains(panel) {
                let (f, removed) = remove_from(*first, panel);
                match f {
                    Some(f) => (
                        Some(Node::Split {
                            axis,
                            ratio,
                            first: Box::new(f),
                            second,
                        }),
                        removed,
                    ),
                    None => (Some(*second), removed),
                }
            } else if second.contains(panel) {
                let (s, removed) = remove_from(*second, panel);
                match s {
                    Some(s) => (
                        Some(Node::Split {
                            axis,
                            ratio,
                            first,
                            second: Box::new(s),
                        }),
                        removed,
                    ),
                    None => (Some(*first), removed),
                }
            } else {
                (
                    Some(Node::Split {
                        axis,
                        ratio,
                        first,
                        second,
                    }),
                    false,
                )
            }
        }
    }
}

/// Troca a folha que contém `target` por uma divisão com `new_group` ao lado.
fn insert_split(node: Node, target: &str, new_group: Node, axis: Axis, after: bool) -> Node {
    if matches!(&node, Node::Panel(g) if g.tabs.iter().any(|t| t == target)) {
        return if after {
            Node::Split {
                axis,
                ratio: 0.5,
                first: Box::new(node),
                second: Box::new(new_group),
            }
        } else {
            Node::Split {
                axis,
                ratio: 0.5,
                first: Box::new(new_group),
                second: Box::new(node),
            }
        };
    }
    match node {
        Node::Split {
            axis: a,
            ratio,
            first,
            second,
        } => {
            if first.contains(target) {
                Node::Split {
                    axis: a,
                    ratio,
                    first: Box::new(insert_split(*first, target, new_group, axis, after)),
                    second,
                }
            } else if second.contains(target) {
                Node::Split {
                    axis: a,
                    ratio,
                    first,
                    second: Box::new(insert_split(*second, target, new_group, axis, after)),
                }
            } else {
                // não deveria acontecer (o alvo foi validado antes)
                Node::Split {
                    axis: a,
                    ratio,
                    first,
                    second,
                }
            }
        }
        other => other,
    }
}

fn node_at_mut<'a>(node: &'a mut Node, path: &[bool]) -> Option<&'a mut Node> {
    match path.split_first() {
        None => Some(node),
        Some((false, rest)) => match node {
            Node::Split { first, .. } => node_at_mut(first, rest),
            _ => None,
        },
        Some((true, rest)) => match node {
            Node::Split { second, .. } => node_at_mut(second, rest),
            _ => None,
        },
    }
}

/// Filtra painéis desconhecidos ou repetidos, conserta a aba ativa, colapsa
/// grupos vazios e prende as proporções em `MIN_RATIO..=MAX_RATIO`.
fn clean(node: Node, allowed: &[&str], seen: &mut Vec<String>) -> Option<Node> {
    match node {
        Node::Panel(mut g) => {
            let mut tabs = Vec::new();
            for t in g.tabs.drain(..) {
                if allowed.contains(&t.as_str()) && !seen.contains(&t) {
                    seen.push(t.clone());
                    tabs.push(t);
                }
            }
            if tabs.is_empty() {
                return None;
            }
            let active = if tabs.contains(&g.active) {
                g.active
            } else {
                tabs[0].clone()
            };
            Some(Node::Panel(Group { tabs, active }))
        }
        Node::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let f = clean(*first, allowed, seen);
            let s = clean(*second, allowed, seen);
            let ratio = if ratio.is_finite() {
                ratio.clamp(MIN_RATIO, MAX_RATIO)
            } else {
                0.5
            };
            match (f, s) {
                (Some(f), Some(s)) => Some(Node::Split {
                    axis,
                    ratio,
                    first: Box::new(f),
                    second: Box::new(s),
                }),
                (Some(n), None) | (None, Some(n)) => Some(n),
                (None, None) => None,
            }
        }
    }
}

/// O layout do dock: a árvore (pode estar vazia, quando tudo foi fechado) e o
/// foco (o painel ativo do grupo em foco).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub root: Option<Node>,
    #[serde(default)]
    pub focus: Option<String>,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            root: None,
            focus: None,
        }
    }
}

impl Layout {
    /// O workspace inicial: obras/cofre à esquerda, notas/atalhos à direita.
    pub fn default_layout() -> Layout {
        let root = Node::Split {
            axis: Axis::Row,
            ratio: 0.36,
            first: Box::new(Node::Panel(Group::new(&["obras", "cofre"], "obras"))),
            second: Box::new(Node::Panel(Group::new(&["notas", "atalhos"], "notas"))),
        };
        Layout {
            root: Some(root),
            focus: Some("obras".to_string()),
        }
    }

    /// O layout inicial, já filtrado pelos painéis que existem.
    pub fn default_for(allowed: &[&str]) -> Layout {
        let mut l = Layout::default_layout();
        l.sanitize(allowed);
        if l.root.is_none() {
            l = Layout::tabs(allowed);
        }
        l
    }

    /// Todos os painéis permitidos num único grupo de abas.
    pub fn tabs(allowed: &[&str]) -> Layout {
        let tabs: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
        let active = tabs.first().cloned().unwrap_or_default();
        let root = if tabs.is_empty() {
            None
        } else {
            Some(Node::Panel(Group {
                tabs,
                active: active.clone(),
            }))
        };
        let focus = if root.is_some() { Some(active) } else { None };
        Layout { root, focus }
    }

    #[allow(dead_code)]
    pub fn has_root(&self) -> bool {
        self.root.is_some()
    }

    pub fn contains(&self, panel: &str) -> bool {
        self.root.as_ref().is_some_and(|r| r.contains(panel))
    }

    /// Todos os painéis abertos, na ordem de leitura do layout.
    #[allow(dead_code)]
    pub fn open_panels(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(r) = &self.root {
            r.collect_tabs(&mut out);
        }
        out
    }

    #[allow(dead_code)]
    pub fn group_of(&self, panel: &str) -> Option<&Group> {
        self.root.as_ref().and_then(|r| r.group(panel))
    }

    /// Ativa a aba `panel` no grupo dela e passa o foco para esse grupo.
    /// Devolve true quando a aba ativa ou o foco mudou.
    pub fn activate(&mut self, panel: &str) -> bool {
        let Some(root) = self.root.as_mut() else {
            return false;
        };
        let Some(g) = root.group_mut(panel) else {
            return false;
        };
        let changed = g.active != panel || self.focus.as_deref() != Some(panel);
        g.active = panel.to_string();
        self.focus = Some(panel.to_string());
        changed
    }

    /// Foca o grupo que contém `panel` (sem trocar a aba ativa dele). O foco
    /// guardado é sempre o painel ativo do grupo em foco.
    pub fn focus(&mut self, panel: &str) -> bool {
        let Some(g) = self.root.as_ref().and_then(|r| r.group(panel)) else {
            return false;
        };
        let target = g.active.clone();
        if self.focus.as_deref() == Some(target.as_str()) {
            return false;
        }
        self.focus = Some(target);
        true
    }

    /// Abre `panel`: se já está aberto, ativa e foca; senão entra como aba do
    /// grupo em foco (ou vira o primeiro grupo quando o layout está vazio).
    /// Devolve true quando algo mudou.
    pub fn open(&mut self, panel: &str) -> bool {
        if self.contains(panel) {
            return self.activate(panel);
        }
        match self.root.as_mut() {
            None => {
                self.root = Some(Node::Panel(Group::new(&[panel], panel)));
                self.focus = Some(panel.to_string());
                true
            }
            Some(root) => {
                let target = self
                    .focus
                    .clone()
                    .filter(|f| root.contains(f))
                    .unwrap_or_else(|| root.first_active());
                if let Some(g) = root.group_mut(&target) {
                    g.tabs.push(panel.to_string());
                    g.active = panel.to_string();
                    self.focus = Some(panel.to_string());
                    return true;
                }
                false
            }
        }
    }

    /// Fecha a aba `panel`. Se o grupo ficar vazio, a divisão colapsa para o
    /// irmão; se o layout ficar vazio, `root` e `focus` viram `None`.
    pub fn close(&mut self, panel: &str) -> bool {
        let Some(root) = self.root.take() else {
            return false;
        };
        let mates: Vec<String> = root
            .group(panel)
            .map(|g| g.tabs.iter().filter(|t| *t != panel).cloned().collect())
            .unwrap_or_default();
        let (new_root, removed) = remove_from(root, panel);
        self.root = new_root;
        if removed {
            let focus_ok = self
                .focus
                .as_deref()
                .is_some_and(|f| self.root.as_ref().is_some_and(|r| r.contains(f)));
            if !focus_ok {
                let next = mates
                    .iter()
                    .find_map(|m| {
                        self.root
                            .as_ref()
                            .and_then(|r| r.group(m))
                            .map(|g| g.active.clone())
                    })
                    .or_else(|| self.root.as_ref().map(|r| r.first_active()));
                self.focus = next;
            }
        }
        removed
    }

    /// Fecha todas as abas, deixando o layout vazio.
    pub fn close_all(&mut self) -> bool {
        if self.root.is_none() && self.focus.is_none() {
            return false;
        }
        self.root = None;
        self.focus = None;
        true
    }

    /// Move a aba `panel` para o grupo de `target`, na posição `index`
    /// (contada na lista de abas de destino antes da remoção; `usize::MAX`
    /// acrescenta no fim). Funciona tanto para reordenar no mesmo grupo quanto
    /// para levar a aba a outro grupo; se o grupo de origem ficar vazio ele
    /// colapsa.
    pub fn move_tab(&mut self, panel: &str, target: &str, index: usize) -> bool {
        let Some((same, from, len)) = ({
            let Some(root) = self.root.as_ref() else {
                return false;
            };
            let Some(src) = root.group(panel) else {
                return false;
            };
            if root.group(target).is_none() {
                return false;
            }
            let from = src.tabs.iter().position(|t| t == panel).unwrap();
            Some((src.tabs.iter().any(|t| t == target), from, src.tabs.len()))
        }) else {
            return false;
        };
        if same {
            let mut to = index.min(len);
            if from < to {
                to -= 1;
            }
            let to = to.min(len - 1);
            if to == from {
                return false;
            }
            let Some(root) = self.root.as_mut() else {
                return false;
            };
            let Some(g) = root.group_mut(panel) else {
                return false;
            };
            let t = g.tabs.remove(from);
            g.tabs.insert(to, t);
            g.active = panel.to_string();
            self.focus = Some(panel.to_string());
            return true;
        }
        let root = self.root.take().unwrap();
        let (mut new_root, removed) = remove_from(root, panel);
        if !removed || new_root.is_none() {
            self.root = new_root;
            return false;
        }
        let root = new_root.as_mut().unwrap();
        if root.group_mut(target).is_none() {
            self.root = new_root;
            return false;
        }
        if let Some(g) = root.group_mut(target) {
            let to = index.min(g.tabs.len());
            g.tabs.insert(to, panel.to_string());
            g.active = panel.to_string();
        }
        self.root = new_root;
        self.focus = Some(panel.to_string());
        true
    }

    /// Solta `panel` sobre `target` no lado `side`: `Center` leva a aba para o
    /// grupo de `target`; uma borda divide o grupo de `target` com a nova aba
    /// (proporção 0,5) à esquerda/direita/acima/abaixo. Devolve true quando o
    /// layout mudou.
    pub fn dock(&mut self, panel: &str, target: &str, side: Side) -> bool {
        let (same_group, tabs_len, tab_after) = {
            let Some(root) = self.root.as_ref() else {
                return false;
            };
            let Some(src) = root.group(panel) else {
                return false;
            };
            let Some(dst) = root.group(target) else {
                return false;
            };
            let same = src.tabs.iter().any(|t| t == target);
            // se `target` é o próprio painel, o grupo é o mesmo; para dividir
            // é preciso outro painel para identificar o grupo depois da saída.
            let other = if target == panel {
                src.tabs.iter().find(|t| t.as_str() != panel).cloned()
            } else {
                None
            };
            let _ = dst;
            (same, src.tabs.len(), other)
        };
        if side == Side::Center {
            return self.move_tab(panel, target, usize::MAX);
        }
        if same_group && tabs_len == 1 {
            return false;
        }
        let target_key = match tab_after {
            Some(other) => other,
            None => target.to_string(),
        };
        let root = self.root.take().unwrap();
        let (new_root, removed) = remove_from(root, panel);
        if !removed {
            self.root = new_root;
            return false;
        }
        let Some(root) = new_root else {
            return false;
        };
        if !root.contains(&target_key) {
            self.root = Some(root);
            return false;
        }
        let new_group = Node::Panel(Group::new(&[panel], panel));
        let root = insert_split(root, &target_key, new_group, side.axis(), side.after());
        self.root = Some(root);
        self.focus = Some(panel.to_string());
        true
    }

    /// Move o divisor no caminho `path` (vazio = a raiz; `false` = primeiro
    /// filho, `true` = segundo) para a proporção `ratio`, presa em
    /// `MIN_RATIO..=MAX_RATIO`.
    pub fn resize(&mut self, path: &[bool], ratio: f32) -> bool {
        let Some(root) = self.root.as_mut() else {
            return false;
        };
        let Some(Node::Split { ratio: r, .. }) = node_at_mut(root, path) else {
            return false;
        };
        let r_new = if ratio.is_finite() {
            ratio.clamp(MIN_RATIO, MAX_RATIO)
        } else {
            0.5
        };
        if (*r - r_new).abs() < 1e-6 {
            return false;
        }
        *r = r_new;
        true
    }

    /// Põe o divisor de `path` no meio (0,5).
    pub fn even(&mut self, path: &[bool]) -> bool {
        let Some(root) = self.root.as_mut() else {
            return false;
        };
        let Some(Node::Split { ratio, .. }) = node_at_mut(root, path) else {
            return false;
        };
        let changed = (*ratio - 0.5).abs() > 1e-6;
        *ratio = 0.5;
        changed
    }

    /// A proporção viva de uma divisão (para desenhar o divisor no lugar certo).
    pub fn ratio_at(&self, path: &[bool]) -> Option<f32> {
        let mut node = self.root.as_ref()?;
        for (i, branch) in path.iter().enumerate() {
            let Node::Split { first, second, .. } = node else {
                return None;
            };
            node = if *branch { second } else { first };
            let _ = i;
        }
        match node {
            Node::Split { ratio, .. } => Some(*ratio),
            Node::Panel(_) => None,
        }
    }

    /// Conserta um layout vindo de fora: tira painéis desconhecidos e
    /// repetidos, ajusta a aba ativa e o foco, colapsa grupos vazios e prende
    /// as proporções.
    pub fn sanitize(&mut self, allowed: &[&str]) {
        let mut seen = Vec::new();
        self.root = self.root.take().and_then(|n| clean(n, allowed, &mut seen));
        match &self.root {
            None => self.focus = None,
            Some(root) => {
                let active = self
                    .focus
                    .as_deref()
                    .and_then(|f| root.group(f))
                    .map(|g| g.active.clone());
                self.focus = Some(active.unwrap_or_else(|| root.first_active()));
            }
        }
    }

    #[allow(dead_code)]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Lê um layout de JSON e aplica `sanitize`. Devolve `None` quando o JSON
    /// não presta ou quando havia uma árvore e nada válido sobrou (para o
    /// chamador cair no layout padrão).
    #[allow(dead_code)]
    pub fn from_json(text: &str, allowed: &[&str]) -> Option<Layout> {
        let mut l: Layout = serde_json::from_str(text).ok()?;
        let had_root = l.root.is_some();
        l.sanitize(allowed);
        if had_root && l.root.is_none() {
            return None;
        }
        Some(l)
    }
}

// ── workspace persistido por estúdio no cofre ───────────────────────────────

fn default_version() -> u32 {
    1
}

fn default_ws_layout() -> Layout {
    Layout::default_for(&PANEL_IDS)
}

fn default_ws_height() -> f32 {
    DEFAULT_HEIGHT
}

/// O workspace salvo de um estúdio: o layout do dock e a altura dele.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub studio: String,
    #[serde(default = "default_ws_layout")]
    pub layout: Layout,
    #[serde(default = "default_ws_height")]
    pub height: f32,
}

impl Default for Workspace {
    fn default() -> Self {
        Workspace {
            version: 1,
            studio: String::new(),
            layout: Layout::default(),
            height: DEFAULT_HEIGHT,
        }
    }
}

impl Workspace {
    /// O workspace inicial de um estúdio.
    pub fn default_for(kind: Kind) -> Workspace {
        Workspace {
            version: 1,
            studio: kind.id().to_string(),
            layout: Layout::default_for(&PANEL_IDS),
            height: DEFAULT_HEIGHT,
        }
    }

    /// Onde o workspace de um estúdio mora dentro do cofre.
    pub fn path(root: &Path, studio: &str) -> PathBuf {
        techne_core::vault::config_dir(root)
            .join("techne")
            .join("workspaces")
            .join(format!("{studio}.json"))
    }

    /// Conserta um workspace lido do disco; campos faltando ou fora de faixa
    /// viram os padrões seguros.
    fn repair(mut ws: Workspace, kind: Kind) -> Workspace {
        let had_root = ws.layout.root.is_some();
        ws.layout.sanitize(&PANEL_IDS);
        if had_root && ws.layout.root.is_none() {
            ws.layout = Layout::default_for(&PANEL_IDS);
        }
        if !ws.height.is_finite() {
            ws.height = DEFAULT_HEIGHT;
        }
        ws.height = ws.height.clamp(MIN_HEIGHT, MAX_HEIGHT);
        ws.version = 1;
        ws.studio = kind.id().to_string();
        ws
    }

    /// Lê o workspace de um texto JSON; qualquer problema cai no padrão do
    /// estúdio em vez de propagar o erro.
    pub fn restore(text: &str, kind: Kind) -> Workspace {
        match serde_json::from_str::<Workspace>(text) {
            Ok(ws) => Workspace::repair(ws, kind),
            Err(_) => Workspace::default_for(kind),
        }
    }

    /// Lê o workspace do cofre; arquivo ausente ou corrompido devolve o padrão.
    pub fn load(root: &Path, kind: Kind) -> Workspace {
        match std::fs::read_to_string(Workspace::path(root, kind.id())) {
            Ok(text) => Workspace::restore(&text, kind),
            Err(_) => Workspace::default_for(kind),
        }
    }

    /// Escreve o workspace no cofre (arquivo temporário + rename, para um
    /// desligamento no meio da escrita não deixar um JSON pela metade).
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let path = Workspace::path(root, &self.studio);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

// ── estado do dock no Studio ─────────────────────────────────────────────────

/// Estado vivo (efêmero) da interação do dock.
#[derive(Clone, Debug, Default)]
pub struct DockUi {
    pub drag: Option<Drag>,
    /// (altura no início do arrasto, y do ponteiro no início do arrasto).
    pub resize: Option<(f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct Drag {
    pub panel: String,
}

/// O dock de um `Studio`: qual workspace está carregado, se mudou e o que a
/// última interação pediu (abrir uma nota, por exemplo).
#[derive(Clone, Debug)]
pub struct Dock {
    pub studio: Kind,
    pub ws: Workspace,
    pub ui: DockUi,
    pub dirty: bool,
    /// Busca de notas do painel `notas`.
    pub notes_query: String,
    /// O painel `notas` pediu para abrir uma nota (consumido em `studio_ui`).
    pub open_note: Option<String>,
}

impl Default for Dock {
    fn default() -> Self {
        Dock {
            studio: Kind::Home,
            ws: Workspace::default_for(Kind::Home),
            ui: DockUi::default(),
            dirty: false,
            notes_query: String::new(),
            open_note: None,
        }
    }
}

impl Dock {
    pub fn load(root: &Path) -> Dock {
        Dock {
            studio: Kind::Home,
            ws: Workspace::load(root, Kind::Home),
            ..Dock::default()
        }
    }

    /// Garante que o workspace carregado é o do estúdio aberto. Ao trocar de
    /// estúdio salva o anterior (se mudou) e lê o do novo.
    pub fn sync(&mut self, root: &Path, kind: Kind) {
        if self.studio == kind {
            return;
        }
        if self.dirty {
            let _ = self.save(root);
        }
        self.studio = kind;
        self.ws = Workspace::load(root, kind);
        self.dirty = false;
        self.ui = DockUi::default();
    }

    /// Salva o workspace do estúdio atual no cofre.
    pub fn save(&mut self, root: &Path) -> Result<(), String> {
        self.ws.version = 1;
        self.ws.studio = self.studio.id().to_string();
        self.ws.layout.sanitize(&PANEL_IDS);
        if !self.ws.height.is_finite() {
            self.ws.height = DEFAULT_HEIGHT;
        }
        self.ws.height = self.ws.height.clamp(MIN_HEIGHT, MAX_HEIGHT);
        let r = self.ws.save(root);
        if r.is_ok() {
            self.dirty = false;
        }
        r
    }
}

// ── desenho e interação ──────────────────────────────────────────────────────

/// O que os painéis pediram ao app.
#[derive(Default)]
pub struct PanelActions {
    pub open_note: Option<String>,
    pub open_work: Option<String>,
}

/// O que aconteceu no dock neste quadro.
#[derive(Default)]
pub struct DockResponse {
    /// O layout ou a altura mudou (o workspace precisa ser salvo).
    pub changed: bool,
    pub act: PanelActions,
}

#[derive(Clone, Debug)]
struct Slot {
    /// Um painel do grupo que serve de alvo para as operações.
    rep: String,
    tabs: Vec<String>,
    active: String,
    rect: Rect,
    body: Rect,
    focused: bool,
    tab_layout: Vec<TabGeom>,
}

#[derive(Clone, Debug)]
struct TabGeom {
    rect: Rect,
}

#[derive(Clone, Debug)]
struct DivGeom {
    path: Vec<bool>,
    axis: Axis,
    ratio: f32,
    grip: Rect,
    span: Rect,
}

fn place(
    node: &Node,
    rect: Rect,
    path: &mut Vec<bool>,
    focus: Option<&str>,
    slots: &mut Vec<Slot>,
    divs: &mut Vec<DivGeom>,
) {
    match node {
        Node::Panel(g) => {
            let strip_bottom = (rect.top() + TAB_H).min(rect.bottom());
            let body = Rect::from_min_max(egui::pos2(rect.left(), strip_bottom), rect.max);
            slots.push(Slot {
                rep: g.tabs.first().cloned().unwrap_or_default(),
                tabs: g.tabs.clone(),
                active: g.active.clone(),
                rect,
                body,
                focused: focus.is_some_and(|f| g.tabs.iter().any(|t| t == f)),
                tab_layout: Vec::new(),
            });
        }
        Node::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let r = if ratio.is_finite() {
                ratio.clamp(MIN_RATIO, MAX_RATIO)
            } else {
                0.5
            };
            let gap = DIVIDER;
            let (ra, rb, grip) = match axis {
                Axis::Row => {
                    let w = rect.width();
                    let half = (gap / 2.0).min(w / 2.0);
                    let x = (rect.left() + (w * r).round()).clamp(
                        rect.left() + half,
                        (rect.right() - half).max(rect.left() + half),
                    );
                    let a = Rect::from_min_max(rect.min, egui::pos2(x - half, rect.max.y));
                    let b = Rect::from_min_max(egui::pos2(x + half, rect.min.y), rect.max);
                    let grip = Rect::from_center_size(
                        egui::pos2(x, rect.center().y),
                        egui::vec2(gap.min(w), rect.height()),
                    );
                    (a, b, grip)
                }
                Axis::Column => {
                    let h = rect.height();
                    let half = (gap / 2.0).min(h / 2.0);
                    let y = (rect.top() + (h * r).round()).clamp(
                        rect.top() + half,
                        (rect.bottom() - half).max(rect.top() + half),
                    );
                    let a = Rect::from_min_max(rect.min, egui::pos2(rect.max.x, y - half));
                    let b = Rect::from_min_max(egui::pos2(rect.left(), y + half), rect.max);
                    let grip = Rect::from_center_size(
                        egui::pos2(rect.center().x, y),
                        egui::vec2(rect.width(), gap.min(h)),
                    );
                    (a, b, grip)
                }
            };
            path.push(false);
            place(first, ra, path, focus, slots, divs);
            path.pop();
            path.push(true);
            place(second, rb, path, focus, slots, divs);
            path.pop();
            divs.push(DivGeom {
                path: path.clone(),
                axis: *axis,
                ratio: r,
                grip,
                span: rect,
            });
        }
    }
}

#[derive(Clone, Debug)]
enum DropTarget {
    /// Entrar como aba do grupo de `rep`, na posição `index`.
    Into { rep: String, index: usize },
    /// Dividir o grupo de `rep` no lado `side`.
    Edge { rep: String, side: Side },
}

fn drop_target(slots: &[Slot], q: Pos2, panel: &str) -> Option<DropTarget> {
    let slot = slots.iter().find(|s| s.rect.contains(q))?;
    // um painel do grupo que não seja o arrastado (para o grupo continuar
    // identificável depois que a aba sair)
    let rep = if slot.tabs.len() > 1 && slot.tabs[0] == panel {
        slot.tabs[1].clone()
    } else {
        slot.rep.clone()
    };
    if q.y <= slot.rect.top() + TAB_H {
        let index = slot
            .tab_layout
            .iter()
            .filter(|t| t.rect.center().x < q.x)
            .count();
        return Some(DropTarget::Into { rep, index });
    }
    match Side::at(slot.rect, q) {
        Side::Center => Some(DropTarget::Into {
            rep,
            index: usize::MAX,
        }),
        side => {
            if slot.tabs.len() == 1 && slot.tabs[0] == panel {
                None
            } else {
                Some(DropTarget::Edge { rep, side })
            }
        }
    }
}

fn apply_drop(layout: &mut Layout, panel: &str, target: DropTarget) -> bool {
    match target {
        DropTarget::Into { rep, index } => layout.move_tab(panel, &rep, index),
        DropTarget::Edge { rep, side } => layout.dock(panel, &rep, side),
    }
}

fn trunc_job(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::epaint::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(0.0));
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Desenha o dock dentro de `ui` (o retângulo inteiro de `ui.max_rect()`) e
/// trata as interações. `render` desenha o conteúdo de um painel pelo id.
pub fn show(
    ui: &mut Ui,
    layout: &mut Layout,
    height: &mut f32,
    state: &mut DockUi,
    p: Palette,
    render: &mut dyn FnMut(&mut Ui, &str, &mut PanelActions),
) -> DockResponse {
    let mut resp = DockResponse::default();
    let full = ui.max_rect();
    let painter = ui.painter().clone();
    painter.rect_filled(full, 0.0, p.bg);

    // ── layout vazio: uma barra fina com os painéis para reabrir ────────────
    let Some(root) = layout.root.clone() else {
        state.drag = None;
        painter.hline(
            full.x_range(),
            full.top() + 0.5,
            Stroke::new(1.0_f32, p.border),
        );
        let bar = Rect::from_min_max(
            full.min,
            egui::pos2(full.max.x, (full.top() + 34.0).min(full.bottom())),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(egui::vec2(10.0, 4.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let job = egui::text::LayoutJob::single_section(
                    "painéis".to_string(),
                    egui::TextFormat {
                        font_id: crate::kit::medium(9.5),
                        color: p.faint,
                        extra_letter_spacing: 1.3,
                        ..Default::default()
                    },
                );
                ui.label(job);
                for info in PANELS {
                    if crate::kit::chip(ui, Some(info.glyph), info.title, false, p)
                        .on_hover_text("abrir este painel no dock")
                        .clicked()
                        && layout.open(info.id)
                    {
                        resp.changed = true;
                    }
                }
                ui.label(
                    egui::RichText::new("arraste abas para reorganizar ou dividir")
                        .size(9.5)
                        .color(p.faint),
                );
            },
        );
        return resp;
    };

    // ── pega de altura no topo do dock ──────────────────────────────────────
    let grip = Rect::from_min_max(full.min, egui::pos2(full.max.x, full.min.y + 5.0));
    let hresp = ui.interact(
        grip,
        ui.scope_id().with("dock-height"),
        Sense::click_and_drag(),
    );
    if hresp.hovered() || hresp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    if hresp.drag_started() {
        if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
            state.resize = Some((*height, pos.y));
        }
    }
    if hresp.dragged() {
        if let (Some((h0, y0)), Some(pos)) = (state.resize, ui.ctx().pointer_latest_pos()) {
            let nh = (h0 + (y0 - pos.y)).clamp(MIN_HEIGHT, MAX_HEIGHT);
            if (nh - *height).abs() > 0.05 {
                *height = nh;
                resp.changed = true;
            }
        }
    }
    if hresp.drag_stopped() {
        state.resize = None;
    }
    if hresp.double_clicked() && (*height - DEFAULT_HEIGHT).abs() > 0.05 {
        *height = DEFAULT_HEIGHT;
        resp.changed = true;
    }
    let top_line = if hresp.hovered() || hresp.dragged() {
        p.accent_strong
    } else {
        p.border
    };
    painter.hline(
        full.x_range(),
        full.top() + 0.5,
        Stroke::new(
            if hresp.hovered() || hresp.dragged() {
                2.0_f32
            } else {
                1.0_f32
            },
            top_line,
        ),
    );

    let area = Rect::from_min_max(egui::pos2(full.left(), full.top() + 6.0), full.max);
    let mut slots = Vec::new();
    let mut divs = Vec::new();
    place(
        &root,
        area,
        &mut Vec::new(),
        layout.focus.as_deref(),
        &mut slots,
        &mut divs,
    );

    let mut click_tab: Option<String> = None;
    let mut click_close: Option<String> = None;
    let mut focus_click: Option<String> = None;
    let mut start_drag: Option<String> = None;

    // ── faixas de abas ──────────────────────────────────────────────────────
    for slot in &mut slots {
        let strip = Rect::from_min_max(
            slot.rect.min,
            egui::pos2(
                slot.rect.max.x,
                (slot.rect.top() + TAB_H).min(slot.rect.bottom()),
            ),
        );
        let strip_fill = if slot.focused {
            mix(p.bg_secondary, p.bg_active, 0.35)
        } else {
            p.bg_secondary
        };
        painter.rect_filled(strip, 0.0, strip_fill);
        painter.hline(
            strip.x_range(),
            strip.bottom() - 0.5,
            Stroke::new(1.0_f32, p.border),
        );

        // largura natural de cada aba; se não couber, encolhe todas juntas
        let mut widths: Vec<f32> = slot
            .tabs
            .iter()
            .map(|t| {
                let title = panel_title(t);
                let tw = ui.fonts_mut(|f| {
                    f.layout_no_wrap(title.to_string(), crate::kit::medium(11.0), p.text)
                        .size()
                        .x
                });
                (tw + 46.0).clamp(62.0, 168.0)
            })
            .collect();
        let avail = (slot.rect.width() - 4.0).max(24.0);
        let total: f32 = widths.iter().sum();
        if total > avail && total > 0.0 {
            let k = avail / total;
            for w in &mut widths {
                *w = (*w * k).max(34.0);
            }
        }
        let mut x = slot.rect.left() + 2.0;
        let clipped = painter.with_clip_rect(slot.rect);
        for (i, panel) in slot.tabs.iter().enumerate() {
            let w = widths.get(i).copied().unwrap_or(62.0);
            let rect = Rect::from_min_size(egui::pos2(x, slot.rect.top()), egui::vec2(w, TAB_H));
            x += w + 1.0;
            let close = Rect::from_center_size(
                egui::pos2(rect.right() - 12.0, rect.center().y),
                egui::vec2(16.0, 16.0),
            );
            slot.tab_layout.push(TabGeom { rect });
            let hit = rect.intersect(slot.rect);
            if hit.width() < 6.0 {
                continue;
            }
            let active = panel == &slot.active;
            let r = ui
                .interact(hit, ui.scope_id().with(("dock-tab", panel)), Sense::click_and_drag())
                .on_hover_text(
                    "Arraste a aba: solte sobre outro grupo para mover, ou na borda de um painel para dividir.",
                );
            let hovered = r.hovered();
            let fill = if active {
                p.bg
            } else if hovered {
                p.bg_hover
            } else {
                Color32::TRANSPARENT
            };
            if fill != Color32::TRANSPARENT {
                clipped.rect_filled(rect, 0.0, fill);
            }
            if active {
                clipped.rect_filled(
                    Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.top() + 2.0)),
                    0.0,
                    p.accent_strong,
                );
            }
            let info = panel_info(panel);
            let fg = if active {
                p.text
            } else if hovered {
                p.text
            } else {
                p.muted
            };
            if let Some(info) = info {
                clipped.text(
                    egui::pos2(rect.left() + 10.0, rect.center().y),
                    Align2::CENTER_CENTER,
                    info.glyph,
                    crate::kit::icon_font(11.0),
                    if active { p.accent_strong } else { p.faint },
                );
            }
            let title_w = (close.left() - rect.left() - 23.0).max(0.0);
            let g = trunc_job(
                ui,
                panel_title(panel),
                crate::kit::medium(11.0),
                fg,
                title_w,
            );
            clipped.galley(
                egui::pos2(rect.left() + 21.0, rect.center().y - g.size().y / 2.0),
                g,
                fg,
            );

            // botão de fechar a aba (registrado depois, fica por cima da aba)
            let xr = close.intersect(slot.rect);
            let xresp = if xr.width() > 4.0 {
                Some(
                    ui.interact(
                        xr,
                        ui.scope_id().with(("dock-close", panel)),
                        Sense::click(),
                    )
                    .on_hover_text("Fechar a aba"),
                )
            } else {
                None
            };
            let x_hot = xresp.as_ref().is_some_and(|x| x.hovered());
            if x_hot {
                clipped.rect_filled(close, 4.0, p.bg_active);
            }
            clipped.text(
                close.center(),
                Align2::CENTER_CENTER,
                crate::icons::X,
                crate::kit::icon_font(10.0),
                if x_hot || active { p.muted } else { p.faint },
            );
            let x_clicked = xresp.is_some_and(|x| x.clicked());
            if x_clicked {
                click_close = Some(panel.clone());
            } else if r.clicked() {
                click_tab = Some(panel.clone());
            }
            if start_drag.is_none() && (r.drag_started() || r.dragged()) {
                start_drag = Some(panel.clone());
            }
            if hovered && !x_hot && state.drag.is_none() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
        }
    }

    // ── conteúdo dos painéis ────────────────────────────────────────────────
    for slot in &slots {
        let body = slot.body;
        if body.height() < 4.0 {
            continue;
        }
        // clique no corpo do grupo dá foco a ele (registrado antes do conteúdo
        // para não roubar os cliques dos widgets do painel)
        let fresp = ui.interact(
            body,
            ui.scope_id().with(("dock-group", &slot.rep)),
            Sense::click(),
        );
        painter.rect_filled(body, 0.0, p.bg);
        let inner = body.shrink2(egui::vec2(10.0, 6.0));
        if inner.width() > 8.0 && inner.height() > 4.0 {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .id_salt(("dock-panel", &slot.active)),
                |ui| {
                    ui.set_clip_rect(body.shrink(1.0));
                    render(ui, &slot.active, &mut resp.act);
                },
            );
        }
        if fresp.clicked() {
            focus_click = Some(slot.active.clone());
        }
    }

    // ── divisores ───────────────────────────────────────────────────────────
    for d in &divs {
        let hovering_drag = state.drag.is_some();
        let (hovered, dragged, double) = if hovering_drag {
            (false, false, false)
        } else {
            let r = ui.interact(
                d.grip,
                ui.scope_id().with(("dock-div", &d.path)),
                Sense::click_and_drag(),
            );
            let dragged = r.dragged();
            if dragged {
                ui.ctx().set_cursor_icon(match d.axis {
                    Axis::Row => CursorIcon::ResizeHorizontal,
                    Axis::Column => CursorIcon::ResizeVertical,
                });
                if let Some(pos) = r.interact_pointer_pos() {
                    let ratio = match d.axis {
                        Axis::Row => (pos.x - d.span.left()) / d.span.width().max(1.0),
                        Axis::Column => (pos.y - d.span.top()) / d.span.height().max(1.0),
                    };
                    if layout.resize(&d.path, ratio) {
                        resp.changed = true;
                    }
                }
            }
            if r.double_clicked() && layout.even(&d.path) {
                resp.changed = true;
            }
            (r.hovered(), dragged, r.double_clicked())
        };
        let _ = double;
        let live = layout.ratio_at(&d.path).unwrap_or(d.ratio);
        let (hot, stroke) = if hovered || dragged {
            (true, Stroke::new(2.0_f32, p.accent_strong))
        } else {
            (false, Stroke::new(1.0_f32, p.border))
        };
        match d.axis {
            Axis::Row => {
                let x = (d.span.left() + d.span.width() * live).round();
                painter.vline(x, d.span.y_range(), stroke);
            }
            Axis::Column => {
                let y = (d.span.top() + d.span.height() * live).round();
                painter.hline(d.span.x_range(), y, stroke);
            }
        }
        if hot {
            // pequenas marcas de pega no meio do divisor
            let c = d.grip.center();
            match d.axis {
                Axis::Row => {
                    for dy in [-6.0_f32, 0.0, 6.0] {
                        painter.circle_filled(egui::pos2(c.x, c.y + dy), 1.2, p.accent_strong);
                    }
                }
                Axis::Column => {
                    for dx in [-6.0_f32, 0.0, 6.0] {
                        painter.circle_filled(egui::pos2(c.x + dx, c.y), 1.2, p.accent_strong);
                    }
                }
            }
        }
    }

    // ── ações de clique nas abas / foco ─────────────────────────────────────
    if let Some(panel) = click_close {
        if layout.close(&panel) {
            resp.changed = true;
        }
    } else if let Some(panel) = click_tab {
        if layout.activate(&panel) {
            resp.changed = true;
        }
    }
    if let Some(panel) = focus_click {
        if layout.focus(&panel) {
            resp.changed = true;
        }
    }
    if let Some(panel) = start_drag {
        if state.drag.is_none() {
            state.drag = Some(Drag { panel });
        }
    }

    // ── arrastar aba: alvo, prévia e soltura ────────────────────────────────
    if let Some(drag) = state.drag.clone() {
        if !layout.contains(&drag.panel) {
            state.drag = None;
        } else {
            let ctx = ui.ctx().clone();
            let pointer = ctx.pointer_latest_pos();
            let released = ctx.input(|i| i.pointer.any_released() || !i.pointer.any_down());
            let target = pointer.and_then(|q| drop_target(&slots, q, &drag.panel));
            if released {
                state.drag = None;
                if let Some(t) = target {
                    if apply_drop(layout, &drag.panel, t) {
                        resp.changed = true;
                    }
                }
            } else {
                let layer = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    ui.scope_id().with("dock-drag"),
                ));
                if let (Some(_), Some(t)) = (pointer, target.as_ref()) {
                    match t {
                        DropTarget::Into { rep, index } => {
                            let slot = slots.iter().find(|s| &s.rep == rep || s.tabs.contains(rep));
                            if let Some(slot) = slot {
                                let strip = Rect::from_min_max(
                                    slot.rect.min,
                                    egui::pos2(
                                        slot.rect.max.x,
                                        (slot.rect.top() + TAB_H).min(slot.rect.max.y),
                                    ),
                                );
                                if *index == usize::MAX {
                                    // soltar no meio do painel: vira aba do grupo
                                    let zone = slot.rect.shrink(2.0);
                                    layer.rect(
                                        zone,
                                        6.0,
                                        p.accent_strong.gamma_multiply(0.12),
                                        Stroke::new(2.0_f32, p.accent_strong),
                                        egui::StrokeKind::Inside,
                                    );
                                    layer.text(
                                        zone.center(),
                                        Align2::CENTER_CENTER,
                                        "mover para este painel",
                                        crate::kit::medium(12.0),
                                        p.accent_strong,
                                    );
                                } else {
                                    layer.rect_filled(
                                        strip,
                                        0.0,
                                        p.accent_strong.gamma_multiply(0.10),
                                    );
                                    layer.rect_stroke(
                                        strip,
                                        0.0,
                                        Stroke::new(1.5_f32, p.accent_strong),
                                        egui::StrokeKind::Inside,
                                    );
                                    let ix = insertion_x(slot, *index);
                                    layer.vline(
                                        ix,
                                        (strip.top() + 4.0)..=(strip.bottom() - 4.0),
                                        Stroke::new(2.5_f32, p.accent_strong),
                                    );
                                }
                            }
                        }
                        DropTarget::Edge { rep, side } => {
                            let slot = slots.iter().find(|s| &s.rep == rep || s.tabs.contains(rep));
                            if let Some(slot) = slot {
                                let zone = side.preview(slot.rect).shrink(3.0);
                                layer.rect(
                                    zone,
                                    6.0,
                                    p.accent_strong.gamma_multiply(0.16),
                                    Stroke::new(2.0_f32, p.accent_strong),
                                    egui::StrokeKind::Inside,
                                );
                                layer.text(
                                    zone.center(),
                                    Align2::CENTER_CENTER,
                                    side.label(),
                                    crate::kit::medium(12.0),
                                    p.accent_strong,
                                );
                            }
                        }
                    }
                }
                // o rótulo que segue o ponteiro
                if let Some(q) = pointer {
                    let title = panel_title(&drag.panel);
                    let g = layer.layout_no_wrap(
                        title.to_string(),
                        crate::kit::medium(11.5),
                        p.on_accent,
                    );
                    let ghost = Rect::from_min_size(
                        q + egui::vec2(14.0, 12.0),
                        g.size() + egui::vec2(18.0, 10.0),
                    );
                    layer.rect_filled(ghost, 6.0, p.accent_strong);
                    layer.galley(ghost.center() - g.size() / 2.0, g, p.on_accent);
                }
                ctx.set_cursor_icon(CursorIcon::Grabbing);
                ctx.request_repaint();
            }
        }
    }

    resp
}

/// Onde desenhar a linha de inserção na faixa de abas de `slot` para `index`.
fn insertion_x(slot: &Slot, index: usize) -> f32 {
    let tabs = &slot.tab_layout;
    if tabs.is_empty() {
        return slot.rect.left() + 3.0;
    }
    if index == 0 {
        (tabs[0].rect.left() - 1.0).max(slot.rect.left() + 1.0)
    } else if index >= tabs.len() {
        (tabs[tabs.len() - 1].rect.right() + 0.5).min(slot.rect.right() - 1.0)
    } else {
        (tabs[index - 1].rect.right() + tabs[index].rect.left()) / 2.0
    }
}

// ── painéis compartilhados ───────────────────────────────────────────────────

fn stat_chip(ui: &mut Ui, n: usize, label: &str, p: Palette) {
    let text = format!("{n} {label}");
    let g = ui.fonts_mut(|f| f.layout_no_wrap(text, egui::FontId::proportional(10.5), p.text));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(g.size().x + 16.0, 22.0), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, p.bg_secondary);
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0),
        g,
        p.text,
    );
}

fn key_row(ui: &mut Ui, key: &str, label: &str, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), Sense::hover());
    let kg =
        ui.fonts_mut(|f| f.layout_no_wrap(key.to_string(), egui::FontId::monospace(9.5), p.muted));
    let kw = (kg.size().x + 12.0).max(26.0);
    let kr = Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 8.0),
        egui::vec2(kw, 16.0),
    );
    ui.painter().rect_stroke(
        kr,
        4.0,
        Stroke::new(1.0_f32, p.border_strong),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        egui::pos2(
            kr.center().x - kg.size().x / 2.0,
            kr.center().y - kg.size().y / 2.0,
        ),
        kg,
        p.muted,
    );
    let max_w = (rect.width() - kw - 10.0).max(20.0);
    let lg = trunc_job(ui, label, egui::FontId::proportional(11.0), p.text, max_w);
    ui.painter().galley(
        egui::pos2(rect.left() + kw + 8.0, rect.center().y - lg.size().y / 2.0),
        lg,
        p.text,
    );
}

fn eyebrow(ui: &mut Ui, text: &str, p: Palette) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_uppercase(),
        egui::TextFormat {
            font_id: crate::kit::medium(9.0),
            color: p.faint,
            extra_letter_spacing: 1.2,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
    ui.label(job);
}

fn panel_works(
    ui: &mut Ui,
    works: &techne_core::techne::Works,
    p: Palette,
    acts: &mut PanelActions,
) {
    egui::ScrollArea::vertical()
        .id_salt("dock-obras")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if works.items.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("nenhuma obra ainda.")
                        .font(crate::kit::serif_italic(15.0))
                        .color(p.muted),
                );
                ui.label(
                    egui::RichText::new("crie uma obra no hub do techne para juntar os estúdios.")
                        .size(10.5)
                        .color(p.faint),
                );
                return;
            }
            for w in &works.items {
                let roles = w.kind.roles().len().max(1);
                let missing = w.missing();
                let done = roles.saturating_sub(missing.len());
                let (rect, r) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(rect, 5.0, p.bg_hover);
                }
                let cy = rect.center().y;
                let right = format!("{done}/{roles}");
                let rw = ui.fonts_mut(|f| {
                    f.layout_no_wrap(right.clone(), egui::FontId::monospace(9.5), p.faint)
                        .size()
                        .x
                });
                let g = trunc_job(
                    ui,
                    &w.title,
                    crate::kit::medium(11.5),
                    p.text,
                    (rect.width() - rw - 28.0).max(20.0),
                );
                ui.painter().galley(
                    egui::pos2(rect.left() + 8.0, cy - g.size().y / 2.0),
                    g,
                    p.text,
                );
                ui.painter().text(
                    egui::pos2(rect.right() - 8.0, cy),
                    Align2::RIGHT_CENTER,
                    &right,
                    egui::FontId::monospace(9.5),
                    p.faint,
                );
                let detail = if missing.is_empty() {
                    format!("{} · completa", w.kind.label())
                } else {
                    let names: Vec<&str> = missing.iter().map(|(_, role)| *role).collect();
                    format!("{} · falta {}", w.kind.label(), names.join(", "))
                };
                if r.on_hover_text(format!("{detail}\nabrir a obra no techne"))
                    .clicked()
                {
                    acts.open_work = Some(w.id.clone());
                }
            }
        });
}

fn panel_notes(
    app: &crate::app::App,
    ui: &mut Ui,
    query: &mut String,
    p: Palette,
    acts: &mut PanelActions,
) {
    crate::kit::search_field(ui, query, "buscar nota…", p);
    ui.add_space(4.0);
    let tokens: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    let mut notes: Vec<(String, String, u64)> = Vec::new();
    if let Some(v) = app.vault.as_ref() {
        for e in &v.files {
            if e.folder || !e.path.to_lowercase().ends_with(".md") {
                continue;
            }
            if e.path.split('/').any(|seg| seg.starts_with('.')) {
                continue;
            }
            let lower = e.path.to_lowercase();
            if tokens.iter().all(|t| lower.contains(t)) {
                notes.push((e.path.clone(), e.path.clone(), e.mtime));
            }
        }
    }
    notes.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    let total = notes.len();
    notes.truncate(120);
    egui::ScrollArea::vertical()
        .id_salt("dock-notas")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if notes.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(if total == 0 && tokens.is_empty() {
                        "nenhuma nota no cofre."
                    } else {
                        "nenhuma nota encontrada."
                    })
                    .size(11.0)
                    .color(p.muted),
                );
                return;
            }
            for (path, _, _) in &notes {
                let (rect, r) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 25.0), Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(rect, 5.0, p.bg_hover);
                }
                let name = path.rsplit('/').next().unwrap_or(path);
                let stem = name
                    .strip_suffix(".md")
                    .or_else(|| name.strip_suffix(".MD"))
                    .unwrap_or(name);
                let folder = match path.rsplit_once('/') {
                    Some((dir, _)) => dir.to_string(),
                    None => "raiz".to_string(),
                };
                let fw = ui.fonts_mut(|f| {
                    f.layout_no_wrap(folder.clone(), egui::FontId::proportional(9.5), p.faint)
                        .size()
                        .x
                });
                let cy = rect.center().y;
                let g = trunc_job(
                    ui,
                    stem,
                    egui::FontId::proportional(11.5),
                    p.text,
                    (rect.width() - fw - 26.0).max(20.0),
                );
                ui.painter().galley(
                    egui::pos2(rect.left() + 8.0, cy - g.size().y / 2.0),
                    g,
                    p.text,
                );
                let fg = trunc_job(
                    ui,
                    &folder,
                    egui::FontId::proportional(9.5),
                    p.faint,
                    (rect.width() * 0.42).max(20.0),
                );
                ui.painter().galley(
                    egui::pos2(rect.right() - 8.0 - fg.size().x, cy - fg.size().y / 2.0),
                    fg,
                    p.faint,
                );
                if r.on_hover_text(format!("{path}\nabrir a nota")).clicked() {
                    acts.open_note = Some(path.clone());
                }
            }
            if total > notes.len() {
                ui.label(
                    egui::RichText::new(format!("… e mais {} notas", total - notes.len()))
                        .size(9.5)
                        .color(p.faint),
                );
            }
        });
}

fn panel_vault(app: &crate::app::App, st: &crate::studios::Studio, ui: &mut Ui, p: Palette) {
    let Some(v) = app.vault.as_ref() else {
        ui.label(
            egui::RichText::new("nenhum cofre aberto.")
                .size(11.0)
                .color(p.muted),
        );
        return;
    };
    let (mut notas, mut imagens, mut audio, mut video, mut modelos, mut outros) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    for e in &v.files {
        if e.folder {
            continue;
        }
        let ext = e
            .path
            .rsplit_once('.')
            .map(|(_, x)| x.to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "md" | "markdown" => notas += 1,
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "tif" | "tiff" => {
                imagens += 1
            }
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => audio += 1,
            "mp4" | "mov" | "mkv" | "webm" | "avi" => video += 1,
            "glb" | "obj" | "tmodel" | "stl" | "3mf" => modelos += 1,
            _ => outros += 1,
        }
    }
    egui::ScrollArea::vertical()
        .id_salt("dock-cofre")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(&v.name)
                    .font(crate::kit::serif_italic(16.0))
                    .color(p.text),
            );
            let path = v.root.display().to_string();
            let g = trunc_job(
                ui,
                &path,
                egui::FontId::monospace(9.5),
                p.faint,
                ui.available_width(),
            );
            ui.painter().galley(ui.cursor().min, g, p.faint);
            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                stat_chip(ui, notas, "notas", p);
                stat_chip(ui, imagens, "imagens", p);
                stat_chip(ui, audio, "áudios", p);
                stat_chip(ui, video, "vídeos", p);
                stat_chip(ui, modelos, "modelos", p);
                stat_chip(ui, outros, "outros", p);
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!(
                    "{} · workspace em .anima/techne/workspaces/{}.json",
                    st.kind.label(),
                    st.kind.id()
                ))
                .size(9.5)
                .color(p.faint),
            );
        });
}

fn studio_shortcuts(kind: Kind) -> &'static [(&'static str, &'static str)] {
    match kind {
        Kind::Cinema => &[
            ("espaço", "tocar / pausar"),
            ("← →", "frame a frame"),
            ("i / o", "in / out"),
            ("⌘D", "duplicar camada"),
            ("s", "salvar composição"),
        ],
        Kind::Home => &[("n", "nova obra"), ("↵", "continuar")],
        _ => &[],
    }
}

const DOCK_HINTS: [(&str, &str); 6] = [
    ("arrastar aba", "reordenar ou mover de painel"),
    ("soltar na borda", "dividir o painel"),
    ("soltar no meio", "virar aba do grupo"),
    ("arrastar divisor", "redimensionar"),
    ("duplo clique", "igualar os lados"),
    ("× na aba", "fechar o painel"),
];

fn panel_shortcuts(ui: &mut Ui, kind: Kind, p: Palette) {
    egui::ScrollArea::vertical()
        .id_salt("dock-atalhos")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            eyebrow(ui, &format!("atalhos · {}", kind.label()), p);
            ui.add_space(2.0);
            key_row(ui, "1–5", "trocar de estúdio", p);
            for (key, label) in studio_shortcuts(kind) {
                key_row(ui, key, label, p);
            }
            ui.add_space(6.0);
            eyebrow(ui, "dock", p);
            ui.add_space(2.0);
            for (key, label) in DOCK_HINTS {
                key_row(ui, key, label, p);
            }
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "o workspace é salvo por estúdio no cofre e volta no próximo início.",
                )
                .size(9.5)
                .color(p.faint),
            );
        });
}

fn render_panel(
    app: &mut crate::app::App,
    st: &mut crate::studios::Studio,
    ui: &mut Ui,
    id: &str,
    p: Palette,
    acts: &mut PanelActions,
) {
    match id {
        "obras" => panel_works(ui, &st.works, p, acts),
        "notas" => panel_notes(app, ui, &mut st.dock.notes_query, p, acts),
        "cofre" => panel_vault(app, st, ui, p),
        "atalhos" => panel_shortcuts(ui, st.kind, p),
        other => {
            ui.label(
                egui::RichText::new(format!("painel desconhecido · {other}"))
                    .size(11.0)
                    .color(p.faint),
            );
        }
    }
}

impl crate::app::App {
    /// O dock do cromo compartilhado: chamado por `studio_ui` antes de o
    /// estúdio desenhar o corpo, dentro da mesma folha. Vira um painel
    /// inferior redimensionável com abas, divisões e workspace salvo por
    /// estúdio no cofre.
    pub(crate) fn dock_shell(&mut self, st: &mut crate::studios::Studio, ui: &mut egui::Ui) {
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        // A techne engine (Jogo 3D / construção de cidade/cenários) trabalha em tela inteira: o dock só aparece
        // quando o usuário pede «painéis» na barra do dev studio.
        if st.kind == crate::studios::Kind::Dev && st.dev.engine_uses_full_screen() {
            return;
        }
        st.dock.sync(&root, st.kind);
        let p = self.palette;

        let mut ws = std::mem::replace(&mut st.dock.ws, Workspace::default());
        let mut ui_state = std::mem::take(&mut st.dock.ui);

        // o workspace nunca pode engolir o estúdio: em janela baixa o dock
        // encolhe só no desenho (a altura salva não é mexida)
        let room = (ui.available_height() - 130.0).max(MIN_HEIGHT);
        let wanted = if ws.layout.root.is_some() {
            ws.height.clamp(MIN_HEIGHT, MAX_HEIGHT).min(room)
        } else {
            34.0
        };

        let dock_id = ui.scope_id().with("studio-dock");
        let mut shown = false;
        egui::Panel::bottom(dock_id)
            .resizable(false)
            .show_separator_line(false)
            .exact_size(wanted)
            .frame(egui::Frame::new().fill(p.bg))
            .show(ui, |ui| {
                shown = true;
                let resp = show(
                    ui,
                    &mut ws.layout,
                    &mut ws.height,
                    &mut ui_state,
                    p,
                    &mut |ui, id, acts| render_panel(self, st, ui, id, p, acts),
                );
                if resp.changed {
                    st.dock.dirty = true;
                }
                if let Some(note) = resp.act.open_note {
                    st.dock.open_note = Some(note);
                }
                if let Some(work) = resp.act.open_work {
                    st.open_work(&work);
                }
            });
        let _ = shown;
        st.dock.ws = ws;
        st.dock.ui = ui_state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout_default() -> Layout {
        Layout::default_layout()
    }

    #[test]
    fn abrir_move_e_reordena_abas() {
        let mut l = Layout::default();
        assert!(!l.has_root());
        assert!(l.open("obras"));
        assert!(l.open("cofre"));
        assert_eq!(l.open_panels(), vec!["obras", "cofre"]);
        assert_eq!(l.focus.as_deref(), Some("cofre"));
        // abrir de novo só ativa e foca (não duplica)
        assert!(l.open("obras"));
        assert_eq!(l.open_panels(), vec!["obras", "cofre"]);
        assert!(!l.open("obras"));
        assert_eq!(l.focus.as_deref(), Some("obras"));

        // reordenar no mesmo grupo
        assert!(l.move_tab("cofre", "obras", 0));
        assert_eq!(l.open_panels(), vec!["cofre", "obras"]);
        assert_eq!(l.focus.as_deref(), Some("cofre"));
        assert_eq!(l.group_of("cofre").unwrap().active, "cofre");
        // soltar na mesma posição não muda nada
        assert!(!l.move_tab("cofre", "obras", 0));
        // acrescentar no fim
        assert!(l.move_tab("cofre", "obras", usize::MAX));
        assert_eq!(l.open_panels(), vec!["obras", "cofre"]);

        // dividir em dois grupos e mover uma aba de um para o outro
        let mut l = layout_default();
        assert_eq!(l.open_panels(), vec!["obras", "cofre", "notas", "atalhos"]);
        assert!(l.move_tab("notas", "obras", 0));
        assert_eq!(l.open_panels(), vec!["notas", "obras", "cofre", "atalhos"]);
        // o grupo da direita perdeu a única... não: ainda tem atalhos
        assert_eq!(
            l.group_of("notas").unwrap().tabs,
            vec!["notas", "obras", "cofre"]
        );
        // mover a última aba de um grupo faz o grupo colapsar
        assert!(l.move_tab("atalhos", "obras", 1));
        assert_eq!(l.open_panels(), vec!["notas", "atalhos", "obras", "cofre"]);
        assert!(matches!(&l.root, Some(Node::Panel(_))));
    }

    #[test]
    fn dividir_pela_borda_cria_splits_horizontais_e_verticais() {
        let mut l = layout_default();
        // arrastar "notas" para a direita do grupo de "obras": o grupo de
        // destino (obras + cofre) racha ao meio e notas entra à direita
        assert!(l.dock("notas", "obras", Side::Right));
        assert_eq!(l.open_panels(), vec!["obras", "cofre", "notas", "atalhos"]);
        assert!((l.ratio_at(&[]).unwrap() - 0.36).abs() < 1e-4);
        assert!((l.ratio_at(&[false]).unwrap() - 0.5).abs() < 1e-4);
        assert_eq!(l.group_of("obras").unwrap().tabs, vec!["obras", "cofre"]);
        assert_eq!(l.group_of("notas").unwrap().tabs, vec!["notas"]);
        assert_eq!(l.focus.as_deref(), Some("notas"));

        // dividir abaixo de "notas": atalhos sai sozinho (o grupo da direita
        // colapsa) e notas racha na vertical
        assert!(l.dock("atalhos", "notas", Side::Bottom));
        assert_eq!(l.open_panels(), vec!["obras", "cofre", "notas", "atalhos"]);
        let root = l.root.clone().unwrap();
        let Node::Split { axis, .. } = &root else {
            panic!()
        };
        assert_eq!(*axis, Axis::Row);
        let mut found_column = false;
        fn walk(n: &Node, out: &mut bool) {
            if let Node::Split {
                axis,
                first,
                second,
                ..
            } = n
            {
                if *axis == Axis::Column && first.contains("notas") && second.contains("atalhos") {
                    *out = true;
                }
                walk(first, out);
                walk(second, out);
            }
        }
        walk(&root, &mut found_column);
        assert!(found_column, "esperava notas acima de atalhos (Column)");

        // dividir à esquerda do grupo de "notas": obras sai do grupo de
        // "cofre" e entra à esquerda de notas+atalhos
        let mut l2 = layout_default();
        assert!(l2.dock("obras", "notas", Side::Left));
        assert_eq!(l2.open_panels(), vec!["cofre", "obras", "notas", "atalhos"]);
        assert_eq!(l2.group_of("cofre").unwrap().tabs, vec!["cofre"]);
        assert_eq!(l2.group_of("obras").unwrap().tabs, vec!["obras"]);
        assert!((l2.ratio_at(&[true]).unwrap() - 0.5).abs() < 1e-4);
        let root = l2.root.clone().unwrap();
        let Node::Split {
            axis,
            first,
            second,
            ..
        } = &root
        else {
            panic!()
        };
        assert_eq!(*axis, Axis::Row);
        assert!(first.contains("cofre") && !first.contains("obras"));
        assert!(second.contains("obras") && second.contains("notas"));
        let Node::Split {
            axis,
            first: nf,
            second: ns,
            ..
        } = &**second
        else {
            panic!()
        };
        assert_eq!(*axis, Axis::Row);
        assert!(nf.contains("obras") && ns.contains("notas"));

        // soltar no centro leva a aba para o grupo de destino
        let mut l3 = layout_default();
        assert!(l3.dock("atalhos", "obras", Side::Center));
        assert_eq!(
            l3.group_of("obras").unwrap().tabs,
            vec!["obras", "cofre", "atalhos"]
        );
        assert_eq!(l3.group_of("obras").unwrap().active, "atalhos");
        assert_eq!(l3.focus.as_deref(), Some("atalhos"));

        // painel sozinho no grupo não se divide consigo mesmo
        let mut l4 = Layout::panel_single("obras");
        assert!(!l4.dock("obras", "obras", Side::Left));
        assert_eq!(l4.open_panels(), vec!["obras"]);

        // um painel de um grupo com várias abas pode sair para dividir o
        // próprio grupo (inclusive sendo a primeira aba): obras sai e fica à
        // direita do grupo que ficou com cofre
        let mut l5 = Layout::panel_single("obras");
        assert!(l5.open("cofre"));
        assert!(l5.dock("obras", "obras", Side::Right));
        let Some(Node::Split {
            axis,
            first,
            second,
            ..
        }) = &l5.root
        else {
            panic!()
        };
        assert_eq!(*axis, Axis::Row);
        assert!(first.contains("cofre") && !first.contains("obras"));
        assert!(second.contains("obras") && !second.contains("cofre"));
        assert_eq!(l5.open_panels(), vec!["cofre", "obras"]);
    }

    #[test]
    fn fechar_aba_colapsa_grupo_e_conserta_foco() {
        let mut l = layout_default();
        // fechar a aba ativa de um grupo escolhe a vizinha
        assert!(l.close("obras"));
        assert_eq!(l.group_of("cofre").unwrap().active, "cofre");
        assert_eq!(l.focus.as_deref(), Some("cofre"));
        assert!(l.contains("cofre"));
        assert!(!l.contains("obras"));
        // fechar a última aba do grupo colapsa a divisão
        assert!(l.close("cofre"));
        assert!(matches!(&l.root, Some(Node::Panel(_))));
        assert_eq!(l.open_panels(), vec!["notas", "atalhos"]);
        assert!(l.focus.is_some());
        // fechar aba inexistente não faz nada
        assert!(!l.close("obras"));
        // fechar tudo deixa o layout vazio e reabrir funciona
        assert!(l.close_all());
        assert!(!l.has_root());
        assert_eq!(l.focus, None);
        assert!(!l.close_all());
        assert!(l.open("atalhos"));
        assert_eq!(l.open_panels(), vec!["atalhos"]);
        assert_eq!(l.focus.as_deref(), Some("atalhos"));
    }

    #[test]
    fn redimensionar_divisor_e_limites() {
        let mut l = layout_default();
        // raiz: Row com razão 0.36
        assert!((l.ratio_at(&[]).unwrap() - 0.36).abs() < 1e-4);
        assert!(l.resize(&[], 0.3));
        assert!((l.ratio_at(&[]).unwrap() - 0.3).abs() < 1e-5);
        // limites
        assert!(l.resize(&[], 0.001));
        assert!((l.ratio_at(&[]).unwrap() - MIN_RATIO).abs() < 1e-5);
        assert!(l.resize(&[], 0.999));
        assert!((l.ratio_at(&[]).unwrap() - MAX_RATIO).abs() < 1e-5);
        // mesmo valor não conta como mudança
        assert!(!l.resize(&[], MAX_RATIO));
        // pôr no meio
        assert!(l.even(&[]));
        assert!((l.ratio_at(&[]).unwrap() - 0.5).abs() < 1e-5);
        assert!(!l.even(&[]));
        // caminho inválido ou folha
        assert!(!l.resize(&[false], 0.4));
        assert!(!l.resize(&[true, true], 0.4));
        assert!(!l.even(&[false]));
        assert_eq!(l.ratio_at(&[false]), None);

        // redimensionar uma divisão interna não mexe na raiz
        let mut l = layout_default();
        assert!(l.dock("atalhos", "notas", Side::Bottom));
        let root_before = l.ratio_at(&[]).unwrap();
        // a divisão de notas/atalhos está no segundo filho da raiz
        assert!(l.ratio_at(&[true]).is_some() || l.ratio_at(&[false]).is_some());
        let path = if l.ratio_at(&[true]).is_some() {
            vec![true]
        } else {
            vec![false]
        };
        assert!(l.resize(&path, 0.7));
        assert!((l.ratio_at(&path).unwrap() - 0.7).abs() < 1e-5);
        assert!((l.ratio_at(&[]).unwrap() - root_before).abs() < 1e-5);
    }

    #[test]
    fn roundtrip_de_serializacao() {
        let mut l = layout_default();
        assert!(l.dock("atalhos", "notas", Side::Bottom));
        assert!(l.move_tab("cofre", "notas", 0));
        assert!(l.resize(&[], 0.42));
        assert!(l.activate("notas"));
        let json = l.to_json();
        let back = Layout::from_json(&json, &PANEL_IDS).unwrap();
        assert_eq!(back, l);
        assert_eq!(back.open_panels(), l.open_panels());
        assert_eq!(back.focus, l.focus);

        // layout vazio também faz roundtrip
        let empty = Layout::default();
        let back = Layout::from_json(&empty.to_json(), &PANEL_IDS).unwrap();
        assert_eq!(back, empty);

        // o JSON é legível e tem os campos do contrato
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(v["root"]["axis"].is_string());
        assert!(v["root"]["ratio"].is_number());
        assert!(v["focus"].is_string());
        assert!(v["root"]["kind"].is_string());

        // workspace completo (layout + altura) faz roundtrip no arquivo
        let d = tempfile::tempdir().unwrap();
        let ws = Workspace {
            version: 1,
            studio: "cinema".into(),
            layout: l.clone(),
            height: 240.0,
        };
        ws.save(d.path()).unwrap();
        let path = Workspace::path(d.path(), "cinema");
        assert!(path.is_file(), "{}", path.display());
        let back = Workspace::load(d.path(), Kind::Cinema);
        assert_eq!(back.layout, l);
        assert!((back.height - 240.0).abs() < 1e-4);
        assert_eq!(back.studio, "cinema");
    }

    #[test]
    fn restaurar_com_fallback_seguro() {
        // arquivo inexistente → padrão
        let d = tempfile::tempdir().unwrap();
        let ws = Workspace::load(d.path(), Kind::Cinema);
        assert_eq!(ws.layout, Layout::default_for(&PANEL_IDS));
        assert!((ws.height - DEFAULT_HEIGHT).abs() < 1e-4);

        // texto corrompido → padrão, sem pânico
        for bad in [
            "",
            "{",
            "não é json",
            "[1,2,3]",
            "null",
            r#"{"layout": 42}"#,
        ] {
            let ws = Workspace::restore(bad, Kind::Audio);
            assert_eq!(ws.layout, Layout::default_for(&PANEL_IDS), "bad: {bad}");
            assert_eq!(ws.studio, "audio");
            assert!((ws.height - DEFAULT_HEIGHT).abs() < 1e-4);
        }

        // arquivo corrompido no disco também cai no padrão
        let root = d.path();
        std::fs::create_dir_all(Workspace::path(root, "visual").parent().unwrap()).unwrap();
        std::fs::write(Workspace::path(root, "visual"), "{ quebrado").unwrap();
        let ws = Workspace::load(root, Kind::Visual);
        assert_eq!(ws.layout, Layout::default_for(&PANEL_IDS));

        // painéis desconhecidos saem, duplicados somem, ativo/foco inválidos
        // são consertados, proporção fora de faixa é presa
        let raw = r#"{
            "version": 1,
            "studio": "cinema",
            "height": 9999,
            "layout": {
                "root": {
                    "kind": "split", "axis": "column", "ratio": 4.0,
                    "first": { "kind": "panel", "tabs": ["fantasma", "obras", "obras"], "active": "sumiu" },
                    "second": { "kind": "panel", "tabs": ["notas", "outro"], "active": "outro" }
                },
                "focus": "nao-existe"
            }
        }"#;
        let ws = Workspace::restore(raw, Kind::Cinema);
        assert_eq!(ws.layout.open_panels(), vec!["obras", "notas"]);
        assert_eq!(ws.layout.group_of("obras").unwrap().active, "obras");
        assert_eq!(ws.layout.group_of("notas").unwrap().active, "notas");
        assert_eq!(ws.layout.focus.as_deref(), Some("obras"));
        assert!((ws.height - MAX_HEIGHT).abs() < 1e-4);
        let Some(Node::Split { ratio, .. }) = &ws.layout.root else {
            panic!()
        };
        assert!((ratio - MAX_RATIO).abs() < 1e-5);

        // folha com só painéis desconhecidos: colapsa para a irmã válida
        let raw = r#"{
            "root": {
                "kind": "split", "axis": "row", "ratio": 0.5,
                "first": { "kind": "panel", "tabs": ["sumiu"], "active": "sumiu" },
                "second": { "kind": "panel", "tabs": ["cofre"], "active": "cofre" }
            }
        }"#;
        let l = Layout::from_json(raw, &PANEL_IDS).unwrap();
        assert_eq!(l.open_panels(), vec!["cofre"]);
        assert!(matches!(l.root, Some(Node::Panel(_))));

        // nada válido sobrou → from_json devolve None para cair no padrão
        let raw =
            r#"{"root": {"kind":"panel","tabs":["sumiu"],"active":"sumiu"}, "focus":"sumiu"}"#;
        assert_eq!(Layout::from_json(raw, &PANEL_IDS), None);
        // root nulo explícito é um workspace vazio legítimo
        let raw = r#"{"root": null, "focus": null}"#;
        let l = Layout::from_json(raw, &PANEL_IDS).unwrap();
        assert!(!l.has_root());

        // altura pequena demais é presa no mínimo; não-numérica vira padrão
        let ws = Workspace::restore(r#"{"height": 1}"#, Kind::Home);
        assert!((ws.height - MIN_HEIGHT).abs() < 1e-4);
        let ws = Workspace::restore(r#"{"height": "alto"}"#, Kind::Home);
        assert!((ws.height - DEFAULT_HEIGHT).abs() < 1e-4);
    }

    #[test]
    fn workspace_por_estudio_no_cofre() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();

        // cada estúdio tem seu arquivo e seu layout
        let mut dock = Dock::load(root);
        assert_eq!(dock.studio, Kind::Home);
        dock.sync(root, Kind::Cinema);
        dock.ws.layout.close("notas");
        dock.ws.layout.resize(&[], 0.22);
        dock.ws.height = 260.0;
        dock.dirty = true;
        dock.save(root).unwrap();
        assert!(!dock.dirty);
        assert!(Workspace::path(root, "cinema").is_file());

        // trocar de estúdio salva o anterior (se sujo) e carrega o novo
        dock.ws.layout.close("obras");
        dock.dirty = true;
        dock.sync(root, Kind::Visual);
        assert_eq!(dock.studio, Kind::Visual);
        assert_eq!(dock.ws.layout, Layout::default_for(&PANEL_IDS));
        assert!(!dock.dirty);
        assert!(Workspace::path(root, "cinema").is_file());
        assert!(!Workspace::path(root, "visual").is_file());

        // voltar para cinema restaura o que foi salvo
        dock.sync(root, Kind::Cinema);
        assert!(!dock.ws.layout.contains("notas"));
        assert!(!dock.ws.layout.contains("obras"));
        assert!(dock.ws.layout.contains("cofre"));
        assert!((dock.ws.layout.ratio_at(&[]).unwrap() - 0.22).abs() < 1e-5);
        assert!((dock.ws.height - 260.0).abs() < 1e-4);

        // um arquivo de cinema corrompido não derruba o dock: cai no padrão
        std::fs::write(Workspace::path(root, "cinema"), "{{{").unwrap();
        dock.sync(root, Kind::Audio);
        dock.sync(root, Kind::Cinema);
        assert_eq!(dock.ws.layout, Layout::default_for(&PANEL_IDS));

        // estúdios diferentes não compartilham workspace
        dock.ws.layout.close("obras");
        dock.dirty = true;
        dock.save(root).unwrap();
        let other = Workspace::load(root, Kind::Dev);
        assert_eq!(other.layout, Layout::default_for(&PANEL_IDS));
        assert!(!Workspace::load(root, Kind::Cinema).layout.contains("obras"));
    }

    #[test]
    fn o_studio_salva_e_restaura_o_workspace_do_dock() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut st = crate::studios::Studio::new(root);
        assert_eq!(st.dock.studio, Kind::Home);
        st.dock.sync(root, Kind::Cinema);
        st.kind = Kind::Cinema;
        st.dock.ws.layout.close("notas");
        st.dock.ws.layout.resize(&[], 0.3);
        st.dock.ws.height = 220.0;
        st.dock.dirty = true;
        st.save(root);
        assert!(!st.dock.dirty);
        assert!(Workspace::path(root, "cinema").is_file());

        // um Studio novo (próximo início) carrega o workspace salvo ao entrar
        // no cinema; o hub continua com o workspace padrão dele
        let mut st2 = crate::studios::Studio::new(root);
        assert_eq!(st2.dock.ws.layout, Layout::default_for(&PANEL_IDS));
        st2.kind = Kind::Cinema;
        st2.dock.sync(root, Kind::Cinema);
        assert!(!st2.dock.ws.layout.contains("notas"));
        assert!((st2.dock.ws.layout.ratio_at(&[]).unwrap() - 0.3).abs() < 1e-5);
        assert!((st2.dock.ws.height - 220.0).abs() < 1e-4);

        // corrompido no disco: o próximo início cai no padrão sem quebrar
        std::fs::write(Workspace::path(root, "cinema"), "não é json").unwrap();
        let mut st3 = crate::studios::Studio::new(root);
        st3.dock.sync(root, Kind::Cinema);
        assert_eq!(st3.dock.ws.layout, Layout::default_for(&PANEL_IDS));
        assert!((st3.dock.ws.height - DEFAULT_HEIGHT).abs() < 1e-4);
    }

    fn headless_frame(
        ctx: &egui::Context,
        t: f64,
        events: Vec<egui::Event>,
        layout: &mut Layout,
        height: &mut f32,
        state: &mut DockUi,
        p: Palette,
    ) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 400.0))),
            time: Some(t),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(800.0, 300.0), Sense::hover());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            show(
                &mut child,
                layout,
                height,
                state,
                p,
                &mut |ui, id, _acts| {
                    ui.label(panel_title(id));
                },
            );
        });
        out.drop_without_applying_deltas();
    }

    fn press(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn o_dock_desenha_e_reage_ao_ponteiro_sem_janela() {
        let ctx = egui::Context::default();
        let p = Palette::new(&crate::config::Appearance::default());
        let mut layout = Layout::default_for(&PANEL_IDS);
        let mut height = DEFAULT_HEIGHT;
        let mut state = DockUi::default();
        let hf = |t, events, layout: &mut Layout, height: &mut f32, state: &mut DockUi| {
            headless_frame(&ctx, t, events, layout, height, state, p);
        };

        // primeiro quadro: só registra os widgets
        hf(0.0, vec![], &mut layout, &mut height, &mut state);

        // clicar na aba "cofre" (segunda aba do grupo da esquerda) a ativa
        let cofre = egui::pos2(117.0, 19.0);
        hf(
            0.1,
            vec![egui::Event::PointerMoved(cofre)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            0.2,
            vec![press(cofre, true)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            0.3,
            vec![press(cofre, false)],
            &mut layout,
            &mut height,
            &mut state,
        );
        assert_eq!(layout.group_of("cofre").unwrap().active, "cofre");
        assert_eq!(layout.focus.as_deref(), Some("cofre"));

        // arrastar a aba "notas" (primeira aba do grupo da direita) até a
        // borda direita do grupo da esquerda: divide aquele painel
        let notas = egui::pos2(331.0, 19.0);
        let borda = egui::pos2(235.0, 90.0);
        hf(
            0.4,
            vec![egui::Event::PointerMoved(notas)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            0.5,
            vec![press(notas, true)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            0.6,
            vec![egui::Event::PointerMoved(egui::pos2(345.0, 21.0))],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            0.7,
            vec![egui::Event::PointerMoved(borda)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            0.8,
            vec![press(borda, false)],
            &mut layout,
            &mut height,
            &mut state,
        );
        assert_eq!(
            layout.open_panels(),
            vec!["obras", "cofre", "notas", "atalhos"]
        );
        assert_eq!(layout.group_of("notas").unwrap().tabs, vec!["notas"]);
        assert!((layout.ratio_at(&[false]).unwrap() - 0.5).abs() < 1e-4);

        // arrastar o divisor da raiz para a metade: redimensiona
        let div = egui::pos2(288.0, 150.0);
        let meio = egui::pos2(450.0, 150.0);
        hf(
            0.9,
            vec![egui::Event::PointerMoved(div)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            1.0,
            vec![press(div, true)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            1.1,
            vec![egui::Event::PointerMoved(meio)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            1.2,
            vec![press(meio, false)],
            &mut layout,
            &mut height,
            &mut state,
        );
        let r = layout.ratio_at(&[]).unwrap();
        assert!((r - 0.5625).abs() < 1e-3, "razão depois do arrasto: {r}");

        // fechar a aba "notas" pelo × (o grupo de uma aba só colapsa)
        let x_notas = egui::pos2(303.0, 19.0);
        hf(
            1.3,
            vec![egui::Event::PointerMoved(x_notas)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            1.4,
            vec![press(x_notas, true)],
            &mut layout,
            &mut height,
            &mut state,
        );
        hf(
            1.5,
            vec![press(x_notas, false)],
            &mut layout,
            &mut height,
            &mut state,
        );
        assert!(!layout.contains("notas"));
        assert_eq!(layout.open_panels(), vec!["obras", "cofre", "atalhos"]);
        assert!(state.drag.is_none());
    }

    #[test]
    fn lados_do_ponteiro_e_presets() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 200.0));
        assert_eq!(Side::at(rect, egui::pos2(200.0, 100.0)), Side::Center);
        assert_eq!(Side::at(rect, egui::pos2(10.0, 100.0)), Side::Left);
        assert_eq!(Side::at(rect, egui::pos2(390.0, 100.0)), Side::Right);
        assert_eq!(Side::at(rect, egui::pos2(200.0, 5.0)), Side::Top);
        assert_eq!(Side::at(rect, egui::pos2(200.0, 195.0)), Side::Bottom);
        assert_eq!(Side::Left.preview(rect).width(), 200.0);
        assert_eq!(Side::Bottom.preview(rect).height(), 100.0);
        assert_eq!(Side::Left.axis(), Axis::Row);
        assert_eq!(Side::Top.axis(), Axis::Column);
        assert!(Side::Right.after() && Side::Bottom.after());
        assert!(!Side::Left.after() && !Side::Top.after());

        // preset de abas: tudo num grupo só
        let l = Layout::tabs(&PANEL_IDS);
        assert_eq!(l.open_panels(), PANEL_IDS.to_vec());
        assert!(matches!(l.root, Some(Node::Panel(_))));
        assert_eq!(l.focus.as_deref(), Some(PANEL_IDS[0]));

        // o padrão filtrado por uma lista menor não inventa painel
        let l = Layout::default_for(&["notas", "cofre"]);
        assert_eq!(l.open_panels(), vec!["cofre", "notas"]);
        assert!(l.focus.is_some());
    }
}

impl Layout {
    #[cfg(test)]
    fn panel_single(panel: &str) -> Layout {
        Layout {
            root: Some(Node::Panel(Group::new(&[panel], panel))),
            focus: Some(panel.to_string()),
        }
    }
}
