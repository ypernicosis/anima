//! Comandos, atalhos de teclado, escopos e keymap do Techne EDA.
//!
//! O modelo é independente de plataforma e de backend gráfico:
//!
//! * [`ActionId`] identifica um comando de forma estável (por exemplo
//!   `teda:file.save` ou `view:board`);
//! * [`KeyChord`] modela uma combinação de modificadores + tecla, com parsing
//!   tolerante (`Mod+Alt+C`, `Shift+Mod+C`, `Cmd+S`, `Option+...`), ordem
//!   canônica de modificadores e exibição determinística para macOS ou para as
//!   demais plataformas;
//! * [`Scope`] representa o escopo de ativação de um comando (`Global`, `Board`,
//!   `Schematic`, visões, `CommandPalette`);
//! * [`CommandDef`] descreve um comando (rótulo, descrição, escopo, atalho,
//!   palavras-chave e se está habilitado);
//! * [`Keymap`] registra comandos sem duplicar identificadores, resolve atalhos
//!   segundo uma pilha de escopos (o último escopo tem prioridade) e detecta
//!   conflitos entre comandos habilitados no mesmo escopo;
//! * [`default_eda_commands`] fornece o conjunto padrão de comandos EDA.
//!
//! # Resolução por pilha de escopos
//!
//! A pilha é passada em ordem crescente de prioridade: `Global < Board <
//! CommandPalette`. [`Keymap::resolve`] percorre a pilha do topo para a base e
//! devolve o primeiro comando habilitado cujo escopo esteja ativo e cujo atalho
//! seja igual à combinação normalizada. Um comando `Global` só é resolvido se
//! `Scope::Global` estiver na pilha — o chamador monta a pilha explicitamente.
//!
//! # Ordem canônica dos modificadores
//!
//! Internamente os modificadores são sempre `Ctrl`, `Alt`, `Shift`, `Meta`.
//! `Mod` é resolvido no momento do parse: vira `Meta` no macOS e `Ctrl` nas
//! demais plataformas. Na exibição:
//!
//! * macOS (`display(true)`): símbolos na ordem Apple HIG `⌃⌥⇧⌘` seguidos da
//!   tecla, sem separadores (ex.: `⌥⌘C`, `⇧⌘S`);
//! * demais plataformas (`display(false)`): nomes separados por `+` na ordem
//!   `Ctrl+Alt+Shift+Meta+Tecla` (ex.: `Ctrl+Alt+C`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::str::FromStr;

/// Identificador estável e único de um comando.
///
/// Por convenção usa o formato `prefixo:nome` (por exemplo `board:add-track`,
/// `view:zoom-fit`). É um newtype transparente para JSON.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActionId(String);

impl ActionId {
    /// Cria um identificador a partir de uma string, removendo espaços nas pontas.
    pub fn new(id: impl Into<String>) -> Self {
        let raw = id.into();
        Self(raw.trim().to_string())
    }

    /// Retorna o identificador como `&str`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for ActionId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for ActionId {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl AsRef<str> for ActionId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Modificadores de um atalho, em ordem canônica `Ctrl`, `Alt`, `Shift`, `Meta`.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(default)]
pub struct Modifiers {
    /// Tecla Control (`Ctrl`/`⌃`).
    pub ctrl: bool,
    /// Tecla Alt/Option (`Alt`/`⌥`).
    pub alt: bool,
    /// Tecla Shift (`Shift`/`⇧`).
    pub shift: bool,
    /// Tecla Meta/Command/Windows (`Meta`/`Cmd`/`⌘`).
    pub meta: bool,
}

impl Modifiers {
    /// Nenhum modificador.
    pub const NONE: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
        meta: false,
    };
    /// Somente `Ctrl`.
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    /// Somente `Alt`.
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    /// Somente `Shift`.
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    /// Somente `Meta`.
    pub const META: Self = Self {
        meta: true,
        ..Self::NONE
    };

    /// Cria um conjunto vazio de modificadores.
    pub const fn new() -> Self {
        Self::NONE
    }

    /// `true` se nenhum modificador está ativo.
    pub const fn is_empty(self) -> bool {
        !self.ctrl && !self.alt && !self.shift && !self.meta
    }

    /// Define `Ctrl`.
    pub const fn with_ctrl(mut self, on: bool) -> Self {
        self.ctrl = on;
        self
    }

    /// Define `Alt`.
    pub const fn with_alt(mut self, on: bool) -> Self {
        self.alt = on;
        self
    }

    /// Define `Shift`.
    pub const fn with_shift(mut self, on: bool) -> Self {
        self.shift = on;
        self
    }

    /// Define `Meta`.
    pub const fn with_meta(mut self, on: bool) -> Self {
        self.meta = on;
        self
    }

    /// Máscara de bits na ordem canônica: `Ctrl=1`, `Alt=2`, `Shift=4`, `Meta=8`.
    pub const fn bits(self) -> u8 {
        (self.ctrl as u8)
            | ((self.alt as u8) << 1)
            | ((self.shift as u8) << 2)
            | ((self.meta as u8) << 3)
    }
}

/// Erro de parsing de um [`KeyChord`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyChordParseError {
    /// A entrada estava vazia.
    Empty,
    /// Havia modificadores, mas nenhuma tecla.
    MissingKey,
    /// Um token entre `+` não é um modificador conhecido.
    UnknownModifier(String),
    /// A parte final não é uma tecla única nem um nome de tecla reconhecido.
    UnknownKey(String),
    /// Um separador `+` apareceu de forma inválida (ex.: `Ctrl++A`).
    EmptyModifier,
}

impl fmt::Display for KeyChordParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("combinação de teclas vazia"),
            Self::MissingKey => f.write_str("combinação sem tecla final"),
            Self::UnknownModifier(token) => write!(f, "modificador desconhecido: {token}"),
            Self::UnknownKey(key) => write!(f, "tecla desconhecida: {key}"),
            Self::EmptyModifier => f.write_str("separador '+' inválido na combinação"),
        }
    }
}

impl std::error::Error for KeyChordParseError {}

/// Normaliza o nome de uma tecla para sua forma canônica.
///
/// Letras viram maiúsculas (`c` -> `C`), nomes conhecidos são padronizados
/// (`esc` -> `Escape`, `arrowleft` -> `Left`, `f5` -> `F5`, `space` ->
/// `Space`, `plus` -> `+`, etc.). Retorna `None` para nomes desconhecidos.
pub fn normalize_key(key: &str) -> Option<String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if chars.next().is_none() {
        // Tecla de um caractere: letras ASCII viram maiúsculas.
        let upper: String = first.to_uppercase().collect();
        return Some(upper);
    }
    let lower = trimmed.to_ascii_lowercase();
    let named = match lower.as_str() {
        "esc" | "escape" => "Escape",
        "enter" | "return" => "Enter",
        "tab" => "Tab",
        "space" | "spacebar" => "Space",
        "backspace" => "Backspace",
        "delete" | "del" => "Delete",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "plus" => "+",
        "minus" => "-",
        "comma" => ",",
        "period" | "dot" => ".",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "quote" => "'",
        "backtick" => "`",
        "bracketleft" | "leftbracket" => "[",
        "bracketright" | "rightbracket" => "]",
        _ => {
            if let Some(rest) = lower.strip_prefix('f') {
                if !rest.is_empty() && rest.len() <= 2 {
                    if let Ok(number) = rest.parse::<u8>() {
                        if (1..=24).contains(&number) {
                            return Some(format!("F{number}"));
                        }
                    }
                }
            }
            return None;
        }
    };
    Some(named.to_string())
}

