//! Commands: the palette (Ctrl+P), the quick switcher (Ctrl+O), template
//! pickers and keyboard shortcuts, including those of `hotkeys.json`.

use crate::icons;
use crate::kit;
use crate::app::{App, LeftTab, Mode};
use crate::config::VaultConfig;
use crate::techne::Studio;
use crate::vault;
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    NewNote,
    OpenDaily,
    ToggleMode,
    Save,
    CloseTab,
    Search,
    Find,
    Replace,
    Switcher,
    InsertTemplate,
    NewFromTemplate,
    ToggleLeft,
    ToggleRight,
    Settings,
    Rename,
    Delete,
    Outline,
    Backlinks,
    Calendar,
    ChangeVault,
    JournalMode,
    TrackerMode,
    SendToJournal,
    NewQuadro,
    NewDrawing,
    WebCanvas,
    WebCanvasTidy,
    WebCanvasSearch,
    WebCanvasCopyTrail,
    WebCanvasReopen,
    Align(crate::align::TextAlign),
    Video,
    ShowVideo,
    ToggleVideo,
    Update,
    Back,
    Forward,
    ReplaceTemplates,
    InsertPicture,
    SplitRight,
    SplitDown,
    SplitSame,
    SplitSameDown,
    JoinPanes,
    FlipPanes,
    ClosePane,
    ReaderShelf,
    ReaderBeside,
    ReaderBesideNotes,
    Effect,
    NextScene,
    NextTab,
    PrevTab,
    /// Open the vault in one of the techne's studios.
    Techne(Studio),
}

pub(crate) const COMMANDS: &[(Cmd, &str, &str)] = &[
    (Cmd::NewNote, "file-explorer:new-file", "Nova nota"),
    (Cmd::OpenDaily, "daily-notes", "Notas diárias: Abrir a nota de hoje"),
    (Cmd::ToggleMode, "markdown:toggle-preview", "Alternar modo leitura"),
    (Cmd::Save, "editor:save-file", "Salvar arquivo"),
    (Cmd::CloseTab, "workspace:close", "Fechar aba"),
    (Cmd::Find, "editor:open-search", "Buscar na nota atual"),
    (Cmd::Replace, "editor:open-replace", "Substituir na nota atual"),
    (Cmd::Search, "global-search:open", "Busca: Buscar em todos os arquivos"),
    (Cmd::Switcher, "switcher:open", "Navegação: Ir para arquivo"),
    (Cmd::InsertTemplate, "templater-anima:insert-templater", "Templater: Inserir modelo"),
    (Cmd::NewFromTemplate, "templater-anima:create-new-note-from-template", "Templater: Nova nota a partir de modelo"),
    (Cmd::ToggleLeft, "app:toggle-left-sidebar", "Alternar barra lateral esquerda"),
    (Cmd::ToggleRight, "app:toggle-right-sidebar", "Alternar painel direito"),
    (Cmd::Settings, "app:open-settings", "Abrir configurações"),
    (Cmd::Rename, "workspace:edit-file-title", "Renomear arquivo"),
    (Cmd::Delete, "app:delete-file", "Excluir arquivo"),
    (Cmd::Outline, "outline:open", "Estrutura: Mostrar títulos"),
    (Cmd::Backlinks, "backlink:open", "Backlinks: Mostrar backlinks"),
    (Cmd::Calendar, "calendar:show-calendar-view", "Calendário: Abrir"),
    (Cmd::ChangeVault, "app:open-vault", "Abrir outro cofre"),
    (Cmd::JournalMode, "journal:toggle-mode", "Journal: Abrir os cadernos"),
    (Cmd::TrackerMode, "tracker:open", "Ateliê: abrir os projetos, os hábitos e as tarefas"),
    (Cmd::SendToJournal, "journal:send-selection", "Journal: Mandar a seleção ao Journal"),
    (Cmd::ReaderShelf, "leitor:estante", "Leitor: Abrir a estante (EPUB, PDF, quadrinhos)"),
    (Cmd::ReaderBeside, "leitor:ler-ao-lado", "Leitor: Ler ao lado do Journal"),
    (Cmd::ReaderBesideNotes, "leitor:ler-ao-lado-das-notas", "Leitor: Ler ao lado das notas (ou fechar o leitor ao lado)"),
    (Cmd::NewQuadro, "quadro:new", "Novo quadro"),
    (Cmd::NewDrawing, "quadro:new-drawing", "Quadro: Novo desenho (Excalidraw)"),
    (Cmd::WebCanvas, "webcanvas:open", "webcanvas: abrir ou criar…"),
    (Cmd::WebCanvasTidy, "webcanvas:tidy", "webcanvas: arrumar as trilhas"),
    (Cmd::WebCanvasSearch, "webcanvas:search", "webcanvas: buscar no canvas"),
    (Cmd::WebCanvasCopyTrail, "webcanvas:copy-trail", "webcanvas: copiar trilha como markdown"),
    (Cmd::WebCanvasReopen, "webcanvas:reopen-closed", "webcanvas: reabrir quadro fechado"),
    (Cmd::Align(crate::align::TextAlign::Left), "editor:align-left", "Texto: Alinhar à esquerda"),
    (Cmd::Align(crate::align::TextAlign::Justify), "editor:align-justify", "Texto: Justificar"),
    (Cmd::Align(crate::align::TextAlign::Center), "editor:align-center", "Texto: Centralizar"),
    (Cmd::Align(crate::align::TextAlign::Right), "editor:align-right", "Texto: Alinhar à direita"),
    (Cmd::Video, "ateliet:video", "Vídeo: Abrir arquivo ou link…"),
    (Cmd::ShowVideo, "ateliet:show-video", "Vídeo: Mostrar no painel de apoio"),
    (Cmd::ToggleVideo, "ateliet:toggle-video", "Vídeo: Pausar ou continuar"),
    (Cmd::Update, "ateliet:update", "Atualizar o Ateliet"),
    (Cmd::Back, "app:go-back", "Voltar"),
    (Cmd::Forward, "app:go-forward", "Avançar"),
    (Cmd::InsertPicture, "ateliet:insert-picture", "Inserir imagem ou vídeo…"),
    (Cmd::SplitRight, "workspace:split-vertical", "Dividir à direita"),
    (Cmd::SplitDown, "workspace:split-horizontal", "Dividir abaixo"),
    (Cmd::SplitSame, "ateliet:split-same", "Abrir a mesma nota à direita"),
    (Cmd::SplitSameDown, "ateliet:split-same-down", "Abrir a mesma nota abaixo"),
    (Cmd::FlipPanes, "ateliet:flip-panes", "Painéis: alternar entre lado a lado e um em cima do outro"),
    (Cmd::ClosePane, "ateliet:close-pane", "Painéis: fechar o painel em uso"),
    (Cmd::JoinPanes, "ateliet:join-panes", "Painéis: juntar todos"),
    (Cmd::ReplaceTemplates, "templater-anima:replace-in-file-templater", "Templater: Substituir templates na nota"),
    (Cmd::Effect, "ateliet:effect", "Aparência: Alternar o efeito de impressão do fundo"),
    (Cmd::NextScene, "ateliet:next-scene", "Aparência: Próxima cena de fundo"),
    (Cmd::NextTab, "workspace:next-tab", "próxima aba"),
    (Cmd::PrevTab, "workspace:previous-tab", "aba anterior"),
    (Cmd::Techne(Studio::Letter), "techne:letter", "abrir no techne: letter"),
    (Cmd::Techne(Studio::Visual), "techne:visual", "abrir no techne: visual"),
    (Cmd::Techne(Studio::Cinema), "techne:cinema", "abrir no techne: cinema"),
    (Cmd::Techne(Studio::Audio), "techne:audio", "abrir no techne: audio"),
    (Cmd::Techne(Studio::Dev), "techne:dev", "abrir no techne: dev"),
];

