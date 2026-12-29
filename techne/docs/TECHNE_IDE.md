# techne IDE — estudo de Zed e Neovim

Estudo para evoluir o modo **IDE** do dev studio do Techne (que passa a aparecer
na interface como **techne IDE**) usando como referência arquitetural o **Zed**
e o **Neovim**. O objetivo não é copiar código nem trocar a stack (o Techne é
Rust + egui, com estado em `.anima/techne/dev.json`): é aproveitar as decisões
de arquitetura, produto e fluxo de trabalho que fizeram essas duas ferramentas
serem boas de usar por anos.

> Estado atual no código: `Mode::Ide`, a chave `"ide"` do `dev.json` e
> `StudioKind::Dev` continuam iguais por compatibilidade. A UI já mostra
> **techne IDE** no seletor, no cabeçalho e no `Mode::label()`; nenhum arquivo
> ou configuração antiga precisa migrar.

## 1. O que existe hoje no techne IDE

| Área | Arquivo | O que já faz | Limite principal |
|------|---------|--------------|------------------|
| Buffers e edição | `techne/src/studios/dev/text.rs` | `Buffer` com texto, `saved`, pilhas de undo/redo por buffer (limite 256), tokenizer real para `rs`, `gd`, `json`, `toml`, `md`, gutter de linhas alteradas, `find_all`, árvore de arquivos | Undo guarda só texto (não devolve seleção/cursor); sem detecção de mudança externa; sem encoding/EOL |
| Tela e comandos | `techne/src/studios/dev.rs` | Árvore, abas, breadcrumbs, números de linha, `Cmd/Ctrl+Shift+P` (paleta), `Cmd/Ctrl+S`, `Cmd/Ctrl+F`, `Cmd/Ctrl+Shift+F/Z`, `Ctrl+\`` terminal; integração com histórico unificado | Atalhos espalhados em `input_mut` manuais; risco de conflito com comandos globais; sem keymap por contexto |
| Busca no projeto | `techne/src/studios/dev/code_search.rs` | Caminhada no projeto com limites (400 hits, 3000 arquivos, profundidade 8), pula `target`, `node_modules`, `dist`, `build`, `.git` | `SearchPanel::run` roda **síncrono na thread da UI**; sem cancelar busca anterior; sem replace/glob/regex |
| LSP | `techne/src/studios/dev/code_lsp.rs` | Cliente JSON-RPC por stdio com framing `Content-Length`, `FrameDecoder`, thread leitora, diagnóstico/hover/completion básicos, servidor opcional | Cobertura parcial de capacidades, sem gerenciar ciclo de vida por workspace/buffer nem aplicar `WorkspaceEdit` |
| Terminal | `techne/src/studios/dev/code_terminal.rs` | Executa comando no diretório do projeto, stdout/stderr em threads, histórico, `process_group(0)` e kill do grupo no `parar`, `Drop` encerra processo | Sem PTY interativo; um comando por vez; sem tarefas persistentes por workspace |

O código atual já está muito bom para um editor embutido. O que falta é
**disciplina de arquitetura**: não deixar estado global crescer, não bloquear a
UI com I/O e não perder dados do usuário em conflitos de arquivo.

## 2. Zed — lições arquiteturais

O Zed (zed-industries/zed, Rust, licença GPL) foi construído como um editor
nativo de alta performance com colaboração em tempo real. Os pontos que
importam para o techne IDE:

### 2.1 Separação entre modelo, visão e processo

- O editor nasceu em volta de um **buffer de texto versionado** com operações
  transacionais, cursores/seleções múltiplas e histórico undo/redo próprio. A
  UI apenas desenha; não é dona da lógica de edição.
- O app usa um **protocolo RPC tipado** entre camadas (e permite rodar partes
  como processo/headless, incluindo colaboração). Isso dá testabilidade e
  isolamento: um travamento de LSP, busca ou terminal não deveria travar a
  edição.
- **GPUI** renderiza na GPU; a lição para nosotros não é adotar GPUI, mas
  **não fazer trabalho pesado no frame**: layout barato, caches por versão,
  tarefas em segundo plano e repaint sob demanda.

### 2.2 Registro de comandos e keymaps com contexto

