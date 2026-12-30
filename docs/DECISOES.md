# decisões

> as escolhas que doem se forem refeitas. cada uma tem um fato e uma
> consequência. data: 2026-12-09.

## d1 — a anima é uma porta, não um terceiro monólito

**fato.** o usuário quer escolher entre dois motores e continuar de onde
parou. Um app que reimplementa os motores adiciona latência e divergência.

**consequência.** `anima` é um lançador nativo + contrato (`anima-core`).
Os motores continuam nos seus repos. O contrato é testável sem janela.

## d2 — clean-room para GPL

**fato.** Blender e KiCad são GPL-2/3; Zed é GPL-3. Copiar código imporia a
licença ao nosso.

**consequência.** desses, só comportamento e layout são estudados. EffectCraft
(MIT/Apache) e Godot (MIT) podem ser citados com atribuição. Nenhuma linha GPL
entra no repo.

## d3 — uma função, um dono

**fato.** o techne nasceu com uma cópia do `src/` do ateliet; hoje há ~18k
linhas de Scriptorium, ~5k de storyboard e ~5k de imagens duplicadas.

**consequência.** ateliet = notas/journal/leitor/tracker/mídia do vault.
techne = letter/visual/cinema/audio/dev. A remoção é incremental, com build
verde em cada passo. O que sobrar está em `DEDUP_ATELIET.md`.

## d4 — worktree por agente, merge só com prova

**fato.** oito frentes em paralelo no mesmo checkout viram conflito e build
quebrado.

**consequência.** cada agente tem branch e worktree; o orquestrador revisa,
roda `cargo check`/`test` e só então integra. Nada de push direto na main.

## d5 — paridade L0/L1/L2, não fantasia

**fato.** clonar Blender/Godot/Zed/KiCad por inteiro é um projeto de anos.

**consequência.** nesta rodada: L0 (shell e gramática) em todos; L1 (fluxo
principal) em cinema, visual e dev; L2 onde o motor já existia (cinema).
A matriz em `PARIDADE.md` diz a verdade.

## d6 — três cores, nenhuma quarta

**fato.** a casa já tem papel `#F4F2EC`, nanquim `#18181C` e azul
`#9BD3EA`; a engrenagem não precisa de latão.

**consequência.** a marca da anima é a engrenagem aberta; a do techne, a
engrenagem sólida. Mesma família, mesma paleta. Nada de gradiente decorativo.

## d7 — tudo minúsculo

**fato.** os nomes das marcas e dos apps já são minúsculos; maiúsculas
quebram a voz.

**consequência.** menu, botão, título de painel e mensagem de erro em
minúsculas. Nomes próprios de terceiros (Blender, Godot, KiCad) mantêm a
grafia original quando citados.

## d8 — local-first, sem conta

**fato.** o vault é a fonte da verdade e já existe no disco.

**consequência.** nenhuma nuvem obrigatória, nenhum login, nenhuma telemetria.
Config local em `~/Library/Application Support/anima/config.json`.

## d9 — egui nativo, sem webview

**fato.** os dois apps já são egui/wgpu; um webview adicionaria memória e
latência.

**consequência.** a anima é egui. O que precisar de GPU usa o wgpu do eframe.

## d10 — target de compilação compartilhado entre agentes

**fato.** o disco tem ~17 GB livres e cada target do techne chega a 10 GB.

**consequência.** agentes usam `CARGO_TARGET_DIR=/Users/omena/Library/Caches/anima/target-techne`;
antes de rodar screenshot, copiam o binário para `/tmp/techne-<agente>` para
não pegar o build de outro agente. Incrementais antigos são limpos.

## d11 — imagens pessoais não entram no repo

**fato.** a biblioteca do usuário é privada e o repo é público.

**consequência.** o moodboard é local e gitignored; só paletas medidas,
rótulos genéricos e regras entram no git.

## d12 — o agente de limpeza é rust, com dry-run

**fato.** apagar arquivo é irreversível; um script solto é perigoso.

**consequência.** `anima-clean` em rust, com `--dry-run` padrão, whitelist,
proteção contra symlink e launchd. Nada fora do HOME.

## d13 — um app só, derivado da anima

**fato.** o usuário não quer três apps instalados (anima, ateliet, techne)
para abrir o mesmo vault.

