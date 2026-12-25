//! Paleta de comandos com busca fuzzy determinística.
//!
//! [`CommandPalette`] mantém a consulta atual e ranqueia comandos habilitados
//! cujo escopo esteja ativo. A pontuação é inteira (sem ponto flutuante), de
//! modo que o resultado é reprodutível entre execuções e máquinas.
//!
//! # Pontuação
//!
//! Para cada campo (rótulo, id, palavras-chave, descrição) e cada token da
//! consulta, a melhor categoria de match define uma faixa de pontuação:
//!
//! 1. **exato** (`10 000`) — o token é igual ao campo inteiro;
//! 2. **prefixo** (`7 000`) — o campo começa pelo token;
//! 3. **substring** (`4 000`) — o token aparece contiguamente no campo, com
//!    bônus se começar em início de palavra (`+800`) e leve penalidade pela
//!    posição (`-10` por caractere até 30);
//! 4. **subsequência** (`1 500`) — os caracteres aparecem em ordem, com bônus
//!    limitados por inícios de palavra e caracteres consecutivos.
//!
//! Cada campo aplica um peso (rótulo `1.00`, id `0.95`, palavras-chave `0.90`,
//! descrição `0.75`) e uma leve penalidade por tamanho (`-0.25` por caractere,
//! até 80 caracteres). As faixas são largas o bastante para que a ordem
//! exato > prefixo > substring > subsequência valha entre campos diferentes.
//! Consultas com vários tokens exigem que todos casem (E lógico) e somam as
//! pontuações.
//!
//! A comparação ignora maiúsculas/minúsculas e acentos do português (`ç`, `á`,
//! `é`, `í`, `ó`, `ú`, `ã`, `õ`, etc.).
//!
//! # Prefixos
//!
//! Se a consulta contém `:` (por exemplo `board:`, `sch:zoom`, `check:drc`,
//! `teda:file.save`), a parte antes dos dois-pontos é um **namespace**: só
//! participam comandos cujo id comece por `namespace:`, cujo escopo tenha esse
//! prefixo/nome, ou que tenham palavra-chave começando por `namespace:`. O
//! restante (se houver) é buscado normalmente dentro desse subconjunto.
//!
//! Empates de pontuação são resolvidos por rótulo dobrado (ordem alfabética) e
//! depois por id, garantindo ordem total independente da ordem de registro.

use crate::commands::{default_eda_commands, ActionId, CommandDef, KeyChord, Keymap, Scope};

/// Resultado de busca da paleta para um comando.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteHit {
    /// Identificador do comando encontrado.
    pub command_id: ActionId,
    /// Pontuação determinística (maior é melhor).
    pub score: i32,
    /// Rótulo do comando.
    pub label: String,
    /// Atalho já formatado para a plataforma atual, quando houver.
    pub shortcut: Option<String>,
}

/// Paleta de comandos com consulta mutável.
///
/// A paleta é uma visão imutável sobre uma coleção de [`CommandDef`]; para
/// refletir alterações de keymap, construa uma nova paleta com
/// [`CommandPalette::from_keymap`].
#[derive(Clone, Debug, Default)]
pub struct CommandPalette {
    commands: Vec<CommandDef>,
    query: String,
}

impl CommandPalette {
    /// Cria uma paleta a partir de comandos (a ordem de entrada não afeta o
    /// resultado final).
    pub fn new<I>(commands: I) -> Self
    where
        I: IntoIterator<Item = CommandDef>,
    {
        Self {
            commands: commands.into_iter().collect(),
            query: String::new(),
        }
    }

    /// Cria uma paleta copiando os comandos de um keymap.
    pub fn from_keymap(keymap: &Keymap) -> Self {
        Self::new(keymap.commands().iter().cloned())
    }

    /// Cria a paleta com o catálogo padrão de comandos EDA.
    pub fn with_defaults() -> Self {
        Self::new(default_eda_commands())
    }