/// The commands that open the palette when the query is empty, in the order
/// they appear (Hick/Miller/serial position): the everyday ones first, at most
/// seven. A bare Enter runs the first one (NewNote).
pub(crate) const PINNED: &[Cmd] = &[
    Cmd::NewNote,
    Cmd::Switcher,
    Cmd::Search,
    Cmd::Save,
    Cmd::ToggleMode,
    Cmd::JournalMode,
    Cmd::TrackerMode,
];

pub(crate) fn default_shortcut(c: Cmd) -> Option<KeyboardShortcut> {
    let cmd = Modifiers::COMMAND;
    Some(match c {
        Cmd::NewNote => KeyboardShortcut::new(cmd, Key::N),
        Cmd::ToggleMode => KeyboardShortcut::new(cmd, Key::E),
        Cmd::Save => KeyboardShortcut::new(cmd, Key::S),
        Cmd::CloseTab => KeyboardShortcut::new(cmd, Key::W),
        Cmd::Find => KeyboardShortcut::new(cmd, Key::F),
        Cmd::Replace => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::F),
        Cmd::Search => KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::F),
        Cmd::Switcher => KeyboardShortcut::new(cmd, Key::O),
        Cmd::InsertTemplate => KeyboardShortcut::new(Modifiers::ALT, Key::E),
        Cmd::NewFromTemplate => KeyboardShortcut::new(Modifiers::ALT, Key::N),
        Cmd::Settings => KeyboardShortcut::new(cmd, Key::Comma),
        Cmd::JournalMode => KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::J),
        Cmd::TrackerMode => KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::T),
        Cmd::Video => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::V),
        Cmd::Back => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::ArrowLeft),
        Cmd::ReplaceTemplates => KeyboardShortcut::new(Modifiers::ALT, Key::R),
        Cmd::Forward => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::ArrowRight),
        Cmd::NextTab => KeyboardShortcut::new(Modifiers::CTRL, Key::Tab),
        Cmd::PrevTab => KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab),
        Cmd::Techne(Studio::Letter) => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::L),
        Cmd::Techne(Studio::Visual) => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::T),
        Cmd::Techne(Studio::Cinema) => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::C),
        Cmd::Techne(Studio::Audio) => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::A),
        Cmd::Techne(Studio::Dev) => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::D),
        _ => return None,
    })
}

/// The palette's sections: commands are found by their job, not by a prefix
/// glued to the label. The order here is the order they appear in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Group {
    Note,
    File,
    Journal,
    Reader,
    Techne,
    Media,
    Panel,
    Look,
    App,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Note => "nota",
            Group::File => "arquivo",
            Group::Journal => "journal",
            Group::Reader => "leitor",
            Group::Techne => "techne",
            Group::Media => "mídia",
            Group::Panel => "painel",
            Group::Look => "aparência",
            Group::App => "app",
        }
    }
}

