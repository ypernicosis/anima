//! Modelo de docking, abas e divisão de painéis do Techne EDA.
//!
//! O layout é composto por painéis dockados em [`DockSide`] (`Left`, `Right` ou
//! `Bottom`), cada um com uma lista ordenada de abas ([`PanelTab`]) e uma aba
//! ativa. As frações de tamanho são normalizadas para que a área central nunca
//! fique menor que 30% na horizontal:
//!
//! * cada painel tem `size_fraction` em `0.10..=0.60`;
//! * a soma das frações visíveis dos painéis `Left` e `Right` é limitada a
//!   `0.70` (portanto a área central horizontal fica com pelo menos 30%);
//! * a soma das frações visíveis dos painéis `Bottom` é limitada a `0.60`
//!   (área central vertical >= 40%).
//!
//! As operações de layout mantêm essas invariantes e devolvem [`DockError`]
//! quando uma operação não é possível (painel/aba inexistente, id duplicado ou
//! espaço horizontal insuficiente para um novo painel com o mínimo de 10%).
//!
//! # Serialização
//!
//! [`DockLayout::serialize_json`] e [`DockLayout::deserialize_json`] fazem
//! roundtrip estável (JSON pretty, ordem determinística de campos e painéis).
//! Campos ausentes usam `#[serde(default)]`, permitindo evoluir o formato sem
//! quebrar layouts antigos; campos desconhecidos são ignorados.
//!
//! # Limitação conhecida
//!
//! Como cada painel tem mínimo de 10%, não é possível manter mais de 7 painéis
//! horizontais visíveis (soma mínima > 70%) nem mais de 6 painéis inferiores
//! visíveis (soma mínima > 60%). As operações de API rejeitam novo painel
//! visível quando o orçamento não permite; um JSON editado à mão com excesso de
//! painéis é acomodado por [`DockLayout::normalize`] respeitando o mínimo
//! individual (a soma pode ultrapassar o orçamento apenas nesse caso
//! degenerado).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Fração mínima de um painel.
pub const MIN_FRACTION: f32 = 0.10;
/// Fração máxima de um painel.
pub const MAX_FRACTION: f32 = 0.60;
/// Fração mínima reservada à área central na horizontal.
pub const MIN_CENTER_FRACTION: f32 = 0.30;
/// Soma máxima das frações visíveis de painéis `Left` + `Right`.
pub const MAX_HORIZONTAL_SIDES_FRACTION: f32 = 1.0 - MIN_CENTER_FRACTION;
/// Fração máxima da área central ocupada por painéis `Bottom`.
pub const MAX_BOTTOM_FRACTION: f32 = MAX_FRACTION;
/// Versão atual do esquema JSON do layout.
pub const SCHEMA_VERSION: u32 = 1;
/// Fração padrão de um painel novo.
pub const DEFAULT_FRACTION: f32 = 0.20;

const EPSILON: f32 = 1e-6;

/// Identificador estável de um painel dockado.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PanelId(String);

impl PanelId {
    /// Cria um identificador de painel.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Retorna o identificador como `&str`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PanelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for PanelId {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for PanelId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl AsRef<str> for PanelId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Lado da janela onde o painel fica dockado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockSide {
    /// Lateral esquerda.
    #[default]
    Left,
    /// Lateral direita.
    Right,
    /// Parte inferior.
    Bottom,
}

impl DockSide {
    /// Todos os lados em ordem determinística.
    pub const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Bottom];

    /// Nome canônico curto.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }

    /// `true` para `Left`/`Right` (consomem largura), `false` para `Bottom`.
    pub const fn is_horizontal(self) -> bool {
        !matches!(self, Self::Bottom)
    }
}

impl fmt::Display for DockSide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Aba dentro de um painel dockado.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelTab {
    /// Identificador da aba (único dentro do painel de destino).
    pub id: String,
    /// Título exibido na aba.
    pub title: String,
    /// Marca de alterações não salvas.
    pub dirty: bool,
}

impl PanelTab {
    /// Cria uma aba limpa (`dirty = false`).
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            dirty: false,
        }
    }

    /// Construtor fluente para a marca de alteração.
    pub fn with_dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }
}

/// Painel dockado com abas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    /// Identificador único do painel no layout.
    pub id: PanelId,
    /// Lado onde o painel está dockado.
    pub side: DockSide,
    /// Abas na ordem de exibição.
    pub tabs: Vec<PanelTab>,
    /// Índice da aba ativa (sempre normalizado para um índice válido).
    pub active: usize,
    /// Se o painel está visível.
    pub visible: bool,
    /// Fração do espaço disponível no seu lado (ver invariantes do módulo).
    pub size_fraction: f32,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            id: PanelId::default(),
            side: DockSide::Left,
            tabs: Vec::new(),
            active: 0,
            visible: true,
            size_fraction: DEFAULT_FRACTION,
        }
    }
}

impl Panel {
    /// Cria um painel vazio, visível, com a fração informada (ainda sem clamp;
    /// use as operações de [`DockLayout`] ou [`Panel::normalize`]).
    pub fn new(id: impl Into<PanelId>, side: DockSide, size_fraction: f32) -> Self {
        Self {
            id: id.into(),
            side,
            tabs: Vec::new(),
            active: 0,
            visible: true,
            size_fraction,
        }
    }

    /// Adiciona uma aba ao final; falha se o id já existir no painel.
    ///
    /// Se `activate` for `true`, a aba nova vira a ativa.
    pub fn add_tab(&mut self, tab: PanelTab, activate: bool) -> Result<(), DockError> {
        if self.tab_index(&tab.id).is_some() {
            return Err(DockError::DuplicateTab {
                panel: self.id.clone(),
                tab: tab.id,
            });
        }
        self.tabs.push(tab);
        if activate {
            self.active = self.tabs.len() - 1;
        }
        self.normalize();
        Ok(())
    }

    /// Construtor fluente: adiciona uma aba e a ativa.
    pub fn with_tab(mut self, tab: PanelTab) -> Self {
        let activate = true;
        // `add_tab` só falha com id duplicado; em builder, ignoramos a falha
        // mantendo a primeira aba com aquele id.
        let _ = self.add_tab(tab, activate);
        self
    }

    /// Índice da aba com o id informado.
    pub fn tab_index(&self, tab_id: &str) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == tab_id)
    }

    /// Aba ativa, se houver.
    pub fn active_tab(&self) -> Option<&PanelTab> {
        self.tabs.get(self.active)
    }

    /// Aba ativa mutável, se houver.
    pub fn active_tab_mut(&mut self) -> Option<&mut PanelTab> {
        self.tabs.get_mut(self.active)
    }

    /// Corrige `active` e limita `size_fraction` a `0.10..=0.60`.
    pub fn normalize(&mut self) {
        self.size_fraction = sanitize_fraction(self.size_fraction);
        if self.tabs.is_empty() {
            self.active = 0;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
    }
}

/// Erros das operações de layout.
#[derive(Clone, Debug, PartialEq)]
pub enum DockError {
    /// Painel não encontrado.
    PanelNotFound(PanelId),
    /// Já existe um painel com este id.
    DuplicatePanel(PanelId),
    /// Aba não encontrada no painel informado.
    TabNotFound {
        /// Painel onde a aba foi procurada.
        panel: PanelId,
        /// Id da aba procurada.
        tab: String,
    },
    /// A aba com este id já existe no painel de destino.
    DuplicateTab {
        /// Painel de destino.
        panel: PanelId,
        /// Id da aba duplicada.
        tab: String,
    },
    /// O painel não tem aba ativa.
    NoActiveTab(PanelId),
    /// Não há espaço horizontal para tornar o painel visível com o mínimo de 10%.
    InsufficientSpace {
        /// Lado que não comporta o painel.
        side: DockSide,
    },
    /// Falha de serialização/desserialização JSON.
    Serialization(String),
}

