//! Commands: the palette (Ctrl+P), the quick switcher (Ctrl+O), template
//! pickers and keyboard shortcuts, including those of `hotkeys.json`.

use crate::icons;
use crate::kit;
use crate::app::{App, LeftTab, Mode};
use crate::config::VaultConfig;
use crate::vault;
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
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
    ImageMode,
    Studio,
    StudioLiterature,
    StudioVisual,
    StudioCinema,
    StudioAudio,
    StudioDev,
    JournalMode,
    TrackerMode,
    SendToJournal,
    NewStoryboard,
    NewQuadro,
    NewDrawing,
    NewCanvas,
    Align(crate::align::TextAlign),
    Library,
    Manuscript,
    Enredo,
    Mundo,
    Trilha,
    Video,
    ShowVideo,
    ToggleVideo,
    Layout,
    Capa,
    InsertPage,
    Update,
    NewBook,
    NewChapter,
    NewCharacter,
    CharacterModel,
    ContinueBook,
    ExportBook,
    Focus,
    Back,
    Forward,
    ReplaceTemplates,
    InsertPicture,
    Pinterest,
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
}

pub(crate) const COMMANDS: &[(Cmd, &str, &str)] = &[
    (Cmd::NewNote, "file-explorer:new-file", "Nova nota"),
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
    (Cmd::ChangeVault, "app:open-vault", "Abrir outro cofre"),
    (Cmd::JournalMode, "journal:toggle-mode", "Journal: Abrir os cadernos"),
    (Cmd::TrackerMode, "tracker:open", "Ateliê: abrir os projetos, os hábitos e as tarefas"),
    (Cmd::ImageMode, "images:toggle-mode", "References: abrir a biblioteca e os moodboards no Visual studio"),
    (Cmd::Studio, "studio:open", "Techne: abrir os estúdios"),
    (Cmd::StudioLiterature, "techne:literature", "Techne: Literature studio (livros e fanfics)"),
    (Cmd::StudioVisual, "techne:visual", "Techne: Visual studio (pintura, references e modelagem)"),
    (Cmd::StudioCinema, "techne:cinema", "Techne: Cinema studio (edição e montagem)"),
    (Cmd::StudioAudio, "techne:audio", "Techne: Audio studio (edição, gravação, beats)"),
    (Cmd::StudioDev, "techne:dev", "Techne: Dev studio (código, circuitos, placas)"),
    (Cmd::NewStoryboard, "storyboard:new", "Storyboard: Novo storyboard"),
    (Cmd::NewQuadro, "quadro:new", "Novo quadro"),
    (Cmd::NewDrawing, "quadro:new-drawing", "Quadro: Novo desenho (Excalidraw)"),
    (Cmd::NewCanvas, "storyboard:new-canvas", "Storyboard: Nova tela infinita"),
    (Cmd::Align(crate::align::TextAlign::Left), "editor:align-left", "Texto: Alinhar à esquerda"),
    (Cmd::Align(crate::align::TextAlign::Justify), "editor:align-justify", "Texto: Justificar"),
    (Cmd::Align(crate::align::TextAlign::Center), "editor:align-center", "Texto: Centralizar"),
    (Cmd::Align(crate::align::TextAlign::Right), "editor:align-right", "Texto: Alinhar à direita"),
    (Cmd::Library, "scriptorium-omena:abrir-biblioteca", "Scriptorium: Abrir biblioteca"),
    (Cmd::Manuscript, "scriptorium-omena:abrir-manuscrito", "Scriptorium: Painel do manuscrito (capítulos)"),
    (Cmd::Enredo, "scriptorium-omena:abrir-enredo", "Scriptorium: Enredo (tramas, escaleta, cronologia)"),
    (Cmd::Mundo, "scriptorium-omena:abrir-mundo", "Scriptorium: Mundo (códice, tempo, genealogias, línguas)"),
    (Cmd::Trilha, "scriptorium-omena:abrir-trilha", "Scriptorium: Trilha sonora do livro"),
    (Cmd::Video, "ateliet:video", "Vídeo: Abrir arquivo ou link…"),
    (Cmd::ShowVideo, "ateliet:show-video", "Vídeo: Mostrar no painel de apoio"),
    (Cmd::ToggleVideo, "ateliet:toggle-video", "Vídeo: Pausar ou continuar"),
    (Cmd::Layout, "scriptorium-omena:abrir-diagramacao", "Scriptorium: Diagramação e PDF"),
    (Cmd::Capa, "scriptorium-omena:capa", "Scriptorium: Capa do livro (3D e capa aberta)"),
    (Cmd::Update, "ateliet:update", "Atualizar o Techne"),
    (Cmd::InsertPage, "scriptorium-omena:pagina-composta", "Scriptorium: Inserir página composta (HQ, mangá, arte)"),
    (Cmd::NewBook, "scriptorium-omena:novo-livro", "Scriptorium: Novo livro"),
    (Cmd::NewChapter, "scriptorium-omena:novo-capitulo", "Scriptorium: Novo capítulo"),
    (Cmd::NewCharacter, "scriptorium-omena:novo-personagem", "Scriptorium: Novo personagem"),
    (Cmd::CharacterModel, "scriptorium-omena:modelo-ficha", "Scriptorium: Editar modelo de ficha de personagem"),
    (Cmd::ContinueBook, "scriptorium-omena:continuar", "Scriptorium: Continuar escrevendo"),
    (Cmd::ExportBook, "scriptorium-omena:exportar", "Scriptorium: Exportar livro…"),
    (Cmd::Focus, "scriptorium-omena:modo-foco", "Scriptorium: Alternar modo foco"),
    (Cmd::Back, "app:go-back", "Voltar"),
    (Cmd::Forward, "app:go-forward", "Avançar"),
    (Cmd::InsertPicture, "ateliet:insert-picture", "Inserir imagem ou vídeo…"),
    (Cmd::Pinterest, "ateliet:pinterest", "References: Trazer do Pinterest…"),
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
        Cmd::ImageMode => KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::I),
        Cmd::Studio => KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::E),
        Cmd::Video => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::V),
        Cmd::Back => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::ArrowLeft),
        Cmd::ReplaceTemplates => KeyboardShortcut::new(Modifiers::ALT, Key::R),
        Cmd::Forward => KeyboardShortcut::new(cmd | Modifiers::ALT, Key::ArrowRight),
        _ => return None,
    })
}