- Toda ação é um **comando nomeado** (`editor::Save`, `workspace::ToggleLeftDock`
  etc.) com handler, condição de disponibilidade e **contexto** (editor,
  workspace, terminal, modo vim).
- Os atalhos vêm de um **keymap.json** com predicados (`context = "Editor &&
  vim_mode == normal"`), e a paleta de comandos mostra o atalho efetivo.
- Conflitos são resolvidos por prioridade e contexto, não por `if key == ...`
  espalhado em cada tela. É exatamente o que falta hoje no `dev.rs`: os
  `consume_key` de `codigo()` competem com atalhos globais e dependem de a tela
  estar em foco.

### 2.3 Projeto, árvore e busca

- O Zed abstrai o projeto atrás de **worktrees** (uma ou mais raízes), com
  caminhos relativos seguros, snapshots e exclusão de diretórios gerados.
- A **busca no projeto** é incremental, roda fora da UI, mostra streaming de
  resultados e pode ser cancelada quando a consulta muda. O buffer aberto é
  atualizado por versão/edição, não por varredura a cada tecla.
- **Tree-sitter** é usado para parse incremental e syntax highlighting com
  edição por intervalo, não por retokenizar o arquivo inteiro a cada frame.

### 2.4 LSP e tarefas

- O LSP é um cliente assíncrono com **ciclo de vida por workspace**:
  inicialização/negociação de capacidades, `didOpen`/`didChange` por buffer
  aberto, `didClose` ao fechar, shutdown e kill ao trocar de projeto.
- Diagnósticos, hover, completion, code actions, rename e formatação são
  **visões sobre dados versionados**; edições do LSP voltam como
  `WorkspaceEdit` aplicado pelo modelo de buffers com undo transacional.
- Tarefas (`tasks.json`) rodam comandos do projeto e casam a saída com
  **problemas** (regex/problem matcher) alimentando o painel de diagnósticos.
- Extensões são isoladas (WASM) e o terminal usa **PTY** real com grupos de
  processos.

### 2.5 O que o Zed faz bem e vale copiar

1. Comandos nomeados + keymap contextual + paleta como fonte de verdade.
2. Buffer transacional com undo/redo e múltiplos cursores/seleções.
3. I/O (busca, LSP, tarefas, preview) sempre fora da thread de UI, cancelável.
4. Sessão de projeto com worktree, abas, painéis e estado persistido.
5. Colaboração e RPC só fazem sentido depois que modelo de buffer e comandos
   estiverem limpos; não começar por aí.

### 2.6 O que não copiar agora

- GPUI/troca de renderer: o Techne já é egui e tem um design próprio.
- Colaboração CRDT completa e extensões WASM: escopo grande demais para o
  estágio atual.
- Processo separado para tudo: pode virar complexidade operacional; começar
  com threads + canais e só isolar LSP/terminal se necessário.

## 3. Neovim — lições de modelo e fluxo

O Neovim (neovim/neovim, licença Apache-2.0) é um fork moderno do Vim. A
grande contribuição dele não é “ser modal”, é ter um **modelo de editor
pequeno, estável e extensível por API**.

### 3.1 Buffer, janela e tabpage

- **Buffer** é o conteúdo de um arquivo (texto, opções locais, undo, variáveis
  `b:`). **Window** é uma viewport sobre um buffer (cursor, scroll, folds,
  número de linha). **Tabpage** é uma coleção de janelas. O mesmo buffer pode
  aparecer em duas janelas com cursores independentes.
- O techne IDE hoje tem `Vec<Buffer>` + uma aba ativa. Adotar o trio
  buffer/window/tabpage cedo evita refatorar depois quando entrarem splits,
  preview de arquivo e “abrir no lado”.

### 3.2 Undo tree e persistência

- O Neovim mantém **undo tree** (não só pilha), com marca de “saved” por
  arquivo, `undofile` persistente e swap/backup para recuperação.
- Para o techne, a versão mínima é: undo com seleção/cursor, marca de save
  correta (desfazer depois de salvar deixa o buffer sujo), agrupamento de
  digitação em transações e backup de recuperação em `.anima/techne/backups/`
  (o PCB já tem esse padrão).

### 3.3 API, RPC e scripting