impl fmt::Display for DockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PanelNotFound(id) => write!(f, "painel não encontrado: {id}"),
            Self::DuplicatePanel(id) => write!(f, "painel duplicado: {id}"),
            Self::TabNotFound { panel, tab } => {
                write!(f, "aba '{tab}' não encontrada no painel {panel}")
            }
            Self::DuplicateTab { panel, tab } => {
                write!(f, "aba '{tab}' já existe no painel {panel}")
            }
            Self::NoActiveTab(id) => write!(f, "painel sem aba ativa: {id}"),
            Self::InsufficientSpace { side } => {
                write!(f, "espaço insuficiente para painel visível no lado {side}")
            }
            Self::Serialization(message) => write!(f, "erro de JSON do layout: {message}"),
        }
    }
}

impl std::error::Error for DockError {}

fn sanitize_fraction(fraction: f32) -> f32 {
    if fraction.is_finite() {
        fraction.clamp(MIN_FRACTION, MAX_FRACTION)
    } else {
        MIN_FRACTION
    }
}

/// Layout completo de painéis dockados.
///
/// `panels` preserva a ordem em que os painéis foram adicionados; a
/// serialização e a maioria das operações são determinísticas em relação a
/// essa ordem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockLayout {
    /// Painéis do layout.
    pub panels: Vec<Panel>,
    /// Painel com foco de teclado, se houver.
    pub focus: Option<PanelId>,
    /// Versão do esquema JSON.
    pub schema_version: u32,
}

impl Default for DockLayout {
    fn default() -> Self {
        Self {
            panels: Vec::new(),
            focus: None,
            schema_version: SCHEMA_VERSION,
        }
    }
}

impl DockLayout {
    /// Layout vazio.
    pub fn new() -> Self {
        Self::default()
    }

    /// Layout padrão do Techne EDA:
    ///
    /// * `left`: abas **Projeto** (`project`) e **Inspetor** (`inspector`), 20%;
    /// * `right`: abas **Camadas** (`layers`) e **Propriedades** (`properties`), 22%;
    /// * `bottom`: abas **DRC** (`drc`), **ERC** (`erc`), **Saída** (`output`) e
    ///   **Console** (`console`), 24%;
    /// * foco inicial no painel `left`.
    pub fn default_eda_layout() -> Self {
        let mut left = Panel::new("left", DockSide::Left, 0.20);
        left.tabs = vec![
            PanelTab::new("project", "Projeto"),
            PanelTab::new("inspector", "Inspetor"),
        ];
        let mut right = Panel::new("right", DockSide::Right, 0.22);
        right.tabs = vec![
            PanelTab::new("layers", "Camadas"),
            PanelTab::new("properties", "Propriedades"),
        ];
        let mut bottom = Panel::new("bottom", DockSide::Bottom, 0.24);
        bottom.tabs = vec![
            PanelTab::new("drc", "DRC"),
            PanelTab::new("erc", "ERC"),
            PanelTab::new("output", "Saída"),
            PanelTab::new("console", "Console"),
        ];
        Self {
            panels: vec![left, right, bottom],
            focus: Some(PanelId::new("left")),
            schema_version: SCHEMA_VERSION,
        }
    }

    fn panel_index(&self, id: &PanelId) -> Option<usize> {
        self.panels.iter().position(|panel| &panel.id == id)
    }

    /// Painel com o id informado.
    pub fn panel(&self, id: &PanelId) -> Option<&Panel> {
        self.panels.iter().find(|panel| &panel.id == id)
    }