    /// Define o texto da consulta (substitui o anterior).
    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
    }

    /// Consulta atual.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Limpa a consulta.
    pub fn clear_query(&mut self) {
        self.query.clear();
    }

    /// Comandos disponíveis na paleta, na ordem em que foram fornecidos.
    pub fn commands(&self) -> &[CommandDef] {
        &self.commands
    }

    /// Calcula e retorna os melhores resultados para a consulta atual.
    ///
    /// Apenas comandos habilitados cujo escopo esteja em `active_scopes` são
    /// considerados. `limit` limita a quantidade de itens retornados (`0`
    /// devolve vetor vazio). Com consulta vazia (ou só espaços), todos os
    /// comandos ativos são devolvidos com pontuação `0`, em ordem alfabética de
    /// rótulo/id.
    pub fn results(&self, active_scopes: &[Scope], limit: usize) -> Vec<PaletteHit> {
        if limit == 0 {
            return Vec::new();
        }
        let query = self.query.trim();
        let mut ranked: Vec<(i32, String, PaletteHit)> = Vec::new();
        for command in &self.commands {
            if !command.enabled || !active_scopes.contains(&command.scope) {
                continue;
            }
            let Some(score) = score_command(query, command) else {
                continue;
            };
            let label_key = fold_string(&command.label);
            let hit = PaletteHit {
                command_id: command.id.clone(),
                score,
                label: command.label.clone(),
                shortcut: command.shortcut.as_ref().map(KeyChord::display_current),
            };
            ranked.push((score, label_key, hit));
        }
        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.command_id.cmp(&b.2.command_id))
        });
        ranked.truncate(limit);
        ranked.into_iter().map(|(_, _, hit)| hit).collect()
    }
}

// Faixas de pontuação (inteiras para determinismo).
const SCORE_EXACT: i32 = 10_000;
const SCORE_PREFIX: i32 = 7_000;
const SCORE_SUBSTRING: i32 = 4_000;
const SCORE_SUBSEQUENCE: i32 = 1_500;
const SUBSTRING_WORD_START_BONUS: i32 = 800;
const SUBSTRING_POSITION_PENALTY: i32 = 10;
const SUBSTRING_MAX_POSITION_PENALTY: usize = 30;
const SUBSEQUENCE_WORD_START_BONUS: i32 = 40;
const SUBSEQUENCE_WORD_START_CAP: i32 = 160;
const SUBSEQUENCE_CONSECUTIVE_BONUS: i32 = 12;
const SUBSEQUENCE_CONSECUTIVE_CAP: i32 = 120;
const WEIGHT_LABEL: i32 = 100;
const WEIGHT_ID: i32 = 95;
const WEIGHT_KEYWORD: i32 = 90;
const WEIGHT_DESCRIPTION: i32 = 75;
const LENGTH_PENALTY_CAP: usize = 80;
const NAMESPACE_BASE: i32 = 6_000;
const EXACT_ID_BONUS: i32 = 12_000;