pub fn group(c: Cmd) -> Group {
    match c {
        Cmd::ToggleMode | Cmd::Find | Cmd::Replace | Cmd::InsertTemplate | Cmd::NewFromTemplate | Cmd::Outline | Cmd::Backlinks | Cmd::ReplaceTemplates | Cmd::Align(_) => Group::Note,
        Cmd::NewNote | Cmd::Save | Cmd::CloseTab | Cmd::Search | Cmd::Switcher | Cmd::Rename | Cmd::Delete | Cmd::NewQuadro | Cmd::NewDrawing | Cmd::WebCanvas | Cmd::WebCanvasTidy | Cmd::WebCanvasSearch | Cmd::WebCanvasCopyTrail | Cmd::WebCanvasReopen | Cmd::Back | Cmd::Forward | Cmd::NextTab | Cmd::PrevTab => Group::File,
        Cmd::OpenDaily | Cmd::Calendar | Cmd::JournalMode | Cmd::TrackerMode | Cmd::SendToJournal => Group::Journal,
        Cmd::ReaderShelf | Cmd::ReaderBeside | Cmd::ReaderBesideNotes => Group::Reader,
        Cmd::Techne(_) => Group::Techne,
        Cmd::Video | Cmd::ShowVideo | Cmd::ToggleVideo | Cmd::InsertPicture => Group::Media,
        Cmd::ToggleLeft | Cmd::ToggleRight | Cmd::SplitRight | Cmd::SplitDown | Cmd::SplitSame | Cmd::SplitSameDown | Cmd::JoinPanes | Cmd::FlipPanes | Cmd::ClosePane => Group::Panel,
        Cmd::Effect | Cmd::NextScene => Group::Look,
        Cmd::Settings | Cmd::ChangeVault | Cmd::Update => Group::App,
    }
}

fn key_from_name(k: &str) -> Option<Key> {
    let k = k.trim();
    if k.chars().count() == 1 {
        let c = k.chars().next().unwrap().to_ascii_uppercase();
        return Key::from_name(&c.to_string()).or(match c {
            ',' => Some(Key::Comma),
            '.' => Some(Key::Period),
            '/' => Some(Key::Slash),
            ';' => Some(Key::Semicolon),
            '[' => Some(Key::OpenBracket),
            ']' => Some(Key::CloseBracket),
            '-' => Some(Key::Minus),
            '=' => Some(Key::Equals),
            '`' => Some(Key::Backtick),
            _ => None,
        });
    }
    Key::from_name(k).or(match k {
        "ArrowUp" => Some(Key::ArrowUp),
        "ArrowDown" => Some(Key::ArrowDown),
        "ArrowLeft" => Some(Key::ArrowLeft),
        "ArrowRight" => Some(Key::ArrowRight),
        _ => None,
    })
}

/// Custom shortcuts from `hotkeys.json` (Anima's format).
pub fn load_hotkeys(cfg: &VaultConfig) -> Vec<(String, KeyboardShortcut)> {
    let v = cfg.read("hotkeys.json");
    let mut out = Vec::new();
    if let Some(o) = v.as_object() {
        for (id, list) in o {
            for h in list.as_array().cloned().unwrap_or_default() {
                let Some(key) = h["key"].as_str().and_then(key_from_name) else { continue };
                let mut m = Modifiers::NONE;
                for md in h["modifiers"].as_array().cloned().unwrap_or_default() {
                    match md.as_str().unwrap_or_default() {
                        "Mod" => m |= Modifiers::COMMAND,
                        "Ctrl" => m |= Modifiers::CTRL,
                        "Meta" => m |= Modifiers::MAC_CMD,
                        "Alt" => m |= Modifiers::ALT,
                        "Shift" => m |= Modifiers::SHIFT,
                        _ => {}
                    }
                }
                out.push((id.clone(), KeyboardShortcut::new(m, key)));
            }
        }
    }
    out
}

