# webcanvas

Um canvas infinito onde páginas web abertas viram quadros vivos: mover,
redimensionar, aproximar, conectar e retomar depois. Longe, o buraco de
coelho inteiro vira mapa; perto, páginas reais; `Espaço` sobre um quadro
entra em modo foco e navega como num navegador comum. A frase que guia:
você não quer abrir menos abas; quer lembrar por que as abriu.

Não é um navegador de IA: sem assistente, resumo ou agente. Sem contas,
sync, telemetria ou servidor. O único motor de página é a WKWebView do
sistema no macOS — o mesmo caminho do vídeo do YouTube. Nenhum pixel de
página atravessa a FFI.

## Redesenho atual: estúdio de tela cheia (não é mais aba)

A tese, a crítica e a arquitetura desta rodada estão em
[`WEBCANVAS_TESE.md`](WEBCANVAS_TESE.md). Em resumo:

- O webcanvas é um **modo de tela cheia** do Ateliet (`webcanvas_mode` +
  `WebCanvasWorkspace`), aberto pelo botão **na ribbon ao lado do Ateliê**
  (não mais no cabeçalho de arquivos) e pelos comandos `webcanvas:*`.
  `Tab.webcanvas` deixou de existir; sessões antigas com
  `webcanvas:<nome>` são migradas para o modo no restore, sem criar aba de
  nota no topo.
- Cromo próprio: barra de comando com **omnibox multi-URL** (cole vários
  endereços separados por vírgula, espaço ou linha; sem URL, busca no
  canvas), seletor de canvas, modos **mapa / grade / comparar** (`⌘1/2/3`),
  painel lateral colapsável (mapa, páginas com fixar/fechar/nota, zonas e
  aba de pesquisa com nota do canvas e exportação), faixa de status com
  zoom e organização.
- **Vários canvases nomeados** no mesmo diretório: listar, criar, trocar,
  renomear, duplicar e excluir (com confirmação em dois passos), pelo
  seletor da barra.
- **Grade**: todas as páginas lado a lado, vivas e interativas no macOS,
  reordenáveis arrastando o topo; teto de 8 vivas/LRU continua valendo.
  **Comparar**: até 4 páginas fixas em colunas com nota por coluna.
  **Foco**: uma página interativa com faixa de saída e `Esc`.
- **Notas e exportação**: nota por página, nota geral do canvas, exportação
  Markdown completa (`export_research_markdown`) para `Web/<nome>.md` ou
  cópia; a trilha em árvore continua exportável à parte.
- **Estética**: superfície de estúdio desenhada com `Painter` próprio
  (`view.rs` + `chrome.rs`), cartões com sombra/fio, tipografia hierárquica,
  ícones Lucide, animação curta só em hover/pulso, estado vazio que ensina.
  As views nativas são recortadas à área do canvas e escondidas sob
  overlay/paleta/diálogo — nunca cobrem cromo, minimapa ou painel.

## Estado desta entrega (honesto)

Integrado ao ateliet e **compilado/testado neste Mac** (núcleo e app com
testes de UI headless em 1280×800; `native/webcanvas.m` é compilado pelo
`build.rs` no `cargo check`/`build`/`test` do macOS). O que **não** foi
medido/validado em runtime real: latência de posicionamento das WKWebViews,
memória com 1/4/8 views, foco de teclado dentro da página e o gesto de
pan/zoom com views nativas — seguem roteiro manual (abaixo). A validação
visual em janela real também é manual; os testes headless cobrem desenho
sem pânico, não pixels.

O que está no código:

- **Núcleo** em `core/src/webcanvas/`: quadros (URL, título, geometria,
  nota, fixada), trilhas, zonas, vista, pilha de fechados, `LayoutMode`,
  `parse_url_batch`, `grid_cells`/`auto_columns`/`arrange_grid`,
  `duplicate_frame`/`reorder_frame`, exportação de trilha e de pesquisa,
  busca por título/URL/nota, política de URL, vivacidade/LRU, JSON
  versionado tolerante (campos novos com `default`; JSON antigo abre).