/// The palette's sections: commands are found by their job, not by a prefix
/// glued to the label. The order here is the order they appear in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Group {
    Note,
    File,
    Board,
    Journal,
    Reader,
    Studio,
    Scriptorium,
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
            Group::Board => "quadro",
            Group::Journal => "journal",
            Group::Reader => "leitor",
            Group::Studio => "techne",
            Group::Scriptorium => "scriptorium",
            Group::Media => "mídia",
            Group::Panel => "painel",
            Group::Look => "aparência",
            Group::App => "app",
        }
    }
}

pub fn group(c: Cmd) -> Group {
    match c {
        Cmd::ToggleMode | Cmd::Find | Cmd::Replace | Cmd::InsertTemplate | Cmd::NewFromTemplate | Cmd::Outline | Cmd::Backlinks | Cmd::ReplaceTemplates | Cmd::Align(_) | Cmd::Focus => Group::Note,
        Cmd::NewNote | Cmd::Save | Cmd::CloseTab | Cmd::Search | Cmd::Switcher | Cmd::Rename | Cmd::Delete | Cmd::Back | Cmd::Forward => Group::File,
        Cmd::NewStoryboard | Cmd::NewQuadro | Cmd::NewDrawing | Cmd::NewCanvas => Group::Board,
        Cmd::OpenDaily | Cmd::Calendar | Cmd::JournalMode | Cmd::TrackerMode | Cmd::SendToJournal => Group::Journal,
        Cmd::ReaderShelf | Cmd::ReaderBeside | Cmd::ReaderBesideNotes => Group::Reader,
        Cmd::ImageMode | Cmd::Studio | Cmd::StudioLiterature | Cmd::StudioVisual | Cmd::StudioCinema | Cmd::StudioAudio | Cmd::StudioDev => Group::Studio,
        Cmd::Library | Cmd::Manuscript | Cmd::Enredo | Cmd::Mundo | Cmd::Trilha | Cmd::Layout | Cmd::Capa | Cmd::InsertPage | Cmd::NewBook | Cmd::NewChapter | Cmd::NewCharacter | Cmd::CharacterModel | Cmd::ContinueBook | Cmd::ExportBook => Group::Scriptorium,
        Cmd::Video | Cmd::ShowVideo | Cmd::ToggleVideo | Cmd::InsertPicture | Cmd::Pinterest => Group::Media,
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
        Cmd::NewStoryboard => app.new_board_dlg = Some(crate::board_ui::NewBoard::new()),
        Cmd::NewQuadro | Cmd::NewDrawing => {
            let folder = app.active_path().map(|p| vault::parent(&p).to_string()).unwrap_or_default();
            app.new_quadro(&folder, matches!(c, Cmd::NewDrawing));
        }
        Cmd::Library => app.open_view("library", None),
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
        Cmd::Focus => app.toggle_focus(),
        Cmd::Back => app.go_history(true),
        Cmd::Forward => app.go_history(false),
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
        Cmd::Pinterest => {
            if let Some(root) = app.vault.as_ref().map(|v| v.root.clone()) {
                app.images.open(&root, ctx);
            }
            app.journal_mode = false;
            app.enter_visual_references();
            app.images.open_pinterest();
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
        Cmd::Manuscript => {
            let b = app.current_book().map(|b| b.path);
            app.open_view("binder", b);
        }
        Cmd::InsertPage => app.insert_composed_page(),
        Cmd::Update => {
            app.updater.open = true;
            app.updater.check();
        }
        Cmd::Capa => match app.current_book() {
            Some(b) => app.open_view("capa", Some(b.path)),
            None => app.toast("Abra um capítulo ou escolha um livro na Biblioteca."),
        },
        Cmd::Layout => match app.current_book() {
            Some(b) => app.open_view("layout", Some(b.path)),
            None => app.toast("Abra um capítulo ou escolha um livro na Biblioteca."),
        },
        Cmd::Trilha => match app.current_book() {
            Some(b) => app.open_view("trilha", Some(b.path)),
            None => app.toast("Abra um capítulo ou escolha um livro na Biblioteca."),
        },
        Cmd::Mundo => match app.current_book() {
            Some(b) => app.open_view("mundo", Some(b.path)),
            None => app.toast("Abra um capítulo ou escolha um livro na Biblioteca."),
        },
        Cmd::Enredo => match app.current_book() {
            Some(b) => app.open_view("enredo", Some(b.path)),
            None => app.toast("Abra um capítulo ou escolha um livro na Biblioteca."),
        },
        Cmd::NewBook => app.new_book_form(),
        Cmd::NewChapter | Cmd::NewCharacter | Cmd::CharacterModel | Cmd::ContinueBook | Cmd::ExportBook => match app.current_book() {
            Some(b) => app.sc_apply(match c {
                Cmd::NewChapter => crate::sc::Action::NewChapter(b.path),
                Cmd::NewCharacter => crate::sc::Action::NewCharacter(b.path),
                Cmd::CharacterModel => crate::sc::Action::CharacterModel(b.path),
                Cmd::ExportBook => crate::sc::Action::Export(b.path),
                _ => crate::sc::Action::Continue(b.path),
            }),
            None => app.toast("Abra um capítulo ou escolha um livro na Biblioteca."),
        },
        Cmd::NewCanvas => app.new_board("canvas"),
        Cmd::OpenDaily => app.open_daily(techne_core::datefmt::today().date()),
        Cmd::Align(a) => {
            if let Some(t) = app.tabs.get_mut(app.active).filter(|t| t.view.is_none() && t.board.is_none() && t.quadro.is_none()) {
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
            if !app.images_mode && !app.journal_mode {
                if let Some(tab) = app.tabs.get_mut(app.active).filter(|t| t.view.is_none() && t.board.is_none() && t.quadro.is_none() && t.reader.is_none()) {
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
        // in image mode: the collections and the notes beside the library
        Cmd::ToggleLeft if app.images_mode => app.images.panels[0] = !app.images.panels[0],
        Cmd::ToggleRight if app.images_mode => app.images.panels[1] = !app.images.panels[1],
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
        Cmd::ImageMode => app.enter_visual_references(),
        Cmd::Studio => {
            if app.studio.is_some() {
                app.flush_studio();
                app.studio = None;
            } else {
                app.enter_studio();
            }
        }
        Cmd::StudioLiterature => app.enter_studio_kind(crate::studios::Kind::Literature),
        Cmd::StudioVisual => app.enter_studio_kind(crate::studios::Kind::Visual),
        Cmd::StudioCinema => app.enter_studio_kind(crate::studios::Kind::Cinema),
        Cmd::StudioAudio => app.enter_studio_kind(crate::studios::Kind::Audio),
        Cmd::StudioDev => app.enter_studio_kind(crate::studios::Kind::Dev),
        Cmd::JournalMode => {
            app.flush_studio();
            app.studio = None;
            app.journal_mode = !app.journal_mode;
            app.images_mode = false;
            app.tracker_mode = false;
        }
        Cmd::TrackerMode => app.toggle_tracker(),
        Cmd::SendToJournal => app.send_to_journal(ctx),
        Cmd::ReaderShelf => {
            app.journal_mode = false;
            app.images_mode = false;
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
            app.flush_studio();
            if let Some(sc) = app.sc.as_mut() {
                sc.settings.save();
            }
            app.vault = None;
            app.tabs.clear();
        }
    }
    let _ = ctx;
}

pub fn shortcuts(app: &mut App, ctx: &egui::Context) {
    // a shortcut being recorded in the settings takes the keys
    if ctx.data(|d| d.get_temp::<String>(egui::Id::unique("hotkey-capture")).is_some()) {
        return;
    }
    // Com um estúdio aberto, o teclado pertence ao estúdio (⌘S salva o
    // capítulo, ⌘P/⌘F etc. são do letter/visual/dev). Só os atalhos globais
    // seguros — sair dos estúdios (⌘⇧E) e configurações (⌘,) — passam por aqui.
    if app.studio.is_some() {
        if ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma))
        }) {
            app.settings_open = !app.settings_open;
            return;
        }
        if ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(
                Modifiers::COMMAND | Modifiers::SHIFT,
                Key::E,
            ))
        }) {
            app.flush_studio();
            app.studio = None;
            return;
        }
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
}

