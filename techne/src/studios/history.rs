//! Histórico unificado de desfazer/refazer entre os estúdios do techne.
//!
//! Cada estúdio continua dono dos seus retratos: o cinema guarda o `Comp`,
//! o áudio a `Session`, o dev a cena/placa/buffers, a modelagem o `Main` e o
//! storyboard seus `Edit`. O que mora aqui é a ordem global: toda ação de
//! qualquer estúdio vira uma `Entry` na pilha única; desfazer tira a última
//! entrada e manda o estúdio dono desfazer o passo local correspondente.
//! Trocar de estúdio não perde nada — os estúdios vivem no mesmo `Studio`.
//!
//! O caminho é assim: cada estúdio tem um `Feed` minúsculo (contadores e os
//! últimos rótulos) que suas pilhas locais atualizam ao empilhar, limpar,
//! desfazer ou refazer. No fim de cada quadro o host puxa os `Probe`s e o
//! `History::sync` reconcilia a pilha global — inclusive quando um botão
//! local do estúdio desfaz por fora do atalho global.

use super::{audio, cinema, dev, model, visual, Studio};
use crate::theme::Palette;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Quantas entradas a pilha global guarda.
pub const DEFAULT_LIMIT: usize = 128;

/// Quantos rótulos recentes cada `Feed` carrega para o host.
pub const FEED_LABELS: usize = 64;

/// Os estúdios que participam do histórico unificado.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StudioKind {
    Cinema,
    Visual,
    Audio,
    Dev,
}

impl StudioKind {
    #[allow(dead_code)]
    pub const ALL: [StudioKind; 4] = [
        StudioKind::Cinema,
        StudioKind::Visual,
        StudioKind::Audio,
        StudioKind::Dev,
    ];

    pub fn id(self) -> &'static str {
        match self {
            StudioKind::Cinema => "cinema",
            StudioKind::Visual => "visual",
            StudioKind::Audio => "audio",
            StudioKind::Dev => "dev",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StudioKind::Cinema => "cinema",
            StudioKind::Visual => "visual",
            StudioKind::Audio => "audio",
            StudioKind::Dev => "dev",
        }
    }
}

/// Qual pilha local aplica e desfaz a entrada. O dev tem três (jogo 3d, placa,
/// código), o visual tem duas (modelagem e storyboard).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Origin {
    Cinema,
    Audio,
    Jogo,
    Placa,
    Codigo,
    Model,
    Board,
}

impl Origin {
    #[allow(dead_code)]
    pub const ALL: [Origin; 7] = [
        Origin::Cinema,
        Origin::Audio,
        Origin::Jogo,
        Origin::Placa,
        Origin::Codigo,
        Origin::Model,
        Origin::Board,
    ];

    pub fn studio(self) -> StudioKind {
        match self {
            Origin::Cinema => StudioKind::Cinema,
            Origin::Audio => StudioKind::Audio,
            Origin::Jogo | Origin::Placa | Origin::Codigo => StudioKind::Dev,
            Origin::Model | Origin::Board => StudioKind::Visual,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Origin::Cinema => "cinema",
            Origin::Audio => "audio",
            Origin::Jogo => "jogo 3d",
            Origin::Placa => "placa",
            Origin::Codigo => "codigo",
            Origin::Model => "model",
            Origin::Board => "board",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Origin::Cinema => "cinema",
            Origin::Audio => "áudio",
            Origin::Jogo => "jogo 3d",
            Origin::Placa => "placa",
            Origin::Codigo => "código",
            Origin::Model => "modelagem",
            Origin::Board => "storyboard",
        }
    }
}

/// Uma ação na pilha global: de quem é, qual ação e (em `código`) em qual
/// arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub studio: StudioKind,
    pub origin: Origin,
    pub label: String,
    pub key: String,
}

impl Entry {
    #[allow(dead_code)]
    pub fn new(origin: Origin, label: impl Into<String>) -> Entry {
        Entry {
            studio: origin.studio(),
            origin,
            label: label.into(),
            key: String::new(),
        }
    }

    #[allow(dead_code)]
    pub fn keyed(origin: Origin, key: impl Into<String>, label: impl Into<String>) -> Entry {
        Entry::new(origin, label).with_key(key)
    }

    #[allow(dead_code)]
    pub fn with_key(mut self, key: impl Into<String>) -> Entry {
        self.key = key.into();
        self
    }

    /// O texto de uma linha na lista: `estúdio · rótulo`.
    pub fn text(&self) -> String {
        format!("{} · {}", self.origin.label(), self.label)
    }
}

static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

fn fresh_epoch() -> u64 {
    NEXT_EPOCH.fetch_add(1, Ordering::Relaxed)
}

/// O contador que cada pilha local mantém para o host reconciliar sem hook
/// em cada botão: quantos passos foram empilhados/desfeitos/refeitos e os
/// últimos rótulos. `epoch` muda quando a pilha é zerada (documento novo).
#[derive(Clone, Debug)]
pub struct Feed {
    epoch: u64,
    pushes: u64,
    undone: u64,
    redone: u64,
    labels: Vec<String>,
}

impl Default for Feed {
    fn default() -> Feed {
        Feed::fresh()
    }
}

impl Feed {
    /// Um feed novo (época única) para um documento/pilha que nasce agora.
    pub fn fresh() -> Feed {
        Feed {
            epoch: fresh_epoch(),
            pushes: 0,
            undone: 0,
            redone: 0,
            labels: Vec::new(),
        }
    }