- **Onda 2 no desenho**: quadros vivos no macOS (`native/webcanvas.m` +
  `src/webcanvas_ui/native.rs`), bifurcação Cmd+clique/`target=_blank`
  como filho à direita com trilha e pulso na origem, modo foco com faixa
  de saída, views mudas no mapa (e interativas no foco, na grade e na
  comparação), miniatura assíncrona ao sair de vista, teto de
  vivas/aquecidas, estados carregando/erro.
- **Trilhas e curadoria**: trilhas em curva com conector arrastável e
  duplo clique remove, copiar trilha como Markdown, salvar a pesquisa
  como nota em `Web/`, minimapa clicável, busca por título/URL/nota,
  tidy de trilhas, organizar em grade, zonas que carregam contidos,
  encaixe (snap) nas bordas/centros com linhas-guia, link já aberto pula
  para o quadro existente, fechar pai reparenta para o avô. A lista de
  canvases salvos na interface, a grade, a comparação e as notas por
  página/canvas chegaram no redesenho acima. Fora ainda: foco dividido em
  dois, recorte de texto via JS na página e realce do link clicado na
  página de origem (o pulso no quadro de origem cobre o essencial).

## Decisões

- **Bifurcar**: `Cmd+clique` (Ctrl no Linux/Windows, onde não há página
  viva) e `target=_blank`/`window.open` geram filho à direita do pai, sem
  sobrepor, com trilha. `Option+clique` no WebKit é download: cai no
  bloqueio e avisa. Descoberta: o vazio do canvas ensina o gesto de criar;
  a barra do quadro tem foco/fora/fechar; a paleta tem os comandos.
- **Modo foco**: `Espaço` com o ponteiro sobre o quadro (ou botão de foco
  na barra, ou duplo clique no corpo). Sai com `Esc` — um monitor local
  de eventos no AppKit, ativo só no foco, consome o `Esc` antes da página
  — ou pelo botão "voltar ao canvas" na faixa. Preço registrado: no foco,
  `Esc` não fecha modal da própria página. Vista e seleção voltam intactas.
  Link em nova aba dentro do foco nasce como filho no canvas, visível ao
  sair.
- **Recorte e oclusão**: cada view vive dentro de um clip `NSView` com
  `masksToBounds` no retângulo visível do canvas (o padrão de
  `inline_video.m`); fora da área, é cortada; sob diálogo/paleta/
  configurações, o app esconde todas (`sync_native(covered)` depois de
  desenhar os diálogos, como `video.sync`). Durante pan a view acompanha
  (transladar é barato); durante zoom e redimensionar, some e a miniatura
  cobre (redimensionar WKWebView é reflow da página a cada passo) e volta
  ~140 ms depois do gesto parar.
- **View muda**: subclasse de `WKWebView` com `hitTest:` devolvendo nil e
  `acceptsFirstResponder` falso fora do foco; ao mutar/esconder, o first
  responder volta para a view do eframe. Assim selecionar, arrastar, pan
  e zoom funcionam sobre a página sem navegar nela.
- **Vivacidade**: vivo = intersecta a viewport, zoom ≥ 0,45, sem diálogo
  por cima, até 8 views; aquecidas de fundo até 14 com despejo LRU por
  último uso. Miniatura (`takeSnapshot`, largura 480, sem forçar layout)
  é pedida uma vez quando o quadro sai de vista, codificada em PNG fora
  da thread principal e entregue como caminho de arquivo temporário no
  snapshot JSON — nunca base64, nunca no meio do gesto. Nada carrega no
  boot nem ao reabrir: quadro invisível é dormente.
- **Arquivo**: um JSON por canvas em `.anima/ateliet/webcanvas/<nome>.json`
  (schema 1; campos desconhecidos preservados; corrompido abre vazio sem
  tocar no arquivo; versão futura é erro legível). O canvas **não** entra
  mais na sessão como aba; a sessão guarda só as abas de nota reais. Se
  uma sessão antiga tiver `webcanvas:<nome>`, o restore abre o modo nesse
  canvas e regrava a sessão sem a aba falsa.