/// Converte uma letra acentuada (maiúscula ou minúscula) para ASCII e minúsculas.
fn fold_char(c: char) -> char {
    let lower = match c.to_lowercase().next() {
        Some(l) => l,
        None => c,
    };
    match lower {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// Dobra maiúsculas/minúsculas e acentos, retornando caracteres.
fn fold(text: &str) -> Vec<char> {
    text.chars().map(fold_char).collect()
}

/// Dobra maiúsculas/minúsculas e acentos, retornando `String`.
fn fold_string(text: &str) -> String {
    text.chars().map(fold_char).collect()
}

fn is_word_start(text: &[char], index: usize) -> bool {
    index == 0 || !text[index - 1].is_alphanumeric()
}

fn find_subslice(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .find(|&start| haystack[start..start + needle.len()] == *needle)
}

/// Pontua um token contra um texto já dobrado.
fn score_text(token: &[char], text: &[char]) -> Option<i32> {
    if token.is_empty() {
        return Some(0);
    }
    if token == text {
        return Some(SCORE_EXACT);
    }
    if text.len() >= token.len() && text[..token.len()] == *token {
        return Some(SCORE_PREFIX);
    }
    if let Some(position) = find_subslice(text, token) {
        let mut score = SCORE_SUBSTRING;
        if is_word_start(text, position) {
            score += SUBSTRING_WORD_START_BONUS;
        }
        let penalty_position = position.min(SUBSTRING_MAX_POSITION_PENALTY) as i32;
        score -= penalty_position * SUBSTRING_POSITION_PENALTY;
        return Some(score);
    }
    // Subsequência gulosa.
    let mut matched = 0usize;
    let mut last_position: Option<usize> = None;
    let mut word_starts = 0i32;
    let mut consecutive = 0i32;
    for (index, &ch) in text.iter().enumerate() {
        if matched < token.len() && ch == token[matched] {
            if is_word_start(text, index) {
                word_starts += 1;
            }
            if let Some(previous) = last_position {
                if index == previous + 1 {
                    consecutive += 1;
                }
            }
            last_position = Some(index);
            matched += 1;
            if matched == token.len() {
                break;
            }
        }
    }
    if matched == token.len() {
        let bonus_word =
            (word_starts * SUBSEQUENCE_WORD_START_BONUS).min(SUBSEQUENCE_WORD_START_CAP);
        let bonus_consecutive =
            (consecutive * SUBSEQUENCE_CONSECUTIVE_BONUS).min(SUBSEQUENCE_CONSECUTIVE_CAP);
        Some(SCORE_SUBSEQUENCE + bonus_word + bonus_consecutive)
    } else {
        None
    }
}

fn field_score(raw: i32, weight: i32, len_chars: usize) -> i32 {
    let penalty = (len_chars.min(LENGTH_PENALTY_CAP) as i32) / 4;
    raw * weight / 100 - penalty
}

fn score_token(token: &[char], command: &CommandDef) -> Option<i32> {
    let mut best: Option<i32> = None;
    let mut consider = |field: &str, weight: i32| {
        let folded = fold(field);
        if let Some(raw) = score_text(token, &folded) {
            let score = field_score(raw, weight, folded.len());
            best = Some(match best {
                Some(current) => current.max(score),
                None => score,
            });
        }
    };

    consider(&command.label, WEIGHT_LABEL);
    consider(command.id.as_str(), WEIGHT_ID);
    consider(&command.description, WEIGHT_DESCRIPTION);
    for keyword in &command.keywords {
        consider(keyword, WEIGHT_KEYWORD);
    }
    best
}

/// Divide `prefixo:resto` quando `prefixo` é um namespace válido.
fn split_namespace(query: &str) -> Option<(String, String)> {
    let (namespace_raw, rest) = query.split_once(':')?;
    let namespace = fold_string(namespace_raw.trim());
    if namespace.is_empty()
        || !namespace
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some((namespace, rest.trim().to_string()))
}

fn command_matches_namespace(command: &CommandDef, namespace: &str) -> bool {
    let prefix_marker = format!("{namespace}:");
    let id = fold_string(command.id.as_str());
    if id.starts_with(&prefix_marker) {
        return true;
    }
    if let Some(scope_prefix) = command.scope.palette_prefix() {
        if fold_string(scope_prefix) == namespace {
            return true;
        }
    }
    if fold_string(command.scope.as_str()) == namespace {
        return true;
    }
    command
        .keywords
        .iter()
        .any(|keyword| fold_string(keyword).starts_with(&prefix_marker))
}

/// Pontua um comando para a consulta (já sem espaços nas pontas).
fn score_command(query: &str, command: &CommandDef) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let folded_query = fold_string(query);

    if let Some((namespace, rest)) = split_namespace(query) {
        if !command_matches_namespace(command, &namespace) {
            return None;
        }
        let tokens: Vec<Vec<char>> = rest.split_whitespace().map(fold).collect();
        let mut total = NAMESPACE_BASE;
        if tokens.is_empty() {
            let label_len = fold(&command.label).len().min(LENGTH_PENALTY_CAP);
            total -= (label_len as i32) / 4;
        } else {
            for token in &tokens {
                if token.is_empty() {
                    continue;
                }
                total += score_token(token, command)?;
            }
        }
        if folded_query == fold_string(command.id.as_str()) {
            total += EXACT_ID_BONUS;
        }
        return Some(total);
    }

    let tokens: Vec<Vec<char>> = query.split_whitespace().map(fold).collect();
    if tokens.is_empty() {
        return Some(0);
    }
    let mut total = 0i32;
    for token in &tokens {
        if token.is_empty() {
            continue;
        }
        total += score_token(token, command)?;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::KeyChord;

    fn chord(text: &str) -> KeyChord {
        KeyChord::parse_for_platform(text, false).expect("atalho")
    }

    fn ids(hits: &[PaletteHit]) -> Vec<&str> {
        hits.iter().map(|h| h.command_id.as_str()).collect()
    }

    fn labels_for_ranking() -> Vec<CommandDef> {
        // "grid" com exato, prefixo, substring e subsequência (sem substring).
        // "giro rapido de indice" contém g-r-i-d como subsequência, sem "grid".
        vec![
            CommandDef::new("s:subseq", "Giro rápido de índice", Scope::Global),
            CommandDef::new("s:substring", "Toggle grid", Scope::Global),
            CommandDef::new("s:prefix", "Grid view", Scope::Global),
            CommandDef::new("s:exact", "Grid", Scope::Global),
        ]
    }

    #[test]
    fn ranking_orders_exact_prefix_substring_subsequence() {
        let mut palette = CommandPalette::new(labels_for_ranking());
        palette.set_query("grid");
        let hits = palette.results(&[Scope::Global], 10);
        assert_eq!(
            ids(&hits),
            vec!["s:exact", "s:prefix", "s:substring", "s:subseq"]
        );
        // Pontuações estritamente decrescentes.
        for pair in hits.windows(2) {
            assert!(pair[0].score > pair[1].score, "{:?}", hits);
        }
    }

    #[test]
    fn word_start_bonus_breaks_substring_ties() {
        // Ambos contêm "grid" como substring; um no início da palavra, outro no meio.
        let commands = vec![
            CommandDef::new("a:mid", "Integridade", Scope::Global),
            CommandDef::new("b:word", "Toggle grid", Scope::Global),
        ];
        let mut palette = CommandPalette::new(commands);
        palette.set_query("grid");
        let hits = palette.results(&[Scope::Global], 10);
        assert_eq!(ids(&hits), vec!["b:word", "a:mid"]);
        assert!(hits[0].score > hits[1].score);
    }

    #[test]
    fn length_penalty_prefers_shorter_labels_when_otherwise_equal() {
        let commands = vec![
            CommandDef::new("a:long", "Grid de configuração avançada", Scope::Global),
            CommandDef::new("b:short", "Grid", Scope::Global),
            CommandDef::new("c:medium", "Grid rápido", Scope::Global),
        ];
        let mut palette = CommandPalette::new(commands);
        palette.set_query("grid");
        let hits = palette.results(&[Scope::Global], 10);
        assert_eq!(ids(&hits), vec!["b:short", "c:medium", "a:long"]);
    }

    #[test]
    fn empty_query_returns_all_active_enabled_sorted_and_respects_limit() {
        let commands = vec![
            CommandDef::new("z", "Zebra", Scope::Global),
            CommandDef::new("a", "Abelha", Scope::Global),
            CommandDef::new("off", "Desligado", Scope::Global).disabled(),
            CommandDef::new("board", "Placa", Scope::Board),
        ];
        let mut palette = CommandPalette::new(commands);
        let all = palette.results(&[Scope::Global], 10);
        assert_eq!(ids(&all), vec!["a", "z"]);
        assert!(all.iter().all(|h| h.score == 0));
        assert_eq!(ids(&palette.results(&[Scope::Global], 1)), vec!["a"]);
        assert!(palette.results(&[Scope::Global], 0).is_empty());
        assert_eq!(
            ids(&palette.results(&[Scope::Global, Scope::Board], 10)),
            vec!["a", "board", "z"]
        );

        palette.set_query("   ");
        assert_eq!(ids(&palette.results(&[Scope::Global], 10)), vec!["a", "z"]);
        palette.clear_query();
        assert_eq!(palette.query(), "");
    }

    #[test]
    fn searches_label_description_keywords_and_id() {
        let commands = vec![
            CommandDef::new("cmd:alpha", "Primeiro", Scope::Global)
                .with_description("Exporta arquivos Gerber")
                .with_keyword("fabricacao"),
            CommandDef::new("cmd:beta", "Segundo", Scope::Global).with_keyword("render:png"),
            CommandDef::new("teda:file.save", "Salvar .teda", Scope::Global)
                .with_shortcut(chord("Ctrl+S")),
        ];
        let mut palette = CommandPalette::new(commands);

        palette.set_query("gerber");
        assert_eq!(
            ids(&palette.results(&[Scope::Global], 10)),
            vec!["cmd:alpha"]
        );

        palette.set_query("fabricação");
        assert_eq!(
            ids(&palette.results(&[Scope::Global], 10)),
            vec!["cmd:alpha"]
        );
        // Sem acento também encontra.
        palette.set_query("fabricacao");
        assert_eq!(
            ids(&palette.results(&[Scope::Global], 10)),
            vec!["cmd:alpha"]
        );

        palette.set_query("render:png");
        assert_eq!(
            ids(&palette.results(&[Scope::Global], 10)),
            vec!["cmd:beta"]
        );

        palette.set_query(".teda");
        let hits = palette.results(&[Scope::Global], 10);
        assert_eq!(ids(&hits), vec!["teda:file.save"]);
        let expected_shortcut = chord("Ctrl+S").display_current();
        assert_eq!(
            hits[0].shortcut.as_deref(),
            Some(expected_shortcut.as_str())
        );

        palette.set_query("teda:file.save");
        let hits = palette.results(&[Scope::Global], 10);
        assert_eq!(ids(&hits), vec!["teda:file.save"]);
        // Sem atalho definido o campo é None.
        palette.set_query("gerber");
        assert_eq!(palette.results(&[Scope::Global], 10)[0].shortcut, None);
    }

    #[test]
    fn multi_token_query_requires_all_tokens() {
        let commands = vec![
            CommandDef::new("a", "Aumentar zoom", Scope::Global),
            CommandDef::new("b", "Diminuir zoom", Scope::Global),
            CommandDef::new("c", "Ajustar zoom (fit)", Scope::Global),
        ];
        let mut palette = CommandPalette::new(commands);
        palette.set_query("zoom out");
        assert!(palette.results(&[Scope::Global], 10).is_empty());
        palette.set_query("diminuir zoom");
        assert_eq!(ids(&palette.results(&[Scope::Global], 10)), vec!["b"]);
        palette.set_query("zoom");
        assert_eq!(palette.results(&[Scope::Global], 10).len(), 3);
    }

    #[test]
    fn respects_enabled_and_active_scopes() {
        let commands = vec![
            CommandDef::new("global", "Global", Scope::Global),
            CommandDef::new("board", "Board", Scope::Board),
            CommandDef::new("disabled", "Desabilitado", Scope::Global).disabled(),
            CommandDef::new("palette", "Paleta", Scope::CommandPalette),
        ];
        let mut palette = CommandPalette::new(commands);
        palette.set_query("a"); // todos contêm 'a' em algum campo
        let global_only = palette.results(&[Scope::Global], 10);
        assert!(global_only.iter().all(|h| h.command_id.as_str() != "board"));
        assert!(global_only
            .iter()
            .all(|h| h.command_id.as_str() != "disabled"));
        assert!(global_only
            .iter()
            .all(|h| h.command_id.as_str() != "palette"));

        let with_board = palette.results(&[Scope::Global, Scope::Board], 10);
        assert!(with_board.iter().any(|h| h.command_id.as_str() == "board"));
        assert!(with_board
            .iter()
            .all(|h| h.command_id.as_str() != "palette"));

        let with_palette =
            palette.results(&[Scope::Global, Scope::Board, Scope::CommandPalette], 10);
        assert!(with_palette
            .iter()
            .any(|h| h.command_id.as_str() == "palette"));
        // Sem escopo global, só o que está na pilha.
        let board_only = palette.results(&[Scope::Board], 10);
        assert_eq!(ids(&board_only), vec!["board"]);
    }

    #[test]
    fn results_are_deterministic_and_independent_of_input_order() {
        let mut a = labels_for_ranking();
        let mut b = labels_for_ranking();
        b.reverse();
        let mut palette_a = CommandPalette::new(a.clone());
        let mut palette_b = CommandPalette::new(b);
        palette_a.set_query("grid");
        palette_b.set_query("grid");
        let hits_a = palette_a.results(&[Scope::Global], 10);
        let hits_b = palette_b.results(&[Scope::Global], 10);
        assert_eq!(hits_a, hits_b);
        // Chamadas repetidas são idênticas.
        assert_eq!(palette_a.results(&[Scope::Global], 10), hits_a);

        // Empate exato de rótulo e pontuação é desempatado por id.
        a.clear();
        let tied = vec![
            CommandDef::new("b", "Igual", Scope::Global),
            CommandDef::new("a", "Igual", Scope::Global),
        ];
        let mut tied_rev = tied.clone();
        tied_rev.reverse();
        let mut p1 = CommandPalette::new(tied);
        let mut p2 = CommandPalette::new(tied_rev);
        p1.set_query("igual");
        p2.set_query("igual");
        assert_eq!(ids(&p1.results(&[Scope::Global], 10)), vec!["a", "b"]);
        assert_eq!(
            p1.results(&[Scope::Global], 10),
            p2.results(&[Scope::Global], 10)
        );
    }

    #[test]
    fn prefix_filters_by_id_and_scope() {
        let palette_source = CommandPalette::with_defaults();
        let all = [
            Scope::Global,
            Scope::Board,
            Scope::Schematic,
            Scope::CommandPalette,
        ];

        let mut palette = CommandPalette::new(palette_source.commands().iter().cloned());
        for prefix in [
            "board:", "sch:", "layer:", "check:", "view:", "teda:", "render:",
        ] {
            palette.set_query(prefix);
            let hits = palette.results(&all, 100);
            assert!(!hits.is_empty(), "prefixo vazio: {prefix}");
            for hit in &hits {
                let command = palette
                    .commands()
                    .iter()
                    .find(|c| c.id == hit.command_id)
                    .expect("comando existe");
                let ns = prefix.trim_end_matches(':');
                assert!(
                    command_matches_namespace(command, ns),
                    "{} não deveria casar com {prefix}",
                    command.id
                );
            }
        }

        palette.set_query("board:");
        let hits = palette.results(&all, 100);
        let board_ids = ids(&hits);
        assert!(board_ids.contains(&"board:add-track"));
        assert!(board_ids.contains(&"check:drc-run")); // escopo Board
        assert!(!board_ids.contains(&"view:board")); // escopo Global
                                                     // Todos os hits têm pontuação > 0 e rótulo não vazio.
        assert!(hits
            .iter()
            .all(|h| h.score >= NAMESPACE_BASE - 20 && !h.label.is_empty()));

        palette.set_query("sch:");
        let hits = palette.results(&all, 100);
        let sch_ids = ids(&hits);
        assert!(sch_ids.contains(&"sch:place-wire"));
        assert!(sch_ids.contains(&"check:erc-run"));
        assert!(!sch_ids.contains(&"check:drc-run"));

        palette.set_query("check:");
        let hits = palette.results(&all, 100);
        let check_ids = ids(&hits);
        assert_eq!(check_ids.len(), 2);
        assert!(check_ids.contains(&"check:drc-run"));
        assert!(check_ids.contains(&"check:erc-run"));

        palette.set_query("render:");
        assert_eq!(ids(&palette.results(&all, 100)), vec!["render:png"]);

        palette.set_query("layer:");
        assert_eq!(
            ids(&palette.results(&all, 100)),
            vec!["layer:toggle-visibility"]
        );

        palette.set_query("teda:");
        let hits = palette.results(&all, 100);
        let teda_ids = ids(&hits);
        assert!(teda_ids.contains(&"teda:file.save"));
        assert!(teda_ids.contains(&"teda:file.open"));
        assert!(teda_ids.iter().all(|id| id.starts_with("teda:")));

        // Prefixo com resto busca dentro do namespace.
        palette.set_query("view:zoom");
        let hits = palette.results(&all, 100);
        let zoom_ids = ids(&hits);
        assert!(zoom_ids.contains(&"view:zoom-in"));
        assert!(zoom_ids.contains(&"view:zoom-out"));
        assert!(zoom_ids.contains(&"view:zoom-fit"));
        assert!(zoom_ids.iter().all(|id| id.starts_with("view:")));

        // Prefixo desconhecido não devolve nada.
        palette.set_query("inexistente:");
        assert!(palette.results(&all, 100).is_empty());
    }

    #[test]
    fn default_palette_finds_eda_commands_and_formats_shortcuts() {
        let mut palette = CommandPalette::with_defaults();
        let all = [
            Scope::Global,
            Scope::Board,
            Scope::Schematic,
            Scope::CommandPalette,
        ];

        palette.set_query("salvar teda");
        let hits = palette.results(&all, 5);
        assert!(!hits.is_empty());
        assert!(ids(&hits).contains(&"teda:file.save"));
        assert!(hits[0].shortcut.is_some());

        palette.set_query("png");
        let hits = palette.results(&all, 5);
        assert_eq!(ids(&hits).first(), Some(&"render:png"));

        palette.set_query("drc");
        let hits = palette.results(&[Scope::Global, Scope::Board], 5);
        assert_eq!(ids(&hits).first(), Some(&"check:drc-run"));

        palette.set_query("esquematico");
        let hits = palette.results(&all, 5);
        assert_eq!(ids(&hits).first(), Some(&"view:schematic"));

        palette.set_query("paleta de comandos");
        let hits = palette.results(&all, 5);
        assert_eq!(ids(&hits).first(), Some(&"view:palette"));

        // Atalho formatado corresponde à plataforma atual.
        let expected = KeyChord::parse("Mod+S").expect("atalho").display_current();
        palette.set_query("teda:file.save");
        let hits = palette.results(&[Scope::Global], 1);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].shortcut.as_deref(), Some(expected.as_str()));

        // Paleta construída a partir do keymap padrão vê os mesmos comandos.
        let keymap = crate::commands::default_eda_keymap().expect("keymap");
        let from_keymap = CommandPalette::from_keymap(&keymap);
        assert_eq!(from_keymap.commands().len(), keymap.len());
    }

    #[test]
    fn extreme_limits_and_no_panics_on_weird_queries() {
        let mut palette = CommandPalette::with_defaults();
        let scopes = [Scope::Global];
        for query in [
            "",
            ":",
            ":::",
            "   :   ",
            "zzzzzzzzzzzz",
            "ãéíóú",
            "board::",
            "x:y:z",
        ] {
            palette.set_query(query);
            let _ = palette.results(&scopes, 100);
            let _ = palette.results(&scopes, 0);
            let _ = palette.results(&[], 100);
        }
        palette.set_query("zoom");
        // Limit maior que o total apenas devolve todos.
        let all = palette.results(&scopes, usize::MAX);
        assert!(all.len() <= palette.commands().len());
        assert!(all.iter().all(|h| h.score > 0));
    }

    #[test]
    fn scoring_bands_are_strict_across_fields() {
        // Exato na descrição ainda vence prefixo no rótulo.
        let commands = vec![
            CommandDef::new("a:desc-exact", "Outro rótulo", Scope::Global).with_description("grid"),
            CommandDef::new("b:label-prefix", "Grid view", Scope::Global),
            CommandDef::new("c:label-substring", "Toggle grid", Scope::Global),
            CommandDef::new("d:label-subseq", "Giro rápido de índice", Scope::Global),
        ];
        let mut palette = CommandPalette::new(commands);
        palette.set_query("grid");
        let hits = palette.results(&[Scope::Global], 10);
        assert_eq!(
            ids(&hits),
            vec![
                "a:desc-exact",
                "b:label-prefix",
                "c:label-substring",
                "d:label-subseq"
            ]
        );
        // Sem nenhum "vinculo" em comum, não retorna nada.
        palette.set_query("xyz");
        assert!(palette.results(&[Scope::Global], 10).is_empty());
    }
}