/// Combinação normalizada de modificadores e uma tecla.
///
/// A igualdade e o hash consideram apenas a forma canônica, de modo que
/// `Ctrl+Shift+C`, `shift+ctrl+c` e `Ctrl+C+Shift` (se aceito pelo parser)
/// representam a mesma combinação. O parser aceita cada modificador no máximo
/// uma vez de forma idempotente.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct KeyChord {
    /// Modificadores em ordem canônica.
    pub modifiers: Modifiers,
    /// Tecla normalizada (`"C"`, `"Escape"`, `"F5"`, `"Left"`, ...).
    pub key: String,
}

impl KeyChord {
    /// Cria uma combinação normalizando a tecla (se reconhecida).
    pub fn new(modifiers: Modifiers, key: &str) -> Self {
        let normalized = normalize_key(key).unwrap_or_else(|| key.trim().to_string());
        Self {
            modifiers,
            key: normalized,
        }
    }

    /// Faz o parse usando a plataforma atual (`Mod` = `Meta` no macOS, `Ctrl` fora).
    pub fn parse(input: &str) -> Result<Self, KeyChordParseError> {
        Self::parse_for_platform(input, cfg!(target_os = "macos"))
    }

    /// Faz o parse com a plataforma explícita (`mac = true` resolve `Mod` para `Meta`).
    ///
    /// Aceita os modificadores `Ctrl` (alias `Control`), `Alt` (alias `Option`,
    /// `Opt`), `Shift`, `Meta` (aliases `Cmd`, `Command`, `Super`, `Win`) e
    /// `Mod`, sem diferenciar maiúsculas/minúsculas. A parte final deve ser uma
    /// tecla única ou um nome conhecido (ver [`normalize_key`]). Para a tecla
    /// `+`, use `Ctrl++` ou apenas `+`.
    pub fn parse_for_platform(input: &str, mac: bool) -> Result<Self, KeyChordParseError> {
        let raw = input.trim();
        if raw.is_empty() {
            return Err(KeyChordParseError::Empty);
        }

        // Separa prefixo de modificadores e tecla, tratando "Ctrl++" / "+".
        let (modifier_part, key_part): (&str, &str) = if raw == "+" {
            ("", "+")
        } else if let Some(prefix) = raw.strip_suffix("++") {
            (prefix, "+")
        } else if let Some((prefix, key)) = raw.rsplit_once('+') {
            if key.is_empty() {
                return Err(KeyChordParseError::MissingKey);
            }
            (prefix, key)
        } else {
            ("", raw)
        };

        let mut modifiers = Modifiers::NONE;
        if !modifier_part.is_empty() {
            for token in modifier_part.split('+') {
                let token = token.trim();
                if token.is_empty() {
                    return Err(KeyChordParseError::EmptyModifier);
                }
                match token.to_ascii_lowercase().as_str() {
                    "ctrl" | "control" => modifiers.ctrl = true,
                    "alt" | "option" | "opt" => modifiers.alt = true,
                    "shift" => modifiers.shift = true,
                    "meta" | "cmd" | "command" | "super" | "win" => modifiers.meta = true,
                    "mod" => {
                        if mac {
                            modifiers.meta = true;
                        } else {
                            modifiers.ctrl = true;
                        }
                    }
                    _ => return Err(KeyChordParseError::UnknownModifier(token.to_string())),
                }
            }
        }

        let key = normalize_key(key_part)
            .ok_or_else(|| KeyChordParseError::UnknownKey(key_part.trim().to_string()))?;
        Ok(Self { modifiers, key })
    }

    /// Exibe a combinação de forma determinística.
    ///
    /// No macOS usa os símbolos `⌃⌥⇧⌘` (Ctrl, Option, Shift, Command) sem
    /// separadores; nas demais plataformas usa `Ctrl+Alt+Shift+Meta+Tecla`.
    pub fn display(&self, mac: bool) -> String {
        if mac {
            let mut out = String::new();
            if self.modifiers.ctrl {
                out.push('⌃');
            }
            if self.modifiers.alt {
                out.push('⌥');
            }
            if self.modifiers.shift {
                out.push('⇧');
            }
            if self.modifiers.meta {
                out.push('⌘');
            }
            out.push_str(&self.key);
            out
        } else {
            let mut parts: Vec<&str> = Vec::new();
            if self.modifiers.ctrl {
                parts.push("Ctrl");
            }
            if self.modifiers.alt {
                parts.push("Alt");
            }
            if self.modifiers.shift {
                parts.push("Shift");
            }
            if self.modifiers.meta {
                parts.push("Meta");
            }
            parts.push(&self.key);
            parts.join("+")
        }
    }

    /// Exibe usando a plataforma atual.
    pub fn display_current(&self) -> String {
        self.display(cfg!(target_os = "macos"))
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_current())
    }
}

/// Escopo de ativação de um comando.
///
/// Os escopos de visão (`Board`, `Schematic`, `ThreeD`, `Gerber`, `Footprint`,
/// `Symbol`) são mutuamente exclusivos na prática, mas a pilha de escopos aceita
/// qualquer combinação. `CommandPalette` normalmente fica no topo da pilha e
/// pode sobrescrever atalhos de escopos inferiores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Comandos globais (arquivo, edição, troca de visão).
    Global,
    /// Visão de placa (PCB).
    Board,
    /// Visão de esquemático.
    Schematic,
    /// Visão 3D.
    ThreeD,
    /// Visão de arquivos Gerber.
    Gerber,
    /// Editor de pegadas (footprints).
    Footprint,
    /// Editor de símbolos.
    Symbol,
    /// Paleta de comandos aberta (escopo de maior prioridade).
    CommandPalette,
}

impl Scope {
    /// Todos os escopos em ordem determinística.
    pub const ALL: [Self; 8] = [
        Self::Global,
        Self::Board,
        Self::Schematic,
        Self::ThreeD,
        Self::Gerber,
        Self::Footprint,
        Self::Symbol,
        Self::CommandPalette,
    ];

    /// Nome canônico curto (estável para JSON e busca por prefixo).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Board => "board",
            Self::Schematic => "schematic",
            Self::ThreeD => "3d",
            Self::Gerber => "gerber",
            Self::Footprint => "footprint",
            Self::Symbol => "symbol",
            Self::CommandPalette => "command_palette",
        }
    }

    /// Prefixo de paleta associado ao escopo, quando houver.
    pub const fn palette_prefix(self) -> Option<&'static str> {
        match self {
            Self::Global => Some("global"),
            Self::Board => Some("board"),
            Self::Schematic => Some("sch"),
            Self::ThreeD => Some("3d"),
            Self::Gerber => Some("gerber"),
            Self::Footprint => Some("footprint"),
            Self::Symbol => Some("symbol"),
            Self::CommandPalette => Some("palette"),
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Scope {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "global" => Ok(Self::Global),
            "board" | "pcb" => Ok(Self::Board),
            "schematic" | "sch" | "esquematico" | "esquemático" => Ok(Self::Schematic),
            "3d" | "threed" | "three_d" | "three-d" => Ok(Self::ThreeD),
            "gerber" => Ok(Self::Gerber),
            "footprint" | "pegada" => Ok(Self::Footprint),
            "symbol" | "símbolo" | "simbolo" => Ok(Self::Symbol),
            "command_palette" | "palette" | "paleta" => Ok(Self::CommandPalette),
            _ => Err(format!("escopo desconhecido: {value}")),
        }
    }
}