pub fn run(app: &mut App, ctx: &egui::Context, c: Cmd) {
    if app.webcanvas_mode {
        match c {
            Cmd::WebCanvas
            | Cmd::WebCanvasTidy
            | Cmd::WebCanvasSearch
            | Cmd::WebCanvasCopyTrail
            | Cmd::WebCanvasReopen
            | Cmd::Settings
            | Cmd::Update
            | Cmd::Video
            | Cmd::ShowVideo
            | Cmd::ToggleVideo => {}
            _ => app.close_webcanvas(),
        }
    }
    if app.tracker_mode {
        match c {
            Cmd::TrackerMode | Cmd::Settings | Cmd::Update | Cmd::Video | Cmd::ShowVideo | Cmd::ToggleVideo => {}
            Cmd::ToggleLeft => {
                app.tracker.show_side = !app.tracker.show_side;
                return;
            }
            Cmd::ToggleRight => {
                app.tracker.show_inspector = !app.tracker.show_inspector;
                return;
            }
            _ => app.close_tracker(),
        }
    }
    match c {
        Cmd::NewNote => {
            // where new notes go (Files and links)
            let appj = app.cfg.as_ref().map(|c| c.read("app.json")).unwrap_or_default();
            let folder = match appj["newFileLocation"].as_str().unwrap_or("current") {
                "root" => String::new(),
                "folder" => appj["newFileFolderPath"].as_str().unwrap_or("").trim_matches('/').to_string(),
                _ => app.active_path().map(|p| vault::parent(&p).to_string()).unwrap_or_default(),
            };
            app.new_note(&folder);
        }
        Cmd::NewQuadro | Cmd::NewDrawing => {
            let folder = app.active_path().map(|p| vault::parent(&p).to_string()).unwrap_or_default();
            app.new_quadro(&folder, matches!(c, Cmd::NewDrawing));
        }
        Cmd::WebCanvas => {
            if app.webcanvas_mode {
                if let Some(w) = app.active_webcanvas() {
                    w.open_search();
                }
            } else {
                app.ask = Some(crate::app::Ask {
                    title: "webcanvas".into(),
                    value: app.webcanvas_default_name(),
                    kind: crate::app::AskKind::WebCanvas,
                });
            }
        }
        Cmd::WebCanvasTidy | Cmd::WebCanvasSearch | Cmd::WebCanvasCopyTrail | Cmd::WebCanvasReopen => {
            if !app.webcanvas_mode || app.active_webcanvas().is_none() {
                let name = app.webcanvas_default_name();
                app.open_webcanvas(&name);
            }
            if let Some(w) = app.active_webcanvas() {
                match c {
                    Cmd::WebCanvasTidy => w.tidy(),
                    Cmd::WebCanvasSearch => w.open_search(),
                    Cmd::WebCanvasCopyTrail => w.copy_trail(ctx),
                    _ => w.reopen_closed(),
                }
            }
        }
        Cmd::Video => {
            #[cfg(target_os = "macos")]
            app.video.choose_source();
            #[cfg(not(target_os = "macos"))]
            {
                // Without the AppKit panel, the useful equivalent is opening
                // the file in the system player.
                if let Some(path) = rfd::FileDialog::new().set_title("Vídeo").add_filter("Vídeos", crate::media_ui::VIDEO_EXTENSIONS).pick_file() {
                    let _ = open::that(path);
                }
            }
        }
        Cmd::ShowVideo => app.video.reveal(),
        Cmd::ToggleVideo => app.video.toggle(),
        Cmd::Back => app.go_history(true),
        Cmd::Forward => app.go_history(false),
        Cmd::NextTab => app.cycle_tab(true),
        Cmd::PrevTab => app.cycle_tab(false),
        Cmd::SplitRight => app.split_pane(crate::panes::Side::Right, false),
        Cmd::SplitDown => app.split_pane(crate::panes::Side::Bottom, false),
        Cmd::SplitSame => app.split_pane(crate::panes::Side::Right, true),
        Cmd::SplitSameDown => app.split_pane(crate::panes::Side::Bottom, true),
        Cmd::JoinPanes => app.join_panes(),
        Cmd::FlipPanes => app.flip_panes(),
        Cmd::ClosePane => {
            if let Some(u) = app.tabs.get(app.active).map(|t| t.uid) {
                app.close_pane(u);
            }
        }
        Cmd::InsertPicture => {
            let start = app.vault.as_ref().map(|v| v.root.clone()).unwrap_or_default();
            let mut media: Vec<&str> = vec!["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"];
            media.extend_from_slice(crate::media_ui::VIDEO_EXTENSIONS);
            if let Some(files) = rfd::FileDialog::new().set_directory(start).add_filter("Imagens e vídeos", &media).pick_files() {
                let keys: Vec<String> = files.iter().map(|f| f.to_string_lossy().to_string()).collect();
                app.insert_pictures(&keys);
                if let Some(v) = app.vault.as_mut() {
                    v.rescan();
                }
            }
        }
        Cmd::ReplaceTemplates => {
            if let Some(c) = app.ctx.clone() {
                app.replace_templates(&c);
            }
        }
        Cmd::Update => {
            app.updater.open = true;
            app.updater.check();
        }
        Cmd::OpenDaily => app.open_daily(ateliet_core::datefmt::today().date()),
        Cmd::Align(a) => {
            if let Some(t) = app.tabs.get_mut(app.active).filter(|t| t.is_note()) {
                crate::align::apply(ctx, t, a);
            }
        }
        Cmd::ToggleMode => {
            if let Some(t) = app.tabs.get_mut(app.active) {
                t.mode = if t.mode == Mode::Edit { Mode::Read } else { Mode::Edit };
            }
        }
        Cmd::Save => {
            let i = app.active;
            app.save_tab(i);
        }
        Cmd::CloseTab => {
            let i = app.active;
            app.close_tab(i);
        }
        Cmd::Find | Cmd::Replace => {
            if !app.journal_mode {
                if let Some(tab) = app.tabs.get_mut(app.active).filter(|t| t.is_note()) {
                    if c == Cmd::Replace { tab.find.open_replace(); } else { tab.find.open(); }
                }
            }
        }
        Cmd::Search => {
            app.left_open = true;
            app.left_tab = LeftTab::Search;
            app.search.run_now = true;
        }
        Cmd::Switcher => app.palette_ui = Some(Palette::files()),
        Cmd::InsertTemplate => app.palette_ui = Some(Palette::templates(app, app.tabs.is_empty())),
        Cmd::NewFromTemplate => app.palette_ui = Some(Palette::templates(app, true)),
        Cmd::ToggleLeft => app.left_open = !app.left_open,
        Cmd::ToggleRight => app.right_open = !app.right_open,
        Cmd::Settings => app.settings_open = !app.settings_open,
        Cmd::Effect => {
            let names = crate::wallpaper::effects::NAMES;
            let i = names.iter().position(|e| e.0 == app.wallpaper.settings.effect).unwrap_or(0);
            app.wallpaper.settings.effect = names[(i + 1) % names.len()].0.to_string();
            app.wallpaper.dirty = true;
            app.toast(format!("Fundo: {}", names[(i + 1) % names.len()].1));
        }
        Cmd::NextScene => {
            let list = crate::wallpaper::scenes();
            let i = list.iter().position(|s| s.0 == app.wallpaper.settings.scene).unwrap_or(0);
            let s = &mut app.wallpaper.settings;
            s.kind = crate::wallpaper::Kind::Scene;
            s.scene = list[(i + 1) % list.len()].0.to_string();
            app.wallpaper.dirty = true;
            app.toast(format!("Fundo: {}", list[(i + 1) % list.len()].1));
        }
        Cmd::Rename => {
            if let Some(p) = app.active_path() {
                app.ask = Some(crate::app::Ask { title: "Rename".into(), value: vault::basename(&p).to_string(), kind: crate::app::AskKind::Rename(p) });
            }
        }
        Cmd::Delete => {
            if let Some(p) = app.active_path() {
                app.ask = Some(crate::app::Ask { title: format!("Delete “{}”?", vault::basename(&p)), value: String::new(), kind: crate::app::AskKind::ConfirmDelete(p) });
            }
        }
        Cmd::Outline => {
            app.right_open = true;
            app.right_tab = crate::app::RightTab::Outline;
        }
        Cmd::Backlinks => {
            app.right_open = true;
            app.right_tab = crate::app::RightTab::Backlinks;
        }
        Cmd::Calendar => {
            app.right_open = true;
            app.right_tab = crate::app::RightTab::Calendar;
        }
        Cmd::JournalMode => {
            app.close_film();
            app.journal_mode = !app.journal_mode;
            app.tracker_mode = false;
        }
        Cmd::TrackerMode => app.toggle_tracker(),
        Cmd::SendToJournal => app.send_to_journal(ctx),
        Cmd::ReaderShelf => {
            app.close_film();
            app.journal_mode = false;
            app.tracker_mode = false;
            app.open_book(crate::reader_ui::SHELF, None, true);
        }
        Cmd::ReaderBesideNotes => {
            if app.side_reader.is_some() && !app.journal_mode {
                app.close_side_reader();
            } else {
                let book = app.tabs.get(app.active).and_then(|t| t.reader.as_ref()).and_then(|r| r.here());
                app.read_beside_notes(book);
            }
        }
        Cmd::ReaderBeside => {
            // the book of the active tab, where it is; else the shelf
            let book = app.tabs.get(app.active).and_then(|t| t.reader.as_ref()).and_then(|r| r.here());
            app.read_beside(book);
        }
        Cmd::ChangeVault => {
            app.save_all();
            app.vault = None;
            app.tabs.clear();
        }
        Cmd::Techne(studio) => app.open_techne(studio),
    }
    let _ = ctx;
}

