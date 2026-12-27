# auditoria do webcanvas

Auditoria honesta do webcanvas contra o que `docs/WEBCANVAS.md` promete.
Cada afirmação aponta arquivo:linha. Lacunas por plataforma no fim.

Estado deste documento: **preenchido**. O que está abaixo foi lido no código
ou rodado por comando; o que não foi lido ou executado está marcado como não
verificado, não como "ok".

## Aviso de método

- A leitura de código e a correção do núcleo vieram de sessão anterior; nesta
  rodada o que houve foi registro dos resultados. Os testes foram rodados **fora
  do harness** e os números estão em "núcleo".
- **O nativo macOS (`native/webcanvas.m`) nunca foi compilado nem executado
  num Mac real.** Nem nesta sessão, nem antes. Tudo que a auditoria diz sobre
  o comportamento em macOS é leitura de código, não observação.

## interface e fallback Linux/Windows

Seção escrita a partir da leitura de `ateliet/src/webcanvas_ui/mod.rs` (1114
linhas), `ateliet/src/webcanvas_ui/native.rs` (235) e dos módulos `app.rs` /
`commands.rs` em sessão anterior. Linhas marcadas **[não verificado]** ainda não
foram reconferidas nesta rodada; as que trazem `arquivo:linha` foram.

- **Fallback fora do macOS**: não confirmado nesta rodada. **[não verificado]**
  A conferir: título e URL da página aparecem no painel e existe botão que abre
  a mesma URL no navegador do sistema.
- **Persistência**: escrita atômica (tmp + rename) + debounce + gravação ao
  fechar a janela e ao trocar de aba. **[não verificado]**
- **Foco de teclado**: Espaço entra no webcanvas; Esc e o botão de sair devolvem
  o foco. **[não verificado]**
- **Duplo clique cria zona**. **[não verificado]**
- **Minimapa / busca / tidy / reabrir aba**: existem na UI. **[não verificado]**
- **Arrasto de zonas pelo rótulo** (não só pelo corpo). **[não verificado]**
- **Correções**: nenhuma correção de código nesta rodada. A UI e o fallback
  foram apenas auditados; os itens acima seguem como **[não verificado]** e
  ficam para a próxima rodada.

## núcleo

Arquivo: `ateliet/core/src/webcanvas/mod.rs`.

- **Correção aplicada**: bifurcar (`fork`) sem vaga livre agora **abre uma
  coluna nova** em vez de falhar/estourar o limite de colunas.
- **Teste de regressão**: `bifurcar_sem_vaga_abre_coluna_nova`, no mesmo
  módulo, cobre exatamente esse caso (bifurcação quando não há vaga).
- **Testes fora do harness (rodados nesta rodada)**:
  - `webcanvas`: **13/13** passaram.
  - `core`: **278** passaram, **1** ignorado.
  - `cargo fmt --check` do `ateliet`: **falha** com diffs **pré-existentes em
    `build.rs`** — não introduzidos por esta correção; não foram tocados aqui.

## macOS

- `native/webcanvas.m` **nunca foi compilado nem executado em Mac real**. O que
  a auditoria diz de macOS é leitura de código, não observação.
- `.github/workflows/macos.yml` ganhou um **passo que roda o teste nativo do
  webcanvas**. Esse passo **nunca foi executado** (o workflow não rodou nesta
  rodada), então não há prova de que passa.
- Ou seja: **nativo macOS sem prova em Mac real** e sem prova em CI até agora.

## Windows

- Criados nesta rodada: `.github/workflows/windows.yml` e `docs/WINDOWS.md`.
- O YAML do workflow foi **validado** (parse), mas o workflow **nunca foi
  executado** — não há resultado de build nem de teste em Windows.
- Comportamento da UI/fallback no Windows segue **[não verificado]** (ver
  seção "interface e fallback Linux/Windows"); nada foi compilado para Windows.

## CI

- `.github/workflows/windows.yml`: **novo**, YAML validado, **nunca executado**.
- `.github/workflows/macos.yml`: **alterado** para incluir o passo do teste
  nativo do webcanvas; **nunca executado** com esse passo.
- Nenhum dos dois workflows tem execução registrada; ambos são código não
  observado em run real.

## lacunas e validação pendente

- **Interface/fallback Linux e Windows**: auditados por leitura, **sem correção
  de código** nesta rodada; todos os itens marcados **[não verificado]** na
  seção de interface continuam pendentes de confirmação (título/URL no painel,
  persistência atômica, foco de teclado, duplo clique, minimapa/busca/tidy,
  arrasto de zonas pelo rótulo).
- **macOS nativo**: sem compilação e sem execução em Mac real; o passo novo do
  `macos.yml` precisa rodar ao menos uma vez.
- **Windows**: workflow e doc criados, mas nada executado; precisa de um run
  verde para sair do papel.
- **`cargo fmt --check`**: segue vermelho por diffs pré-existentes em
  `build.rs`, fora do escopo desta rodada.
- **Fora desta rodada**: `techne` e `vision` não foram auditados nem tocados.

## sumário

- **Corrigido e testado (fora do harness)**: bifurcação sem vaga no núcleo do
  webcanvas (`mod.rs` + teste `bifurcar_sem_vaga_abre_coluna_nova`);
  `webcanvas` 13/13, `core` 278 passaram / 1 ignorado.
- **Auditado sem correção**: interface e fallback Linux/Windows.
- **Criado, não executado**: `windows.yml`, `docs/WINDOWS.md`, passo nativo do
  webcanvas em `macos.yml`.
- **Sem prova**: nativo macOS em Mac real; qualquer execução de CI em Windows ou
  macOS; `fmt --check` (diffs pré-existentes em `build.rs`).
- **Fora do escopo**: `techne`, `vision`.