/// Definição completa de um comando da aplicação.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandDef {
    /// Identificador único e estável.
    pub id: ActionId,
    /// Rótulo curto exibido na paleta e nos menus.
    pub label: String,
    /// Descrição mais longa para dica e busca.
    pub description: String,
    /// Escopo em que o comando está ativo.
    pub scope: Scope,
    /// Atalho principal (opcional).
    pub shortcut: Option<KeyChord>,
    /// Palavras-chave extras para busca (incluindo prefixos como `board:`).
    pub keywords: Vec<String>,
    /// Se o comando pode ser executado/ resolvido no momento.
    pub enabled: bool,
}

impl CommandDef {
    /// Cria um comando habilitado, sem atalho, descrição ou palavras-chave.
    pub fn new(id: impl Into<String>, label: impl Into<String>, scope: Scope) -> Self {
        Self {
            id: ActionId::new(id),
            label: label.into(),
            description: String::new(),
            scope,
            shortcut: None,
            keywords: Vec::new(),
            enabled: true,
        }
    }

    /// Define a descrição.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Define o atalho.
    pub fn with_shortcut(mut self, shortcut: KeyChord) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Define o atalho a partir de uma string de combinação.
    ///
    /// Retorna `Err` se o texto não for uma combinação válida.
    pub fn try_with_shortcut(mut self, shortcut: &str) -> Result<Self, KeyChordParseError> {
        self.shortcut = Some(KeyChord::parse(shortcut)?);
        Ok(self)
    }

    /// Adiciona várias palavras-chave.
    pub fn with_keywords<I, S>(mut self, keywords: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.keywords.extend(keywords.into_iter().map(Into::into));
        self
    }

    /// Adiciona uma palavra-chave.
    pub fn with_keyword(mut self, keyword: impl Into<String>) -> Self {
        self.keywords.push(keyword.into());
        self
    }

    /// Marca o comando como desabilitado.
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// Define explicitamente se o comando está habilitado.
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// Erros de manipulação de um [`Keymap`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapError {
    /// Já existe um comando com este identificador.
    DuplicateCommand(ActionId),
    /// O identificador não está registrado.
    UnknownCommand(ActionId),
}

impl fmt::Display for KeymapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateCommand(id) => write!(f, "comando duplicado no keymap: {id}"),
            Self::UnknownCommand(id) => write!(f, "comando desconhecido no keymap: {id}"),
        }
    }
}

impl std::error::Error for KeymapError {}

/// Conflito de atalho entre dois ou mais comandos habilitados no mesmo escopo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutConflict {
    /// Escopo compartilhado pelos comandos.
    pub scope: Scope,
    /// Combinação em conflito.
    pub chord: KeyChord,
    /// Comandos habilitados que usam a mesma combinação no mesmo escopo, na
    /// ordem de registro.
    pub commands: Vec<ActionId>,
}

impl fmt::Display for ShortcutConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.commands.iter().map(ActionId::as_str).collect();
        write!(
            f,
            "atalho {} em {} usado por {}",
            self.chord.display_current(),
            self.scope,
            names.join(", ")
        )
    }
}

/// Registro de comandos, resolução de atalhos e detecção de conflitos.
///
/// A ordem de registro é preservada em [`Keymap::commands`], o que torna a
/// resolução de empates e a listagem determinísticas.
#[derive(Clone, Debug, Default)]
pub struct Keymap {
    commands: Vec<CommandDef>,
    index: HashMap<ActionId, usize>,
}

impl Keymap {
    /// Cria um keymap vazio.
    pub fn new() -> Self {
        Self::default()
    }

    /// Constrói um keymap a partir de comandos, falhando em identificadores duplicados.
    pub fn from_commands<I>(commands: I) -> Result<Self, KeymapError>
    where
        I: IntoIterator<Item = CommandDef>,
    {
        let mut keymap = Self::new();
        for command in commands {
            keymap.register(command)?;
        }
        Ok(keymap)
    }

    /// Registra um comando; falha se o `id` já existir.
    pub fn register(&mut self, command: CommandDef) -> Result<(), KeymapError> {
        if self.index.contains_key(&command.id) {
            return Err(KeymapError::DuplicateCommand(command.id));
        }
        let position = self.commands.len();
        self.index.insert(command.id.clone(), position);
        self.commands.push(command);
        Ok(())
    }

    /// Altera o atalho de um comando registrado.
    pub fn rebind(&mut self, id: &ActionId, shortcut: Option<KeyChord>) -> Result<(), KeymapError> {
        let position = *self
            .index
            .get(id)
            .ok_or_else(|| KeymapError::UnknownCommand(id.clone()))?;
        if let Some(command) = self.commands.get_mut(position) {
            command.shortcut = shortcut;
            Ok(())
        } else {
            Err(KeymapError::UnknownCommand(id.clone()))
        }
    }

    /// Habilita ou desabilita um comando registrado.
    pub fn set_enabled(&mut self, id: &ActionId, enabled: bool) -> Result<(), KeymapError> {
        let position = *self
            .index
            .get(id)
            .ok_or_else(|| KeymapError::UnknownCommand(id.clone()))?;
        if let Some(command) = self.commands.get_mut(position) {
            command.enabled = enabled;
            Ok(())
        } else {
            Err(KeymapError::UnknownCommand(id.clone()))
        }
    }

    /// Busca um comando pelo identificador.
    pub fn get(&self, id: &ActionId) -> Option<&CommandDef> {
        self.index
            .get(id)
            .and_then(|position| self.commands.get(*position))
    }

    /// Todos os comandos na ordem de registro.
    pub fn commands(&self) -> &[CommandDef] {
        &self.commands
    }

    /// Quantidade de comandos registrados.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// `true` se não há comandos registrados.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Comandos pertencentes a um escopo, na ordem de registro.
    pub fn commands_in_scope(&self, scope: Scope) -> impl Iterator<Item = &CommandDef> + '_ {
        self.commands.iter().filter(move |c| c.scope == scope)
    }

    /// Resolve a combinação para o comando habilitado de maior prioridade.
    ///
    /// `active_scopes` é uma pilha em ordem crescente de prioridade: o último
    /// escopo vence. Dentro de um mesmo escopo, se houver mais de um comando
    /// habilitado com a mesma combinação (situação reportada por
    /// [`Keymap::conflicts`]), vence o primeiro registrado.
    pub fn resolve(&self, chord: &KeyChord, active_scopes: &[Scope]) -> Option<&CommandDef> {
        for scope in active_scopes.iter().rev() {
            let found = self.commands.iter().find(|command| {
                command.enabled
                    && command.scope == *scope
                    && command.shortcut.as_ref() == Some(chord)
            });
            if let Some(command) = found {
                return Some(command);
            }
        }
        None
    }

    /// Lista todos os conflitos entre comandos habilitados no mesmo escopo.
    ///
    /// Comandos desabilitados são ignorados. O resultado é ordenado por
    /// `(escopo, combinação)` e cada grupo lista os comandos na ordem de
    /// registro. Dois comandos em escopos diferentes (por exemplo `Board` e
    /// `Schematic`) não são considerados conflito, pois não ficam ativos ao
    /// mesmo tempo; a prioridade entre escopos é tratada em [`Keymap::resolve`].
    pub fn conflicts(&self) -> Vec<ShortcutConflict> {
        let mut grouped: BTreeMap<(Scope, KeyChord), Vec<ActionId>> = BTreeMap::new();
        for command in &self.commands {
            if !command.enabled {
                continue;
            }
            if let Some(chord) = &command.shortcut {
                grouped
                    .entry((command.scope, chord.clone()))
                    .or_default()
                    .push(command.id.clone());
            }
        }
        grouped
            .into_iter()
            .filter(|(_, ids)| ids.len() > 1)
            .map(|((scope, chord), commands)| ShortcutConflict {
                scope,
                chord,
                commands,
            })
            .collect()
    }

    /// `true` se existir algum conflito no keymap.
    pub fn has_conflicts(&self) -> bool {
        !self.conflicts().is_empty()
    }
}