- **Linux/Windows**: canvas, quadros, trilhas, zonas e persistência
  funcionam; o corpo mostra domínio/título/miniatura quando houver e o
  botão "fora" abre no navegador do sistema. A barra avisa "página viva
  só no macOS". Sem WebKitGTK/WebView2.
- **Permissões, downloads, popups**: só `http`/`https`/`about:blank`
  (defesa em profundidade: núcleo e `decidePolicy`). Downloads cancelados
  com aviso; câmera/microfone negados no delegate; geolocalização sem
  chave no Info.plist (negada pelo sistema); upload de arquivo negado;
  `alert`/`confirm`/`prompt` respondidos sem modal nativo (confirm =
  não). Senhas nunca são preenchidas. Sessão persistente padrão do
  WebKit: cookies ficam entre aberturas. User-Agent padrão do WebKit (o
  de Safari), com `applicationNameForUserAgent = ateliet/webcanvas` —
  sem `customUserAgent`, que quebra farejamento de sites.
  `window.open` devolve `null` na página (não criamos view descartável):
  popup de OAuth fica fora do MVP.
- **Link já aberto**: pula para o quadro existente com pulso e aviso, em
  vez de duplicar. **Fechar pai com filhos**: filhos sobem para o avô
  (trilhas acompanham) ou ficam soltos; o fechado vai para a pilha
  (50, `Cmd+Shift+T` ou botão reabre). **Origem**: pulso breve no pai e
  trilha destacada quando pai ou filho está selecionado.
- **Atalhos**: comandos na paleta (`webcanvas: abrir ou criar`,
  `webcanvas: arrumar as trilhas`, `webcanvas: buscar no canvas`,
  `webcanvas: copiar trilha como markdown`, `webcanvas: reabrir quadro
  fechado`), remapeáveis pelo `hotkeys.json` pelos ids `webcanvas:*`.
  Dentro do modo: `⌘L`/`⌘F` omnibox, `⌘1/2/3` mapa/grade/comparar,
  `Espaço` foco, `Esc` volta do foco/limpa seleção, `⇧1` enquadrar,
  `+`/`-`/`0` zoom, `Delete` fecha página selecionada, `⌘⇧T` reabre
  fechada; o botão de ajuda lista os gestos. Os atalhos globais de nota
  não disparam no modo (com campo de texto focado, nem os do estúdio).

## Limites respeitados

Sem crate/lib/engine novo (módulo em `ateliet_core`, UI em
`src/webcanvas_ui/`), sem fork/patch/vendor de egui/eframe/wgpu, sem
dependência nova (`url`, `serde`, `image`, `open` já existiam), nativo só
a WKWebView em Objective-C no molde de `work_video.m`, compilada pelo
`build.rs` existente (acrescentar `native/webcanvas.m` à lista e
`ImageIO`/`UniformTypeIdentifiers` aos frameworks). Lançador `anima` e
`techne` intactos. Textos em português, minúsculos, sem emoji.

## Validação a fazer no Mac (a prova)

```sh
cd ateliet
cargo test --workspace            # ou make test (na raiz, só o lançador)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --no-default-features # Linux/Windows também
xcrun clang -fobjc-arc -Wall -Wextra -Werror -framework AppKit \
  -framework WebKit -framework ImageIO -framework UniformTypeIdentifiers \
  native/tests/webcanvas_test.m -o /tmp/ateliet-webcanvas-test
/tmp/ateliet-webcanvas-test
sh scripts/bench.sh ~/caminho/do/vault
```

Roteiro manual com capturas (o loop inteiro): abrir webcanvas pela paleta
→ abrir 2 páginas reais → Cmd+clique gera filho ao lado do pai com trilha
→ mover/redimensionar → `Espaço` sobre um quadro entra no foco e navega
(scroll, digitar num campo, clicar) → `Esc` devolve o canvas como estava
→ fechar e reabrir o app e tudo volta sem carregar o invisível → desligar
a rede e ver erro sem travar → 8+ quadros só mantêm vivas as visíveis →
paleta/diálogo por cima esconde as views → medir memória com 1/4/8 views
(Activity Monitor, processos WebContent) e latência de pan/zoom.

## Fora de escopo

