//! Modelo de foco, navegação por teclado e árvore de acessibilidade (AccessKit).
//!
//! Este módulo é Rust puro e testável, pensado para ser adaptado tanto ao
//! backend egui quanto ao backend nativo futuro:
//!
//! * [`FocusRing`] mantém a ordem de tabulação e move o foco com `next`/`prev`
//!   (com wrapping), pulando nós desabilitados;
//! * [`A11yRole`], [`A11yAction`] e [`A11yNode`] descrevem papel, nome,
//!   descrição, estado e ações de cada elemento;
//! * [`A11yTree`] mantém a hierarquia (raízes e filhos na ordem de inserção),
//!   achata em pré-ordem determinística, busca por nome, calcula a ordem de
//!   foco e executa ações retornando um [`A11yEvent`] para o callback da UI.
//!
//! # Teclado, foco, IME e atalhos (contrato)
//!
//! * **Tab / Shift+Tab** percorrem [`A11yTree::focusable_order`] através de um
//!   [`FocusRing`]; nós `disabled` são pulados e o foco dá a volta nas pontas.
//! * **Enter / Espaço** disparam `Activate` no nó focado; **Espaço** em
//!   checkbox/radio dispara `Toggle`; **setas** em `TreeItem` disparam
//!   `Expand`/`Collapse` e movem entre irmãos; **Escape** fecha diálogos/paleta.
//! * **Atalhos globais** são resolvidos pelo keymap (`crate::commands`) *depois*
//!   que o campo focado tiver a chance de consumir a tecla. A pilha de escopos
//!   deve colocar `CommandPalette` no topo quando a paleta estiver aberta.
//! * **IME**: enquanto um `TextField` está em composição (texto pré-edit
//!   ativo), teclas imprimíveis, Enter e Escape pertencem ao IME e *não* devem
//!   ser encaminhadas ao keymap nem virar ações de acessibilidade; apenas
//!   teclas de navegação explícitas (Tab, setas com modificadores) seguem o
//!   fluxo normal. O estado de composição vive na camada de entrada (backend);
//!   este módulo modela o foco e as ações resultantes.
//! * **AccessKit**: [`A11yRole`] mapeia para `accesskit::Role` no adaptador;
//!   `flatten_preorder` fornece a ordem determinística de nós (pais antes dos
//!   filhos) para construir a árvore virtual; `apply_action` recebe as ações
//!   pedidas por leitores de tela (`activate`, `focus`, `toggle`, `expand`,
//!   `collapse`) e devolve o evento a ser despachado pela aplicação, além de
//!   atualizar o estado local (`focused`, `checked`, `expanded`).
//!
//! Ações não alteram o callback diretamente: [`A11yTree::apply_action`] retorna
//! [`A11yEvent`] e [`A11yTree::apply_action_with`] também invoca um callback
//! síncrono, mantendo o modelo desacoplado de closures guardadas na árvore.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::str::FromStr;

/// Identificador de um nó focável/navegável.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FocusId(String);

impl FocusId {
    /// Cria um identificador.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Retorna o identificador como `&str`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FocusId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for FocusId {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<&FocusId> for FocusId {
    fn from(value: &FocusId) -> Self {
        value.clone()
    }
}

impl From<String> for FocusId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl AsRef<str> for FocusId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Papel semântico de um nó de acessibilidade.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum A11yRole {
    /// Botão.
    #[default]
    Button,
    /// Aba de painel/notebook.
    Tab,
    /// Item de árvore (hierarquia de projeto, camadas, etc.).
    TreeItem,
    /// Campo de texto.
    TextField,
    /// Canvas de desenho (placa, esquemático, 3D, Gerber...).
    Canvas,
    /// Painel/região.
    Panel,
    /// Mensagem/barra de status.
    Status,
    /// Item de menu/contexto.
    MenuItem,
    /// Caixa de seleção.
    Checkbox,
    /// Botão de rádio.
    Radio,
    /// Controle deslizante.
    Slider,
    /// Link.
    Link,
    /// Cabeçalho.
    Heading,
    /// Lista.
    List,
    /// Item de lista.
    ListItem,
    /// Diálogo/modal.
    Dialog,
    /// Tooltip/dica.
    Tooltip,
    /// Separador visual.
    Separator,
}

impl A11yRole {
    /// Todos os papéis em ordem determinística.
    pub const ALL: [Self; 18] = [
        Self::Button,
        Self::Tab,
        Self::TreeItem,
        Self::TextField,
        Self::Canvas,
        Self::Panel,
        Self::Status,
        Self::MenuItem,
        Self::Checkbox,
        Self::Radio,
        Self::Slider,
        Self::Link,
        Self::Heading,
        Self::List,
        Self::ListItem,
        Self::Dialog,
        Self::Tooltip,
        Self::Separator,
    ];