/// Retorna a lista padrão de comandos EDA do Techne.
///
/// Inclui arquivo (abrir, salvar `.teda`, importar, exportar), edição
/// (desfazer/refazer), troca entre as seis visões (Board, Schematic, 3D, Gerber,
/// Footprint, Symbol), zoom fit/in/out, grade, camadas, paleta de comandos,
/// renderização PNG, DRC, ERC e comandos específicos de placa e esquemático.
///
/// Os atalhos usam `Mod` (Command no macOS, Ctrl fora) e não geram conflitos
/// dentro de um mesmo escopo. Os prefixos de paleta `board:`, `sch:`, `layer:`,
/// `check:`, `view:`, `teda:` e `render:` aparecem nos identificadores e/ou nas
/// palavras-chave.
pub fn default_eda_commands() -> Vec<CommandDef> {
    use Scope::*;

    // Atalhos parseados com Mod = Meta (macOS) apenas para construir; como
    // `Mod` já foi resolvido para o modificador da plataforma atual, o mesmo
    // comando funciona em qualquer sistema. Usamos `parse_for_platform` com a
    // plataforma atual para que o atalho seja normalizado como `Mod` do host.
    let chord = |text: &str| KeyChord::parse(text);

    let mut commands = Vec::new();

    // --- Arquivo e edição (Global) ---
    if let Ok(c) = chord("Mod+O") {
        commands.push(
            CommandDef::new("teda:file.open", "Abrir projeto", Global)
                .with_description("Abrir um projeto ou arquivo existente")
                .with_shortcut(c)
                .with_keywords(["abrir", "open", "file", "arquivo", "teda:open"]),
        );
    }
    if let Ok(c) = chord("Mod+S") {
        commands.push(
            CommandDef::new("teda:file.save", "Salvar .teda", Global)
                .with_description("Salvar o projeto no formato .teda")
                .with_shortcut(c)
                .with_keywords(["salvar", "save", "teda:save", "projeto", "arquivo"]),
        );
    }
    if let Ok(c) = chord("Mod+Shift+S") {
        commands.push(
            CommandDef::new("teda:file.save-as", "Salvar como…", Global)
                .with_description("Salvar uma cópia do projeto .teda com outro nome")
                .with_shortcut(c)
                .with_keywords(["salvar como", "save as", "teda:save-as", "cópia", "copia"]),
        );
    }
    if let Ok(c) = chord("Mod+I") {
        commands.push(
            CommandDef::new("teda:file.import", "Importar…", Global)
                .with_description("Importar KiCad, Gerber ou outros formatos para o projeto")
                .with_shortcut(c)
                .with_keywords(["importar", "import", "kicad", "gerber", "teda:import"]),
        );
    }
    if let Ok(c) = chord("Mod+E") {
        commands.push(
            CommandDef::new("teda:file.export", "Exportar…", Global)
                .with_description("Exportar o projeto para outro formato")
                .with_shortcut(c)
                .with_keywords(["exportar", "export", "teda:export"]),
        );
    }
    if let Ok(c) = chord("Mod+Z") {
        commands.push(
            CommandDef::new("edit:undo", "Desfazer", Global)
                .with_description("Desfazer a última edição")
                .with_shortcut(c)
                .with_keywords(["undo", "desfazer", "editar", "edit"]),
        );
    }
    if let Ok(c) = chord("Mod+Shift+Z") {
        commands.push(
            CommandDef::new("edit:redo", "Refazer", Global)
                .with_description("Refazer a última edição desfeita")
                .with_shortcut(c)
                .with_keywords(["redo", "refazer", "editar", "edit"]),
        );
    }

    // --- Seis visões ---
    let views: [(&str, &str, &str, &str, &[&str]); 6] = [
        (
            "view:board",
            "Visão Board (placa)",
            "Alternar para a visão de placa PCB",
            "Mod+1",
            &["board", "placa", "pcb", "view:board"],
        ),
        (
            "view:schematic",
            "Visão Schematic (esquemático)",
            "Alternar para a visão de esquemático",
            "Mod+2",
            &[
                "schematic",
                "esquemático",
                "esquematico",
                "sch",
                "view:schematic",
            ],
        ),
        (
            "view:three-d",
            "Visão 3D",
            "Alternar para a visão 3D da placa",
            "Mod+3",
            &["3d", "three-d", "three_d", "view:3d", "modelo"],
        ),
        (
            "view:gerber",
            "Visão Gerber",
            "Alternar para a visão de arquivos Gerber",
            "Mod+4",
            &["gerber", "fabricação", "fabricacao", "view:gerber"],
        ),
        (
            "view:footprint",
            "Visão Footprint (pegada)",
            "Alternar para o editor de pegadas",
            "Mod+5",
            &["footprint", "pegada", "view:footprint"],
        ),
        (
            "view:symbol",
            "Visão Symbol (símbolo)",
            "Alternar para o editor de símbolos",
            "Mod+6",
            &["symbol", "símbolo", "simbolo", "view:symbol"],
        ),
    ];
    for (id, label, description, shortcut, keywords) in views {
        if let Ok(c) = chord(shortcut) {
            commands.push(
                CommandDef::new(id, label, Global)
                    .with_description(description)
                    .with_shortcut(c)
                    .with_keywords(keywords.iter().map(|k| k.to_string())),
            );
        }
    }

    // --- Visualização e zoom ---
    if let Ok(c) = chord("Mod+0") {
        commands.push(
            CommandDef::new("view:zoom-fit", "Ajustar zoom (fit)", Global)
                .with_description("Enquadrar todo o conteúdo na área visível")
                .with_shortcut(c)
                .with_keywords(["zoom fit", "fit", "enquadrar", "ajustar", "view:zoom-fit"]),
        );
    }
    if let Ok(c) = chord("Mod+=") {
        commands.push(
            CommandDef::new("view:zoom-in", "Aumentar zoom", Global)
                .with_description("Aumentar o zoom da interface ou do canvas")
                .with_shortcut(c)
                .with_keywords(["zoom in", "aumentar zoom", "mais", "plus", "view:zoom-in"]),
        );
    }
    if let Ok(c) = chord("Mod+-") {
        commands.push(
            CommandDef::new("view:zoom-out", "Diminuir zoom", Global)
                .with_description("Diminuir o zoom da interface ou do canvas")
                .with_shortcut(c)
                .with_keywords([
                    "zoom out",
                    "diminuir zoom",
                    "menos",
                    "minus",
                    "view:zoom-out",
                ]),
        );
    }
    if let Ok(c) = chord("Mod+K") {
        commands.push(
            CommandDef::new("view:palette", "Abrir paleta de comandos", Global)
                .with_description("Buscar e executar comandos por nome ou prefixo")
                .with_shortcut(c)
                .with_keywords([
                    "command palette",
                    "paleta",
                    "comandos",
                    "buscar",
                    "view:palette",
                    "palette",
                ]),
        );
    }
    if let Ok(c) = chord("Mod+G") {
        commands.push(
            CommandDef::new("view:toggle-grid", "Alternar grade", Global)
                .with_description("Mostrar ou ocultar a grade do canvas")
                .with_shortcut(c)
                .with_keywords([
                    "grid",
                    "grade",
                    "toggle grid",
                    "view:grid",
                    "view:toggle-grid",
                ]),
        );
    }
    if let Ok(c) = chord("Mod+Shift+T") {
        commands.push(
            CommandDef::new("view:cycle-theme", "Alternar tema", Global)
                .with_description("Ciclar entre tema claro, escuro e alto contraste")
                .with_shortcut(c)
                .with_keywords([
                    "tema",
                    "theme",
                    "claro",
                    "escuro",
                    "alto contraste",
                    "view:theme",
                ]),
        );
    }
    if let Ok(c) = chord("Mod+Shift+L") {
        commands.push(
            CommandDef::new(
                "layer:toggle-visibility",
                "Alternar visibilidade das camadas",
                Global,
            )
            .with_description("Mostrar ou ocultar as camadas da visão ativa")
            .with_shortcut(c)
            .with_keywords([
                "layer",
                "camada",
                "camadas",
                "layers",
                "layer:toggle",
                "layer:visibility",
            ]),
        );
    }
    if let Ok(c) = chord("Mod+Shift+R") {
        commands.push(
            CommandDef::new("render:png", "Renderizar PNG", Global)
                .with_description("Renderizar a visão atual para uma imagem PNG")
                .with_shortcut(c)
                .with_keywords(["render", "png", "imagem", "exportar png", "render:png"]),
        );
    }

    // --- Placa (Board) ---
    if let Ok(c) = chord("Mod+Shift+D") {
        commands.push(
            CommandDef::new("check:drc-run", "Executar DRC", Board)
                .with_description("Rodar a verificação de regras de design na placa")
                .with_shortcut(c)
                .with_keywords([
                    "drc",
                    "regras de design",
                    "regras",
                    "verificação",
                    "verificacao",
                    "check:drc",
                    "board:drc",
                ]),
        );
    }
    if let Ok(c) = chord("Mod+A") {
        commands.push(
            CommandDef::new("board:select-all", "Selecionar tudo (placa)", Board)
                .with_description("Selecionar todos os objetos da placa")
                .with_shortcut(c)
                .with_keywords(["selecionar tudo", "select all", "board:select"]),
        );
    }
    if let Ok(c) = chord("Delete") {
        commands.push(
            CommandDef::new("board:delete-selected", "Excluir seleção (placa)", Board)
                .with_description("Remover os objetos selecionados da placa")
                .with_shortcut(c)
                .with_keywords(["excluir", "apagar", "delete", "remover", "board:delete"]),
        );
    }
    if let Ok(c) = chord("R") {
        commands.push(
            CommandDef::new("board:rotate", "Girar objeto", Board)
                .with_description("Girar a seleção em 90°")
                .with_shortcut(c)
                .with_keywords(["girar", "rotate", "90", "board:rotate"]),
        );
    }
    if let Ok(c) = chord("F") {
        commands.push(
            CommandDef::new("board:flip", "Inverter lado (flip)", Board)
                .with_description("Inverter o componente ou objeto para a outra face")
                .with_shortcut(c)
                .with_keywords(["flip", "inverter", "face", "board:flip"]),
        );
    }
    if let Ok(c) = chord("X") {
        commands.push(
            CommandDef::new("board:add-track", "Adicionar trilha", Board)
                .with_description("Iniciar o roteamento de uma trilha")
                .with_shortcut(c)
                .with_keywords(["trilha", "track", "rota", "rotear", "board:track"]),
        );
    }
    if let Ok(c) = chord("V") {
        commands.push(
            CommandDef::new("board:add-via", "Adicionar via", Board)
                .with_description("Inserir uma via de transição entre camadas")
                .with_shortcut(c)
                .with_keywords(["via", "furo", "transição", "transicao", "board:via"]),
        );
    }
    if let Ok(c) = chord("B") {
        commands.push(
            CommandDef::new("board:zone-fill", "Preencher zonas", Board)
                .with_description("Preencher todas as zonas de cobre da placa")
                .with_shortcut(c)
                .with_keywords(["zona", "zone", "fill", "cobre", "board:zone"]),
        );
    }

    // --- Esquemático (Schematic) ---
    if let Ok(c) = chord("Mod+Shift+E") {
        commands.push(
            CommandDef::new("check:erc-run", "Executar ERC", Schematic)
                .with_description("Rodar a verificação de regras elétricas no esquemático")
                .with_shortcut(c)
                .with_keywords([
                    "erc",
                    "regras elétricas",
                    "regras eletricas",
                    "elétrico",
                    "verificação",
                    "verificacao",
                    "check:erc",
                    "sch:erc",
                ]),
        );
    }
    if let Ok(c) = chord("Mod+A") {
        commands.push(
            CommandDef::new("sch:select-all", "Selecionar tudo (esquemático)", Schematic)
                .with_description("Selecionar todos os objetos do esquemático")
                .with_shortcut(c)
                .with_keywords(["selecionar tudo", "select all", "sch:select"]),
        );
    }
    if let Ok(c) = chord("Delete") {
        commands.push(
            CommandDef::new(
                "sch:delete-selected",
                "Excluir seleção (esquemático)",
                Schematic,
            )
            .with_description("Remover os objetos selecionados do esquemático")
            .with_shortcut(c)
            .with_keywords(["excluir", "apagar", "delete", "remover", "sch:delete"]),
        );
    }
    if let Ok(c) = chord("P") {
        commands.push(
            CommandDef::new("sch:place-symbol", "Colocar símbolo", Schematic)
                .with_description("Inserir um símbolo no esquemático")
                .with_shortcut(c)
                .with_keywords(["símbolo", "simbolo", "symbol", "place", "sch:symbol"]),
        );
    }
    if let Ok(c) = chord("W") {
        commands.push(
            CommandDef::new("sch:place-wire", "Desenhar fio", Schematic)
                .with_description("Iniciar a conexão elétrica entre pinos")
                .with_shortcut(c)
                .with_keywords(["fio", "wire", "conectar", "sch:wire"]),
        );
    }
    if let Ok(c) = chord("L") {
        commands.push(
            CommandDef::new("sch:place-label", "Colocar rótulo de rede", Schematic)
                .with_description("Adicionar um rótulo de rede ao esquemático")
                .with_shortcut(c)
                .with_keywords(["rótulo", "rotulo", "label", "rede", "net", "sch:label"]),
        );
    }
    if let Ok(c) = chord("N") {
        commands.push(
            CommandDef::new("sch:place-netclass", "Adicionar classe de rede", Schematic)
                .with_description("Inserir uma diretiva de classe de rede")
                .with_shortcut(c)
                .with_keywords(["netclass", "classe", "diretiva", "sch:netclass"]),
        );
    }

    // --- Paleta de comandos (CommandPalette) ---
    if let Ok(c) = chord("Down") {
        commands.push(
            CommandDef::new("palette:next", "Próximo resultado", CommandPalette)
                .with_description("Selecionar o próximo resultado da paleta")
                .with_shortcut(c)
                .with_keywords(["palette:next", "próximo", "proximo", "down"]),
        );
    }
    if let Ok(c) = chord("Up") {
        commands.push(
            CommandDef::new("palette:previous", "Resultado anterior", CommandPalette)
                .with_description("Selecionar o resultado anterior da paleta")
                .with_shortcut(c)
                .with_keywords(["palette:previous", "anterior", "up"]),
        );
    }
    if let Ok(c) = chord("Enter") {
        commands.push(
            CommandDef::new(
                "palette:run-selected",
                "Executar comando selecionado",
                CommandPalette,
            )
            .with_description("Executar o comando destacado na paleta")
            .with_shortcut(c)
            .with_keywords(["palette:run", "executar", "enter"]),
        );
    }
    if let Ok(c) = chord("Escape") {
        commands.push(
            CommandDef::new("palette:close", "Fechar paleta", CommandPalette)
                .with_description("Fechar a paleta de comandos")
                .with_shortcut(c)
                .with_keywords(["palette:close", "fechar", "escape"]),
        );
    }

    commands
}