    /// Painéis de um determinado lado, na ordem do layout.
    pub fn panels_on_side(&self, side: DockSide) -> impl Iterator<Item = &Panel> + '_ {
        self.panels.iter().filter(move |panel| panel.side == side)
    }

    /// Painel atualmente focado, se existir e estiver visível.
    pub fn focused_panel(&self) -> Option<&Panel> {
        let id = self.focus.as_ref()?;
        self.panel(id).filter(|panel| panel.visible)
    }

    /// Soma das frações visíveis dos painéis horizontais (`Left` + `Right`),
    /// opcionalmente excluindo um índice.
    fn horizontal_visible_sum_excluding(&self, exclude: Option<usize>) -> f32 {
        self.panels
            .iter()
            .enumerate()
            .filter(|(index, panel)| {
                Some(*index) != exclude && panel.visible && panel.side.is_horizontal()
            })
            .map(|(_, panel)| sanitize_fraction(panel.size_fraction))
            .sum()
    }

    /// Soma das frações visíveis dos painéis `Bottom`, opcionalmente excluindo
    /// um índice.
    fn vertical_visible_sum_excluding(&self, exclude: Option<usize>) -> f32 {
        self.panels
            .iter()
            .enumerate()
            .filter(|(index, panel)| {
                Some(*index) != exclude && panel.visible && panel.side == DockSide::Bottom
            })
            .map(|(_, panel)| sanitize_fraction(panel.size_fraction))
            .sum()
    }

    /// Orçamento total do lado (`Bottom` = 60%; `Left`/`Right` = 70% somados).
    fn side_budget(side: DockSide) -> f32 {
        if side.is_horizontal() {
            MAX_HORIZONTAL_SIDES_FRACTION
        } else {
            MAX_BOTTOM_FRACTION
        }
    }

    fn visible_sum_for_side_excluding(&self, side: DockSide, exclude: Option<usize>) -> f32 {
        if side.is_horizontal() {
            self.horizontal_visible_sum_excluding(exclude)
        } else {
            self.vertical_visible_sum_excluding(exclude)
        }
    }

    /// Fração horizontal disponível para a área central (1.0 - laterais visíveis).
    pub fn center_width_fraction(&self) -> f32 {
        (1.0 - self.horizontal_visible_sum_excluding(None)).clamp(0.0, 1.0)
    }

    /// Fração vertical disponível para a área central (1.0 - painéis `Bottom` visíveis).
    pub fn center_height_fraction(&self) -> f32 {
        let bottom: f32 = self
            .panels
            .iter()
            .filter(|panel| panel.visible && panel.side == DockSide::Bottom)
            .map(|panel| sanitize_fraction(panel.size_fraction))
            .sum();
        (1.0 - bottom).clamp(0.0, 1.0)
    }

    /// Valida o layout: ids únicos, abas com ids únicos por painel, frações e
    /// foco válidos. Retorna a lista de problemas encontrados (vazia se válido).
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if self.schema_version == 0 {
            errors.push("schema_version não pode ser 0".to_string());
        }
        for (i, panel) in self.panels.iter().enumerate() {
            if self.panels[..i].iter().any(|other| other.id == panel.id) {
                errors.push(format!("painel duplicado: {}", panel.id));
            }
            if !(MIN_FRACTION..=MAX_FRACTION).contains(&panel.size_fraction)
                || !panel.size_fraction.is_finite()
            {
                errors.push(format!(
                    "fração fora do intervalo em {}: {}",
                    panel.id, panel.size_fraction
                ));
            }
            if !panel.tabs.is_empty() && panel.active >= panel.tabs.len() {
                errors.push(format!("aba ativa inválida em {}", panel.id));
            }
            for (j, tab) in panel.tabs.iter().enumerate() {
                if panel.tabs[..j].iter().any(|other| other.id == tab.id) {
                    errors.push(format!("aba duplicada '{}' em {}", tab.id, panel.id));
                }
            }
        }
        if let Some(focus) = &self.focus {
            match self.panel(focus) {
                None => errors.push(format!("foco em painel inexistente: {focus}")),
                Some(panel) if !panel.visible => {
                    errors.push(format!("foco em painel oculto: {focus}"));
                }
                _ => {}
            }
        }
        if self.horizontal_visible_sum_excluding(None) > MAX_HORIZONTAL_SIDES_FRACTION + EPSILON {
            errors.push("laterais somam mais que 70% (área central < 30%)".to_string());
        }
        if self
            .panels
            .iter()
            .filter(|panel| panel.visible && panel.side == DockSide::Bottom)
            .map(|panel| sanitize_fraction(panel.size_fraction))
            .sum::<f32>()
            > MAX_BOTTOM_FRACTION + EPSILON
        {
            errors.push("painéis inferiores somam mais que 60%".to_string());
        }
        errors
    }

    /// Normaliza o layout após desserialização ou edição estrutural:
    ///
    /// * ajusta `schema_version == 0` para a versão atual;
    /// * remove painéis com id duplicado (mantém o primeiro);
    /// * normaliza cada painel (aba ativa e fração individual);
    /// * reaplica os orçamentos (laterais visíveis <= 70%, inferiores <= 60%)
    ///   fracionando os painéis visíveis em ordem;
    /// * limpa o foco se o painel não existir ou estiver oculto.
    pub fn normalize(&mut self) {
        if self.schema_version == 0 {
            self.schema_version = SCHEMA_VERSION;
        }
        let mut seen: Vec<PanelId> = Vec::new();
        self.panels.retain(|panel| {
            if seen.contains(&panel.id) {
                false
            } else {
                seen.push(panel.id.clone());
                true
            }
        });
        for panel in &mut self.panels {
            panel.normalize();
        }
        let mut used_horizontal = 0.0_f32;
        for panel in &mut self.panels {
            if panel.visible && panel.side.is_horizontal() {
                let allowed = (MAX_HORIZONTAL_SIDES_FRACTION - used_horizontal).max(MIN_FRACTION);
                let upper = allowed.min(MAX_FRACTION);
                panel.size_fraction = panel.size_fraction.clamp(MIN_FRACTION, upper);
                used_horizontal += panel.size_fraction;
            }
        }
        let mut used_vertical = 0.0_f32;
        for panel in &mut self.panels {
            if panel.visible && panel.side == DockSide::Bottom {
                let allowed = (MAX_BOTTOM_FRACTION - used_vertical).max(MIN_FRACTION);
                let upper = allowed.min(MAX_FRACTION);
                panel.size_fraction = panel.size_fraction.clamp(MIN_FRACTION, upper);
                used_vertical += panel.size_fraction;
            }
        }
        if let Some(focus) = &self.focus {
            let valid = self
                .panel(focus)
                .map(|panel| panel.visible)
                .unwrap_or(false);
            if !valid {
                self.focus = None;
            }
        }
    }

    /// Adiciona um painel novo; falha em id duplicado ou falta de espaço no
    /// lado (se visível).
    pub fn add_panel(&mut self, mut panel: Panel) -> Result<(), DockError> {
        if self.panel_index(&panel.id).is_some() {
            return Err(DockError::DuplicatePanel(panel.id));
        }
        panel.normalize();
        if panel.visible {
            let side = panel.side;
            let others = self.visible_sum_for_side_excluding(side, None);
            let available = Self::side_budget(side) - others;
            if available + EPSILON < MIN_FRACTION {
                return Err(DockError::InsufficientSpace { side });
            }
            let upper = available.min(MAX_FRACTION);
            panel.size_fraction = panel.size_fraction.min(upper).max(MIN_FRACTION);
        }
        self.panels.push(panel);
        Ok(())
    }

    /// Remove um painel (e suas abas); limpa o foco se era o painel focado.
    pub fn remove_panel(&mut self, id: &PanelId) -> Option<Panel> {
        let index = self.panel_index(id)?;
        let removed = self.panels.remove(index);
        if self.focus.as_ref() == Some(id) {
            self.focus = None;
        }
        Some(removed)
    }

    /// Ativa a aba `tab_id` do painel, torna o painel visível e dá foco a ele.
    ///
    /// Se o painel estava oculto, sua fração pode ser reduzida para caber no
    /// orçamento do lado (70% nas laterais, 60% na base); se não houver espaço
    /// mínimo, retorna [`DockError::InsufficientSpace`] sem alterar o layout.
    pub fn activate_tab(&mut self, panel_id: &PanelId, tab_id: &str) -> Result<(), DockError> {
        let index = self
            .panel_index(panel_id)
            .ok_or_else(|| DockError::PanelNotFound(panel_id.clone()))?;
        let tab_index =
            self.panels[index]
                .tab_index(tab_id)
                .ok_or_else(|| DockError::TabNotFound {
                    panel: panel_id.clone(),
                    tab: tab_id.to_string(),
                })?;
        if !self.panels[index].visible {
            let side = self.panels[index].side;
            let desired = sanitize_fraction(self.panels[index].size_fraction);
            let others = self.visible_sum_for_side_excluding(side, Some(index));
            let available = Self::side_budget(side) - others;
            if available + EPSILON < MIN_FRACTION {
                return Err(DockError::InsufficientSpace { side });
            }
            let upper = available.min(MAX_FRACTION);
            self.panels[index].size_fraction = desired.min(upper).max(MIN_FRACTION);
        }
        let panel = &mut self.panels[index];
        panel.active = tab_index;
        panel.visible = true;
        self.focus = Some(panel_id.clone());
        Ok(())
    }

    /// Dá foco a um painel existente.
    pub fn focus_panel(&mut self, panel_id: &PanelId) -> Result<(), DockError> {
        if self.panel_index(panel_id).is_none() {
            return Err(DockError::PanelNotFound(panel_id.clone()));
        }
        self.focus = Some(panel_id.clone());
        Ok(())
    }

    /// Remove o foco de painel.
    pub fn clear_focus(&mut self) {
        self.focus = None;
    }

    /// Remove e devolve a aba na posição `tab_pos` do painel no índice
    /// `panel_index`; se o painel ficar vazio, remove-o (e limpa o foco).
    fn remove_tab_at(&mut self, panel_index: usize, tab_pos: usize) -> PanelTab {
        let tab = self.panels[panel_index].tabs.remove(tab_pos);
        {
            let source = &mut self.panels[panel_index];
            if source.tabs.is_empty() {
                source.active = 0;
            } else if source.active == tab_pos {
                source.active = tab_pos.min(source.tabs.len() - 1);
            } else if source.active > tab_pos {
                source.active -= 1;
            }
            source.normalize();
        }
        if self.panels[panel_index].tabs.is_empty() {
            let removed = self.panels.remove(panel_index);
            if self.focus.as_ref() == Some(&removed.id) {
                self.focus = None;
            }
        }
        tab
    }

    /// Move a aba `tab_id` do painel `from` para o painel `to`.
    ///
    /// A aba é removida da origem (a aba ativa de origem é ajustada), adicionada
    /// ao final do destino e ativada; o destino torna-se visível e recebe o
    /// foco. Se o painel de origem ficar vazio, ele é removido. Mover uma aba
    /// para o próprio painel apenas a ativa e foca o painel.
    ///
    /// Erros: painel de origem/destino inexistente, aba inexistente na origem,
    /// ou aba com o mesmo id já presente no destino.
    pub fn move_tab(
        &mut self,
        from: &PanelId,
        tab_id: &str,
        to: &PanelId,
    ) -> Result<(), DockError> {
        let from_idx = self
            .panel_index(from)
            .ok_or_else(|| DockError::PanelNotFound(from.clone()))?;
        let to_idx = self
            .panel_index(to)
            .ok_or_else(|| DockError::PanelNotFound(to.clone()))?;
        if from_idx == to_idx {
            return self.activate_tab(from, tab_id);
        }
        let tab_pos =
            self.panels[from_idx]
                .tab_index(tab_id)
                .ok_or_else(|| DockError::TabNotFound {
                    panel: from.clone(),
                    tab: tab_id.to_string(),
                })?;
        if self.panels[to_idx].tab_index(tab_id).is_some() {
            return Err(DockError::DuplicateTab {
                panel: to.clone(),
                tab: tab_id.to_string(),
            });
        }
        // Se o destino estava oculto, verifica o orçamento do lado antes de
        // remover a aba da origem (considerando que a origem pode sumir).
        if !self.panels[to_idx].visible {
            let side = self.panels[to_idx].side;
            let source_disappears = self.panels[from_idx].tabs.len() == 1;
            let others: f32 = self
                .panels
                .iter()
                .enumerate()
                .filter(|(index, panel)| {
                    if *index == to_idx || (*index == from_idx && source_disappears) {
                        return false;
                    }
                    if !panel.visible {
                        return false;
                    }
                    if side.is_horizontal() {
                        panel.side.is_horizontal()
                    } else {
                        panel.side == DockSide::Bottom
                    }
                })
                .map(|(_, panel)| sanitize_fraction(panel.size_fraction))
                .sum();
            let available = Self::side_budget(side) - others;
            if available + EPSILON < MIN_FRACTION {
                return Err(DockError::InsufficientSpace { side });
            }
        }
        let tab = self.remove_tab_at(from_idx, tab_pos);
        // Recalcula o índice do destino, pois a remoção da origem pode tê-lo deslocado.
        let dest_idx = self
            .panel_index(to)
            .ok_or_else(|| DockError::PanelNotFound(to.clone()))?;
        let dest_side = self.panels[dest_idx].side;
        let others = self.visible_sum_for_side_excluding(dest_side, Some(dest_idx));
        let available = Self::side_budget(dest_side) - others;
        let upper = available.clamp(MIN_FRACTION, MAX_FRACTION);
        let desired = sanitize_fraction(self.panels[dest_idx].size_fraction);
        self.panels[dest_idx].size_fraction = desired.min(upper).max(MIN_FRACTION);
        let dest = &mut self.panels[dest_idx];
        dest.tabs.push(tab);
        dest.active = dest.tabs.len() - 1;
        dest.visible = true;
        dest.normalize();
        self.focus = Some(to.clone());
        Ok(())
    }

    /// Divide um painel: move `tab_id` de `from` para um painel novo `new_id`
    /// no lado `side`, com a fração `fraction` (limitada pelas regras de
    /// layout). O painel novo fica visível, com a aba ativa, e recebe o foco.
    ///
    /// Se a origem ficar vazia ela é removida (liberando sua fração antes do
    /// cálculo do limite). Erros: `new_id` duplicado, painel origem/aba
    /// inexistentes, ou espaço insuficiente no lado para um painel visível.
    pub fn split(
        &mut self,
        from: &PanelId,
        tab_id: &str,
        side: DockSide,
        new_id: PanelId,
        fraction: f32,
    ) -> Result<(), DockError> {
        if self.panel_index(&new_id).is_some() {
            return Err(DockError::DuplicatePanel(new_id));
        }
        let from_idx = self
            .panel_index(from)
            .ok_or_else(|| DockError::PanelNotFound(from.clone()))?;
        let tab_pos =
            self.panels[from_idx]
                .tab_index(tab_id)
                .ok_or_else(|| DockError::TabNotFound {
                    panel: from.clone(),
                    tab: tab_id.to_string(),
                })?;
        let source_disappears = self.panels[from_idx].tabs.len() == 1;
        let mut others = 0.0_f32;
        for (index, panel) in self.panels.iter().enumerate() {
            if index == from_idx && source_disappears {
                continue;
            }
            if !panel.visible {
                continue;
            }
            let same_budget = if side.is_horizontal() {
                panel.side.is_horizontal()
            } else {
                panel.side == DockSide::Bottom
            };
            if same_budget {
                others += sanitize_fraction(panel.size_fraction);
            }
        }
        let available = Self::side_budget(side) - others;
        if available + EPSILON < MIN_FRACTION {
            return Err(DockError::InsufficientSpace { side });
        }
        let upper = available.min(MAX_FRACTION);
        let clamped = sanitize_fraction(fraction).min(upper).max(MIN_FRACTION);
        let tab = self.remove_tab_at(from_idx, tab_pos);
        let mut panel = Panel::new(new_id.clone(), side, clamped);
        panel.tabs.push(tab);
        panel.active = 0;
        panel.visible = true;
        panel.normalize();
        self.panels.push(panel);
        self.focus = Some(new_id);
        Ok(())
    }

    /// Divide o painel movendo sua aba ativa para um painel novo.
    pub fn split_active(
        &mut self,
        from: &PanelId,
        side: DockSide,
        new_id: PanelId,
        fraction: f32,
    ) -> Result<(), DockError> {
        let index = self
            .panel_index(from)
            .ok_or_else(|| DockError::PanelNotFound(from.clone()))?;
        let active_tab = self.panels[index]
            .active_tab()
            .map(|tab| tab.id.clone())
            .ok_or_else(|| DockError::NoActiveTab(from.clone()))?;
        self.split(from, &active_tab, side, new_id, fraction)
    }

    /// Alterna a visibilidade do painel e devolve o novo estado.
    ///
    /// Tornar visível um painel pode reduzir sua fração para caber no orçamento
    /// do lado (70% nas laterais, 60% na base) ou falhar com
    /// [`DockError::InsufficientSpace`]. Ocultar o painel focado limpa o foco.
    pub fn toggle_visible(&mut self, panel_id: &PanelId) -> Result<bool, DockError> {
        let index = self
            .panel_index(panel_id)
            .ok_or_else(|| DockError::PanelNotFound(panel_id.clone()))?;
        let new_visible = !self.panels[index].visible;
        self.set_visible(panel_id, new_visible)?;
        Ok(new_visible)
    }

    /// Define a visibilidade do painel (ver [`DockLayout::toggle_visible`]).
    pub fn set_visible(&mut self, panel_id: &PanelId, visible: bool) -> Result<(), DockError> {
        let index = self
            .panel_index(panel_id)
            .ok_or_else(|| DockError::PanelNotFound(panel_id.clone()))?;
        if visible {
            let side = self.panels[index].side;
            let desired = sanitize_fraction(self.panels[index].size_fraction);
            let others = self.visible_sum_for_side_excluding(side, Some(index));
            let available = Self::side_budget(side) - others;
            if available + EPSILON < MIN_FRACTION {
                return Err(DockError::InsufficientSpace { side });
            }
            let upper = available.min(MAX_FRACTION);
            self.panels[index].size_fraction = desired.min(upper).max(MIN_FRACTION);
            self.panels[index].visible = true;
        } else {
            self.panels[index].visible = false;
            if self.focus.as_ref() == Some(panel_id) {
                self.focus = None;
            }
        }
        Ok(())
    }

    /// Define a fração de um painel, com clamp em `0.10..=0.60` e respeito ao
    /// orçamento do lado (laterais somadas <= 70%, inferiores <= 60%). Devolve
    /// a fração efetivamente aplicada.
    pub fn set_fraction(&mut self, panel_id: &PanelId, fraction: f32) -> Result<f32, DockError> {
        let index = self
            .panel_index(panel_id)
            .ok_or_else(|| DockError::PanelNotFound(panel_id.clone()))?;
        let mut clamped = sanitize_fraction(fraction);
        let side = self.panels[index].side;
        let visible = self.panels[index].visible;
        if visible {
            let others = self.visible_sum_for_side_excluding(side, Some(index));
            let available = Self::side_budget(side) - others;
            let upper = available.clamp(MIN_FRACTION, MAX_FRACTION);
            clamped = clamped.min(upper).max(MIN_FRACTION);
        }
        self.panels[index].size_fraction = clamped;
        Ok(clamped)
    }

    /// Fecha (remove) a aba `tab_id` do painel; remove o painel se ficar vazio.
    pub fn close_tab(&mut self, panel_id: &PanelId, tab_id: &str) -> Result<PanelTab, DockError> {
        let index = self
            .panel_index(panel_id)
            .ok_or_else(|| DockError::PanelNotFound(panel_id.clone()))?;
        let tab_pos =
            self.panels[index]
                .tab_index(tab_id)
                .ok_or_else(|| DockError::TabNotFound {
                    panel: panel_id.clone(),
                    tab: tab_id.to_string(),
                })?;
        Ok(self.remove_tab_at(index, tab_pos))
    }

    /// Serializa o layout em JSON pretty estável.
    ///
    /// Uma cópia normalizada é serializada, de modo que o resultado é sempre
    /// válido para roundtrip com [`DockLayout::deserialize_json`].
    pub fn serialize_json(&self) -> Result<String, DockError> {
        let mut normalized = self.clone();
        normalized.normalize();
        serde_json::to_string_pretty(&normalized)
            .map_err(|error| DockError::Serialization(error.to_string()))
    }

    /// Desserializa um layout de JSON e o normaliza.
    ///
    /// Campos ausentes usam os defaults documentados no módulo; campos
    /// desconhecidos são ignorados.
    pub fn deserialize_json(json: &str) -> Result<Self, DockError> {
        let mut layout: Self = serde_json::from_str(json)
            .map_err(|error| DockError::Serialization(error.to_string()))?;
        layout.normalize();
        Ok(layout)
    }
}