    /// Nome canônico (snake_case, estável para serialização e AccessKit).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Tab => "tab",
            Self::TreeItem => "tree_item",
            Self::TextField => "text_field",
            Self::Canvas => "canvas",
            Self::Panel => "panel",
            Self::Status => "status",
            Self::MenuItem => "menu_item",
            Self::Checkbox => "checkbox",
            Self::Radio => "radio",
            Self::Slider => "slider",
            Self::Link => "link",
            Self::Heading => "heading",
            Self::List => "list",
            Self::ListItem => "list_item",
            Self::Dialog => "dialog",
            Self::Tooltip => "tooltip",
            Self::Separator => "separator",
        }
    }

    /// Faz o parse do nome canônico (aceita também aliases com hífen/espaço).
    pub fn parse(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        let role = match normalized.as_str() {
            "button" => Self::Button,
            "tab" => Self::Tab,
            "tree_item" | "treeitem" => Self::TreeItem,
            "text_field" | "textfield" => Self::TextField,
            "canvas" => Self::Canvas,
            "panel" => Self::Panel,
            "status" => Self::Status,
            "menu_item" | "menuitem" => Self::MenuItem,
            "checkbox" => Self::Checkbox,
            "radio" => Self::Radio,
            "slider" => Self::Slider,
            "link" => Self::Link,
            "heading" => Self::Heading,
            "list" => Self::List,
            "list_item" | "listitem" => Self::ListItem,
            "dialog" => Self::Dialog,
            "tooltip" => Self::Tooltip,
            "separator" => Self::Separator,
            _ => return None,
        };
        Some(role)
    }

    /// Ações habilitadas por padrão para o papel.
    pub fn default_actions(self) -> Vec<A11yAction> {
        use A11yAction::*;
        match self {
            Self::Button | Self::Tab | Self::MenuItem | Self::Link | Self::ListItem => {
                vec![Activate, Focus]
            }
            Self::TreeItem => vec![Activate, Focus, Expand, Collapse],
            Self::TextField | Self::Slider => vec![Focus, Activate],
            Self::Canvas => vec![Focus],
            Self::Checkbox | Self::Radio => vec![Activate, Focus, Toggle],
            Self::Panel
            | Self::Status
            | Self::Heading
            | Self::List
            | Self::Dialog
            | Self::Tooltip
            | Self::Separator => Vec::new(),
        }
    }

    /// `true` se o papel participa da ordem de tabulação por padrão.
    pub const fn is_focusable(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Tab
                | Self::TreeItem
                | Self::TextField
                | Self::Canvas
                | Self::MenuItem
                | Self::Checkbox
                | Self::Radio
                | Self::Slider
                | Self::Link
                | Self::ListItem
        )
    }
}

impl fmt::Display for A11yRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for A11yRole {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value).ok_or_else(|| format!("papel de acessibilidade desconhecido: {value}"))
    }
}

/// Ações que um nó de acessibilidade pode receber.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum A11yAction {
    /// Ativar (clique/Enter/Espaço): dispara o comando associado.
    Activate,
    /// Mover o foco de teclado para o nó.
    Focus,
    /// Alternar o estado marcado (`checked`).
    Toggle,
    /// Expandir um nó hierárquico (`expanded = true`).
    Expand,
    /// Recolher um nó hierárquico (`expanded = false`).
    Collapse,
}

impl A11yAction {
    /// Todas as ações em ordem determinística.
    pub const ALL: [Self; 5] = [
        Self::Activate,
        Self::Focus,
        Self::Toggle,
        Self::Expand,
        Self::Collapse,
    ];

    /// Nome canônico em minúsculas (`activate`, `focus`, `toggle`, `expand`, `collapse`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::Focus => "focus",
            Self::Toggle => "toggle",
            Self::Expand => "expand",
            Self::Collapse => "collapse",
        }
    }

    /// Parse tolerante (maiúsculas/minúsculas e espaços nas pontas).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "activate" => Some(Self::Activate),
            "focus" => Some(Self::Focus),
            "toggle" => Some(Self::Toggle),
            "expand" => Some(Self::Expand),
            "collapse" => Some(Self::Collapse),
            _ => None,
        }
    }
}

impl fmt::Display for A11yAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for A11yAction {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value).ok_or_else(|| format!("ação de acessibilidade desconhecida: {value}"))
    }
}

/// Nó da árvore de acessibilidade.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct A11yNode {
    /// Identificador único do nó.
    pub id: FocusId,
    /// Papel semântico.
    pub role: A11yRole,
    /// Nome anunciado por leitores de tela.
    pub name: String,
    /// Descrição/dica adicional.
    pub description: String,
    /// Se o nó está desabilitado (não recebe foco nem ações).
    pub disabled: bool,
    /// Se o nó está selecionado.
    pub selected: bool,
    /// Estado marcado (checkbox/radio/toggle).
    pub checked: bool,
    /// Estado expandido (itens de árvore/painéis expansíveis).
    pub expanded: bool,
    /// Ações permitidas neste nó.
    pub actions: Vec<A11yAction>,
}

impl Default for A11yNode {
    fn default() -> Self {
        Self {
            id: FocusId::default(),
            role: A11yRole::Button,
            name: String::new(),
            description: String::new(),
            disabled: false,
            selected: false,
            checked: false,
            expanded: false,
            actions: Vec::new(),
        }
    }
}

impl A11yNode {
    /// Cria um nó habilitado com as ações padrão do papel.
    pub fn new(id: impl Into<FocusId>, role: A11yRole, name: impl Into<String>) -> Self {
        let id = id.into();
        Self {
            id,
            role,
            name: name.into(),
            description: String::new(),
            disabled: false,
            selected: false,
            checked: false,
            expanded: false,
            actions: role.default_actions(),
        }
    }

    /// Define a descrição.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Define `disabled`.
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Define `selected`.
    pub fn with_selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Define `checked`.
    pub fn with_checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Define `expanded`.
    pub fn with_expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// Substitui a lista de ações.
    pub fn with_actions<I>(mut self, actions: I) -> Self
    where
        I: IntoIterator<Item = A11yAction>,
    {
        self.actions = actions.into_iter().collect();
        self
    }

    /// Acrescenta uma ação, se ainda não estiver presente.
    pub fn with_action(mut self, action: A11yAction) -> Self {
        if !self.actions.contains(&action) {
            self.actions.push(action);
        }
        self
    }

    /// `true` se o nó pode receber foco de teclado.
    pub fn is_focusable(&self) -> bool {
        !self.disabled && (self.role.is_focusable() || self.actions.contains(&A11yAction::Focus))
    }
}