**consequência.** `anima.app` é o produto: `Contents/MacOS/` leva `anima`,
`ateliet` e `techne`. O lançador descobre os irmãos ao lado do próprio
executável antes de qualquer bundle antigo, e `scripts/bundle-macos.sh`
compila e empacota os três. O instalador aposenta `Ateliet.app` e
`Techne.app`. No GitHub, `ateliet/` e `techne/` vivem no monorepo `anima`;
os repositórios antigos ficam arquivados como histórico.

## d14 — atualização assinada com ssh-keygen, sem dependência nova

**fato.** a atualização roda `git pull` e compila a suíte; um manifesto ou
artefato sem assinatura permitiria trocar o que será aplicado. O sistema já
tem `ssh-keygen` (OpenSSH) e não precisa de rede para verificar.

**consequência.** o manifesto JSON (`schema: 1`, versão, artefato + sha256 +
`url` https opcional) é assinado com Ed25519 por
`ssh-keygen -Y sign -n anima-update` (`scripts/sign-update.sh`). A verificação
é pura em `anima-core::signed`, com o verificador real (`SshKeygenVerifier`)
injetado; a chave pública é fixada em `PINNED_UPDATE_KEY` (override local só
via `update_key` na config) e o sha256 do artefato é calculado em Rust.
`update::prepare_verified` recusa com `atualização recusada: ...` antes de
montar o plano. **Quando há artefato, `update::execute` o aplica direto**
(baixa se preciso, confere o sha256, extrai e troca o `anima.app` inteiro com
rollback, validando `anima`, `ateliet` e `techne`) — sem git pull nem cargo;
atualizar por qualquer um dos três apps atualiza a suíte inteira em sequência,
e pacote parcial é recusado. O build por código-fonte é só fallback de
desenvolvimento (`artifact: null` com `ANIMA_DEV_UPDATE=1`): em build release
o updater recusa manifesto sem artefato, e `scripts/release-update.sh` gera o
zip/tar completo já com a versão do `Cargo.toml` e o manifesto assinado.
O feed padrão é a release mais recente do GitHub (`manifest.json` +
`manifest.json.sig`, validados com a chave fixada) e o workflow
`.github/workflows/release.yml` publica a suíte completa assinada a cada
versão nova do `Cargo.toml` enviada à `main` (secret `ANIMA_UPDATE_KEY`). A config vira v2 (v1 é migrada com
backup `config.json.v1.bak`) e guarda `last_file`/`recent_files` por modo e
vault — o cartão do modo mostra `continuar: <arquivo>` e
`--file`/`--continue` passam o arquivo como argumento posicional do modo.

## d15 — escrita do letter studio com rascunhos fora do livro

**fato.** o editor do letter studio ganhou preferências de texto/página,
outline, busca/substituição e rascunhos nomeados (snapshots do livro) no
espírito do Ellipsus, mas o livro continua sendo uma pasta de capítulos
Markdown no cofre que outras ferramentas (Scriptorium, exportação,
diagramação) leem diretamente.

**consequência.** as preferências ficam em
`.anima/techne/letter-writer.json` e os rascunhos em
`.anima/techne/letter-drafts/<hash-do-livro>/<id>.json`, nunca dentro da
pasta do livro. Restaurar um rascunho regrava apenas os capítulos presentes
no snapshot (com o frontmatter original) e não apaga capítulos novos; a
formatação age sobre a seleção do `TextEdit` e grava Markdown no corpo, sem
mexer no frontmatter. O modo foco oculta o cabeçalho do estúdio, a trilha de
ferramentas e os painéis, deixando o texto com uma linha mínima de saída
(`Esc`). A barra flutuante pode ser ocultada no painel de formatação ou pelo
próprio botão da barra.

## d16 — letter studio: simulação de capa, elenco e enredo completo

**fato.** a simulação de páginas da Capa só trocava o número de páginas, mas
`compose::cover_env` continuava respeitando a lombada manual salva
(`lombadaAuto: false`), então 1200 páginas simuladas continuavam um livro de
2 mm. O Elenco tinha campos esticados e relações espremidas, sem as ações do
Scriptorium original (modelo de ficha, aplicar modelo, retrato). O Enredo do
letter studio só expunha Board/Escaleta/Linhas, enquanto o `EnredoView`
legado (7 modos, filtros, estruturas, saga, mural, relações, drawer completo)
já existia no binário.