pub fn shortcuts(app: &mut App, ctx: &egui::Context) {
    // a shortcut being recorded in the settings takes the keys
    if ctx.data(|d| d.get_temp::<String>(egui::Id::unique("hotkey-capture")).is_some()) {
        return;
    }
    if app.palette_ui.is_some() || app.ask.is_some() || app.templater.current.is_some() {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            app.palette_ui = None;
        }
        return;
    }
    // typing in the Journal: its keys are the text's (the app's shortcuts
    // would act on the note behind it)
    if app.journal_mode && ctx.egui_wants_keyboard_input() {
        return;
    }
    // the tracker's own text fields take the keys too
    if app.tracker_mode && ctx.egui_wants_keyboard_input() {
        return;
    }
    // O modo Filme trata os próprios atalhos (Cmd+S, Cmd+Z, 1–6, N, delete…);
    // os atalhos de nota do app não podem agir na aba escondida por trás.
    if app.film_mode {
        return;
    }
    // no WebCanvas, campos de texto (omnibox, notas do painel) ficam com as
    // teclas; o próprio estúdio trata os atalhos do canvas.
    if app.webcanvas_mode && ctx.egui_wants_keyboard_input() {
        return;
    }
    if let Some(tab) = app.tabs.get_mut(app.active).filter(|t| t.find.open) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            tab.find.close();
            return;
        }
    }
    let open = KeyboardShortcut::new(Modifiers::COMMAND, Key::P);
    let open_shift = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
    if ctx.input_mut(|i| i.consume_shortcut(&open) || i.consume_shortcut(&open_shift)) {
        app.palette_ui = Some(Palette::commands());
        return;
    }
    // hotkeys.json first (custom bindings win), then the defaults
    let custom = app.hotkeys.clone();
    for (id, sc) in custom {
        if !ctx.input_mut(|i| i.consume_shortcut(&sc)) {
            continue;
        }
        if let Some((c, _, _)) = COMMANDS.iter().find(|(_, cid, _)| *cid == id) {
            run(app, ctx, *c);
            return;
        }
        if let Some(path) = id.strip_prefix("templater-anima:") {
            if app.vault.as_ref().is_some_and(|v| v.abs(path).is_file()) {
                let new_note = app.tabs.is_empty();
                app.run_template(ctx, path, new_note);
                return;
            }
        }
    }
    // No WebCanvas, os atalhos globais de nota não disparam; o estúdio tem
    // os seus (tratados no próprio modo) e a paleta/custom hotkeys seguem.
    if app.webcanvas_mode {
        return;
    }
    for (c, _, _) in COMMANDS {
        if let Some(sc) = default_shortcut(*c) {
            if ctx.input_mut(|i| i.consume_shortcut(&sc)) {
                run(app, ctx, *c);
                return;
            }
        }
    }
}

// ── palette ────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub enum Kind {
    Commands,
    Files,
    Templates { new_note: bool },
}

pub struct Palette {
    pub kind: Kind,
    pub query: String,
    pub selected: usize,
    /// The search field asked for focus already: once, not every frame.
    pub focused: bool,
}

impl Palette {
    pub fn commands() -> Self {
        Palette { kind: Kind::Commands, query: String::new(), selected: 0, focused: false }
    }
    pub fn files() -> Self {
        Palette { kind: Kind::Files, query: String::new(), selected: 0, focused: false }
    }
    pub fn templates(_app: &App, new_note: bool) -> Self {
        Palette { kind: Kind::Templates { new_note }, query: String::new(), selected: 0, focused: false }
    }
}

/// Fuzzy match: every query character in order; earlier and contiguous hits score higher.
pub fn fuzzy(query: &str, text: &str) -> Option<i64> {
    if query.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut score = 0i64;
    let mut ti = 0;
    let mut last: Option<usize> = None;
    for qc in query.to_lowercase().chars() {
        if qc == ' ' {
            continue;
        }
        let pos = (ti..t.len()).find(|&i| t[i] == qc)?;
        score += 10 - (pos as i64 - last.map(|l| l as i64 + 1).unwrap_or(0)).min(9);
        if pos == 0 || !t[pos - 1].is_alphanumeric() {
            score += 5;
        }
        last = Some(pos);
        ti = pos + 1;
    }
    Some(score - t.len() as i64 / 10)
}

enum Choice {
    Cmd(Cmd),
    File(String),
    Create(String),
    Template(String, bool),
}