/// Erros de operação na árvore de acessibilidade ou na execução de ações.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A11yError {
    /// Nó não encontrado.
    NodeNotFound(FocusId),
    /// Já existe um nó com este id.
    DuplicateNode(FocusId),
    /// O pai informado não existe.
    ParentNotFound(FocusId),
    /// Nome de ação desconhecido.
    UnknownAction(String),
    /// A ação não está na lista `actions` do nó.
    ActionNotAllowed {
        /// Nó alvo.
        node: FocusId,
        /// Ação pedida.
        action: String,
    },
    /// O nó está desabilitado.
    NodeDisabled(FocusId),
}

impl fmt::Display for A11yError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NodeNotFound(id) => write!(f, "nó de acessibilidade não encontrado: {id}"),
            Self::DuplicateNode(id) => write!(f, "nó de acessibilidade duplicado: {id}"),
            Self::ParentNotFound(id) => write!(f, "nó pai não encontrado: {id}"),
            Self::UnknownAction(action) => write!(f, "ação desconhecida: {action}"),
            Self::ActionNotAllowed { node, action } => {
                write!(f, "ação '{action}' não permitida no nó {node}")
            }
            Self::NodeDisabled(id) => write!(f, "nó desabilitado: {id}"),
        }
    }
}

impl std::error::Error for A11yError {}

/// Evento emitido por [`A11yTree::apply_action`] após executar uma ação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct A11yEvent {
    /// Nó alvo.
    pub node_id: FocusId,
    /// Papel do nó.
    pub role: A11yRole,
    /// Nome do nó no momento da ação.
    pub name: String,
    /// Ação executada.
    pub action: A11yAction,
    /// Estado `checked` resultante.
    pub checked: bool,
    /// Estado `expanded` resultante.
    pub expanded: bool,
    /// Estado `selected` resultante.
    pub selected: bool,
}

impl fmt::Display for A11yEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} em {} ({})",
            self.action, self.name, self.role, self.node_id
        )
    }
}

/// Árvore hierárquica de nós acessíveis.
///
/// A ordem das raízes e dos filhos é a ordem de inserção; nenhuma operação
/// depende da iteração de `HashMap`, portanto `flatten_preorder` e
/// `focusable_order` são determinísticos.
#[derive(Clone, Debug, Default)]
pub struct A11yTree {
    nodes: HashMap<FocusId, A11yNode>,
    roots: Vec<FocusId>,
    children: HashMap<FocusId, Vec<FocusId>>,
    parent: HashMap<FocusId, FocusId>,
    focused: Option<FocusId>,
}

impl A11yTree {
    /// Cria uma árvore vazia.
    pub fn new() -> Self {
        Self::default()
    }

    /// Quantidade de nós.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// `true` se não há nós.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// `true` se existe nó com este id.
    pub fn contains(&self, id: &FocusId) -> bool {
        self.nodes.contains_key(id)
    }

    /// Busca um nó pelo id.
    pub fn get(&self, id: &FocusId) -> Option<&A11yNode> {
        self.nodes.get(id)
    }

    /// Busca um nó mutável pelo id.
    pub fn get_mut(&mut self, id: &FocusId) -> Option<&mut A11yNode> {
        self.nodes.get_mut(id)
    }

    /// Id do nó com foco de acessibilidade, se houver.
    pub fn focused(&self) -> Option<&FocusId> {
        self.focused.as_ref()
    }

    /// Nó atualmente focado, se existir.
    pub fn focused_node(&self) -> Option<&A11yNode> {
        let id = self.focused.as_ref()?;
        self.nodes.get(id)
    }

    /// Limpa o foco da árvore.
    pub fn clear_focus(&mut self) {
        self.focused = None;
    }

    /// Insere um nó como raiz (falha em id duplicado).
    pub fn insert(&mut self, node: A11yNode) -> Result<(), A11yError> {
        let id = node.id.clone();
        if self.nodes.contains_key(&id) {
            return Err(A11yError::DuplicateNode(id));
        }
        self.nodes.insert(id.clone(), node);
        self.roots.push(id);
        Ok(())
    }

    /// Insere um nó como filho de `parent` (falha em id duplicado ou pai inexistente).
    pub fn insert_child(&mut self, parent: &FocusId, node: A11yNode) -> Result<(), A11yError> {
        let id = node.id.clone();
        if self.nodes.contains_key(&id) {
            return Err(A11yError::DuplicateNode(id));
        }
        if !self.nodes.contains_key(parent) {
            return Err(A11yError::ParentNotFound(parent.clone()));
        }
        self.nodes.insert(id.clone(), node);
        self.children
            .entry(parent.clone())
            .or_default()
            .push(id.clone());
        self.parent.insert(id, parent.clone());
        Ok(())
    }

    /// Remove um nó e toda a sua subárvore; devolve o nó removido.
    ///
    /// Se o nó focado pertencer à subárvore removida, o foco é limpo.
    pub fn remove(&mut self, id: &FocusId) -> Option<A11yNode> {
        let root = self.nodes.remove(id)?;
        if let Some(parent) = self.parent.remove(id) {
            if let Some(siblings) = self.children.get_mut(&parent) {
                siblings.retain(|child| child != id);
            }
        } else {
            self.roots.retain(|root_id| root_id != id);
        }
        let mut stack: Vec<FocusId> = Vec::new();
        if let Some(kids) = self.children.remove(id) {
            stack.extend(kids);
        }
        let mut removed_ids = vec![id.clone()];
        while let Some(current) = stack.pop() {
            removed_ids.push(current.clone());
            if let Some(kids) = self.children.remove(&current) {
                stack.extend(kids);
            }
            self.parent.remove(&current);
            self.nodes.remove(&current);
        }
        if let Some(focused) = &self.focused {
            if removed_ids.contains(focused) {
                self.focused = None;
            }
        }
        Some(root)
    }

    /// Achata a árvore em pré-ordem (raízes e filhos na ordem de inserção),
    /// devolvendo referências aos nós.
    pub fn flatten_preorder(&self) -> Vec<&A11yNode> {
        self.flatten_preorder_with_depth()
            .into_iter()
            .map(|(node, _)| node)
            .collect()
    }