    /// Um passo novo foi empilhado (e o redo local foi limpo).
    pub fn push(&mut self, label: impl Into<String>) {
        self.pushes += 1;
        self.labels.push(label.into());
        if self.labels.len() > FEED_LABELS {
            self.labels.remove(0);
        }
    }

    /// A pilha local foi zerada (abrir documento novo, descartar, limpar).
    pub fn clear(&mut self) {
        self.epoch = fresh_epoch();
        self.pushes = 0;
        self.undone = 0;
        self.redone = 0;
        self.labels.clear();
    }

    /// Um desfazer local aconteceu (inclusive os roteados pelo host).
    pub fn note_undo(&mut self) {
        self.undone += 1;
    }

    /// Um refazer local aconteceu.
    pub fn note_redo(&mut self) {
        self.redone += 1;
    }

    pub fn probe(&self) -> Probe {
        Probe {
            epoch: self.epoch,
            pushes: self.pushes,
            undone: self.undone,
            redone: self.redone,
            labels: self.labels.clone(),
        }
    }
}

/// O que uma pilha local conta ao host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub epoch: u64,
    pub pushes: u64,
    pub undone: u64,
    pub redone: u64,
    pub labels: Vec<String>,
}

impl Probe {
    pub fn from_parts(
        epoch: u64,
        pushes: u64,
        undone: u64,
        redone: u64,
        labels: &[String],
    ) -> Probe {
        let skip = labels.len().saturating_sub(FEED_LABELS);
        Probe {
            epoch,
            pushes,
            undone,
            redone,
            labels: labels[skip..].to_vec(),
        }
    }
}

/// Quem aplica e desfaz uma entrada. O host implementa sobre o `Studio`;
/// os testes usam um aplicador falso.
pub trait Applier {
    fn undo(&mut self, entry: &Entry) -> bool;
    fn redo(&mut self, entry: &Entry) -> bool;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cursor {
    epoch: u64,
    pushes: u64,
    undone: u64,
    redone: u64,
}

/// A pilha global de desfazer/refazer: limite, agrupamento e a ordem entre
/// todos os estúdios.
#[derive(Clone, Debug)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    limit: usize,
    group: Option<String>,
    cursors: HashMap<(Origin, String), Cursor>,
    /// O painel de histórico está aberto.
    pub open: bool,
}

impl Default for History {
    fn default() -> History {
        History::new(DEFAULT_LIMIT)
    }
}