impl Palette {
    pub fn commands() -> Self {
        Palette { kind: Kind::Commands, query: String::new(), selected: 0 }
    }
    pub fn files() -> Self {
        Palette { kind: Kind::Files, query: String::new(), selected: 0 }
    }
    pub fn templates(_app: &App, new_note: bool) -> Self {
        Palette { kind: Kind::Templates { new_note }, query: String::new(), selected: 0 }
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

fn available(c: Cmd) -> bool {
    cfg!(target_os = "macos") || !matches!(c, Cmd::ShowVideo | Cmd::ToggleVideo)
}

/// The pinned commands shown by an empty query, in their fixed order.
fn pinned_entries() -> Vec<(Cmd, &'static str, &'static str)> {
    PINNED
        .iter()
        .take(7)
        .filter_map(|wanted| COMMANDS.iter().find(|e| e.0 == *wanted && available(e.0)).copied())
        .collect()
}

/// How many commands (and hotkeyed templates) stay behind the empty-query
/// "mais N — digite para filtrar" line.
fn hidden_behind_filter(shown: usize, templates: usize) -> usize {
    let total = COMMANDS.iter().filter(|(c, _, _)| available(*c)).count();
    total.saturating_sub(shown) + templates
}

/// Which row Enter activates. The palette opens with row 0 selected, so a bare
/// Enter on the empty command palette runs the first pinned command.
fn enter_row(enter: bool, selected: usize, rows: usize) -> Option<usize> {
    (enter && rows > 0).then(|| selected.min(rows - 1))
}

/// Order for a typed query: fuzzy score first; on ties an everyday command
/// comes before a destructive or app-level one (App closes the list).
fn by_query(a: &Item, b: &Item) -> std::cmp::Ordering {
    b.score
        .cmp(&a.score)
        .then_with(|| danger_rank(&a.choice).cmp(&danger_rank(&b.choice)))
        .then_with(|| (a.group == Group::App).cmp(&(b.group == Group::App)))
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
                for (c, id, name) in pinned_entries() {
                    items.push(Item { score: 0, group: group(c), title: name.to_string(), note: shortcut_for(c, id), choice: Choice::Cmd(c) });
                }
                more_hidden = hidden_behind_filter(items.len(), app.templater_settings.hotkey_templates.len());
            } else {
                for (c, id, name) in COMMANDS {
                    if !available(*c) {
                        continue;
                    }
                    let g = group(*c);
                    // the section is part of the search ("scriptorium", "journal", …)
                    let hay = format!("{} {}", g.label(), name);
                    if let Some(score) = fuzzy(&pal.query, &hay) {
                        items.push(Item { score, group: g, title: (*name).to_string(), note: shortcut_for(*c, *id), choice: Choice::Cmd(*c) });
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
            items.sort_by(by_query);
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
                    r.request_focus();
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
                                Group::Studio => icons::COMPONENT,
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
            if let Some(row) = enter_row(ui.input(|i| i.key_pressed(Key::Enter)), pal.selected, n) {
                chosen = Some(row);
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
    fn the_empty_palette_starts_with_new_note_followed_by_pinned_commands() {
        assert!(!PINNED.is_empty() && PINNED.len() <= 7, "Miller: at most seven pinned commands");
        assert_eq!(PINNED[0], Cmd::NewNote, "a bare Enter runs New Note");
        for (i, c) in PINNED.iter().enumerate() {
            assert!(COMMANDS.iter().any(|entry| entry.0 == *c), "{c:?} is not in COMMANDS");
            assert_ne!(group(*c), Group::App, "{c:?}: App commands stay at the end, never pinned first");
            assert_eq!(danger_rank(&Choice::Cmd(*c)), 0, "{c:?}: destructive commands are never pinned");
            assert!(!PINNED[..i].contains(c), "{c:?} is pinned twice");
        }
        let order: Vec<Cmd> = pinned_entries().into_iter().map(|e| e.0).collect();
        assert_eq!(order, PINNED.to_vec(), "the empty palette keeps the fixed order");
    }

    #[test]
    fn the_empty_palette_counts_what_the_filter_hides() {
        let shown = pinned_entries().len();
        let hidden = hidden_behind_filter(shown, 0);
        assert!(hidden > 0, "the rest of the catalogue waits behind the filter");
        let available_total = COMMANDS.iter().filter(|(c, _, _)| available(*c)).count();
        assert_eq!(hidden, available_total - shown);
        assert_eq!(hidden_behind_filter(shown, 2), hidden + 2, "hotkeyed templates count too");
    }

    #[test]
    fn enter_on_the_empty_palette_runs_the_first_pinned_command() {
        let pal = Palette::commands();
        assert!(pal.query.is_empty() && matches!(pal.kind, Kind::Commands));
        assert_eq!(pal.selected, 0);
        let shown = pinned_entries();
        let row = enter_row(true, pal.selected, shown.len());
        assert_eq!(row, Some(0));
        assert_eq!(shown[row.unwrap()].0, PINNED[0]);
        assert_eq!(shown[row.unwrap()].0, Cmd::NewNote);
        assert_eq!(enter_row(false, 0, shown.len()), None);
        assert_eq!(enter_row(true, 0, 0), None, "nothing to run in an empty list");
    }

    #[test]
    fn a_typed_query_puts_app_and_destructive_commands_last_on_ties() {
        let item = |score: i64, c: Cmd, g: Group| Item { score, group: g, title: String::new(), note: String::new(), choice: Choice::Cmd(c) };
        let mut items = vec![
            item(10, Cmd::Update, Group::App),
            item(10, Cmd::Delete, Group::File),
            item(10, Cmd::NewNote, Group::File),
            item(10, Cmd::Settings, Group::App),
            item(12, Cmd::CloseTab, Group::File),
        ];
        items.sort_by(by_query);
        let order: Vec<Cmd> = items.iter().map(|it| match &it.choice { Choice::Cmd(c) => *c, _ => unreachable!() }).collect();
        assert_eq!(order, vec![Cmd::CloseTab, Cmd::NewNote, Cmd::Settings, Cmd::Delete, Cmd::Update]);
    }

    #[test]
    fn journal_and_tracker_are_in_the_palette_and_pinned() {
        for c in [Cmd::JournalMode, Cmd::TrackerMode] {
            assert!(COMMANDS.iter().any(|(cmd, _, _)| *cmd == c), "{c:?} must be in COMMANDS to be pinned");
            assert!(PINNED.contains(&c), "{c:?} is one of the everyday pinned commands");
            assert_eq!(group(c), Group::Journal);
        }
        assert_eq!(default_shortcut(Cmd::JournalMode), Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::J)));
        assert_eq!(default_shortcut(Cmd::TrackerMode), Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::T)));
    }

    #[test]
    fn groups_give_sections_and_drop_the_redundant_prefix() {
        assert_eq!(command_title(Group::Scriptorium, "Scriptorium: Abrir biblioteca"), "abrir biblioteca");
        assert_eq!(command_title(Group::Studio, "Techne: abrir os estúdios"), "abrir os estúdios");
        assert_eq!(command_title(Group::Note, "Alternar modo leitura"), "alternar modo leitura");
        assert_eq!(group(Cmd::NewNote), Group::File);
        assert_eq!(group(Cmd::ToggleMode), Group::Note);
        assert_eq!(group(Cmd::NewQuadro), Group::Board);
        assert_eq!(group(Cmd::Library), Group::Scriptorium);
        assert_eq!(group(Cmd::Studio), Group::Studio);
        assert_eq!(group(Cmd::InsertPicture), Group::Media);
        assert_eq!(group(Cmd::ClosePane), Group::Panel);
        assert_eq!(group(Cmd::Effect), Group::Look);
        assert_eq!(group(Cmd::Update), Group::App);
        for (c, _, _) in COMMANDS {
            let _ = group(*c).label();
        }
    }
}