    /// Achata a árvore em pré-ordem devolvendo `(nó, profundidade)`.
    pub fn flatten_preorder_with_depth(&self) -> Vec<(&A11yNode, usize)> {
        let mut result = Vec::with_capacity(self.nodes.len());
        let mut stack: Vec<(FocusId, usize)> =
            self.roots.iter().rev().map(|id| (id.clone(), 0)).collect();
        while let Some((id, depth)) = stack.pop() {
            if let Some(node) = self.nodes.get(&id) {
                result.push((node, depth));
                if let Some(kids) = self.children.get(&id) {
                    for child in kids.iter().rev() {
                        stack.push((child.clone(), depth + 1));
                    }
                }
            }
        }
        result
    }

    /// Ids dos nós em pré-ordem.
    pub fn flatten_preorder_ids(&self) -> Vec<FocusId> {
        self.flatten_preorder()
            .into_iter()
            .map(|node| node.id.clone())
            .collect()
    }

    /// Busca o primeiro nó (em pré-ordem) cujo nome, ignorando espaços nas
    /// pontas e maiúsculas/minúsculas, é igual a `name`.
    pub fn find_by_name(&self, name: &str) -> Option<&A11yNode> {
        let needle = name.trim().to_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.flatten_preorder()
            .into_iter()
            .find(|node| node.name.trim().to_lowercase() == needle)
    }

    /// Ids dos nós focáveis em ordem de tabulação (pré-ordem), excluindo
    /// desabilitados.
    pub fn focusable_order(&self) -> Vec<FocusId> {
        self.flatten_preorder()
            .into_iter()
            .filter(|node| node.is_focusable())
            .map(|node| node.id.clone())
            .collect()
    }

    /// Executa uma ação nomeada (`activate`, `focus`, `toggle`, `expand`,
    /// `collapse`) em um nó e retorna o evento resultante.
    ///
    /// Regras:
    ///
    /// * o nó precisa existir, estar habilitado e listar a ação em `actions`;
    /// * `focus` atualiza o foco da árvore;
    /// * `toggle` inverte `checked`;
    /// * `expand` define `expanded = true` e `collapse` define `expanded = false`;
    /// * `activate` não altera estado intrínseco; o efeito (executar comando)
    ///   é responsabilidade do chamador ao tratar o evento.
    pub fn apply_action(&mut self, id: &FocusId, action: &str) -> Result<A11yEvent, A11yError> {
        let parsed = A11yAction::parse(action)
            .ok_or_else(|| A11yError::UnknownAction(action.to_string()))?;
        let (role, name, disabled, actions) = {
            let node = self
                .nodes
                .get(id)
                .ok_or_else(|| A11yError::NodeNotFound(id.clone()))?;
            (
                node.role,
                node.name.clone(),
                node.disabled,
                node.actions.clone(),
            )
        };
        if disabled {
            return Err(A11yError::NodeDisabled(id.clone()));
        }
        if !actions.contains(&parsed) {
            return Err(A11yError::ActionNotAllowed {
                node: id.clone(),
                action: parsed.as_str().to_string(),
            });
        }
        let (checked, expanded, selected) = {
            let node = self
                .nodes
                .get_mut(id)
                .ok_or_else(|| A11yError::NodeNotFound(id.clone()))?;
            match parsed {
                A11yAction::Activate => {}
                A11yAction::Focus => {}
                A11yAction::Toggle => node.checked = !node.checked,
                A11yAction::Expand => node.expanded = true,
                A11yAction::Collapse => node.expanded = false,
            }
            (node.checked, node.expanded, node.selected)
        };
        if parsed == A11yAction::Focus {
            self.focused = Some(id.clone());
        }
        Ok(A11yEvent {
            node_id: id.clone(),
            role,
            name,
            action: parsed,
            checked,
            expanded,
            selected,
        })
    }

    /// Como [`A11yTree::apply_action`], mas também chama `callback` com o
    /// evento antes de devolvê-lo.
    pub fn apply_action_with<F>(
        &mut self,
        id: &FocusId,
        action: &str,
        mut callback: F,
    ) -> Result<A11yEvent, A11yError>
    where
        F: FnMut(&A11yEvent),
    {
        let event = self.apply_action(id, action)?;
        callback(&event);
        Ok(event)
    }
}

/// Anel de foco de teclado com ordem de tabulação e wrapping.
///
/// `next`/`prev` percorrem a ordem em ciclo, pulando ids marcados como
/// desabilitados (ou ausentes da ordem). Quando não há foco atual, `next`
/// começa no primeiro habilitado e `prev` no último. Se o nó focado for
/// desabilitado ou removido, o foco é limpo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FocusRing {
    order: Vec<FocusId>,
    disabled: HashSet<FocusId>,
    focused: Option<FocusId>,
}

impl FocusRing {
    /// Anel vazio.
    pub fn new() -> Self {
        Self::default()
    }

    /// Cria um anel com a ordem informada (ids duplicados são ignorados).
    pub fn with_order<I>(order: I) -> Self
    where
        I: IntoIterator<Item = FocusId>,
    {
        let mut ring = Self::new();
        for id in order {
            ring.push(id);
        }
        ring
    }

    /// Constrói o anel a partir da árvore: inclui todos os nós focáveis por
    /// papel ou com ação `Focus` (inclusive os desabilitados, marcados para
    /// serem pulados), na ordem de tabulação da árvore.
    pub fn from_tree(tree: &A11yTree) -> Self {
        let mut ring = Self::new();
        for node in tree.flatten_preorder() {
            if node.role.is_focusable() || node.actions.contains(&A11yAction::Focus) {
                ring.push(node.id.clone());
                if node.disabled {
                    ring.set_disabled(&node.id, true);
                }
            }
        }
        ring
    }