Extensões/bloqueador, importar favoritos/senhas/cookies, histórico
global, perfis, modo privado, gerenciador de downloads, RSS, tradução,
DRM/streaming, WebGL pesado, reuniões, IA de qualquer tipo, contas, sync,
abas tradicionais dentro do webcanvas, barra de URL global, página viva
em Linux/Windows.

## stack: decisão leve/rápida

Dois posts no X mostram um canvas infinito de descoberta com dezenas de
itens e páginas vivas lado a lado: um feito com CEF + Rust, outro com
WebGL performático. A pergunta — qual é a stack mais leve e rápida — se
responde comparando três opções. Os números abaixo são **ordens de
grandeza de conhecimento público** (documentação, issues, medidores de
memória de navegadores), não medições deste repositório: nada aqui foi
medido ainda, e o roteiro de medição segue sendo o da seção de validação
no Mac (Activity Monitor, processos WebContent, latência de pan/zoom).

### (a) CEF/Chromium embutido (`cef`/`cef-rs`)

- **peso binário**: ~150–300 MB só do runtime CEF no pacote final (o
  `libcef` isolado passa de 200 MB; builds de debug distribuem ~1 GB). Um
  app inteiro na casa das dezenas de MB vira um framework pesado a
  assinar/notarizar no macOS e a empacotar por arquitetura em Linux/Windows.
- **memória por página viva**: Chromium é multiprocesso — processo
  browser (~50–100 MB) + processo GPU (~100–200 MB, uma vez) + um renderer
  por site instance (~80–200 MB em página comum). Piso realista de
  ~300–500 MB com uma página; 8 vivas passam de ~1 GB sem esforço.
  Embutir não barateia a conta: é o mesmo tipo de processo.
- **arranque/frame**: inicializar o subsistema CEF custa centenas de ms de
  arranque (por isso a prática é adiar); e página em OSR (offscreen) custa
  cópia de bitmap por frame — 1280×800×4 ≈ 4 MB; 8 páginas a 60 fps ≈
  ~2 GB/s de cópias dentro do processo, exatamente no gesto mais frequente
  do app (pan/zoom). Windowed rendering evitaria a cópia, mas devolve o
  problema de recorte/oclusão que a WKWebView já resolve.
- **manutenção**: a pior das três. O CEF acompanha o Chromium, que lança a
  cada ~4 semanas; quebra de API, rebuilds de dezenas de minutos a frio e
  urgência de CVE. Seria o único item do projeto com esse ciclo.
- **paridade**: a melhor em tese (mesmo motor nas três plataformas) — o
  argumento real a favor —, mas com codecs variando por build.
- **licenças**: CEF é BSD-3; Chromium é BSD-3 com third-party pesado
  (FFmpeg em LGPL ou GPL conforme o build; codecs H.264/AAC proprietários
  exigem licença à parte se distribuídos). Compatível, com obrigações a
  documentar por build.

### (b) motores do sistema: WKWebView / WebView2 / WebKitGTK

- **peso binário**: ~0 no macOS (WebKit está no sistema) e ~0 no Windows
  10/11 atualizado (o runtime WebView2 vem do Edge; o modo fixed-version,
  ~150 MB, deve ser evitado); no Linux são dezenas de MB em pacotes
  (WebKitGTK), em geral já instalados ou ~50–100 MB.
- **memória por página viva**: ~50–150 MB por WebContent/renderer em
  página comum, mais ~100–200 MB de processo GPU/composto compartilhado;
  view vazia custa bem menos que página real. Mesma ordem da linha (a) por
  página, com piso menor porque não há processo browser nosso.
- **arranque/frame**: arranque rápido (motor já no sistema); a página é
  composta pelo compositor do sistema, então pan/zoom de cromo não
  atravessa a FFI — zero cópia por frame. Custos reais: snapshot e reflow
  ao redimensionar, já cobertos no desenho (miniatura cobre o gesto).
- **manutenção**: baixíssima no macOS, média no Windows (WebView2 é
  estável e retrocompatível), média no Linux (WebKitGTK tem API própria e
  quebra mais; hoje não é usado). O custo é **três APIs e três códigos
  nativos**.