struct Item {
    score: i64,
    group: Group,
    title: String,
    note: String,
    choice: Choice,
}

/// The palette's title, lowercase. A "Group: name" prefix is redundant under
/// the section header, so it comes off for commands.
fn command_title(group: Group, title: &str) -> String {
    let lower = title.to_lowercase();
    let prefix = format!("{}: ", group.label());
    lower.strip_prefix(&prefix).unwrap_or(&lower).to_string()
}

/// Tie-break for a typed query: when two matches score the same, a destructive
/// or app-level command does not jump ahead of an everyday one.
fn danger_rank(choice: &Choice) -> u8 {
    match choice {
        Choice::Cmd(c) if matches!(c, Cmd::Delete | Cmd::CloseTab | Cmd::ClosePane | Cmd::ChangeVault | Cmd::Update) => 1,
        _ => 0,
    }
}

pub fn show_palette(app: &mut App, ctx: &egui::Context) {
    let Some(mut pal) = app.palette_ui.take() else { return };
    let mut items: Vec<Item> = Vec::new();
    // commands hidden behind the empty-query "mais N — digite para filtrar" line
    let mut more_hidden: usize = 0;
    match &pal.kind {
        Kind::Commands => {
            let shortcut_for = |c: Cmd, id: &str| -> String {
                app.hotkeys
                    .iter()
                    .find(|(h, _)| h.as_str() == id)
                    .map(|(_, k)| ctx.format_shortcut(k))
                    .or_else(|| default_shortcut(c).map(|k| ctx.format_shortcut(&k)))
                    .unwrap_or_default()
            };
            if pal.query.is_empty() {
                // empty query: only the pinned everyday commands, in their
                // fixed order — no dump of the whole catalogue, no App first
                for wanted in PINNED.iter().take(7) {
                    let Some(entry) = COMMANDS.iter().find(|e| e.0 == *wanted) else { continue };
                    let (c, id, name) = entry;
                    if !cfg!(target_os = "macos") && matches!(*c, Cmd::ShowVideo | Cmd::ToggleVideo) {
                        continue;
                    }
                    items.push(Item { score: 0, group: group(*c), title: (*name).to_string(), note: shortcut_for(*c, *id), choice: Choice::Cmd(*c) });
                }
                let total = COMMANDS
                    .iter()
                    .filter(|(c, _, _)| cfg!(target_os = "macos") || !matches!(c, Cmd::ShowVideo | Cmd::ToggleVideo))
                    .count();
                // hotkeyed templates stay behind the filter as well
                more_hidden = total.saturating_sub(items.len()) + app.templater_settings.hotkey_templates.len();
            } else {
                for (c, id, name) in COMMANDS {
                    if !cfg!(target_os = "macos") && matches!(c, Cmd::ShowVideo | Cmd::ToggleVideo) {
                        continue;
                    }
                    let group = group(*c);
                    // the section is part of the search ("techne", "journal", …)
                    let hay = format!("{} {}", group.label(), name);
                    if let Some(score) = fuzzy(&pal.query, &hay) {
                        items.push(Item { score, group, title: (*name).to_string(), note: shortcut_for(*c, *id), choice: Choice::Cmd(*c) });
                    }
                }
                // a command for each template given a hotkey in Templater's settings
                for t in &app.templater_settings.hotkey_templates {
                    let path = if t.to_lowercase().ends_with(".md") { t.clone() } else { format!("{t}.md") };
                    let name = format!("Templater: Inserir {}", vault::basename(&path).trim_end_matches(".md"));
                    if let Some(score) = fuzzy(&pal.query, &name) {
                        let id = format!("templater-anima:{path}");
                        let sc = app.hotkeys.iter().find(|(h, _)| *h == id).map(|(_, k)| ctx.format_shortcut(k)).unwrap_or_default();
                        items.push(Item { score, group: Group::Note, title: name, note: sc, choice: Choice::Template(path, app.tabs.is_empty()) });
                    }
                }
            }
        }
        Kind::Files => {
            if let Some(v) = &app.vault {
                for e in v.markdown_files() {
                    let name = vault::basename(&e.path);
                    if let Some(score) = fuzzy(&pal.query, name).map(|s| s + 20).or_else(|| fuzzy(&pal.query, &e.path)) {
                        items.push(Item { score, group: Group::File, title: name.to_string(), note: vault::parent(&e.path).to_string(), choice: Choice::File(e.path.clone()) });
                    }
                }
                if pal.query.is_empty() {
                    items.clear();
                    for r in &app.recent {
                        items.push(Item { score: 0, group: Group::File, title: vault::basename(r).to_string(), note: vault::parent(r).to_string(), choice: Choice::File(r.clone()) });
                    }
                } else if !pal.query.trim().is_empty() {
                    items.push(Item { score: i64::MIN + 1, group: Group::File, title: format!("Criar “{}”", pal.query.trim()), note: String::new(), choice: Choice::Create(pal.query.trim().to_string()) });
                }
            }
        }
        Kind::Templates { new_note } => {
            if let Some(v) = &app.vault {
                for t in app.templater.templates(v, &app.templater_settings) {
                    if let Some(score) = fuzzy(&pal.query, &t) {
                        items.push(Item { score, group: Group::Note, title: vault::basename(&t).to_string(), note: vault::parent(&t).to_string(), choice: Choice::Template(t.clone(), *new_note) });
                    }
                }
            }
        }
    }
    if !pal.query.is_empty() {
        if matches!(pal.kind, Kind::Commands) {
            items.sort_by(|a, b| {
                b.score
                    .cmp(&a.score)
                    .then_with(|| danger_rank(&a.choice).cmp(&danger_rank(&b.choice)))
                    .then_with(|| (a.group == Group::App).cmp(&(b.group == Group::App)))
            });
        } else {
            items.sort_by_key(|x| std::cmp::Reverse(x.score));
        }
    }
    items.truncate(60);
    let flat_commands = matches!(pal.kind, Kind::Commands) && pal.query.is_empty();
    let n = items.len();
    if ctx.input(|i| i.key_pressed(Key::ArrowDown)) && n > 0 {
        pal.selected = (pal.selected + 1) % n;
    }
    if ctx.input(|i| i.key_pressed(Key::ArrowUp)) && n > 0 {
        pal.selected = (pal.selected + n - 1) % n;
    }
    pal.selected = pal.selected.min(n.saturating_sub(1));
    let mut chosen: Option<usize> = None;
    let close = ctx.input(|i| i.key_pressed(Key::Escape));
    let placeholder = match pal.kind {
        Kind::Commands => "digite um comando",
        Kind::Files => "encontre ou crie uma nota",
        Kind::Templates { .. } => "escolha um modelo",
    };
    let p = app.palette;
    kit::scrim(ctx, p);
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::ZERO).corner_radius(12.0);
    egui::Window::new("palette")
        .title_bar(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 90.0])
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(600.0);
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 14, bottom: 14 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(kit::icon(icons::SEARCH, 16.0).color(p.faint));
                    ui.add_space(10.0);
                    let r = ui.add(egui::TextEdit::singleline(&mut pal.query).hint_text(RichText::new(placeholder).color(p.faint)).frame(egui::Frame::NONE).desired_width(f32::INFINITY).font(egui::FontId::proportional(16.0)));
                    if !pal.focused {
                        r.request_focus();
                        pal.focused = true;
                    }
                    if r.changed() {
                        pal.selected = 0;
                    }
                });
            });
            kit::hairline(ui, p);
            egui::Frame::new().inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
                    let show_groups = matches!(pal.kind, Kind::Commands);
                    if flat_commands && !items.is_empty() {
                        let w = ui.available_width();
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
                        ui.painter().text(egui::pos2(rect.left() + 14.0, rect.center().y), egui::Align2::LEFT_CENTER, "frequentes", kit::medium(10.5), p.faint);
                    }
                    let mut last_group: Option<Group> = None;
                    for (i, item) in items.iter().enumerate() {
                        if show_groups && !flat_commands && last_group != Some(item.group) {
                            if last_group.is_some() {
                                ui.add_space(6.0);
                            }
                            let w = ui.available_width();
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
                            ui.painter().text(egui::pos2(rect.left() + 14.0, rect.center().y), egui::Align2::LEFT_CENTER, item.group.label(), kit::medium(10.5), p.faint);
                            last_group = Some(item.group);
                        }
                        let sel = i == pal.selected;
                        let w = ui.available_width();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::click());
                        if sel || resp.hovered() {
                            ui.painter().rect_filled(rect, 6.0, if sel { p.bg_active } else { p.bg_hover });
                        }
                        let glyph = match &item.choice {
                            Choice::Cmd(c) => match group(*c) {
                                Group::Techne => icons::COMPONENT,
                                _ => icons::CHEVRON_RIGHT,
                            },
                            Choice::File(_) => icons::FILE_TEXT,
                            Choice::Create(_) => icons::PLUS,
                            Choice::Template(..) => icons::LAYOUT_TEMPLATE,
                        };
                        let cy = rect.center().y;
                        ui.painter().text(egui::pos2(rect.left() + 18.0, cy), egui::Align2::CENTER_CENTER, glyph, kit::icon_font(14.0), if sel { p.text } else { p.faint });
                        let mut job = egui::text::LayoutJob::default();
                        let body = egui::FontId::proportional(13.0);
                        let title = match &item.choice {
                            Choice::Cmd(_) => command_title(item.group, &item.title),
                            _ => item.title.clone(),
                        };
                        job.append(&title, 0.0, egui::TextFormat { font_id: body, color: p.text, ..Default::default() });
                        let mut right = rect.right() - 12.0;
                        if !item.note.is_empty() {
                            if matches!(&item.choice, Choice::Cmd(_)) {
                                // shortcut as key caps
                                for key in item.note.split('+').collect::<Vec<_>>().into_iter().rev() {
                                    let g = ui.painter().layout_no_wrap(key.to_string(), egui::FontId::proportional(10.5), p.muted);
                                    let cap = egui::Rect::from_min_size(egui::pos2(right - g.size().x - 12.0, cy - 9.0), egui::vec2(g.size().x + 12.0, 18.0));
                                    ui.painter().rect(cap, 4.0, p.bg_secondary, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                                    ui.painter().galley(egui::pos2(cap.left() + 6.0, cy - g.size().y / 2.0), g, p.muted);
                                    right = cap.left() - 4.0;
                                }
                            } else {
                                let g = ui.painter().layout_no_wrap(item.note.clone(), egui::FontId::proportional(11.5), p.faint);
                                let max = (rect.width() * 0.4).min(g.size().x);
                                let mut nj = egui::text::LayoutJob::single_section(item.note.clone(), egui::TextFormat { font_id: egui::FontId::proportional(11.5), color: p.faint, ..Default::default() });
                                nj.wrap = egui::text::TextWrapping::truncate_at_width(max);
                                let g = ui.fonts_mut(|f| f.layout_job(nj));
                                ui.painter().galley(egui::pos2(right - g.size().x, cy - g.size().y / 2.0), g, p.faint);
                                right -= max + 12.0;
                            }
                        }
                        job.wrap = egui::text::TextWrapping::truncate_at_width((right - rect.left() - 40.0).max(40.0));
                        let g = ui.fonts_mut(|f| f.layout_job(job));
                        ui.painter().galley(egui::pos2(rect.left() + 38.0, cy - g.size().y / 2.0), g, p.text);
                        if sel {
                            resp.scroll_to_me(None);
                        }
                        if resp.clicked() {
                            chosen = Some(i);
                        }
                    }
                    if items.is_empty() {
                        ui.add_space(14.0);
                        ui.vertical_centered(|ui| ui.label(RichText::new("nada encontrado").color(p.faint)));
                        ui.add_space(14.0);
                    }
                    if more_hidden > 0 && !items.is_empty() {
                        ui.add_space(2.0);
                        let w = ui.available_width();
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::hover());
                        ui.painter().text(egui::pos2(rect.left() + 18.0, rect.center().y), egui::Align2::LEFT_CENTER, format!("mais {more_hidden} — digite para filtrar"), egui::FontId::proportional(11.5), p.faint);
                    }
                });
            });
            kit::hairline(ui, p);
            egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 8, bottom: 9 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let mut hints: Vec<String> = vec!["↑↓ navegar".into()];
                    match pal.kind {
                        Kind::Commands => hints.push("↵ executar".into()),
                        Kind::Files => {
                            hints.push("↵ abrir".into());
                            hints.push(format!("{} nova aba", ctx.format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter))));
                        }
                        Kind::Templates { .. } => hints.push("↵ inserir".into()),
                    }
                    hints.push("esc fechar".into());
                    for t in hints {
                        ui.label(RichText::new(t).size(11.0).color(p.faint));
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Enter)) && n > 0 {
                chosen = Some(pal.selected);
            }
        });
    if let Some(i) = chosen {
        // the Enter that chose must not also confirm whatever opens next
        ctx.input_mut(|inp| {
            inp.consume_key(Modifiers::NONE, Key::Enter);
            inp.consume_key(Modifiers::COMMAND, Key::Enter);
        });
        let choice = items.swap_remove(i).choice;
        app.palette_ui = None;
        let new_tab = ctx.input(|i| i.modifiers.command);
        match choice {
            Choice::Cmd(c) => run(app, ctx, c),
            Choice::File(f) => app.open(&f, new_tab),
            Choice::Create(name) => app.open_link(&name, new_tab),
            Choice::Template(t, new_note) => app.run_template(ctx, &t, new_note),
        }
    } else if close {
        app.palette_ui = None;
    } else {
        app.palette_ui = Some(pal);
    }
}

