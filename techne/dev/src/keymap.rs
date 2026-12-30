//! Atalhos e comandos do techne IDE num só lugar.
//!
//! A tabela abaixo é a fonte de verdade do teclado do modo código: cada
//! comando declara a tecla, os modificadores e o contexto em que pode agir.
//! Assim `⌘/Ctrl+S` salva mesmo com um campo de texto focado, enquanto
//! `⌘/Ctrl+Z` só mexe no buffer quando o editor (ou o fundo, sem texto) tem o
//! foco — nunca rouba o desfazer de um campo de busca, terminal ou paleta.

use eframe::egui::{self, Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdeCommand {
    Save,
    Palette,
    FindInFile,
    GlobalSearch,
    ToggleTerminal,
    Undo,
    Redo,
    CloseTab,
}

impl IdeCommand {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            IdeCommand::Save => "salvar arquivo",
            IdeCommand::Palette => "paleta de comandos",
            IdeCommand::FindInFile => "buscar no arquivo",
            IdeCommand::GlobalSearch => "busca no projeto",
            IdeCommand::ToggleTerminal => "terminal integrado",
            IdeCommand::Undo => "desfazer no arquivo",
            IdeCommand::Redo => "refazer no arquivo",
            IdeCommand::CloseTab => "fechar aba",
        }
    }
}

/// Onde um atalho pode ser consumido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Vale mesmo quando qualquer campo de texto está focado (salvar, paleta,
    /// busca, terminal, fechar aba).
    Anywhere,
    /// Vale quando o editor de código está focado ou quando não há campo de
    /// texto com foco (ex.: desfazer/refazer e a paleta simples).
    EditorOrFree,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub command: IdeCommand,
    pub key: Key,
    pub shift: bool,
    pub scope: Scope,
}

/// Ordem importa: atalhos com Shift vêm antes do atalho base da mesma tecla.
pub const BINDINGS: &[Binding] = &[
    Binding {
        command: IdeCommand::Redo,
        key: Key::Z,
        shift: true,
        scope: Scope::EditorOrFree,
    },
    Binding {
        command: IdeCommand::Palette,
        key: Key::P,
        shift: true,
        scope: Scope::Anywhere,
    },
    Binding {
        command: IdeCommand::GlobalSearch,
        key: Key::F,
        shift: true,
        scope: Scope::Anywhere,
    },
    Binding {
        command: IdeCommand::Save,
        key: Key::S,
        shift: false,
        scope: Scope::Anywhere,
    },
    Binding {
        command: IdeCommand::Palette,
        key: Key::P,
        shift: false,
        scope: Scope::EditorOrFree,
    },
    Binding {
        command: IdeCommand::FindInFile,
        key: Key::F,
        shift: false,
        scope: Scope::Anywhere,
    },
    Binding {
        command: IdeCommand::ToggleTerminal,
        key: Key::Backtick,
        shift: false,
        scope: Scope::Anywhere,
    },
    Binding {
        command: IdeCommand::Undo,
        key: Key::Z,
        shift: false,
        scope: Scope::EditorOrFree,
    },
    Binding {
        command: IdeCommand::CloseTab,
        key: Key::W,
        shift: false,
        scope: Scope::Anywhere,
    },
];

fn eligible(scope: Scope, editor_focused: bool, wants_keyboard: bool) -> bool {
    match scope {
        Scope::Anywhere => true,
        Scope::EditorOrFree => editor_focused || !wants_keyboard,
    }
}

/// Consome os atalhos do IDE neste frame, na ordem de `BINDINGS`.
///
/// A comparação de modificadores é **exata**: Alt/AltGr/⌥ e Shift extras não
/// disparam atalhos (importantíssimo para digitação internacional e para
/// campos de texto); só `Command` no macOS ou `Ctrl` nos demais sistemas.
pub fn resolve(
    input: &mut egui::InputState,
    editor_focused: bool,
    wants_keyboard: bool,
) -> Vec<IdeCommand> {
    let mut out = Vec::new();
    for binding in BINDINGS {
        if !eligible(binding.scope, editor_focused, wants_keyboard) {
            continue;
        }
        let mut cmd = Modifiers::COMMAND;
        cmd.shift = binding.shift;
        let mut ctrl = Modifiers::NONE;
        ctrl.ctrl = true;
        ctrl.shift = binding.shift;
        let mut matched = false;
        input.events.retain(|event| {
            let hit = matches!(
                event,
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } if *key == binding.key
                    && (modifiers.matches_exact(cmd) || modifiers.matches_exact(ctrl))
            );
            if hit {
                matched = true;
            }
            !hit
        });
        if matched {
            out.push(binding.command);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Event;

    fn resolve_with(key: Key, modifiers: Modifiers, editor_focused: bool, wants: bool) -> Vec<IdeCommand> {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let mut out = Vec::new();
        let _ = techne_gui::testutil::run_ui(&ctx, raw, |ui| {
            out = ui.input_mut(|i| resolve(i, editor_focused, wants));
        });
        out
    }

    fn cmd(shift: bool) -> Modifiers {
        let mut m = Modifiers::COMMAND;
        m.shift = shift;
        m
    }

    #[test]
    fn save_works_inside_text_but_undo_does_not_steal_it() {
        assert_eq!(
            resolve_with(Key::S, cmd(false), false, true),
            vec![IdeCommand::Save]
        );
        assert!(resolve_with(Key::Z, cmd(false), false, true).is_empty());
        assert_eq!(
            resolve_with(Key::Z, cmd(false), true, true),
            vec![IdeCommand::Undo]
        );
        assert!(resolve_with(Key::F, cmd(false), false, true) == vec![IdeCommand::FindInFile]);
    }

    #[test]
    fn shift_variants_win_over_base_shortcuts() {
        assert_eq!(
            resolve_with(Key::Z, cmd(true), true, true),
            vec![IdeCommand::Redo]
        );
        assert_eq!(
            resolve_with(Key::P, cmd(true), false, true),
            vec![IdeCommand::Palette]
        );
        assert_eq!(
            resolve_with(Key::F, cmd(true), false, true),
            vec![IdeCommand::GlobalSearch]
        );
    }

    #[test]
    fn plain_keys_are_never_consumed() {
        assert!(resolve_with(Key::S, Modifiers::NONE, true, true).is_empty());
        assert!(resolve_with(Key::Z, Modifiers::NONE, true, true).is_empty());
        assert!(resolve_with(Key::W, Modifiers::NONE, true, true).is_empty());
    }

    #[test]
    fn alt_altgr_and_extra_shift_do_not_trigger_shortcuts() {
        let alt = Modifiers::COMMAND | Modifiers::ALT;
        assert!(resolve_with(Key::S, alt, false, true).is_empty());
        assert!(resolve_with(Key::F, alt, false, true).is_empty());
        assert!(resolve_with(Key::W, alt, false, true).is_empty());
        // AltGr no Windows/Linux chega como Ctrl+Alt.
        let altgr = Modifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert!(resolve_with(Key::S, altgr, false, true).is_empty());
        // ⌘⇧S não é “salvar” (não há salvar como ainda); não pode salvar por engano.
        assert!(resolve_with(Key::S, cmd(true), true, true).is_empty());
    }

    #[test]
    fn bindings_are_not_duplicated() {
        for (i, a) in BINDINGS.iter().enumerate() {
            for b in BINDINGS.iter().skip(i + 1) {
                assert!(
                    !(a.key == b.key && a.shift == b.shift && a.scope == b.scope),
                    "atalho duplicado: {:?}",
                    a
                );
            }
        }
    }
}