impl History {
    pub fn new(limit: usize) -> History {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            limit: limit.max(1),
            group: None,
            cursors: HashMap::new(),
            open: false,
        }
    }

    #[allow(dead_code)]
    pub fn limit(&self) -> usize {
        self.limit
    }

    #[allow(dead_code)]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    #[allow(dead_code)]
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty() && self.redo.is_empty()
    }

    #[allow(dead_code)]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[allow(dead_code)]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Pilha de desfazer, mais antiga primeiro; a última é a próxima.
    pub fn undo_entries(&self) -> &[Entry] {
        &self.undo
    }

    /// Pilha de refazer, mais antiga primeiro; a última é a próxima.
    pub fn redo_entries(&self) -> &[Entry] {
        &self.redo
    }

    /// Uma ação discreta: entra na pilha, limpa o refazer e fecha o grupo.
    pub fn record(&mut self, entry: Entry) {
        self.group = None;
        self.redo.clear();
        self.push_undo(entry);
    }

    /// Uma ação contínua (arrastar um controle, digitar): chamadas
    /// consecutivas com a mesma `group`, origem e alvo viram um passo só, que
    /// fica com o rótulo mais recente.
    #[allow(dead_code)]
    pub fn record_grouped(&mut self, entry: Entry, group: impl Into<String>) {
        let group = group.into();
        if self.group.as_deref() == Some(group.as_str()) {
            if let Some(last) = self.undo.last_mut() {
                if last.origin == entry.origin && last.key == entry.key {
                    last.label = entry.label;
                    self.redo.clear();
                    return;
                }
            }
        }
        self.redo.clear();
        self.push_undo(entry);
        self.group = Some(group);
    }

    /// Fecha o agrupamento aberto: a próxima ação será outro passo.
    #[allow(dead_code)]
    pub fn end_group(&mut self) {
        self.group = None;
    }

    fn push_undo(&mut self, entry: Entry) {
        self.undo.push(entry);
        self.trim_undo();
    }

    fn trim_undo(&mut self) {
        while self.undo.len() > self.limit {
            self.undo.remove(0);
        }
    }

    fn ack(&mut self, entry: &Entry, undone: bool) {
        if let Some(c) = self.cursors.get_mut(&(entry.origin, entry.key.clone())) {
            if undone {
                c.undone += 1;
            } else {
                c.redone += 1;
            }
        }
    }

    /// Desfaz a última ação global. Entradas cuja pilha local já não tem o
    /// passo (documento fechado, histórico local limpo) são descartadas.
    pub fn undo(&mut self, applier: &mut impl Applier) -> Option<Entry> {
        self.group = None;
        while let Some(entry) = self.undo.pop() {
            if applier.undo(&entry) {
                self.ack(&entry, true);
                self.redo.push(entry.clone());
                return Some(entry);
            }
        }
        None
    }

    /// Refaz a última ação desfeita, na mesma ordem global.
    pub fn redo(&mut self, applier: &mut impl Applier) -> Option<Entry> {
        self.group = None;
        while let Some(entry) = self.redo.pop() {
            if applier.redo(&entry) {
                self.ack(&entry, false);
                self.undo.push(entry.clone());
                self.trim_undo();
                return Some(entry);
            }
        }
        None
    }

    /// Limpa as duas pilhas. Os cursores ficam: os estúdios continuam com o
    /// que tinham, e sincronizar de novo não ressuscita entradas antigas.
    pub fn clear(&mut self) -> usize {
        let n = self.undo.len() + self.redo.len();
        self.undo.clear();
        self.redo.clear();
        self.group = None;
        n
    }

    fn drop_origin_key(&mut self, origin: Origin, key: &str) -> bool {
        let before = self.undo.len() + self.redo.len();
        self.undo.retain(|e| !(e.origin == origin && e.key == key));
        self.redo.retain(|e| !(e.origin == origin && e.key == key));
        before != self.undo.len() + self.redo.len()
    }

    /// Tira da pilha global tudo de uma origem (ex.: storyboard fechado).
    pub fn clear_origin(&mut self, origin: Origin) -> bool {
        let before = self.undo.len() + self.redo.len();
        self.undo.retain(|e| e.origin != origin);
        self.redo.retain(|e| e.origin != origin);
        self.cursors.retain(|(o, _), _| *o != origin);
        before != self.undo.len() + self.redo.len()
    }

    /// Tira da pilha global as chaves de uma origem que não existem mais
    /// (buffers de código fechados). Os cursores dessas chaves somem junto.
    pub fn prune_keys(&mut self, origin: Origin, keep: &[String]) -> bool {
        let before = self.undo.len() + self.redo.len();
        self.undo
            .retain(|e| e.origin != origin || keep.iter().any(|k| k == &e.key));
        self.redo
            .retain(|e| e.origin != origin || keep.iter().any(|k| k == &e.key));
        self.cursors
            .retain(|(o, k), _| *o != origin || keep.iter().any(|x| x == k));
        before != self.undo.len() + self.redo.len()
    }

    fn note_local_undo(&mut self, origin: Origin, key: &str) -> bool {
        let Some(pos) = self
            .undo
            .iter()
            .rposition(|e| e.origin == origin && e.key == key)
        else {
            return false;
        };
        let entry = self.undo.remove(pos);
        self.redo.push(entry);
        self.group = None;
        true
    }

    fn note_local_redo(&mut self, origin: Origin, key: &str) -> bool {
        let Some(pos) = self
            .redo
            .iter()
            .rposition(|e| e.origin == origin && e.key == key)
        else {
            return false;
        };
        let entry = self.redo.remove(pos);
        self.undo.push(entry);
        self.trim_undo();
        self.group = None;
        true
    }

    /// Reconcilia a pilha global com o que as pilhas locais contam. Devolve
    /// `true` quando alguma entrada nasceu, mudou de lado ou sumiu.
    pub fn sync(&mut self, probes: &[(Origin, String, Probe)]) -> bool {
        let mut changed = false;
        for (origin, key, probe) in probes {
            let origin = *origin;
            let ck = (origin, key.clone());
            let cur = self.cursors.get(&ck).copied().unwrap_or_default();
            let reset = probe.epoch != cur.epoch || probe.pushes < cur.pushes;
            let mut cursor = if reset {
                if self.drop_origin_key(origin, key) {
                    changed = true;
                }
                Cursor {
                    epoch: probe.epoch,
                    ..Cursor::default()
                }
            } else {
                cur
            };
            while cursor.pushes < probe.pushes {
                let from_end = probe.pushes - cursor.pushes;
                let label = if from_end as usize <= probe.labels.len() {
                    probe.labels[probe.labels.len() - from_end as usize].clone()
                } else {
                    "edição".to_string()
                };
                self.record(Entry {
                    studio: origin.studio(),
                    origin,
                    label,
                    key: key.clone(),
                });
                cursor.pushes += 1;
                changed = true;
            }
            while cursor.undone < probe.undone {
                if self.note_local_undo(origin, key) {
                    changed = true;
                }
                cursor.undone += 1;
            }
            while cursor.redone < probe.redone {
                if self.note_local_redo(origin, key) {
                    changed = true;
                }
                cursor.redone += 1;
            }
            cursor.epoch = probe.epoch;
            cursor.pushes = probe.pushes;
            cursor.undone = probe.undone;
            cursor.redone = probe.redone;
            self.cursors.insert(ck, cursor);
        }
        changed
    }

    /// A fotografia que o techne grava em `.anima/techne/history.json`
    /// para a anima consultar.
    pub fn to_log(&self) -> anima_core::history::Log {
        let convert = |e: &Entry| anima_core::history::Entry {
            studio: e.studio.id().to_string(),
            origin: e.origin.id().to_string(),
            action: e.label.clone(),
            key: e.key.clone(),
        };
        anima_core::history::Log {
            version: 1,
            updated_ms: 0,
            undo: self.undo.iter().map(convert).collect(),
            redo: self.redo.iter().map(convert).collect(),
        }
    }

    /// Grava o diário no cofre; erro de disco não interrompe a edição.
    pub fn save_log(&self, root: &Path) {
        let _ = anima_core::history::save(root, &self.to_log());
    }
}

/// Apaga o diário persistido (o histórico vivo começa vazio num processo
/// novo; deixar o arquivo antigo faria a anima ler passos mortos).
pub fn clear_log(root: &Path) {
    let _ = anima_core::history::clear(root);
}

// ── roteamento para os estúdios reais ──────────────────────────────────────

struct Router<'a> {
    cinema: &'a mut cinema::Cinema,
    audio: &'a mut audio::Audio,
    dev: &'a mut dev::Dev,
    model: &'a mut model::Model,
    visual: &'a mut visual::Visual,
    root: Option<&'a Path>,
}