#[cfg(test)]
mod find_shortcut_tests {
    use super::*;

    #[test]
    fn local_and_global_search_have_distinct_shortcuts() {
        assert_eq!(default_shortcut(Cmd::Find), Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::F)));
        assert_eq!(default_shortcut(Cmd::Replace), Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::F)));
        assert!(COMMANDS.iter().any(|(cmd, id, _)| *cmd == Cmd::Replace && *id == "editor:open-replace"));
        assert_eq!(default_shortcut(Cmd::Search), Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::F)));
        assert!(COMMANDS.iter().any(|(cmd, id, _)| *cmd == Cmd::Find && *id == "editor:open-search"));
    }

    #[test]
    fn tabs_and_techne_have_their_shortcuts() {
        assert_eq!(default_shortcut(Cmd::NextTab), Some(KeyboardShortcut::new(Modifiers::CTRL, Key::Tab)));
        assert_eq!(default_shortcut(Cmd::PrevTab), Some(KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab)));
        assert_eq!(default_shortcut(Cmd::Techne(Studio::Visual)), Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::T)));
    }

    #[test]
    fn every_techne_studio_is_in_the_palette() {
        let techne: Vec<_> = COMMANDS.iter().filter(|(c, _, _)| matches!(c, Cmd::Techne(_))).collect();
        assert_eq!(techne.len(), 5, "the five studios, no leftovers");
        for studio in Studio::ALL {
            assert!(COMMANDS.iter().any(|(c, id, name)| *c == Cmd::Techne(studio) && id.starts_with("techne:") && name.contains(studio.label())), "{}", studio.key());
            assert!(techne.iter().any(|(c, _, _)| *c == Cmd::Techne(studio)));
        }
        for (c, _, _) in techne {
            assert_eq!(group(*c), Group::Techne, "{c:?} belongs to the techne group");
        }
        // every studio has its own direct key (one key per studio)
        let direct = [
            (Studio::Letter, Key::L),
            (Studio::Visual, Key::T),
            (Studio::Cinema, Key::C),
            (Studio::Audio, Key::A),
            (Studio::Dev, Key::D),
        ];
        for (studio, key) in direct {
            assert_eq!(
                default_shortcut(Cmd::Techne(studio)),
                Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, key)),
                "{}",
                studio.key()
            );
        }
        assert!(Studio::ALL.iter().filter(|s| default_shortcut(Cmd::Techne(**s)).is_some()).count() == 5);
    }

    #[test]
    fn the_empty_palette_starts_with_new_note_followed_by_pinned_commands() {
        assert!(!PINNED.is_empty() && PINNED.len() <= 7, "Miller: at most seven pinned commands");
        assert_eq!(PINNED[0], Cmd::NewNote, "a bare Enter runs New Note");
        for (i, c) in PINNED.iter().enumerate() {
            assert!(COMMANDS.iter().any(|entry| entry.0 == *c), "{c:?} is not in COMMANDS");
            assert_ne!(group(*c), Group::App, "{c:?}: App commands stay at the end, never pinned first");
            assert!(!PINNED[..i].contains(c), "{c:?} is pinned twice");
        }
    }

    #[test]
    fn removed_studios_do_not_come_back_to_the_palette() {
        // the dedup took the studios out of the ateliet; the palette must not
        // offer a door to code that is no longer here.
        for (_, id, _) in COMMANDS {
            let id = id.to_lowercase();
            assert!(!id.contains("storyboard") && !id.contains("scriptorium") && !id.contains("images-ui"), "{id}");
        }
    }
}