    /// Ordem de tabulação.
    pub fn order(&self) -> &[FocusId] {
        &self.order
    }

    /// Quantidade de ids na ordem (incluindo desabilitados).
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// `true` se a ordem está vazia.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// `true` se o id está na ordem.
    pub fn contains(&self, id: &FocusId) -> bool {
        self.order.contains(id)
    }

    /// Adiciona um id ao final da ordem; devolve `false` se já existia.
    pub fn push(&mut self, id: FocusId) -> bool {
        if self.order.contains(&id) {
            return false;
        }
        self.order.push(id);
        true
    }

    /// Remove um id da ordem e dos desabilitados; limpa o foco se era o focado.
    pub fn remove(&mut self, id: &FocusId) -> bool {
        let existed = self.order.contains(id);
        self.order.retain(|current| current != id);
        self.disabled.remove(id);
        if self.focused.as_ref() == Some(id) {
            self.focused = None;
        }
        existed
    }

    /// Marca/desmarca um id como desabilitado.
    ///
    /// Desabilitar o nó atualmente focado limpa o foco.
    pub fn set_disabled(&mut self, id: &FocusId, disabled: bool) {
        if disabled {
            self.disabled.insert(id.clone());
            if self.focused.as_ref() == Some(id) {
                self.focused = None;
            }
        } else {
            self.disabled.remove(id);
        }
    }

    /// `true` se o id está marcado como desabilitado.
    pub fn is_disabled(&self, id: &FocusId) -> bool {
        self.disabled.contains(id)
    }

    /// Id atualmente focado, se houver.
    pub fn focused(&self) -> Option<&FocusId> {
        self.focused.as_ref()
    }

    /// Foca um id se ele existir na ordem e não estiver desabilitado.
    pub fn set_focus(&mut self, id: &FocusId) -> bool {
        if self.order.contains(id) && !self.disabled.contains(id) {
            self.focused = Some(id.clone());
            true
        } else {
            false
        }
    }

    /// Remove o foco atual.
    pub fn clear_focus(&mut self) {
        self.focused = None;
    }