impl Applier for Router<'_> {
    fn undo(&mut self, entry: &Entry) -> bool {
        match entry.origin {
            Origin::Cinema => self.cinema.undo(),
            Origin::Audio => self.audio.undo(),
            Origin::Model => self.model.undo_history(),
            Origin::Board => self.visual.board.as_mut().is_some_and(|b| b.undo()),
            Origin::Jogo => self.root.is_some_and(|root| self.dev.undo_scene(root)),
            Origin::Placa => self.root.is_some_and(|root| self.dev.undo_pcb(root)),
            Origin::Codigo => self.dev.undo_buffer(&entry.key),
        }
    }

    fn redo(&mut self, entry: &Entry) -> bool {
        match entry.origin {
            Origin::Cinema => self.cinema.redo(),
            Origin::Audio => self.audio.redo(),
            Origin::Model => self.model.redo_history(),
            Origin::Board => self.visual.board.as_mut().is_some_and(|b| b.redo()),
            Origin::Jogo => self.root.is_some_and(|root| self.dev.redo_scene(root)),
            Origin::Placa => self.root.is_some_and(|root| self.dev.redo_pcb(root)),
            Origin::Codigo => self.dev.redo_buffer(&entry.key),
        }
    }
}

/// Desfaz uma entrada na pilha do estúdio dono.
pub fn undo(st: &mut Studio, root: Option<&Path>) -> Option<Entry> {
    let super::Studio {
        history,
        cinema,
        audio,
        dev,
        model,
        visual,
        ..
    } = st;
    let mut router = Router {
        cinema,
        audio,
        dev,
        model,
        visual,
        root,
    };
    history.undo(&mut router)
}

/// Refaz uma entrada na pilha do estúdio dono.
pub fn redo(st: &mut Studio, root: Option<&Path>) -> Option<Entry> {
    let super::Studio {
        history,
        cinema,
        audio,
        dev,
        model,
        visual,
        ..
    } = st;
    let mut router = Router {
        cinema,
        audio,
        dev,
        model,
        visual,
        root,
    };
    history.redo(&mut router)
}

fn studio_of(kind: super::Kind) -> Option<StudioKind> {
    match kind {
        super::Kind::Cinema => Some(StudioKind::Cinema),
        super::Kind::Visual => Some(StudioKind::Visual),
        super::Kind::Audio => Some(StudioKind::Audio),
        super::Kind::Dev => Some(StudioKind::Dev),
        _ => None,
    }
}

impl Studio {
    /// Recolhe os `Probe`s de todas as pilhas locais.
    fn history_probes(&self) -> Vec<(Origin, String, Probe)> {
        let mut out = vec![
            (Origin::Cinema, String::new(), self.cinema.history.probe()),
            (Origin::Audio, String::new(), self.audio.history.probe()),
            (Origin::Model, String::new(), self.model.history_probe()),
            (
                Origin::Jogo,
                String::new(),
                self.dev.jogo3d.scene_history.probe(),
            ),
            (Origin::Placa, String::new(), self.dev.pcb_history.probe()),
        ];
        if let Some(board) = self.visual.board.as_ref() {
            out.push((Origin::Board, String::new(), board.history.probe()));
        }
        for b in &self.dev.buffers {
            out.push((Origin::Codigo, b.rel.clone(), b.history.probe()));
        }
        out
    }

    /// Reconcilia a pilha global com os estúdios. Chamado no fim de cada
    /// quadro do host. Devolve `true` quando o histórico mudou.
    pub fn sync_history(&mut self) -> bool {
        let mut changed = false;
        if self.visual.board.is_none() {
            changed |= self.history.clear_origin(Origin::Board);
        }
        let keys: Vec<String> = self.dev.buffers.iter().map(|b| b.rel.clone()).collect();
        changed |= self.history.prune_keys(Origin::Codigo, &keys);
        let probes = self.history_probes();
        changed |= self.history.sync(&probes);
        changed
    }

    /// Limpa o histórico unificado E as pilhas locais: depois disso `⌘Z`
    /// não traz nada de volta em estúdio nenhum.
    pub fn clear_history(&mut self) {
        self.cinema.clear_undo();
        self.audio.clear_undo();
        self.dev.clear_undo();
        self.model.clear_undo();
        if let Some(board) = self.visual.board.as_mut() {
            board.clear_undo();
        }
        self.history.clear();
    }

    pub fn history_undo(&mut self, root: Option<&Path>) -> Option<Entry> {
        undo(self, root)
    }

    pub fn history_redo(&mut self, root: Option<&Path>) -> Option<Entry> {
        redo(self, root)
    }
}

/// Ponto de entrada do host para `⌘Z` / `Ctrl+Z` e `⇧⌘Z` / `Ctrl+Shift+Z`.
/// Vale só dentro dos estúdios, e nunca enquanto um campo de texto, um menu
/// ou um diálogo está com o teclado. Devolve `true` quando mudou algo.
pub fn handle_shortcuts(st: &mut Studio, root: Option<&Path>, ctx: &eframe::egui::Context) -> bool {
    use eframe::egui;
    if st.kind == super::Kind::Home {
        return false;
    }
    if ctx.egui_wants_keyboard_input() || ctx.any_popup_open() {
        return false;
    }
    if st.new_work.is_some() || st.pending_asset.is_some() {
        return false;
    }
    let mut do_redo = false;
    let mut do_undo = false;
    ctx.input_mut(|i| {
        let cmd_shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
        let cmd = egui::Modifiers::COMMAND;
        let ctrl = egui::Modifiers::CTRL;
        if i.consume_key(cmd_shift, egui::Key::Z) || i.consume_key(ctrl_shift, egui::Key::Z) {
            do_redo = true;
        } else if i.consume_key(cmd, egui::Key::Z) || i.consume_key(ctrl, egui::Key::Z) {
            do_undo = true;
        }
    });
    if do_redo {
        st.history_redo(root).is_some()
    } else if do_undo {
        st.history_undo(root).is_some()
    } else {
        false
    }
}