- Quase tudo é exposto por **`nvim_*` API** sobre MessagePack-RPC: um cliente
  externo pode controlar o editor (UIs remotas, testes, integrações). Existe
  modo **headless** sem UI para rodar testes/CI.
- A configuração e plugins usam **Lua** com eventos (`autocmd`), opções,
  mapeamentos locais ao buffer e namespaces (ex.: diagnósticos). É o oposto de
  “cada recurso tem seu if hardcoded”: os recursos conversam por API/eventos.

### 3.4 Extmarks, diagnósticos e LSP

- **Extmarks** ancoram marcas ao texto (não a deslocamentos em bytes): elas
  acompanham edições, inserções e deleções. É a base de diagnósticos, signos
  de gutter, realce de busca e anotações sem recalcular tudo a cada tecla.
- O cliente LSP embutido (`vim.lsp`) usa o mesmo modelo de buffer/posição do
  editor e um namespace de diagnósticos independente de UI; o painel
  `vim.diagnostic` só desenha esses dados.
- Tree-sitter é incremental e alimentado pelos buffers abertos; plugins não
  precisam reimplementar parser.

### 3.5 Modalidade, keymaps e “which key”

- Modos explícitos (`normal`, `insert`, `visual`, `terminal`, `command-line`)
  definem quem consome cada tecla. Mapeamentos são locais ao buffer quando
  preciso, aceitam `<Cmd>` (comando sem mudar de modo), sequências com
  `timeoutlen` e teclas líderes.
- O comando `:help` é primeira classe, e `:checkhealth` diagnostica o ambiente.
  A mensagem para o techne IDE: atalhos e ajuda precisam ser **descobríveis**,
  não só existir.

### 3.6 Processos e terminal

- Jobs (`jobstart`), canais e terminais são cidadãos de primeira classe, com
  callbacks/eventos, captura de saída e encerramento explícito. O terminal
  interativo usa PTY de verdade.
- O techne já tem a base certa no `code_terminal.rs` (grupo de processos e
  kill em `Drop`); falta transformar isso em painel de tarefas com histórico
  por projeto e, se necessário, PTY.

## 4. Diagnóstico do techne IDE atual

### P0 — antes de crescer a IDE

| ID | Problema | Onde | Direção |
|----|----------|------|---------|
| P0.1 | Atalhos tratados manualmente em `codigo()`, sem contexto nem registro único; risco de roubar teclas de texto ou depender de foco | `dev.rs::codigo` | Registro de comandos + keymap por contexto (global/editor/terminal/paleta). `Ctrl/Cmd+S` sempre salva; teclas simples só fora de texto ou com foco no editor |
| P0.2 | Buffer pode sobrescrever mudança externa; escrita direta sem checagem de caminho; fechamento/troca pode perder alterações se um salvamento falhar | `text.rs::Buffer`, `dev.rs::open_file/save_buffers` | Caminho relativo validado dentro da raiz do workspace; gravação atômica; guardar mtime/hash; conflito externo vira aviso e recarga explícita; salvar tudo / confirmar saída já existe para PCB, estender a buffers |
| P0.3 | Busca e LSP não têm escopo de workspace rigoroso; busca pode incluir lixo; LSP sem ciclo de vida por projeto | `code_search.rs`, `code_lsp.rs` | Escopo = workspace/worktree ativo; ignorar ocultos/binários/symlinks para fora; LSP com `rootUri`, `workspaceFolders`, shutdown/kill ao trocar projeto/cofre; `didOpen/didChange/didClose` só para buffers abertos |
| P0.4 | Busca no projeto roda síncrona na UI; parse/highlight e pedidos LSP tendem a bloquear o frame | `code_search.rs::run`, `text.rs::highlight`, `code_lsp.rs` | Worker thread com canal, geração/cancelamento por consulta; parse/highlight por debounce e cache por `(versão, path)`; LSP request/response já em thread leitora, mas nunca esperar resposta na UI |
| P0.5 | Undo guarda só texto; não restaura seleção/cursor, não tem marca de save/transação; múltiplos cursores inexistentes | `text.rs::Buffer` | Undo transacional por buffer com `(texto, seleções, versão)`; agrupar digitação; marcar save point; undo após salvar mantém `dirty`; preparar modelo para cursor múltiplo |
| P0.6 | Processos do terminal: um por vez, morto só no `parar`/`Drop`; threads leitoras não têm ciclo de vida por workspace; sem tarefas | `code_terminal.rs` | Tabela de processos com `Child`/pid, encerramento em fechar workspace/app; tarefas nomeadas (`cargo test`, `godot --headless`) com saída e código de saída; PTY em etapa posterior |