/// Layout padrão do Techne EDA (atalho para [`DockLayout::default_eda_layout`]).
///
/// Contém `left` (Projeto/Inspetor), `right` (Camadas/Propriedades) e
/// `bottom` (DRC/ERC/Saída/Console), com foco inicial em `left`.
pub fn default_eda_layout() -> DockLayout {
    DockLayout::default_eda_layout()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-5, "esperado {b}, obtido {a}");
    }

    fn panel_id(text: &str) -> PanelId {
        PanelId::new(text)
    }

    fn default_layout() -> DockLayout {
        DockLayout::default_eda_layout()
    }

    #[test]
    fn default_eda_layout_has_expected_panels_tabs_and_order() {
        let layout = default_layout();
        assert_eq!(layout.schema_version, SCHEMA_VERSION);
        assert_eq!(layout.focus, Some(panel_id("left")));
        assert_eq!(layout.panels.len(), 3);
        assert!(
            layout.validate().is_empty(),
            "layout inválido: {:?}",
            layout.validate()
        );

        let left = layout.panel(&panel_id("left")).expect("left");
        assert_eq!(left.side, DockSide::Left);
        assert_eq!(left.active, 0);
        assert!(left.visible);
        assert_eq!(
            left.tabs
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Projeto", "Inspetor"]
        );

        let right = layout.panel(&panel_id("right")).expect("right");
        assert_eq!(right.side, DockSide::Right);
        assert_eq!(
            right
                .tabs
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Camadas", "Propriedades"]
        );

        let bottom = layout.panel(&panel_id("bottom")).expect("bottom");
        assert_eq!(bottom.side, DockSide::Bottom);
        assert_eq!(
            bottom
                .tabs
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>(),
            vec!["DRC", "ERC", "Saída", "Console"]
        );
        assert_eq!(bottom.tabs[2].title, "Saída");

        approx(left.size_fraction, 0.20);
        approx(right.size_fraction, 0.22);
        approx(bottom.size_fraction, 0.24);
        assert!(layout.center_width_fraction() >= MIN_CENTER_FRACTION - EPSILON);
        assert!(layout.center_height_fraction() >= 0.40);
        assert_eq!(
            layout.focused_panel().map(|p| &p.id),
            Some(&panel_id("left"))
        );
        assert_eq!(layout.panels_on_side(DockSide::Left).count(), 1);
        assert_eq!(layout.panels_on_side(DockSide::Right).count(), 1);
        assert_eq!(layout.panels_on_side(DockSide::Bottom).count(), 1);
        assert_eq!(DockSide::Left.to_string(), "left");
        assert!(DockSide::Right.is_horizontal());
        assert!(!DockSide::Bottom.is_horizontal());
    }

    #[test]
    fn activate_tab_updates_active_shows_and_focuses() {
        let mut layout = default_layout();
        layout
            .activate_tab(&panel_id("right"), "properties")
            .expect("ativa");
        let right = layout.panel(&panel_id("right")).expect("right");
        assert_eq!(right.active, 1);
        assert_eq!(
            right.active_tab().map(|t| t.id.as_str()),
            Some("properties")
        );
        assert_eq!(layout.focus, Some(panel_id("right")));
        assert!(right.visible);

        // Painel oculto volta a ficar visível ao ativar aba.
        layout.toggle_visible(&panel_id("right")).expect("oculta");
        assert!(!layout.panel(&panel_id("right")).expect("right").visible);
        assert_eq!(layout.focus, None);
        layout
            .activate_tab(&panel_id("right"), "layers")
            .expect("ativa");
        let right = layout.panel(&panel_id("right")).expect("right");
        assert!(right.visible);
        assert_eq!(right.active, 0);
        assert_eq!(layout.focus, Some(panel_id("right")));

        // Aba/painel inexistentes.
        assert_eq!(
            layout.activate_tab(&panel_id("nope"), "x"),
            Err(DockError::PanelNotFound(panel_id("nope")))
        );
        assert_eq!(
            layout.activate_tab(&panel_id("left"), "nope"),
            Err(DockError::TabNotFound {
                panel: panel_id("left"),
                tab: "nope".to_string()
            })
        );
        layout.focus_panel(&panel_id("bottom")).expect("foco");
        assert_eq!(layout.focus, Some(panel_id("bottom")));
        assert!(layout.focus_panel(&panel_id("nope")).is_err());
        layout.clear_focus();
        assert_eq!(layout.focus, None);
        assert!(layout.focused_panel().is_none());
    }

    #[test]
    fn set_fraction_clamps_individual_and_horizontal_budget() {
        let mut layout = default_layout();
        // Clamp individual.
        approx(
            layout
                .set_fraction(&panel_id("left"), 0.01)
                .expect("clamp low"),
            MIN_FRACTION,
        );
        approx(
            layout
                .set_fraction(&panel_id("bottom"), 0.99)
                .expect("clamp high"),
            MAX_FRACTION,
        );
        approx(
            layout
                .set_fraction(&panel_id("bottom"), f32::NAN)
                .expect("nan"),
            MIN_FRACTION,
        );
        approx(
            layout.set_fraction(&panel_id("bottom"), 0.25).expect("ok"),
            0.25,
        );

        // Laterais somadas <= 0.70: right em 0.60 força left <= 0.10.
        approx(
            layout
                .set_fraction(&panel_id("right"), 0.60)
                .expect("right"),
            0.60,
        );
        let left = layout.set_fraction(&panel_id("left"), 0.50).expect("left");
        approx(left, 0.10);
        approx(
            layout.panel(&panel_id("left")).expect("left").size_fraction,
            0.10,
        );
        assert!(layout.center_width_fraction() >= MIN_CENTER_FRACTION - EPSILON);
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Se right for ocultado, left pode crescer até 0.60.
        assert!(!layout.toggle_visible(&panel_id("right")).expect("oculta"));
        approx(
            layout.set_fraction(&panel_id("left"), 0.45).expect("left"),
            0.45,
        );
        // Ao mostrar right de novo, a fração dela é limitada a 0.25 (70% - 45%).
        assert!(layout.toggle_visible(&panel_id("right")).expect("mostra"));
        approx(
            layout
                .panel(&panel_id("right"))
                .expect("right")
                .size_fraction,
            0.25,
        );
        assert!(layout.center_width_fraction() >= MIN_CENTER_FRACTION - EPSILON);
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Painel desconhecido.
        assert_eq!(
            layout.set_fraction(&panel_id("nope"), 0.2),
            Err(DockError::PanelNotFound(panel_id("nope")))
        );
    }

    #[test]
    fn toggle_visible_clears_focus_and_respects_horizontal_budget() {
        let mut layout = default_layout();
        assert_eq!(layout.focus, Some(panel_id("left")));
        // Ocultar o painel focado limpa o foco.
        let visible = layout.toggle_visible(&panel_id("left")).expect("oculta");
        assert!(!visible);
        assert!(!layout.panel(&panel_id("left")).expect("left").visible);
        assert_eq!(layout.focus, None);
        // Mostrar de novo não rouba foco.
        let visible = layout.toggle_visible(&panel_id("left")).expect("mostra");
        assert!(visible);
        assert!(layout.panel(&panel_id("left")).expect("left").visible);
        assert_eq!(layout.focus, None);

        // Bottom alterna sem afetar orçamento horizontal.
        let bottom_visible = layout
            .toggle_visible(&panel_id("bottom"))
            .expect("oculta bottom");
        assert!(!bottom_visible);
        assert!(layout.center_height_fraction() <= 1.0);
        layout
            .toggle_visible(&panel_id("bottom"))
            .expect("mostra bottom");

        // Ocupa todo o orçamento horizontal com left+right = 70% e cria um
        // terceiro painel horizontal oculto; mostrá-lo deve falhar.
        layout.set_fraction(&panel_id("left"), 0.35).expect("left");
        layout
            .set_fraction(&panel_id("right"), 0.35)
            .expect("right");
        let extra = Panel::new("extra", DockSide::Left, 0.10).with_tab(PanelTab::new("x", "Extra"));
        assert!(layout.add_panel(extra).is_err());
        // Adicionar oculto é permitido, mas mostrar não cabe.
        let mut hidden =
            Panel::new("hidden", DockSide::Left, 0.10).with_tab(PanelTab::new("h", "Oculto"));
        hidden.visible = false;
        layout.add_panel(hidden).expect("adiciona oculto");
        assert!(layout.panel(&panel_id("hidden")).is_some());
        assert_eq!(
            layout.toggle_visible(&panel_id("hidden")),
            Err(DockError::InsufficientSpace {
                side: DockSide::Left
            })
        );
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Livrando 10%, o painel oculto cabe.
        layout
            .set_fraction(&panel_id("right"), 0.25)
            .expect("right");
        assert!(layout.toggle_visible(&panel_id("hidden")).expect("mostra"));
        approx(
            layout
                .panel(&panel_id("hidden"))
                .expect("hidden")
                .size_fraction,
            0.10,
        );
        assert!(layout.center_width_fraction() >= MIN_CENTER_FRACTION - EPSILON);
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        assert_eq!(
            layout.toggle_visible(&panel_id("nope")),
            Err(DockError::PanelNotFound(panel_id("nope")))
        );
    }

    #[test]
    fn split_moves_tab_to_new_panel_and_clamps_fraction() {
        let mut layout = default_layout();
        // Divide o painel esquerdo movendo "inspector" para um novo painel.
        layout
            .split(
                &panel_id("left"),
                "inspector",
                DockSide::Left,
                panel_id("inspector-dock"),
                0.45,
            )
            .expect("split");
        let left = layout.panel(&panel_id("left")).expect("left");
        assert_eq!(left.tabs.len(), 1);
        assert_eq!(left.tabs[0].id, "project");
        assert_eq!(left.active, 0);
        let new_panel = layout.panel(&panel_id("inspector-dock")).expect("novo");
        assert_eq!(new_panel.side, DockSide::Left);
        assert_eq!(new_panel.tabs.len(), 1);
        assert_eq!(new_panel.tabs[0].id, "inspector");
        assert_eq!(new_panel.active, 0);
        assert!(new_panel.visible);
        // left 0.20 + right 0.22 = 0.42; novo limitado a 0.28 (70% - 42%).
        approx(new_panel.size_fraction, 0.28);
        assert_eq!(layout.focus, Some(panel_id("inspector-dock")));
        assert!(layout.center_width_fraction() >= MIN_CENTER_FRACTION - EPSILON);
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Split de aba ativa para o lado inferior não afeta orçamento horizontal.
        layout
            .split_active(
                &panel_id("inspector-dock"),
                DockSide::Bottom,
                panel_id("bottom-2"),
                0.2,
            )
            .expect("split ativo");
        // Origem ficou vazia e foi removida.
        assert!(layout.panel(&panel_id("inspector-dock")).is_none());
        // A fração de 0.2 do bottom-2 + 0.24 do bottom existente = 0.44 <= 0.60.
        let bottom2 = layout.panel(&panel_id("bottom-2")).expect("bottom-2");
        assert_eq!(bottom2.tabs[0].id, "inspector");
        approx(bottom2.size_fraction, 0.2);
        assert_eq!(layout.focus, Some(panel_id("bottom-2")));
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Erros.
        assert_eq!(
            layout.split(
                &panel_id("left"),
                "project",
                DockSide::Left,
                panel_id("right"),
                0.2
            ),
            Err(DockError::DuplicatePanel(panel_id("right")))
        );
        assert_eq!(
            layout.split(
                &panel_id("nope"),
                "project",
                DockSide::Left,
                panel_id("new"),
                0.2
            ),
            Err(DockError::PanelNotFound(panel_id("nope")))
        );
        assert_eq!(
            layout.split(
                &panel_id("left"),
                "nope",
                DockSide::Left,
                panel_id("new"),
                0.2
            ),
            Err(DockError::TabNotFound {
                panel: panel_id("left"),
                tab: "nope".to_string()
            })
        );

        // Sem espaço horizontal para novo painel visível.
        let mut tight = default_layout();
        tight.set_fraction(&panel_id("left"), 0.35).expect("left");
        tight.set_fraction(&panel_id("right"), 0.35).expect("right");
        let err = tight
            .split(
                &panel_id("bottom"),
                "drc",
                DockSide::Left,
                panel_id("too-many"),
                0.1,
            )
            .expect_err("sem espaço");
        assert_eq!(
            err,
            DockError::InsufficientSpace {
                side: DockSide::Left
            }
        );
        // A origem não foi alterada pela tentativa falha.
        assert_eq!(
            tight.panel(&panel_id("bottom")).expect("bottom").tabs.len(),
            4
        );

        // split_active em painel vazio.
        let mut empty = DockLayout::new();
        empty
            .add_panel(Panel::new("empty", DockSide::Left, 0.2))
            .expect("adiciona");
        assert_eq!(
            empty.split_active(&panel_id("empty"), DockSide::Bottom, panel_id("new"), 0.2),
            Err(DockError::NoActiveTab(panel_id("empty")))
        );
    }

    #[test]
    fn move_tab_removes_from_source_activates_destination_and_cleans_empty_panel() {
        let mut layout = default_layout();
        // Move "project" do left para o bottom; left ainda tem "inspector".
        layout
            .move_tab(&panel_id("left"), "project", &panel_id("bottom"))
            .expect("move");
        let left = layout.panel(&panel_id("left")).expect("left");
        assert_eq!(left.tabs.len(), 1);
        assert_eq!(left.tabs[0].id, "inspector");
        assert_eq!(left.active, 0);
        let bottom = layout.panel(&panel_id("bottom")).expect("bottom");
        assert_eq!(bottom.tabs.len(), 5);
        assert_eq!(bottom.tabs.last().map(|t| t.id.as_str()), Some("project"));
        assert_eq!(bottom.active, 4);
        assert_eq!(layout.focus, Some(panel_id("bottom")));
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Move a última aba de left ("inspector") para right: left some.
        layout
            .move_tab(&panel_id("left"), "inspector", &panel_id("right"))
            .expect("move última");
        assert!(layout.panel(&panel_id("left")).is_none());
        let right = layout.panel(&panel_id("right")).expect("right");
        assert_eq!(right.tabs.len(), 3);
        assert_eq!(right.active, 2);
        assert_eq!(right.tabs[2].id, "inspector");
        assert_eq!(layout.panels.len(), 2);
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Mover para painel oculto torna o destino visível.
        layout.toggle_visible(&panel_id("right")).expect("oculta");
        layout
            .move_tab(&panel_id("bottom"), "project", &panel_id("right"))
            .expect("move para oculto");
        assert!(layout.panel(&panel_id("right")).expect("right").visible);
        assert_eq!(layout.focus, Some(panel_id("right")));

        // Mesmo painel: apenas ativa e foca, sem duplicar.
        let before = layout.panel(&panel_id("right")).expect("right").tabs.len();
        layout
            .move_tab(&panel_id("right"), "layers", &panel_id("right"))
            .expect("mesmo painel");
        let right = layout.panel(&panel_id("right")).expect("right");
        assert_eq!(right.tabs.len(), before);
        assert_eq!(right.active_tab().map(|t| t.id.as_str()), Some("layers"));
        assert_eq!(layout.focus, Some(panel_id("right")));

        // Erros.
        assert_eq!(
            layout.move_tab(&panel_id("nope"), "x", &panel_id("right")),
            Err(DockError::PanelNotFound(panel_id("nope")))
        );
        assert_eq!(
            layout.move_tab(&panel_id("right"), "x", &panel_id("nope")),
            Err(DockError::PanelNotFound(panel_id("nope")))
        );
        assert_eq!(
            layout.move_tab(&panel_id("right"), "missing", &panel_id("bottom")),
            Err(DockError::TabNotFound {
                panel: panel_id("right"),
                tab: "missing".to_string()
            })
        );
        // Destino já tem aba com o mesmo id ("project" está no right agora).
        let mut dup_layout = default_layout();
        let tab = PanelTab::new("project", "Projeto duplicado");
        // Adiciona manualmente para exercitar o erro de duplicata no destino.
        let right_mut = dup_layout
            .panels
            .iter_mut()
            .find(|p| p.id == panel_id("right"))
            .expect("right mut");
        right_mut.tabs.push(tab);
        assert_eq!(
            dup_layout.move_tab(&panel_id("left"), "project", &panel_id("right")),
            Err(DockError::DuplicateTab {
                panel: panel_id("right"),
                tab: "project".to_string()
            })
        );
        // A origem permanece intacta após o erro.
        assert_eq!(
            dup_layout
                .panel(&panel_id("left"))
                .expect("left")
                .tabs
                .len(),
            2
        );
    }

    #[test]
    fn move_tab_adjusts_source_active_when_moving_before_or_after_it() {
        let mut layout = default_layout();
        // Torna "inspector" (índice 1) ativa no left; mover "project" (índice 0)
        // deve decrementar o active para continuar em "inspector".
        layout
            .activate_tab(&panel_id("left"), "inspector")
            .expect("ativa");
        layout
            .move_tab(&panel_id("left"), "project", &panel_id("bottom"))
            .expect("move");
        let left = layout.panel(&panel_id("left")).expect("left");
        assert_eq!(left.tabs.len(), 1);
        assert_eq!(left.active, 0);
        assert_eq!(left.active_tab().map(|t| t.id.as_str()), Some("inspector"));

        // Ativa "project" (índice 0) e move (remove) a própria ativa.
        layout
            .activate_tab(&panel_id("bottom"), "project")
            .expect("ativa project");
        layout
            .move_tab(&panel_id("bottom"), "project", &panel_id("right"))
            .expect("move");
        let bottom = layout.panel(&panel_id("bottom")).expect("bottom");
        assert_eq!(bottom.tabs.len(), 4);
        assert_eq!(bottom.active, 3);
        assert_eq!(bottom.active_tab().map(|t| t.id.as_str()), Some("console"));
    }

    #[test]
    fn close_tab_removes_panel_when_empty_and_clears_focus() {
        let mut layout = default_layout();
        let closed = layout
            .close_tab(&panel_id("left"), "project")
            .expect("fecha");
        assert_eq!(closed.id, "project");
        let left = layout.panel(&panel_id("left")).expect("left");
        assert_eq!(left.tabs.len(), 1);
        assert_eq!(left.active, 0);
        assert_eq!(left.active_tab().map(|t| t.id.as_str()), Some("inspector"));

        // Fecha a última aba do left (que estava focado).
        layout.focus_panel(&panel_id("left")).expect("foco");
        let closed = layout
            .close_tab(&panel_id("left"), "inspector")
            .expect("fecha última");
        assert_eq!(closed.id, "inspector");
        assert!(layout.panel(&panel_id("left")).is_none());
        assert_eq!(layout.focus, None);

        assert!(layout.close_tab(&panel_id("left"), "project").is_err());
        assert!(layout.close_tab(&panel_id("right"), "nope").is_err());

        // Aba suja é preservada no fechamento.
        let mut layout = default_layout();
        let right_mut = layout
            .panels
            .iter_mut()
            .find(|p| p.id == panel_id("right"))
            .expect("right");
        right_mut.tabs[1].dirty = true;
        let closed = layout
            .close_tab(&panel_id("right"), "properties")
            .expect("fecha suja");
        assert!(closed.dirty);
        assert_eq!(closed.title, "Propriedades");
    }

    #[test]
    fn panel_helpers_validate_tabs_and_normalize() {
        let mut panel = Panel::new("p", DockSide::Right, 9.0);
        panel.normalize();
        approx(panel.size_fraction, MAX_FRACTION);
        assert_eq!(panel.active, 0);
        assert!(panel.active_tab().is_none());

        panel
            .add_tab(PanelTab::new("a", "A"), false)
            .expect("add a");
        assert_eq!(panel.active, 0);
        panel
            .add_tab(PanelTab::new("b", "B").with_dirty(true), true)
            .expect("add b");
        assert_eq!(panel.active, 1);
        assert_eq!(panel.active_tab().map(|t| t.id.as_str()), Some("b"));
        assert!(panel.active_tab_mut().expect("ativa").dirty);
        assert_eq!(panel.tab_index("a"), Some(0));
        assert_eq!(panel.tab_index("zzz"), None);
        assert_eq!(
            panel.add_tab(PanelTab::new("a", "Duplicada"), true),
            Err(DockError::DuplicateTab {
                panel: panel_id("p"),
                tab: "a".to_string()
            })
        );
        panel.active = 99;
        panel.normalize();
        assert_eq!(panel.active, 1);

        // `with_tab` encadeia e ativa a última; duplicata é ignorada.
        let built = Panel::new("q", DockSide::Bottom, 0.1)
            .with_tab(PanelTab::new("x", "X"))
            .with_tab(PanelTab::new("x", "X2"))
            .with_tab(PanelTab::new("y", "Y"));
        assert_eq!(built.tabs.len(), 2);
        assert_eq!(built.active, 1);
        assert_eq!(built.active_tab().map(|t| t.id.as_str()), Some("y"));
    }

    #[test]
    fn json_roundtrip_is_stable() {
        let layout = default_layout();
        let json = layout.serialize_json().expect("serializa");
        // JSON pretty e determinístico.
        assert!(json.contains("\"schema_version\": 1"));
        assert!(json.contains("\"Projeto\""));
        assert!(json.contains("\"Saída\""));
        assert!(json.lines().count() > 10);

        let parsed = DockLayout::deserialize_json(&json).expect("desserializa");
        assert_eq!(parsed, layout);
        let json_again = parsed.serialize_json().expect("serializa de novo");
        assert_eq!(json_again, json);
        assert_eq!(
            DockLayout::deserialize_json(&json_again).expect("roundtrip 2"),
            layout
        );

        // Roundtrip também após operações.
        let mut changed = default_layout();
        changed
            .move_tab(&panel_id("left"), "inspector", &panel_id("bottom"))
            .expect("move");
        changed
            .set_fraction(&panel_id("right"), 0.33)
            .expect("fração");
        changed.focus_panel(&panel_id("bottom")).expect("foco");
        changed
            .close_tab(&panel_id("bottom"), "console")
            .expect("fecha");
        let json = changed.serialize_json().expect("serializa");
        let back = DockLayout::deserialize_json(&json).expect("desserializa");
        assert_eq!(back, changed);
        assert_eq!(back.serialize_json().expect("serializa"), json);
    }

    #[test]
    fn json_defaults_allow_evolution_and_normalize_invalid_values() {
        // JSON mínimo: campos ausentes usam defaults.
        let minimal = r#"{
            "panels": [
                { "id": "left", "tabs": [{ "id": "p", "title": "P" }] }
            ],
            "focus": "left",
            "campo_futuro": { "x": 1 }
        }"#;
        let layout = DockLayout::deserialize_json(minimal).expect("minimal");
        assert_eq!(layout.schema_version, 1);
        assert_eq!(layout.panels.len(), 1);
        let panel = &layout.panels[0];
        assert_eq!(panel.side, DockSide::Left);
        assert_eq!(panel.active, 0);
        assert!(panel.visible);
        approx(panel.size_fraction, 0.20);
        assert!(!panel.tabs[0].dirty);
        assert_eq!(layout.focus, Some(panel_id("left")));
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Frações fora do limite e índices inválidos são normalizados.
        let dirty = r#"{
            "schema_version": 0,
            "panels": [
                { "id": "left", "side": "left", "tabs": [{"id":"a","title":"A"},{"id":"b","title":"B"}], "active": 9, "size_fraction": 0.95 },
                { "id": "right", "side": "right", "tabs": [{"id":"c","title":"C"}], "size_fraction": 0.95 },
                { "id": "left", "side": "right", "tabs": [{"id":"dup","title":"Dup"}], "size_fraction": 0.2 }
            ],
            "focus": "missing"
        }"#;
        let layout = DockLayout::deserialize_json(dirty).expect("dirty");
        assert_eq!(layout.schema_version, 1);
        assert_eq!(layout.panels.len(), 2);
        assert_eq!(layout.focus, None);
        let left = layout.panel(&panel_id("left")).expect("left");
        assert_eq!(left.active, 1);
        approx(left.size_fraction, 0.60);
        let right = layout.panel(&panel_id("right")).expect("right");
        approx(right.size_fraction, 0.10);
        assert!(layout.center_width_fraction() >= MIN_CENTER_FRACTION - EPSILON);
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // JSON inválido devolve erro de serialização legível.
        let err = DockLayout::deserialize_json("{ não é json").expect_err("inválido");
        assert!(matches!(err, DockError::Serialization(_)));
        assert!(err.to_string().contains("JSON"));

        // Campos ausentes em Panel/DockLayout usam os defaults.
        let empty = DockLayout::deserialize_json("{}").expect("vazio");
        assert_eq!(empty, DockLayout::new());
        let tab: PanelTab = serde_json::from_str(r#"{"id":"x"}"#).expect("tab default");
        assert_eq!(tab.id, "x");
        assert!(!tab.dirty);
        let side: DockSide = serde_json::from_str("\"bottom\"").expect("side");
        assert_eq!(side, DockSide::Bottom);
    }

    #[test]
    fn add_and_remove_panel_respect_invariants() {
        let mut layout = DockLayout::new();
        assert!(layout.is_empty_layout());
        let mut left = Panel::new("left", DockSide::Left, 0.9);
        left.tabs.push(PanelTab::new("a", "A"));
        layout.add_panel(left).expect("add left");
        approx(
            layout.panel(&panel_id("left")).expect("left").size_fraction,
            MAX_FRACTION,
        );

        let right = Panel::new("right", DockSide::Right, 0.5).with_tab(PanelTab::new("b", "B"));
        layout.add_panel(right).expect("add right");
        approx(
            layout
                .panel(&panel_id("right"))
                .expect("right")
                .size_fraction,
            0.10,
        );
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        assert_eq!(
            layout.add_panel(Panel::new("left", DockSide::Left, 0.2)),
            Err(DockError::DuplicatePanel(panel_id("left")))
        );
        layout.focus_panel(&panel_id("left")).expect("foco");
        let removed = layout.remove_panel(&panel_id("left")).expect("remove");
        assert_eq!(removed.id, panel_id("left"));
        assert_eq!(layout.focus, None);
        assert!(layout.remove_panel(&panel_id("left")).is_none());

        // Remover painel não focado preserva o foco.
        layout.focus_panel(&panel_id("right")).expect("foco");
        layout.remove_panel(&panel_id("right"));
        assert_eq!(layout.focus, None);
    }

    impl DockLayout {
        fn is_empty_layout(&self) -> bool {
            self.panels.is_empty() && self.focus.is_none() && self.schema_version == SCHEMA_VERSION
        }
    }

    #[test]
    fn bottom_budget_is_shared_by_visible_bottom_panels() {
        let mut layout = default_layout(); // bottom = 0.24
        let extra = Panel::new("bottom-2", DockSide::Bottom, 0.9)
            .with_tab(PanelTab::new("x", "Extra inferior"));
        layout.add_panel(extra).expect("cabe no orçamento");
        let bottom2 = layout.panel(&panel_id("bottom-2")).expect("bottom-2");
        approx(bottom2.size_fraction, 0.36); // 0.60 - 0.24
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());
        assert!(layout.center_height_fraction() >= 0.40 - 1e-5);

        // Aumentar o bottom original além do disponível é limitado a 0.24.
        approx(
            layout
                .set_fraction(&panel_id("bottom"), 0.50)
                .expect("clamp"),
            0.24,
        );
        // Um terceiro painel inferior visível não cabe (mínimo 0.10).
        let third = Panel::new("bottom-3", DockSide::Bottom, 0.10)
            .with_tab(PanelTab::new("y", "Outro inferior"));
        assert_eq!(
            layout.add_panel(third),
            Err(DockError::InsufficientSpace {
                side: DockSide::Bottom
            })
        );

        // Ocultar bottom-2 libera espaço para bottom crescer até 0.55...
        layout
            .toggle_visible(&panel_id("bottom-2"))
            .expect("oculta");
        approx(
            layout
                .set_fraction(&panel_id("bottom"), 0.55)
                .expect("cresce"),
            0.55,
        );
        // ... mas mostrar bottom-2 com 0.55 ocupado exigiria mais 0.10 (> 0.60).
        assert_eq!(
            layout.toggle_visible(&panel_id("bottom-2")),
            Err(DockError::InsufficientSpace {
                side: DockSide::Bottom
            })
        );
        // Reduzindo bottom para 0.50, bottom-2 volta com 0.10.
        layout
            .set_fraction(&panel_id("bottom"), 0.50)
            .expect("reduz");
        assert!(layout
            .toggle_visible(&panel_id("bottom-2"))
            .expect("mostra"));
        approx(
            layout
                .panel(&panel_id("bottom-2"))
                .expect("bottom-2")
                .size_fraction,
            0.10,
        );
        assert!(layout.validate().is_empty(), "{:?}", layout.validate());

        // Função livre é equivalente ao método associado.
        assert_eq!(default_eda_layout(), DockLayout::default_eda_layout());
    }

    #[test]
    fn dock_error_display_messages() {
        let errors = [
            DockError::PanelNotFound(panel_id("x")),
            DockError::DuplicatePanel(panel_id("x")),
            DockError::TabNotFound {
                panel: panel_id("p"),
                tab: "t".into(),
            },
            DockError::DuplicateTab {
                panel: panel_id("p"),
                tab: "t".into(),
            },
            DockError::NoActiveTab(panel_id("p")),
            DockError::InsufficientSpace {
                side: DockSide::Left,
            },
            DockError::Serialization("bad".into()),
        ];
        for error in errors {
            assert!(!error.to_string().is_empty());
        }
    }
}