enum PanelAction {
    Undo,
    Redo,
    UndoTo(usize),
    RedoTo(usize),
    Clear,
}

/// O painel flutuante do histórico: uma lista só, com as entradas de todos
/// os estúdios. Clicar numa entrada desfaz (ou refaz) até ela.
pub fn panel(
    st: &mut Studio,
    root: Option<&Path>,
    ctx: &eframe::egui::Context,
    p: Palette,
) -> bool {
    use eframe::egui::{self, RichText};
    if !st.history.open {
        return false;
    }
    let mut open = true;
    let mut act: Option<PanelAction> = None;
    let undo_entries: Vec<Entry> = st.history.undo_entries().to_vec();
    let redo_entries: Vec<Entry> = st.history.redo_entries().to_vec();
    let current = studio_of(st.kind);
    let frame = egui::Frame::window(&ctx.global_style())
        .inner_margin(egui::Margin::same(12))
        .corner_radius(12.0);
    egui::Window::new("histórico")
        .id(egui::Id::unique("techne-history"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(330.0)
        .anchor(egui::Align2::RIGHT_TOP, [-16.0, 66.0])
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_min_width(300.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui
                    .add_enabled(
                        !undo_entries.is_empty(),
                        egui::Button::new(RichText::new("desfazer").size(11.5)),
                    )
                    .on_hover_text("⌘Z")
                    .clicked()
                {
                    act = Some(PanelAction::Undo);
                }
                if ui
                    .add_enabled(
                        !redo_entries.is_empty(),
                        egui::Button::new(RichText::new("refazer").size(11.5)),
                    )
                    .on_hover_text("⇧⌘Z")
                    .clicked()
                {
                    act = Some(PanelAction::Redo);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !undo_entries.is_empty() || !redo_entries.is_empty(),
                            egui::Button::new(RichText::new("limpar").size(11.5)),
                        )
                        .clicked()
                    {
                        act = Some(PanelAction::Clear);
                    }
                });
            });
            ui.label(
                RichText::new(
                    "⌘Z e ⇧⌘Z valem em todos os estúdios; trocar de estúdio não apaga nada.",
                )
                .size(10.0)
                .color(p.faint),
            );
            ui.add_space(4.0);
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(340.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if undo_entries.is_empty() && redo_entries.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("nenhuma ação ainda")
                                .size(11.0)
                                .color(p.faint),
                        );
                    }
                    if !redo_entries.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("refazer · {}", redo_entries.len()))
                                .size(9.5)
                                .color(p.faint),
                        );
                        for (i, e) in redo_entries.iter().rev().enumerate() {
                            let active = current == Some(e.studio);
                            let text = format!("  ↻  {}", e.text());
                            let color = if active { p.muted } else { p.faint };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(text).size(11.0).color(color))
                                        .frame(false),
                                )
                                .on_hover_text(format!(
                                    "refazer até aqui · estúdio {}",
                                    e.studio.label()
                                ))
                                .clicked()
                            {
                                act = Some(PanelAction::RedoTo(i + 1));
                            }
                        }
                    }
                    if !undo_entries.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("desfazer · {}", undo_entries.len()))
                                .size(9.5)
                                .color(p.faint),
                        );
                        for (i, e) in undo_entries.iter().rev().enumerate() {
                            let active = current == Some(e.studio);
                            let text = format!("  ↶  {}", e.text());
                            let color = if active { p.text } else { p.muted };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(text).size(11.5).color(color))
                                        .frame(false),
                                )
                                .on_hover_text(format!(
                                    "desfazer até aqui · estúdio {}",
                                    e.studio.label()
                                ))
                                .clicked()
                            {
                                act = Some(PanelAction::UndoTo(i + 1));
                            }
                        }
                    }
                });
        });
    st.history.open = open;
    match act {
        Some(PanelAction::Undo) => st.history_undo(root).is_some(),
        Some(PanelAction::Redo) => st.history_redo(root).is_some(),
        Some(PanelAction::UndoTo(n)) => {
            let mut any = false;
            for _ in 0..n {
                if st.history_undo(root).is_some() {
                    any = true;
                } else {
                    break;
                }
            }
            any
        }
        Some(PanelAction::RedoTo(n)) => {
            let mut any = false;
            for _ in 0..n {
                if st.history_redo(root).is_some() {
                    any = true;
                } else {
                    break;
                }
            }
            any
        }
        Some(PanelAction::Clear) => {
            st.clear_history();
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        calls: Vec<(bool, Entry)>,
        refuse: Vec<String>,
    }

    impl Applier for Fake {
        fn undo(&mut self, entry: &Entry) -> bool {
            if self.refuse.contains(&entry.label) {
                return false;
            }
            self.calls.push((true, entry.clone()));
            true
        }

        fn redo(&mut self, entry: &Entry) -> bool {
            if self.refuse.contains(&entry.label) {
                return false;
            }
            self.calls.push((false, entry.clone()));
            true
        }
    }

    fn labels(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.label.as_str()).collect()
    }

    #[test]
    fn desfazer_e_refazer_alternam_entre_os_estudios_na_ordem_global() {
        let mut h = History::default();
        h.record(Entry::new(Origin::Cinema, "editar composição"));
        h.record(Entry::new(Origin::Audio, "editar sessão"));
        h.record(Entry::new(Origin::Model, "adicionar cubo"));
        h.record(Entry::new(Origin::Board, "traço"));
        h.record(Entry::new(Origin::Codigo, "editar main.rs").with_key("src/main.rs"));

        let mut fake = Fake::default();
        let undone: Vec<Entry> = std::iter::from_fn(|| h.undo(&mut fake)).collect();
        let order: Vec<(&str, &str)> = undone
            .iter()
            .map(|e| (e.studio.id(), e.label.as_str()))
            .collect();
        assert_eq!(
            order,
            vec![
                ("dev", "editar main.rs"),
                ("visual", "traço"),
                ("visual", "adicionar cubo"),
                ("audio", "editar sessão"),
                ("cinema", "editar composição"),
            ],
            "a pilha global guarda a ordem cronológica entre os estúdios"
        );
        assert_eq!(h.undo_len(), 0);
        assert_eq!(h.redo_len(), 5);
        assert!(h.undo(&mut fake).is_none());

        let redone: Vec<Entry> = std::iter::from_fn(|| h.redo(&mut fake)).collect();
        assert_eq!(
            labels(&redone),
            vec![
                "editar composição",
                "editar sessão",
                "adicionar cubo",
                "traço",
                "editar main.rs"
            ],
            "refazer devolve na mesma ordem, alternando os estúdios"
        );
        assert_eq!(h.undo_len(), 5);
        assert_eq!(h.redo_len(), 0);
        assert!(h.redo(&mut fake).is_none());
        assert_eq!(fake.calls.len(), 10);
    }

    #[test]
    fn o_limite_descarta_o_mais_antigo_e_vale_para_as_duas_pilhas() {
        let mut h = History::new(3);
        for i in 1..=5 {
            let origin = if i % 2 == 0 {
                Origin::Audio
            } else {
                Origin::Cinema
            };
            h.record(Entry::new(origin, format!("passo {i}")));
        }
        assert_eq!(h.limit(), 3);
        assert_eq!(h.undo_len(), 3);
        assert_eq!(
            labels(h.undo_entries()),
            vec!["passo 3", "passo 4", "passo 5"]
        );
        let mut fake = Fake::default();
        for _ in 0..5 {
            h.undo(&mut fake);
        }
        assert_eq!(
            labels(h.redo_entries()),
            vec!["passo 5", "passo 4", "passo 3"]
        );
        assert!(h.undo(&mut fake).is_none(), "passo 1 e 2 foram descartados");
        for _ in 0..5 {
            h.redo(&mut fake);
        }
        assert_eq!(h.undo_len(), 3);
        assert!(h.redo(&mut fake).is_none());
        assert_eq!(h.redo_len(), 0);

        // o limite mínimo é 1; nunca chega a zero
        let one = History::new(0);
        assert_eq!(one.limit(), 1);
    }

    #[test]
    fn uma_acao_nova_limpa_o_refazer() {
        let mut h = History::default();
        h.record(Entry::new(Origin::Cinema, "a"));
        h.record(Entry::new(Origin::Audio, "b"));
        let mut fake = Fake::default();
        assert!(h.undo(&mut fake).is_some());
        assert!(h.undo(&mut fake).is_some());
        assert_eq!(h.redo_len(), 2);
        h.record(Entry::new(Origin::Model, "c"));
        assert_eq!(h.redo_len(), 0);
        assert!(!h.can_redo());
        assert_eq!(labels(h.undo_entries()), vec!["c"]);
        assert!(h.redo(&mut fake).is_none());
    }

    #[test]
    fn o_agrupamento_junta_um_gesto_e_fecha_no_proximo_passo() {
        let mut h = History::default();
        h.record_grouped(Entry::new(Origin::Model, "mover x"), "arrasto");
        h.record_grouped(Entry::new(Origin::Model, "mover x"), "arrasto");
        h.record_grouped(Entry::new(Origin::Model, "mover x"), "arrasto");
        assert_eq!(h.undo_len(), 1, "o gesto inteiro é um passo só");
        assert_eq!(h.undo_entries()[0].label, "mover x");

        // mesma chave de grupo mas outra origem: não junta
        h.record_grouped(Entry::new(Origin::Board, "mover x"), "arrasto");
        assert_eq!(h.undo_len(), 2);
        // mesmo grupo e origem, mas o primeiro passo foi fechado: novo passo
        h.record_grouped(Entry::new(Origin::Board, "mover y"), "arrasto");
        assert_eq!(h.undo_len(), 2);
        h.end_group();
        h.record_grouped(Entry::new(Origin::Board, "mover z"), "arrasto");
        assert_eq!(h.undo_len(), 3);
        // ação discreta fecha o grupo aberto
        h.record_grouped(Entry::new(Origin::Board, "mover w"), "arrasto");
        assert_eq!(h.undo_len(), 3);
        h.record(Entry::new(Origin::Board, "soltar"));
        assert_eq!(h.undo_len(), 4);
        h.record_grouped(Entry::new(Origin::Board, "mover v"), "arrasto");
        assert_eq!(h.undo_len(), 5, "depois de record() o grupo recomeça");
    }

    #[test]
    fn entrada_obsoleta_e_descartada_sem_travar_o_desfazer() {
        let mut h = History::default();
        h.record(Entry::new(Origin::Cinema, "boa"));
        h.record(Entry::new(Origin::Audio, "sumiu"));
        let mut fake = Fake {
            refuse: vec!["sumiu".into()],
            ..Fake::default()
        };
        let got = h.undo(&mut fake).expect("pula a entrada obsoleta");
        assert_eq!(got.label, "boa");
        assert!(h.undo_entries().is_empty());
        assert_eq!(labels(h.redo_entries()), vec!["boa"]);
        assert_eq!(fake.calls.len(), 1);
    }

    #[test]
    fn trocar_de_estudio_preserva_o_historico_e_o_sync_nao_duplica() {
        let mut h = History::default();
        let mut cinema = Feed::fresh();
        let mut audio = Feed::fresh();
        cinema.push("editar composição");
        audio.push("editar sessão");
        let probes = |c: &Feed, a: &Feed| {
            vec![
                (Origin::Cinema, String::new(), c.probe()),
                (Origin::Audio, String::new(), a.probe()),
            ]
        };
        assert!(h.sync(&probes(&cinema, &audio)));
        assert_eq!(
            labels(h.undo_entries()),
            vec!["editar composição", "editar sessão"]
        );
        // sincronizar de novo sem mudanças não duplica nada
        assert!(!h.sync(&probes(&cinema, &audio)));
        assert_eq!(h.undo_len(), 2);

        // "trocar de estúdio" não toca na pilha: uma ação nova no cinema entra depois
        cinema.push("apagar camada");
        assert!(h.sync(&probes(&cinema, &audio)));
        assert_eq!(
            labels(h.undo_entries()),
            vec!["editar composição", "editar sessão", "apagar camada"]
        );

        // desfazer local (botão do estúdio) é reconciliado pelo sync
        audio.note_undo();
        assert!(h.sync(&probes(&cinema, &audio)));
        assert_eq!(
            labels(h.undo_entries()),
            vec!["editar composição", "apagar camada"]
        );
        assert_eq!(labels(h.redo_entries()), vec!["editar sessão"]);
        // refazer local reaplica o passo do áudio depois do passo do cinema,
        // então ele volta ao topo da pilha global de desfazer
        audio.note_redo();
        assert!(h.sync(&probes(&cinema, &audio)));
        assert_eq!(
            labels(h.undo_entries()),
            vec!["editar composição", "apagar camada", "editar sessão"]
        );
        assert!(h.redo_entries().is_empty());
    }

    #[test]
    fn desfazer_pelo_host_nao_e_contado_duas_vezes_pelo_sync() {
        struct Bumps<'a> {
            feed: &'a mut Feed,
        }
        impl Applier for Bumps<'_> {
            fn undo(&mut self, _e: &Entry) -> bool {
                self.feed.note_undo();
                true
            }
            fn redo(&mut self, _e: &Entry) -> bool {
                self.feed.note_redo();
                true
            }
        }
        let mut h = History::default();
        let mut f1 = Feed::fresh();
        f1.push("um");
        f1.push("dois");
        h.sync(&[(Origin::Cinema, String::new(), f1.probe())]);
        assert_eq!(h.undo_len(), 2);

        // o host roteia o desfazer: o contador local sobe e o cursor dá baixa
        {
            let mut bump = Bumps { feed: &mut f1 };
            assert_eq!(h.undo(&mut bump).unwrap().label, "dois");
        }
        assert_eq!(h.undo_len(), 1);
        assert_eq!(h.redo_len(), 1);
        // sync depois não move mais nada por causa do mesmo desfazer
        assert!(!h.sync(&[(Origin::Cinema, String::new(), f1.probe(),)]));
        assert_eq!(h.undo_len(), 1);
        assert_eq!(h.redo_len(), 1);
        // refazer pelo host idem
        {
            let mut bump = Bumps { feed: &mut f1 };
            assert_eq!(h.redo(&mut bump).unwrap().label, "dois");
        }
        assert!(!h.sync(&[(Origin::Cinema, String::new(), f1.probe(),)]));
        assert_eq!(h.undo_len(), 2);
        assert_eq!(h.redo_len(), 0);

        // uma pilha que zerou (documento novo) tira as entradas antigas
        f1.clear();
        assert!(h.sync(&[(Origin::Cinema, String::new(), f1.probe(),)]));
        assert!(h.undo_entries().is_empty());
        f1.push("documento novo");
        assert!(h.sync(&[(Origin::Cinema, String::new(), f1.probe(),)]));
        assert_eq!(labels(h.undo_entries()), vec!["documento novo"]);
    }

    #[test]
    fn limpeza_esvazia_as_pilhas_sem_ressuscitar_e_prune_tira_buffer_fechado() {
        let mut h = History::default();
        let mut feed = Feed::fresh();
        feed.push("a");
        feed.push("b");
        h.sync(&[(Origin::Audio, String::new(), feed.probe())]);
        h.record(Entry::new(Origin::Cinema, "c"));
        let mut fake = Fake::default();
        h.undo(&mut fake);
        assert_eq!(h.undo_len(), 2);
        assert_eq!(h.redo_len(), 1);

        assert_eq!(h.clear(), 3);
        assert!(h.is_empty());
        assert_eq!(h.clear(), 0);
        // sincronizar de novo não traz "a"/"b" de volta
        assert!(!h.sync(&[(Origin::Audio, String::new(), feed.probe())]));
        assert!(h.is_empty());

        // prune por chave (buffers de código)
        let mut h2 = History::default();
        let mut f1 = Feed::fresh();
        let mut f2 = Feed::fresh();
        f1.push("editar main.rs");
        f2.push("editar lib.rs");
        let probes = vec![
            (Origin::Codigo, "src/main.rs".to_string(), f1.probe()),
            (Origin::Codigo, "src/lib.rs".to_string(), f2.probe()),
        ];
        h2.sync(&probes);
        assert_eq!(h2.undo_len(), 2);
        // fecha lib.rs
        let keep = vec!["src/main.rs".to_string()];
        assert!(h2.prune_keys(Origin::Codigo, &keep));
        assert_eq!(h2.undo_entries().len(), 1);
        assert_eq!(h2.undo_entries()[0].key, "src/main.rs");
        // limpar uma origem só tira dela
        h2.record(Entry::new(Origin::Cinema, "c"));
        assert!(h2.clear_origin(Origin::Cinema));
        assert_eq!(h2.undo_entries().len(), 1);
        assert!(!h2.clear_origin(Origin::Cinema));
    }

    #[test]
    fn o_diario_do_contrato_espelha_rotulo_estudio_e_origem() {
        let mut h = History::default();
        h.record(Entry::new(Origin::Cinema, "editar composição"));
        h.record(Entry::keyed(
            Origin::Codigo,
            "src/main.rs",
            "editar main.rs",
        ));
        let mut fake = Fake::default();
        h.undo(&mut fake);
        let log = h.to_log();
        assert_eq!(log.undo.len(), 1);
        assert_eq!(log.undo[0].studio, "cinema");
        assert_eq!(log.undo[0].origin, "cinema");
        assert_eq!(log.undo[0].action, "editar composição");
        assert_eq!(log.redo.len(), 1);
        assert_eq!(log.redo[0].studio, "dev");
        assert_eq!(log.redo[0].origin, "codigo");
        assert_eq!(log.redo[0].key, "src/main.rs");
        assert_eq!(log.redo[0].action, "editar main.rs");
        let text = anima_core::history::describe(&log);
        assert!(text.contains("cinema · editar composição"), "{text}");
        assert!(text.contains("codigo · editar main.rs"), "{text}");
    }

    #[test]
    fn estudios_reais_modelo_e_audio_alternam_pelo_host() {
        use techne_core::model::Primitive;
        let mut st = Studio::default();
        st.clear_history();
        assert!(!st.sync_history());

        // cada ação acontece no seu quadro, como no host: o sync roda entre elas
        let cube = st.model.scene.main.add_primitive(Primitive::Cube, 2.0);
        assert!(st.sync_history());
        st.audio.add_empty_session();
        st.audio.add_marker();
        assert!(st.sync_history());
        let order: Vec<(&str, &str)> = st
            .history
            .undo_entries()
            .iter()
            .map(|e| (e.origin.id(), e.label.as_str()))
            .collect();
        assert_eq!(
            order,
            vec![("model", "adicionar cubo"), ("audio", "criar marcador")]
        );

        // desfazer global: áudio, depois modelo
        let e = st.history_undo(None).unwrap();
        assert_eq!(e.origin, Origin::Audio);
        assert!(st
            .audio
            .session
            .as_ref()
            .unwrap()
            .markers
            .iter()
            .all(|m| m.kind != "user"));
        let e = st.history_undo(None).unwrap();
        assert_eq!(e.origin, Origin::Model);
        assert!(st.model.scene.main.object(cube).is_none());
        assert!(st.history_undo(None).is_none());
        // o sync não conta duas vezes o desfazer roteado pelo host
        assert!(!st.sync_history());
        assert_eq!(st.history.redo_entries().len(), 2);

        // refazer global: modelo, depois áudio
        assert_eq!(st.history_redo(None).unwrap().origin, Origin::Model);
        assert!(st.model.scene.main.object(cube).is_some());
        assert_eq!(st.history_redo(None).unwrap().origin, Origin::Audio);
        assert!(st
            .audio
            .session
            .as_ref()
            .unwrap()
            .markers
            .iter()
            .any(|m| m.kind == "user"));
        assert!(!st.sync_history());

        // o diário gravado no cofre espelha as pilhas e limpa junto
        let d = tempfile::tempdir().unwrap();
        st.history.save_log(d.path());
        let log = anima_core::history::load(d.path());
        assert_eq!(log.undo.len(), 2);
        assert_eq!(log.undo[0].studio, "visual");
        assert_eq!(log.undo[1].studio, "audio");
        clear_log(d.path());
        assert!(anima_core::history::load(d.path()).is_empty());

        // desfazer local pelo botão do áudio (fora do host) é reconciliado
        assert!(st.audio.undo());
        assert!(st.sync_history());
        assert_eq!(st.history.undo_entries().len(), 1);
        assert_eq!(st.history.redo_entries().len(), 1);
        assert_eq!(st.history.redo_entries()[0].origin, Origin::Audio);

        // limpar: pilhas globais e locais vazias; ⌘Z não traz nada de volta
        st.clear_history();
        assert!(st.history.is_empty());
        assert!(!st.sync_history());
        assert!(st.history_undo(None).is_none());
        assert!(!st.audio.undo());
        assert!(!st.model.scene.main.undo());
    }

    #[test]
    fn origens_mapeiam_para_os_quatro_estudios() {
        assert_eq!(Origin::Cinema.studio(), StudioKind::Cinema);
        assert_eq!(Origin::Audio.studio(), StudioKind::Audio);
        assert_eq!(Origin::Model.studio(), StudioKind::Visual);
        assert_eq!(Origin::Board.studio(), StudioKind::Visual);
        for o in [Origin::Jogo, Origin::Placa, Origin::Codigo] {
            assert_eq!(o.studio(), StudioKind::Dev);
        }
        assert_eq!(Entry::new(Origin::Model, "x").studio, StudioKind::Visual);
        assert_eq!(Entry::new(Origin::Model, "x").text(), "modelagem · x");
    }
}