/// Constrói o [`Keymap`] padrão com [`default_eda_commands`].
pub fn default_eda_keymap() -> Result<Keymap, KeymapError> {
    Keymap::from_commands(default_eda_commands())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn must_parse(input: &str) -> KeyChord {
        KeyChord::parse_for_platform(input, true).expect("parse válido")
    }

    #[test]
    fn parse_normalizes_modifiers_and_key() {
        let chord = KeyChord::parse_for_platform("Mod+Alt+C", true).expect("parse");
        assert_eq!(chord.key, "C");
        assert_eq!(
            chord.modifiers,
            Modifiers {
                ctrl: false,
                alt: true,
                shift: false,
                meta: true
            }
        );
        // Ordem canônica: shift + mod + c é equivalente a mod+shift+c.
        assert_eq!(
            KeyChord::parse_for_platform("shift+mod+c", true).expect("parse"),
            KeyChord::parse_for_platform("Mod+Shift+C", true).expect("parse")
        );

        // Mod fora do macOS vira Ctrl.
        let non_mac = KeyChord::parse_for_platform("mod+alt+c", false).expect("parse");
        assert_eq!(
            non_mac.modifiers,
            Modifiers {
                ctrl: true,
                alt: true,
                shift: false,
                meta: false
            }
        );

        // Aliases: Option -> Alt, Cmd/Command -> Meta, Control -> Ctrl.
        let aliases =
            KeyChord::parse_for_platform("Option+Command+Control+Shift+A", true).expect("parse");
        assert_eq!(
            aliases.modifiers,
            Modifiers {
                ctrl: true,
                alt: true,
                shift: true,
                meta: true
            }
        );
        assert_eq!(
            KeyChord::parse_for_platform("opt+cmd+ctrl+win+z", false)
                .expect("parse")
                .modifiers,
            Modifiers {
                ctrl: true,
                alt: true,
                shift: false,
                meta: true
            }
        );

        // Teclas nomeadas e de um caractere.
        assert_eq!(must_parse("Esc").key, "Escape");
        assert_eq!(must_parse("return").key, "Enter");
        assert_eq!(must_parse("arrowleft").key, "Left");
        assert_eq!(must_parse("pgdn").key, "PageDown");
        assert_eq!(must_parse("f5").key, "F5");
        assert_eq!(must_parse("space").key, "Space");
        assert_eq!(must_parse("del").key, "Delete");
        assert_eq!(must_parse("Ctrl++").key, "+");
        assert_eq!(must_parse("Ctrl+Plus").key, "+");
        assert_eq!(must_parse("+").key, "+");
        assert_eq!(must_parse("Shift+1").key, "1");
        assert_eq!(must_parse("ç").key, "Ç");
    }

    #[test]
    fn parse_rejects_invalid_chords() {
        assert_eq!(
            KeyChord::parse_for_platform("", true),
            Err(KeyChordParseError::Empty)
        );
        assert_eq!(
            KeyChord::parse_for_platform("   ", true),
            Err(KeyChordParseError::Empty)
        );
        assert_eq!(
            KeyChord::parse_for_platform("Ctrl+", true),
            Err(KeyChordParseError::MissingKey)
        );
        assert_eq!(
            KeyChord::parse_for_platform("Ctrl++A", true),
            Err(KeyChordParseError::EmptyModifier)
        );
        assert_eq!(
            KeyChord::parse_for_platform("Hyper+C", true),
            Err(KeyChordParseError::UnknownModifier("Hyper".into()))
        );
        assert_eq!(
            KeyChord::parse_for_platform("Ctrl+Bogus", true),
            Err(KeyChordParseError::UnknownKey("Bogus".into()))
        );
        assert_eq!(
            KeyChord::parse_for_platform("A+B", true),
            Err(KeyChordParseError::UnknownModifier("A".into()))
        );
        // Mensagens de erro úteis.
        assert!(KeyChordParseError::Empty.to_string().contains("vazia"));
        assert!(KeyChordParseError::UnknownModifier("X".into())
            .to_string()
            .contains('X'));
    }

    #[test]
    fn display_is_deterministic_on_mac_and_elsewhere() {
        let mac_chord = KeyChord::parse_for_platform("Mod+Alt+Shift+C", true).expect("parse");
        assert_eq!(mac_chord.display(true), "⌥⇧⌘C");
        assert_eq!(mac_chord.display(false), "Alt+Shift+Meta+C");

        let chord = KeyChord::parse_for_platform("Mod+Alt+C", true).expect("parse");
        assert_eq!(chord.display(true), "⌥⌘C");
        assert_eq!(chord.display(false), "Alt+Meta+C");

        let non_mac = KeyChord::parse_for_platform("Mod+Alt+C", false).expect("parse");
        assert_eq!(non_mac.display(false), "Ctrl+Alt+C");
        assert_eq!(non_mac.display(true), "⌃⌥C");

        let plain = KeyChord::parse_for_platform("F5", true).expect("parse");
        assert_eq!(plain.display(true), "F5");
        assert_eq!(plain.display(false), "F5");

        let all = KeyChord::parse_for_platform("Ctrl+Alt+Shift+Meta+K", false).expect("parse");
        assert_eq!(all.display(false), "Ctrl+Alt+Shift+Meta+K");
        assert_eq!(all.display(true), "⌃⌥⇧⌘K");

        // Roundtrip pela exibição não-mac.
        let reparsed = KeyChord::parse_for_platform(&all.display(false), false).expect("roundtrip");
        assert_eq!(reparsed, all);

        // Hash/eq canônicos.
        use std::collections::HashSet;
        let mut set = HashSet::new();
        set.insert(KeyChord::parse_for_platform("Ctrl+Shift+C", false).expect("parse"));
        assert!(
            set.contains(&KeyChord::parse_for_platform("shift+control+c", false).expect("parse"))
        );
        assert!(!set.contains(&KeyChord::parse_for_platform("Ctrl+C", false).expect("parse")));

        // Display do KeyChord usa a plataforma atual sem entrar em pânico.
        let platform = all.display_current();
        assert!(!platform.is_empty());
        assert_eq!(format!("{all}"), platform);

        assert!(KeyChord::new(Modifiers::CTRL, "esc").key == "Escape");
        assert_eq!(Modifiers::NONE.bits(), 0);
        assert_eq!(Modifiers::CTRL.bits(), 1);
        assert_eq!(Modifiers::NONE.with_meta(true).with_shift(true).bits(), 12);
        assert!(Modifiers::NONE.is_empty());
    }

    #[test]
    fn scope_names_parse_and_serialize() {
        for scope in Scope::ALL {
            let json = serde_json::to_string(&scope).expect("serializa");
            let back: Scope = serde_json::from_str(&json).expect("desserializa");
            assert_eq!(back, scope);
            assert_eq!(scope.as_str().parse::<Scope>(), Ok(scope));
        }
        assert_eq!("pcb".parse::<Scope>(), Ok(Scope::Board));
        assert_eq!("sch".parse::<Scope>(), Ok(Scope::Schematic));
        assert_eq!("palette".parse::<Scope>(), Ok(Scope::CommandPalette));
        assert!("nope".parse::<Scope>().is_err());
        assert_eq!(Scope::Board.palette_prefix(), Some("board"));
        assert_eq!(Scope::Schematic.palette_prefix(), Some("sch"));
        assert_eq!(Scope::Board.to_string(), "board");
    }

    #[test]
    fn keymap_rejects_duplicate_ids_and_unknown_updates() {
        let mut keymap = Keymap::new();
        assert!(keymap.is_empty());
        keymap
            .register(
                CommandDef::new("a", "A", Scope::Global)
                    .with_shortcut(KeyChord::parse_for_platform("Ctrl+A", false).expect("parse")),
            )
            .expect("primeiro registro");
        let duplicate = keymap.register(CommandDef::new("a", "Outro", Scope::Global));
        assert_eq!(
            duplicate,
            Err(KeymapError::DuplicateCommand(ActionId::new("a")))
        );
        assert_eq!(keymap.len(), 1);
        assert!(!keymap.is_empty());
        assert!(keymap.get(&ActionId::new("a")).is_some());
        assert!(keymap.get(&ActionId::new("missing")).is_none());

        let err = keymap
            .rebind(&ActionId::new("missing"), None)
            .expect_err("desconhecido");
        assert_eq!(err, KeymapError::UnknownCommand(ActionId::new("missing")));
        assert!(err.to_string().contains("missing"));
        assert!(keymap
            .set_enabled(&ActionId::new("missing"), false)
            .is_err());

        keymap
            .set_enabled(&ActionId::new("a"), false)
            .expect("desabilita");
        assert!(!keymap.get(&ActionId::new("a")).expect("existe").enabled);
        keymap
            .rebind(&ActionId::new("a"), None)
            .expect("remove atalho");
        assert!(keymap
            .get(&ActionId::new("a"))
            .expect("existe")
            .shortcut
            .is_none());

        let built = Keymap::from_commands([
            CommandDef::new("x", "X", Scope::Global),
            CommandDef::new("x", "Y", Scope::Global),
        ]);
        assert!(matches!(built, Err(KeymapError::DuplicateCommand(_))));
    }

    #[test]
    fn resolve_uses_scope_stack_priority_and_enabled_flag() {
        let chord = KeyChord::parse_for_platform("Ctrl+K", false).expect("parse");
        let other = KeyChord::parse_for_platform("Ctrl+J", false).expect("parse");
        let global = CommandDef::new("global", "G", Scope::Global).with_shortcut(chord.clone());
        let board = CommandDef::new("board", "B", Scope::Board).with_shortcut(chord.clone());
        let palette =
            CommandDef::new("palette", "P", Scope::CommandPalette).with_shortcut(chord.clone());
        let schematic =
            CommandDef::new("schematic", "S", Scope::Schematic).with_shortcut(other.clone());
        let mut keymap =
            Keymap::from_commands([global, board, palette, schematic]).expect("keymap válido");

        let id = |keymap: &Keymap, scopes: &[Scope]| {
            keymap.resolve(&chord, scopes).map(|c| c.id.clone())
        };
        assert_eq!(id(&keymap, &[Scope::Global]), Some(ActionId::new("global")));
        assert_eq!(
            id(&keymap, &[Scope::Global, Scope::Board]),
            Some(ActionId::new("board"))
        );
        assert_eq!(
            id(
                &keymap,
                &[Scope::Global, Scope::Board, Scope::CommandPalette]
            ),
            Some(ActionId::new("palette"))
        );
        // Board sem Global não herda comandos globais.
        assert_eq!(id(&keymap, &[Scope::Board]), Some(ActionId::new("board")));
        assert_eq!(id(&keymap, &[Scope::Schematic]), None);
        assert_eq!(id(&keymap, &[]), None);
        assert!(keymap
            .resolve(&other, &[Scope::Global, Scope::Schematic])
            .is_some());
        assert!(keymap
            .resolve(&other, &[Scope::Global, Scope::Board])
            .is_none());

        // Ordem da pilha importa: o último escopo é o de maior prioridade.
        assert_eq!(
            id(&keymap, &[Scope::Board, Scope::Global]),
            Some(ActionId::new("global"))
        );

        // Desabilitado é ignorado, revelando o próximo da pilha.
        keymap
            .set_enabled(&ActionId::new("palette"), false)
            .expect("desabilita");
        assert_eq!(
            id(
                &keymap,
                &[Scope::Global, Scope::Board, Scope::CommandPalette]
            ),
            Some(ActionId::new("board"))
        );
        keymap
            .set_enabled(&ActionId::new("board"), false)
            .expect("desabilita");
        assert_eq!(
            id(
                &keymap,
                &[Scope::Global, Scope::Board, Scope::CommandPalette]
            ),
            Some(ActionId::new("global"))
        );

        // Rebinding troca o atalho resolvido.
        keymap
            .set_enabled(&ActionId::new("palette"), true)
            .expect("habilita");
        let new_chord = KeyChord::parse_for_platform("Ctrl+P", false).expect("parse");
        keymap
            .rebind(&ActionId::new("palette"), Some(new_chord.clone()))
            .expect("rebind");
        assert_eq!(
            keymap
                .resolve(&new_chord, &[Scope::Global, Scope::CommandPalette])
                .map(|c| c.id.clone()),
            Some(ActionId::new("palette"))
        );
        assert!(keymap
            .resolve(&chord, &[Scope::Global, Scope::CommandPalette])
            .is_some());
    }

    #[test]
    fn conflicts_detects_same_scope_enabled_shortcuts_only() {
        let ctrl_k = KeyChord::parse_for_platform("Ctrl+K", false).expect("parse");
        let ctrl_j = KeyChord::parse_for_platform("Ctrl+J", false).expect("parse");
        let commands = vec![
            CommandDef::new("a", "A", Scope::Global).with_shortcut(ctrl_k.clone()),
            CommandDef::new("b", "B", Scope::Global).with_shortcut(ctrl_k.clone()),
            CommandDef::new("c", "C", Scope::Global).with_shortcut(ctrl_k.clone()),
            CommandDef::new("d", "D", Scope::Board).with_shortcut(ctrl_k.clone()),
            CommandDef::new("disabled", "Disabled", Scope::Global).with_shortcut(ctrl_k.clone()),
            CommandDef::new("e", "E", Scope::Global).with_shortcut(ctrl_j.clone()),
        ];
        let mut keymap = Keymap::from_commands(commands).expect("keymap");
        keymap
            .set_enabled(&ActionId::new("disabled"), false)
            .expect("desabilita");

        let conflicts = keymap.conflicts();
        assert!(keymap.has_conflicts());
        assert_eq!(conflicts.len(), 1);
        let conflict = &conflicts[0];
        assert_eq!(conflict.scope, Scope::Global);
        assert_eq!(conflict.chord, ctrl_k);
        assert_eq!(
            conflict.commands,
            vec![ActionId::new("a"), ActionId::new("b"), ActionId::new("c")]
        );
        assert!(conflict.to_string().contains("global"));
        assert!(conflict.to_string().contains('a'));

        // Escopos diferentes não conflitam entre si.
        let mut separate = Keymap::new();
        separate
            .register(CommandDef::new("a", "A", Scope::Board).with_shortcut(ctrl_k.clone()))
            .expect("registra");
        separate
            .register(CommandDef::new("b", "B", Scope::Schematic).with_shortcut(ctrl_k))
            .expect("registra");
        assert!(separate.conflicts().is_empty());
        assert!(!separate.has_conflicts());
    }

    #[test]
    fn default_eda_commands_cover_required_features_without_conflicts() {
        let commands = default_eda_commands();
        assert!(commands.len() >= 35, "apenas {} comandos", commands.len());

        // Sem ids duplicados.
        let mut seen = std::collections::HashSet::new();
        for command in &commands {
            assert!(
                seen.insert(command.id.clone()),
                "id duplicado: {}",
                command.id
            );
            assert!(!command.label.is_empty());
            assert!(
                !command.description.is_empty(),
                "sem descrição: {}",
                command.id
            );
            assert!(command.enabled);
            if let Some(chord) = &command.shortcut {
                assert!(!chord.key.is_empty());
                assert!(!chord.display(false).is_empty());
                assert!(!chord.display(true).is_empty());
            }
        }

        let keymap = default_eda_keymap().expect("keymap padrão");
        assert_eq!(keymap.len(), commands.len());
        assert!(
            keymap.conflicts().is_empty(),
            "conflitos: {:?}",
            keymap.conflicts()
        );

        let find = |id: &str| {
            keymap
                .get(&ActionId::new(id))
                .unwrap_or_else(|| panic!("falta {id}"))
        };
        for required in [
            "teda:file.open",
            "teda:file.save",
            "teda:file.save-as",
            "teda:file.import",
            "teda:file.export",
            "edit:undo",
            "edit:redo",
            "view:board",
            "view:schematic",
            "view:three-d",
            "view:gerber",
            "view:footprint",
            "view:symbol",
            "view:zoom-fit",
            "view:zoom-in",
            "view:zoom-out",
            "view:toggle-grid",
            "view:palette",
            "layer:toggle-visibility",
            "check:drc-run",
            "check:erc-run",
            "render:png",
        ] {
            assert!(find(required).shortcut.is_some(), "{required} sem atalho");
        }
        assert_eq!(find("check:drc-run").scope, Scope::Board);
        assert_eq!(find("check:erc-run").scope, Scope::Schematic);
        assert_eq!(find("render:png").scope, Scope::Global);
        assert!(find("teda:file.save").label.contains(".teda"));

        // Prefixos de paleta cobertos nos ids/keywords.
        let prefixes = [
            "board:", "sch:", "layer:", "check:", "view:", "teda:", "render:",
        ];
        for prefix in prefixes {
            let covered = commands.iter().any(|c| {
                c.id.as_str().starts_with(prefix)
                    || c.keywords.iter().any(|k| k.starts_with(prefix))
            });
            assert!(covered, "prefixo sem comando: {prefix}");
        }

        // Resolução por pilha: no Board, o DRC responde; no Schematic, o ERC.
        let drc_chord = KeyChord::parse_for_platform("Mod+Shift+D", true).expect("parse");
        let resolved = keymap
            .resolve(&drc_chord, &[Scope::Global, Scope::Board])
            .expect("DRC resolve no Board");
        assert_eq!(resolved.id, ActionId::new("check:drc-run"));
        assert!(keymap
            .resolve(&drc_chord, &[Scope::Global, Scope::Schematic])
            .is_none());

        let erc_chord = KeyChord::parse_for_platform("Mod+Shift+E", true).expect("parse");
        let resolved = keymap
            .resolve(&erc_chord, &[Scope::Global, Scope::Schematic])
            .expect("ERC resolve no Schematic");
        assert_eq!(resolved.id, ActionId::new("check:erc-run"));

        // Paleta no topo da pilha captura Escape/Enter.
        let escape = must_parse("Escape");
        let resolved = keymap
            .resolve(
                &escape,
                &[Scope::Global, Scope::Board, Scope::CommandPalette],
            )
            .expect("fecha paleta");
        assert_eq!(resolved.id, ActionId::new("palette:close"));

        // Atalho de salvar usa o Mod correto da plataforma.
        let save = KeyChord::parse("Mod+S").expect("parse");
        let resolved = keymap
            .resolve(&save, &[Scope::Global])
            .expect("salvar resolve");
        assert_eq!(resolved.id, ActionId::new("teda:file.save"));
        if cfg!(target_os = "macos") {
            assert_eq!(save.display(true), "⌘S");
        } else {
            assert_eq!(save.display(false), "Ctrl+S");
        }
    }

    #[test]
    fn command_builder_and_command_def_json() {
        let chord = KeyChord::parse_for_platform("Ctrl+G", false).expect("parse");
        let command = CommandDef::new("demo:go", "Ir", Scope::Global)
            .with_description("Descrição")
            .with_shortcut(chord.clone())
            .with_keywords(["um", "dois"])
            .with_keyword("três")
            .disabled();
        assert!(!command.enabled);
        assert_eq!(command.keywords.len(), 3);
        assert_eq!(command.shortcut, Some(chord));
        assert!(
            !CommandDef::new("x", "X", Scope::Global)
                .with_enabled(false)
                .enabled
        );

        let with_try = CommandDef::new("y", "Y", Scope::Global)
            .try_with_shortcut("Mod+Q")
            .expect("atalho");
        assert!(with_try.shortcut.is_some());
        assert!(CommandDef::new("z", "Z", Scope::Global)
            .try_with_shortcut("Bogus+X")
            .is_err());

        let json = serde_json::to_string(&command).expect("serializa");
        let back: CommandDef = serde_json::from_str(&json).expect("desserializa");
        assert_eq!(back, command);
        assert_eq!(ActionId::from("  teda:x ").as_str(), "teda:x");
        assert_eq!(ActionId::from(String::from("a")).to_string(), "a");
        assert_eq!(ActionId::new("a").as_ref(), "a");
    }
}