    /// Move o foco para o próximo id habilitado, com wrapping.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&FocusId> {
        self.step(true)
    }

    /// Move o foco para o id habilitado anterior, com wrapping.
    pub fn prev(&mut self) -> Option<&FocusId> {
        self.step(false)
    }

    fn step(&mut self, forward: bool) -> Option<&FocusId> {
        let len = self.order.len();
        if len == 0 {
            self.focused = None;
            return None;
        }
        let current = self
            .focused
            .as_ref()
            .and_then(|focused| self.order.iter().position(|id| id == focused));
        for offset in 1..=len {
            let index = match current {
                Some(current_index) if forward => (current_index + offset) % len,
                Some(current_index) => (current_index + len - (offset % len)) % len,
                None if forward => offset - 1,
                None => len - offset,
            };
            if let Some(candidate) = self.order.get(index) {
                if !self.disabled.contains(candidate) {
                    self.focused = Some(candidate.clone());
                    return self.focused.as_ref();
                }
            }
        }
        self.focused = None;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> FocusId {
        FocusId::new(text)
    }

    #[test]
    fn focus_ring_next_prev_wrap_and_set_focus() {
        let ring_ids = [id("a"), id("b"), id("c")];
        let mut ring = FocusRing::with_order(ring_ids.clone());
        assert_eq!(ring.len(), 3);
        assert!(!ring.is_empty());
        assert!(ring.contains(&id("a")));
        assert!(!ring.contains(&id("z")));
        assert_eq!(ring.focused(), None);

        // Sem foco: next pega o primeiro; prev pega o último.
        assert_eq!(ring.next().map(FocusId::as_str), Some("a"));
        assert_eq!(ring.focused().map(FocusId::as_str), Some("a"));
        assert_eq!(ring.next().map(FocusId::as_str), Some("b"));
        assert_eq!(ring.next().map(FocusId::as_str), Some("c"));
        // Wrapping para frente.
        assert_eq!(ring.next().map(FocusId::as_str), Some("a"));
        // Wrapping para trás.
        assert_eq!(ring.prev().map(FocusId::as_str), Some("c"));
        assert_eq!(ring.prev().map(FocusId::as_str), Some("b"));

        // set_focus em id válido.
        assert!(ring.set_focus(&id("b")));
        assert_eq!(ring.focused(), Some(&id("b")));
        assert_eq!(ring.next().map(FocusId::as_str), Some("c"));
        // set_focus em id inexistente não muda o foco.
        assert!(!ring.set_focus(&id("z")));
        assert_eq!(ring.focused(), Some(&id("c")));

        // Sem foco e prev: último.
        ring.clear_focus();
        assert_eq!(ring.prev().map(FocusId::as_str), Some("c"));
        ring.clear_focus();
        assert_eq!(ring.prev().map(FocusId::as_str), Some("c"));

        // push duplicado é ignorado; remove limpa foco se necessário.
        assert!(!ring.push(id("a")));
        assert!(ring.push(id("d")));
        assert_eq!(ring.len(), 4);
        assert!(ring.remove(&id("c")));
        assert_eq!(ring.focused(), None);
        assert!(!ring.remove(&id("c")));
        assert_eq!(ring.order().len(), 3);

        // Anel vazio.
        let mut empty = FocusRing::new();
        assert!(empty.is_empty());
        assert!(empty.next().is_none());
        assert!(empty.prev().is_none());
        assert_eq!(empty.focused(), None);
    }

    #[test]
    fn focus_ring_skips_disabled_and_clears_focus_when_disabling_it() {
        let mut ring = FocusRing::with_order([id("a"), id("b"), id("c"), id("d")]);
        ring.set_disabled(&id("b"), true);
        assert!(ring.is_disabled(&id("b")));
        assert!(!ring.set_focus(&id("b")));
        assert_eq!(ring.focused(), None);

        assert_eq!(ring.next().map(FocusId::as_str), Some("a"));
        assert_eq!(ring.next().map(FocusId::as_str), Some("c")); // pula b
        assert_eq!(ring.next().map(FocusId::as_str), Some("d"));
        assert_eq!(ring.next().map(FocusId::as_str), Some("a")); // wrapping pula b
        assert_eq!(ring.prev().map(FocusId::as_str), Some("d"));
        assert_eq!(ring.prev().map(FocusId::as_str), Some("c"));
        assert_eq!(ring.prev().map(FocusId::as_str), Some("a")); // pula b

        // Desabilitar o focado limpa o foco; sem foco, next recomeça no primeiro.
        ring.set_focus(&id("c"));
        ring.set_disabled(&id("c"), true);
        assert_eq!(ring.focused(), None);
        assert_eq!(ring.next().map(FocusId::as_str), Some("a"));
        // Reabilitar volta a permitir foco.
        ring.set_disabled(&id("b"), false);
        assert!(ring.set_focus(&id("b")));
        assert_eq!(ring.focused(), Some(&id("b")));

        // Todos desabilitados -> sem foco.
        let mut all = FocusRing::with_order([id("x"), id("y")]);
        all.set_disabled(&id("x"), true);
        all.set_disabled(&id("y"), true);
        assert!(all.next().is_none());
        assert!(all.prev().is_none());
        assert_eq!(all.focused(), None);

        // with_order ignora duplicados.
        let ring = FocusRing::with_order([id("a"), id("a"), id("b")]);
        assert_eq!(ring.len(), 2);
    }

    #[test]
    fn role_and_action_names_parse_and_serialize() {
        for role in A11yRole::ALL {
            let json = serde_json::to_string(&role).expect("serializa");
            let back: A11yRole = serde_json::from_str(&json).expect("desserializa");
            assert_eq!(back, role);
            assert_eq!(role.as_str().parse::<A11yRole>(), Ok(role));
            assert_eq!(role.to_string(), role.as_str());
        }
        assert_eq!(A11yRole::parse("tree-item"), Some(A11yRole::TreeItem));
        assert_eq!(A11yRole::parse("TextField"), Some(A11yRole::TextField));
        assert_eq!(A11yRole::parse("menu item"), Some(A11yRole::MenuItem));
        assert_eq!(A11yRole::parse("nope"), None);
        assert!("nope".parse::<A11yRole>().is_err());
        assert_eq!(A11yRole::default(), A11yRole::Button);
        assert!(A11yRole::Canvas.is_focusable());
        assert!(A11yRole::Checkbox.is_focusable());
        assert!(!A11yRole::Panel.is_focusable());
        assert!(!A11yRole::Status.is_focusable());
        assert!(!A11yRole::Separator.is_focusable());

        for action in A11yAction::ALL {
            let json = serde_json::to_string(&action).expect("serializa");
            let back: A11yAction = serde_json::from_str(&json).expect("desserializa");
            assert_eq!(back, action);
            assert_eq!(action.as_str().parse::<A11yAction>(), Ok(action));
            assert_eq!(action.to_string(), action.as_str());
        }
        assert_eq!(A11yAction::parse("  TOGGLE "), Some(A11yAction::Toggle));
        assert_eq!(A11yAction::parse("collapse"), Some(A11yAction::Collapse));
        assert_eq!(A11yAction::parse("jump"), None);
        assert_eq!(
            A11yRole::Checkbox.default_actions(),
            vec![A11yAction::Activate, A11yAction::Focus, A11yAction::Toggle]
        );
        assert!(A11yRole::TreeItem
            .default_actions()
            .contains(&A11yAction::Expand));
        assert!(A11yRole::Panel.default_actions().is_empty());
    }

    fn sample_tree() -> A11yTree {
        let mut tree = A11yTree::new();
        let root = id("root");
        tree.insert(A11yNode::new(&root, A11yRole::Panel, "Janela"))
            .expect("root");
        tree.insert_child(
            &root,
            A11yNode::new("save", A11yRole::Button, "Salvar").with_description("Salvar .teda"),
        )
        .expect("save");
        tree.insert_child(&root, A11yNode::new("search", A11yRole::TextField, "Busca"))
            .expect("busca");
        tree.insert_child(
            &root,
            A11yNode::new("disabled-btn", A11yRole::Button, "Desabilitado").with_disabled(true),
        )
        .expect("disabled");
        tree.insert_child(
            &root,
            A11yNode::new("grid-check", A11yRole::Checkbox, "Grade").with_checked(true),
        )
        .expect("checkbox");
        tree.insert_child(
            &root,
            A11yNode::new("board-item", A11yRole::TreeItem, "Placa").with_expanded(true),
        )
        .expect("tree item");
        tree.insert_child(
            &root,
            A11yNode::new("canvas", A11yRole::Canvas, "Canvas da placa"),
        )
        .expect("canvas");
        tree.insert_child(&root, A11yNode::new("status", A11yRole::Status, "Pronto"))
            .expect("status");
        // Segunda raiz, com subárvore.
        let dialogs = id("dialogs");
        tree.insert(A11yNode::new(&dialogs, A11yRole::Panel, "Diálogos"))
            .expect("dialogs");
        tree.insert_child(&dialogs, A11yNode::new("ok", A11yRole::Button, "OK"))
            .expect("ok");
        tree
    }

    #[test]
    fn tree_preorder_is_deterministic_and_respects_insertion_order() {
        let tree = sample_tree();
        assert_eq!(tree.len(), 10);
        assert!(!tree.is_empty());
        assert_eq!(
            tree.flatten_preorder()
                .iter()
                .map(|n| n.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Janela",
                "Salvar",
                "Busca",
                "Desabilitado",
                "Grade",
                "Placa",
                "Canvas da placa",
                "Pronto",
                "Diálogos",
                "OK",
            ]
        );
        let ids = tree.flatten_preorder_ids();
        assert_eq!(ids[0], id("root"));
        assert_eq!(ids[1], id("save"));
        assert_eq!(ids[9], id("ok"));

        let with_depth = tree.flatten_preorder_with_depth();
        assert_eq!(with_depth[0].1, 0);
        assert_eq!(with_depth[1].1, 1);
        assert_eq!(with_depth[9].1, 1);

        // Duas chamadas produzem a mesma ordem.
        assert_eq!(tree.flatten_preorder_ids(), tree.flatten_preorder_ids());

        // Inserção duplicada e pai inexistente.
        assert_eq!(
            tree.clone()
                .insert(A11yNode::new("save", A11yRole::Button, "Dup")),
            Err(A11yError::DuplicateNode(id("save")))
        );
        assert_eq!(
            tree.clone().insert_child(
                &id("missing"),
                A11yNode::new("new", A11yRole::Button, "Novo")
            ),
            Err(A11yError::ParentNotFound(id("missing")))
        );
        assert_eq!(
            tree.clone()
                .insert_child(&id("root"), A11yNode::new("save", A11yRole::Button, "Dup")),
            Err(A11yError::DuplicateNode(id("save")))
        );

        // Nós de exemplo têm os estados certos.
        assert!(tree.get(&id("grid-check")).expect("existe").checked);
        assert!(tree.get(&id("board-item")).expect("existe").expanded);
        assert!(tree.get(&id("disabled-btn")).expect("existe").disabled);
        assert_eq!(
            tree.get(&id("save")).expect("existe").description,
            "Salvar .teda"
        );
        assert!(tree.get(&id("nope")).is_none());
    }

    #[test]
    fn find_by_name_is_case_insensitive_and_preorder() {
        let mut tree = sample_tree();
        assert_eq!(
            tree.find_by_name("salvar").map(|n| n.id.clone()),
            Some(id("save"))
        );
        assert_eq!(
            tree.find_by_name("  SALVAR ").map(|n| n.id.clone()),
            Some(id("save"))
        );
        assert!(tree.find_by_name("inexistente").is_none());
        assert!(tree.find_by_name("   ").is_none());

        // Nomes duplicados: vence o primeiro em pré-ordem.
        tree.insert_child(
            &id("root"),
            A11yNode::new("save2", A11yRole::Button, "Salvar"),
        )
        .expect("save2");
        assert_eq!(
            tree.find_by_name("Salvar").map(|n| n.id.clone()),
            Some(id("save"))
        );
    }

    #[test]
    fn focusable_order_and_focus_ring_from_tree_skip_disabled() {
        let tree = sample_tree();
        let focusable = tree.focusable_order();
        assert_eq!(
            focusable,
            vec![
                id("save"),
                id("search"),
                id("grid-check"),
                id("board-item"),
                id("canvas"),
                id("ok"),
            ]
        );

        let mut ring = FocusRing::from_tree(&tree);
        // O anel contém também o botão desabilitado, marcado para pular.
        assert!(ring.contains(&id("disabled-btn")));
        assert!(ring.is_disabled(&id("disabled-btn")));
        assert!(!ring.contains(&id("root")));
        assert!(!ring.contains(&id("status")));

        // Navegação segue exatamente a ordem focável e dá a volta.
        let mut visited = Vec::new();
        for _ in 0..focusable.len() {
            visited.push(ring.next().expect("próximo").clone());
        }
        assert_eq!(visited, focusable);
        assert_eq!(ring.next().map(FocusId::as_str), Some("save"));

        // Para trás a partir do primeiro vai para o último (OK).
        ring.set_focus(&id("save"));
        assert_eq!(ring.prev().map(FocusId::as_str), Some("ok"));
        assert_eq!(ring.prev().map(FocusId::as_str), Some("canvas"));

        // Nó com ação Focus explícita entra mesmo com papel não focável.
        let mut custom = A11yTree::new();
        custom
            .insert(
                A11yNode::new("panel", A11yRole::Panel, "Painel").with_action(A11yAction::Focus),
            )
            .expect("panel");
        custom
            .insert(A11yNode::new("btn", A11yRole::Button, "Botão"))
            .expect("btn");
        assert_eq!(custom.focusable_order(), vec![id("panel"), id("btn")]);
    }

    #[test]
    fn remove_deletes_subtree_and_cleans_focus() {
        let mut tree = sample_tree();
        // Foca um nó dentro da subárvore que será removida.
        tree.get_mut(&id("save")).expect("save").disabled = false;
        tree.apply_action(&id("save"), "focus").expect("foco");
        assert_eq!(tree.focused(), Some(&id("save")));
        assert_eq!(tree.focused_node().map(|n| n.name.as_str()), Some("Salvar"));

        // Remove a raiz "root": todos os filhos e netos somem.
        let removed = tree.remove(&id("root")).expect("remove root");
        assert_eq!(removed.id, id("root"));
        assert!(!tree.contains(&id("root")));
        assert!(!tree.contains(&id("save")));
        assert!(!tree.contains(&id("canvas")));
        assert!(tree.contains(&id("dialogs")));
        assert!(tree.contains(&id("ok")));
        assert_eq!(tree.len(), 2);
        assert_eq!(tree.focused(), None);
        assert_eq!(tree.flatten_preorder_ids(), vec![id("dialogs"), id("ok")]);

        // Remover folha remove do pai e permite reinserir.
        let removed = tree.remove(&id("ok")).expect("remove ok");
        assert_eq!(removed.name, "OK");
        assert_eq!(tree.len(), 1);
        tree.insert_child(
            &id("dialogs"),
            A11yNode::new("ok", A11yRole::Button, "OK 2"),
        )
        .expect("reinsere");
        assert_eq!(tree.len(), 2);
        assert!(tree.remove(&id("missing")).is_none());
        tree.clear_focus();
        assert_eq!(tree.focused(), None);
    }

    #[test]
    fn apply_action_activate_focus_toggle_expand_collapse() {
        let mut tree = sample_tree();
        // Activate em botão não muda estado e devolve evento.
        let event = tree.apply_action(&id("save"), "activate").expect("ativa");
        assert_eq!(event.node_id, id("save"));
        assert_eq!(event.role, A11yRole::Button);
        assert_eq!(event.name, "Salvar");
        assert_eq!(event.action, A11yAction::Activate);
        assert!(!event.checked);

        // Focus atualiza o foco da árvore.
        let event = tree.apply_action(&id("search"), "focus").expect("foco");
        assert_eq!(event.action, A11yAction::Focus);
        assert_eq!(tree.focused(), Some(&id("search")));

        // Toggle inverte checked e reflete no evento.
        let event = tree
            .apply_action(&id("grid-check"), "toggle")
            .expect("toggle");
        assert!(!event.checked);
        assert!(!tree.get(&id("grid-check")).expect("existe").checked);
        let event = tree
            .apply_action(&id("grid-check"), "TOGGLE")
            .expect("toggle 2");
        assert!(event.checked);
        assert!(tree.get(&id("grid-check")).expect("existe").checked);

        // Expand/Collapse em TreeItem.
        let event = tree
            .apply_action(&id("board-item"), "collapse")
            .expect("colapsa");
        assert!(!event.expanded);
        assert!(!tree.get(&id("board-item")).expect("existe").expanded);
        let event = tree
            .apply_action(&id("board-item"), "expand")
            .expect("expande");
        assert!(event.expanded);
        assert!(tree.get(&id("board-item")).expect("existe").expanded);

        // Callback é invocado com o evento.
        let mut seen: Vec<String> = Vec::new();
        let event = tree
            .apply_action_with(&id("save"), "activate", |ev| seen.push(ev.to_string()))
            .expect("callback");
        assert_eq!(seen.len(), 1);
        assert!(seen[0].contains("Salvar"));
        assert!(event.to_string().contains("activate"));
    }

    #[test]
    fn apply_action_errors_for_missing_disabled_or_disallowed() {
        let mut tree = sample_tree();
        assert_eq!(
            tree.apply_action(&id("missing"), "activate"),
            Err(A11yError::NodeNotFound(id("missing")))
        );
        assert_eq!(
            tree.apply_action(&id("save"), "jump"),
            Err(A11yError::UnknownAction("jump".to_string()))
        );
        assert_eq!(
            tree.apply_action(&id("disabled-btn"), "activate"),
            Err(A11yError::NodeDisabled(id("disabled-btn")))
        );
        // Status não tem ações.
        assert_eq!(
            tree.apply_action(&id("status"), "activate"),
            Err(A11yError::ActionNotAllowed {
                node: id("status"),
                action: "activate".to_string()
            })
        );
        // Ação existente em outro papel não permitida aqui.
        assert_eq!(
            tree.apply_action(&id("save"), "toggle"),
            Err(A11yError::ActionNotAllowed {
                node: id("save"),
                action: "toggle".to_string()
            })
        );
        // Foco não muda em erro.
        tree.apply_action(&id("save"), "focus").expect("foco");
        let _ = tree.apply_action(&id("save"), "toggle");
        assert_eq!(tree.focused(), Some(&id("save")));

        // Erros têm Display útil.
        for error in [
            A11yError::NodeNotFound(id("x")),
            A11yError::DuplicateNode(id("x")),
            A11yError::ParentNotFound(id("x")),
            A11yError::UnknownAction("x".into()),
            A11yError::ActionNotAllowed {
                node: id("x"),
                action: "y".into(),
            },
            A11yError::NodeDisabled(id("x")),
        ] {
            assert!(!error.to_string().is_empty());
        }
    }

    #[test]
    fn node_builders_and_json_roundtrip() {
        let node = A11yNode::new("n1", A11yRole::Checkbox, "Camada de cobre")
            .with_description("Exibe a camada F.Cu")
            .with_checked(true)
            .with_selected(true)
            .with_disabled(false)
            .with_expanded(true)
            .with_action(A11yAction::Expand)
            .with_action(A11yAction::Activate); // já existe: não duplica
        assert!(node.checked);
        assert!(node.selected);
        assert!(node.expanded);
        assert!(node.actions.contains(&A11yAction::Expand));
        assert_eq!(
            node.actions
                .iter()
                .filter(|a| **a == A11yAction::Activate)
                .count(),
            1
        );

        let json = serde_json::to_string(&node).expect("serializa");
        let back: A11yNode = serde_json::from_str(&json).expect("desserializa");
        assert_eq!(back, node);

        // with_actions substitui a lista; nó desabilitado não é focável.
        let custom = A11yNode::new("n2", A11yRole::Button, "X")
            .with_actions([A11yAction::Toggle])
            .with_disabled(true);
        assert_eq!(custom.actions, vec![A11yAction::Toggle]);
        assert!(!custom.is_focusable());

        // Default de A11yNode e parse via FromStr.
        let default = A11yNode::default();
        assert_eq!(default.role, A11yRole::Button);
        assert!(default.actions.is_empty());
        assert_eq!("toggle".parse::<A11yAction>(), Ok(A11yAction::Toggle));
        assert!("x".parse::<A11yAction>().is_err());
        assert_eq!(FocusId::from("a").as_str(), "a");
        assert_eq!(FocusId::from(String::from("b")).to_string(), "b");
        assert_eq!(FocusId::new("c").as_ref(), "c");
    }
}