### P1 — experiência completa de IDE

| ID | Entrega | Inspiração |
|----|---------|------------|
| P1.1 | Cliente LSP completo: hover, completion com documentação, signature help, goto definition/declaration/implementation, references, rename, code actions, formatação, símbolos de documento/workspace; aplicar `WorkspaceEdit` nos buffers com undo | Zed LSP + `vim.lsp` |
| P1.2 | Painel de problemas/quickfix: diagnósticos por arquivo/severidade, navegação, aplicar code action, contagem no status | `vim.diagnostic` + Zed diagnostics |
| P1.3 | Busca e substituição no projeto: incluir/excluir globs, regex, palavra inteira, case, streaming, substituir com prévia e undo por arquivo | Zed project search |
| P1.4 | Estrutura de símbolos/outline, árvore de arquivos com operações (novo/renomear/excluir), abas múltiplas, breadcrumbs; depois preview de arquivo sem abrir aba | Zed worktree + Neovim buffer/window |
| P1.5 | Panes/splits e sessão persistente: abas, buffers, posição de split, workspace recente, cursor/scroll por arquivo em `.anima/techne/ide/session.json` | Sessão/workspace do Zed + `mksession` do Vim |
| P1.6 | Edição robusta: UTF-8 estrito, encoding/EOL configuráveis, detecção de binário, arquivo grande sem highlight (ou virtualizado), detecção de linguagem por extensão/shebang | Neovim `fileformats`/detecção + Zed |
| P1.7 | Keymap e configuração: `keymap.json`/`settings.json` com contextos e overrides, paleta de comandos com atalho efetivo, dica de sequência (*which-key*), checagem de conflitos | Zed keymap + Neovim `:map`/`which-key` |
| P1.8 | Terminal PTY e tarefas com problem matcher: ANSI, input interativo, execução de build/test/run com saída casada em diagnósticos, git status/diff/gutter | Zed tasks/terminal + Neovim jobs/terminal |

## 5. Arquitetura proposta para o techne IDE

Manter o que já funciona e extrair o modo IDE de `dev.rs` (hoje ~4 mil linhas
com Engine, EDA e IDE juntos) para um módulo próprio, sem mudar os
identificadores de persistência:

```
techne/src/studios/dev/
  ide/
    mod.rs          ponto de entrada do techne IDE (chamado por dev_ui)
    workspace.rs    raiz/worktree, validação de caminho, árvore, arquivos externos
    buffer.rs       Buffer, seleção, undo transacional, encoding/EOL, backups
    keymap.rs       CommandId, contexto, mapping, sequência, resolução
    commands.rs     catálogo de comandos (UI + paleta)
    search.rs       busca/substituição assíncrona e cancelável
    lsp.rs          gerente de servidores por workspace + cliente JSON-RPC
    diagnostics.rs  namespace de diagnósticos (extmarks lógicos)
    tasks.rs        tarefas do projeto + problem matcher
    terminal.rs     processos/PTY e sessão
    ui/
      editor.rs     desenho do editor, decoradores, gutter, minimapa opcional
      tree.rs       árvore e abas
      panels.rs     busca, problemas, LSP, terminal
  text.rs           tokenizer/sintaxe atual (pode virar cache de parse)
  code_lsp.rs       base JSON-RPC/framing (pode ser absorvida por ide/lsp.rs)
  code_search.rs    busca atual (migrar para search.rs assíncrono)
  code_terminal.rs  terminal atual (base para tasks/terminal)
```

Compatibilidade obrigatória:

- `Mode::Ide` continua serializado como `"ide"` em `dev.json`;
- `from_key` continua aceitando `"código"`, `"code"`, `"zed"`;
- `StudioKind::Dev`, `TECHNE_DEV_MODE`, `TECHNE_DEV_TAB` e a paleta de
  comandos global continuam funcionando;