**consequência.** a Capa usa um modelo de prévia que força `lombadaAuto` quando
a simulação está ativa: 1200 páginas com Pólen 80 dão ~73,2 mm no 3D, na capa
aberta e no cabeçalho; o modelo salvo e a exportação (PNG/PDF) continuam com a
lombada real do livro e o slider manual fica bloqueado só durante a simulação.
O Elenco foi refeito em mestre-detalhe (lista densa + ficha em grid de 2
colunas, relações em cartões, retrato com preview, seções em cartões) e
recuperou `Modelo de ficha`, `Aplicar às fichas`, criação de listas de relação
e preservação de tipos no YAML (números/listas). O Enredo do letter studio
hospeda o `EnredoView` completo dentro da própria aba, sem abrir aba nem sair
do estúdio; as ações legadas (`Open`, `OpenLink`, `NewChapter`,
`NewCharacter`, `Saved`, `SetFm`, `RetitleChapter`) são traduzidas para o
letter studio (capítulo abre no manuscrito, personagem no elenco, diálogos
nativos, frontmatter e rename preservando o texto). A escrita virou crates
internos do workspace `techne`: `techne_gui` (tema/fontes/ícones/kit/config/
vault), `techne_writer` (escrita, outline, busca, rascunhos) e `techne_dev`
(IDE, EDA, engine), com o binário só fazendo a cola de `App`/`Studio`.

## d17 — polimento do Elenco após a primeira rodada

**fato.** a primeira versão do Elenco novo ainda tinha o item selecionado
escondido pelo scroll persistido da lista (o primeiro item aparecia cortado),
espaçamentos internos herdados zerados grudavam contagens nos títulos
("SEÇÕES5"), alguns campos estouravam alguns pixels à direita (Retrato, nova
lista e nova seção) e as seções livres abriam sempre com quatro linhas, mesmo
vazias ou com o bloco de query cortado.

**consequência.** a lista usa um id novo, rola o item selecionado para dentro
da vista (`scroll_to_me(None)`) quando a seleção muda e volta ao topo ao
buscar; as colunas restauram o espaçamento horizontal padrão; os campos com
botão descontam o botão e o espaçamento da largura; o swatch de cor vazio fica
neutro em vez de parecer preenchido; as seções abrem com `linhas.clamp(3, 10)`
(mostrando o bloco de query inteiro até 10 linhas); e a linha de dicas ganhou
separadores e teclas destacadas.

## d18 — Pinterest: backfill de verdade e recuperação de downloads órfãos

**fato.** a biblioteca compartilhada só mostrava 14 imagens de um quadro com
1440 pins. O archive do gallery-dl tinha 66 entradas — 13 já na biblioteca e
53 paradas em `ateliet-download-*` no temp do sistema, de uma importação
interrompida — e o acompanhamento só baixava a janela dos 20 pins mais novos,
que o archive já mandava pular. Resultado: atualizar nunca trazia o resto.

**consequência.** uma importação completa (`backfill`/limit 0) ignora o archive
antigo e baixa o quadro inteiro; o import mora em `data/web-staging/<hash>`
(estável entre execuções), então arquivos deixados por um fechamento no meio
do import são importados na próxima tentativa; pastas `ateliet-download-*`
órfãs de processos mortos são recuperadas para o destino e removidas. No
acompanhamento, um worker consulta `pin_count` do quadro (sem bloquear a UI):
se a coleção/pasta tem menos de 80% dos pins (e falta mais de 3), o update
vira backfill sem archive; senão baixa só os novos. O botão da pasta seguida
virou `atualizar` visível e o archive/pins de cada fonte continuam
compatíveis com o Pictogrep.

## d19 — tarefas do Ateliê com detalhes, renomear e reordenar

**fato.** no Ateliê, uma tarefa de projeto era só uma linha `- [ ] texto` e o
menu de contexto só oferecia removê-la; não havia como escrever sobre ela,
mudar o nome ou mudar a ordem na etapa.

**consequência.** `ProjectTask` ganhou `details`; o Markdown guarda os detalhes
como linhas de continuação recuadas por quatro espaços abaixo do item (com
linhas em branco e listas aninhadas preservadas), e `rewrite_list_section`
ignora essas continuações ao renderizar de novo para não duplicá-las. No
Tracker, a linha da tarefa ganhou seta para abrir um editor de detalhes (salvo
pelo mesmo debounce de 650 ms do brief/caderno), menu de contexto para
**Renomear tarefa** (edição inline com Enter/Esc) e **Escrever detalhes**, e
setas ↑/↓ (também no menu) para trocar a tarefa de lugar dentro do mesmo grupo
de etapa, levando os detalhes junto. Cada ação discreta entra na pilha de
desfazer do projeto; os índices do editor/renomear são remapeados ao mover ou
remover.