- **paridade**: o ponto fraco. Não é um motor, são três: WebKit no macOS,
  Blink no Windows, WebKitGTK no Linux — CSS/JS/DRM divergem, e "funciona
  no Mac" não promete "funciona no Windows".
- **licenças**: WKWebView é componente fechado do sistema (grátis com o
  SO); WebView2 é redistribuível proprietário da Microsoft (grátis, sob os
  termos do SDK); WebKitGTK é LGPL-2.1+/BSD (linkagem dinâmica resolve a
  LGPL). Todas compatíveis.

### (c) estado atual: egui/wgpu + WKWebView no macOS + fallback Linux/Windows

- **peso binário**: o app inteiro na casa das dezenas de MB (egui/wgpu +
  imagem + resvg + áudio + fontes), e o nativo do macOS soma **zero** —
  é Obj-C que pede a WKWebView do sistema. A mais leve das três, por
  ordens de grandeza frente ao CEF.
- **memória por página viva**: a mesma da linha (b). A página vive num
  WebContent do sistema e **nenhum pixel de página atravessa a FFI**; o
  app não paga segunda cópia. O que o projeto controla é a quantidade:
  até 8 vivas, 14 aquecidas com LRU, invisível é dormente e vira PNG.
  Conta: ~80–150 MB do app + (50–150 MB × vivas).
- **arranque/frame**: arranque de binário Rust na casa das centenas de ms;
  o canvas desenha só o visível; página é composta pelo sistema. Pan é
  transladar view (barato); zoom e redimensionar escondem a view por
  ~140 ms e mostram a miniatura. Para dezenas de itens é a mais rápida,
  porque item não-vivo é retângulo + miniatura num atlas — o mesmo truque
  do post de WebGL.
- **manutenção**: baixa hoje; cresce só se e quando houver WebView2/
  WebKitGTK. Nada de acompanhar release de Chromium. Respeita o limite
  "sem crate/lib/engine novo".
- **paridade**: a pior em um eixo só — página viva é macOS; Linux/Windows
  têm canvas, quadros, trilhas, zonas, persistência e "abrir fora".
  Assumido e escrito aqui, não é surpresa.
- **licenças**: só o que já está no `Cargo.toml` (eframe/egui/wgpu e
  demais sob MIT/Apache-2.0) mais o componente do sistema no macOS. Nada
  novo a auditar.

### recomendação: (c), com o caminho leve equivalente

Ficar em (c). Em números: (a) custa ~10× o binário e ~2–4× a memória
total, e a cópia por frame do OSR brigaria com o gesto mais frequente do
app; (b) resolveria paridade ao preço de três códigos nativos e três
motores, um deles (WebKitGTK) sem uso hoje; (c) é a mais leve, a mais
rápida no que importa e a única que respeita os limites do projeto — e a
página que mostra continua sendo motor de verdade (WebKit do sistema), não
simulação.

O caminho leve equivalente ao que os posts mostram, sem CEF:

1. **dezenas de itens no canvas** já são o desenho: miniatura + título +
   domínio, desenhados como quads texturizados num atlas único (é o que o
   egui faz por baixo), sem view viva. Se um dia passar de centenas e o
   frame cair, o passo é o mesmo mesh único, não um motor novo.
2. **páginas vivas só onde o olho está**: teto de 8 (14 aquecidas, LRU).
   Se o requisito virar "dezenas de páginas vivas ao mesmo tempo", a
   resposta por números é a que já está no código: ~8 vivas já custam
   memória do WebKit × N, e nenhuma stack leve resolve isso — CEF incluso,
   que paga o mesmo renderer por página e ainda soma o próprio processo.
3. **se a paridade virar requisito**, o caminho é (b), não (a): WebView2
   no Windows e WebKitGTK no Linux atrás da mesma interface que
   `native/webcanvas.m` já define (`src/webcanvas_ui/native.rs`), somando
   poucos MB de pacote em vez de ~200 MB de Chromium. Medir antes (roteiro
   no Mac), decidir depois.

Critério registrado: o que decide não é "quem desenha mais rápido um
canvas" — egui/wgpu já desenha — é não pagar duas vezes por um motor que o
sistema já tem.