- o rótulo visível é **techne IDE** (já aplicado em `Mode::label()`, no
  seletor e no cabeçalho do dev studio);
- nada de `git mv` destrutivo antes de os testes e a paridade estarem cobertos.

## 6. Ordem de implementação sugerida

1. **P0.1 + P0.2**: comandos/keymap e proteção de buffers/caminhos. São
   baratos e evitam perda de dados e regressões de atalho enquanto o resto
   muda.
2. **P0.4 + P0.3**: tirar busca/parse/LSP da UI e prender tudo ao workspace.
3. **P0.5 + P0.6**: undo transacional e ciclo de vida de processos.
4. **P1.1 + P1.2**: LSP completo e painel de problemas (o que mais aproxima
   da sensação de IDE).
5. **P1.3 + P1.4**: busca/substituição e estrutura de arquivos/símbolos.
6. **P1.5 + P1.6 + P1.7 + P1.8**: sessão, encoding, keymap configurável e
   terminal/tarefas/PTY.

Critérios de aceitação por etapa: testes headless para (a) comandos não
roubarem teclas em campo de texto, (b) conflito externo detectado sem
sobrescrita, (c) busca antiga cancelada ao mudar consulta/workspace, (d) LSP
encerrado ao fechar workspace, (e) undo restaurando seleção e marca de save,
(f) processo filho morto ao fechar o terminal/app; nenhuma operação de I/O
pesada na thread de UI em teste de frame.

## 7. Licenças e escopo

- O Zed é GPL; o Neovim é Apache-2.0. Nada de código é copiado: o estudo usa
  apenas ideias de arquitetura, produto e fluxo. Se algum trecho de referência
  for reutilizado no futuro, a licença e os avisos de terceiros precisam ser
  conferidos antes.
- O techne IDE não substitui o VS Code/Zed para projetos gigantes; o alvo é
  ser a IDE confortável do ecossistema Anima/Techne: Rust, GDScript, JSON,
  TOML, Markdown e os formatos do cofre, integrada ao histórico unificado e
  ao cofre.

## 9. Estado da implementação

- **P0.1 implementado** em `techne/src/studios/dev/keymap.rs`: comando/atalho
  único, contexto (`Anywhere` × `EditorOrFree`), comparação exata de
  modificadores (Alt/AltGr/⌥ e Shift extras não disparam) e testes de
  `resolve`.
- **P0.2 implementado** em `techne/src/studios/dev/safe_path.rs`,
  `text.rs` e `dev.rs`: caminho relativo validado dentro da raiz (inclusive
  contra symlink final e saída por symlink), hash FNV do conteúdo além do
  `mtime`, conflito externo detectado sem sobrescrever, recarga automática de
  buffer limpo, "manter minhas edições"/"recarregar do disco", confirmação ao
  fechar aba suja (salvando o buffer certo, não a aba ativa), bloqueio de
  troca de pasta com buffer sujo e proteção do clique/atalho por contexto.
- Os P0.3–P0.6 e P1.1–P1.8 seguem como próximos passos na ordem da seção 6.

## 10. Fontes consultadas

- Zed — repositório e documentação: https://github.com/zed-industries/zed ·
  https://zed.dev/docs/
- Zed — arquitetura de extensões, keymaps e configurações:
  https://zed.dev/docs/extensions · https://zed.dev/docs/key-bindings ·
  https://zed.dev/docs/configuring-zed
- Neovim — repositório e documentação: https://github.com/neovim/neovim ·
  https://neovim.io/doc/
- Neovim — API e RPC: `:help api` · `:help rpc` ·
  https://neovim.io/doc/user/api.html
- Neovim — LSP, treesitter, diagnósticos e extmarks: `:help lsp` ·
  `:help treesitter` · `:help diagnostic` · `:help api-extmark`
- Neovim — jobs, canais, terminal e undo: `:help job` · `:help channel` ·
  `:help terminal` · `:help undo-persistence`
- Estado atual do Techne: `techne/src/studios/dev.rs`,
  `techne/src/studios/dev/text.rs`,
  `techne/src/studios/dev/code_search.rs`,
  `techne/src/studios/dev/code_lsp.rs`,
  `techne/src/studios/dev/code_terminal.rs` e `techne/docs/ESTUDIOS.md`.
