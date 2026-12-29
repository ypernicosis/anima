# webcanvas — tese, arquitetura e redesenho

> documento de estudo e decisão da rodada que tirou o webcanvas das abas de
> nota e o transformou num **estúdio de pesquisa visual** próprio do Ateliet.
> o que está escrito aqui foi lido no código e nas referências antes de mexer;
> o que não pôde ser medido neste ambiente está marcado como limite.

## 1. para que serve um webcanvas

Aba não é lugar, é fila. Ela responde bem a "qual é a próxima página?", e
responde mal a "como estas cinco páginas se relacionam?". Pesquisa visual é
comparação, ramificação e curadoria: o valor não está em abrir mais rápido,
está em **manter o contexto visível enquanto se pensa**.

Primeiros princípios:

1. **Memória espacial é mais barata que memória verbal.** O cérebro lembra
   onde deixou uma coisa melhor do que o título exato dela. Um mapa dá lugar
   a cada página; a fila dá a todas o mesmo retângulo que se aperta.
2. **Relação é conteúdo.** A trilha de uma página até outra (link, citação,
   contraponto) é tão importante quanto a página. Se o histórico esconde
   isso, o usuário refaz o caminho toda vez.
3. **Olhar é comparar.** Pesquisa de verdade abre 2–4 fontes lado a lado,
   não uma por vez. O modo de comparação precisa ser cidadão de primeira
   classe, não uma janela extra.
4. **Anotar é fixar o pensamento ao lugar.** Uma nota solta se perde; uma
   nota presa a uma página, e uma nota geral presa ao canvas, viram o rascunho
   da síntese. Exportar para o cofre fecha o laço com as notas do Ateliet.
5. **O custo é real e precisa ser dito.** Cada página viva é um processo de
   conteúdo do WebKit e centenas de milhares de pixels. O desenho tem que
   mostrar muito com poucas views vivas — miniaturas, LOD, foco, pausa — em
   vez de fingir que 50 sites vivos são de graça.
6. **Local primeiro.** Sem conta, telemetria, sync ou servidor. O canvas é um
   JSON legível no cofre do usuário.

### Casos de uso que o desenho atende

- **Comparação**: 2–4 páginas fixas lado a lado, cada uma viva e navegável,
  com uma faixa de nota por coluna (mesa de comparação).
- **Exploração em leque**: colar 5 URLs de uma vez (vírgula, espaço ou linha)
  e vê-las em grade; abrir um link em nova página cria um filho ligado ao pai
  por uma trilha.
- **Curadoria**: selecionar o que importa, fixar, anotar, organizar em zonas
  e exportar um Markdown limpo para `Web/` no cofre.
- **Retomada**: fechar o app e reabrir o canvas exatamente onde estava, com
  miniaturas no lugar das páginas que não estão em vista (nada carrega nem
  gasta rede antes de aparecer).

## 2. o que as referências ensinam

### Vortex (extensão Chrome, React Flow + iframes)

O que funciona e foi aproveitado como princípio:

- canvas infinito com nós arrastáveis/redimensionáveis, links viram filhos
  conectados, notas adesivas presas ao nó, minimapa, painel de camadas,
  atalhos (`⌘K` adicionar URL, `⌘F` buscar, `⌘1` enquadrar, `⌘D` duplicar),
  autosave local;
- a ideia de "adicionar URL" e "importar abas" como porta de entrada única
  (no Ateliet vira o omnibox que aceita várias URLs de uma vez);
- reconhecer que memória é o gargalo: o roadmap do Vortex admite suspender
  nós fora da vista e trocar por miniatura (LRU/virtualização).

O que **não** copiamos:

- a "mágica" de remover `X-Frame-Options`/CSP para forçar sites em iframe:
  é um bypass de proteção contra clickjacking e quebra isolamento; o Ateliet
  usa WKWebView do sistema, que é uma página de verdade e respeita o site;
- iframes sofrem SameSite/cookies de terceiros (login some) e cada iframe é
  um contexto completo; WebKit nativo já resolve login e composição;
- visual de "ferramenta de nós" com barra de debug e muitos botões expostos.

### Drift (navegador espacial, Electron/Chromium, GPL-3.0)

O que funciona e foi adotado como princípio:

- **"maps, not tabs"**: o mapa da sessão é a interface; zoom out mostra
  miniaturas legíveis, zoom in mostra a página; `⌘0` enquadra tudo;
- **trilhas visíveis e editáveis**: link em nova aba nasce como filho ligado
  ao pai; trilha pode ser exportada como lista Markdown;
- **grupos/zonas** nomeadas e coloridas que movem juntas;
- **modos de foco**: um cartão, dois fixados lado a lado, tela cheia, `Esc`
  volta ao mapa;
- **calma visual**: canvas com fundo próprio, cartões limpos, cromo mínimo;
- **soberania local**: canvas e histórico ficam na máquina; sem log de
  navegação.

O que ficou de fora, conscientemente:

- Electron/Chromium (~200 MB+, um renderer por página, ciclo de CVE): o
  Ateliet já tem o WebKit do sistema e um binário de dezenas de MB;
- assistente de IA/MCP e extensões do Chrome: fora do escopo do produto e
  contrariam "sem assistente, sem contas, sem servidor";
- abas tradicionais dentro do navegador: o webcanvas não é um navegador
  substituto; é o caderno de campo da pesquisa.

Síntese: do Vortex fica a **mecânica do canvas e das notas**; do Drift fica a
**filosofia espacial e o cuidado visual**; de nenhum dos dois vem peso de
motor, conta ou nuvem.

## 3. crítica ao estado anterior

O webcanvas existente já tinha um núcleo sólido (quadros, trilhas, zonas,
vivacidade/LRU, persistência JSON versionada, WKWebView muda fora do foco,
política de URL). O problema era de **produto e superfície**:

- **Erro de categoria**: abria como aba de nota (`Tab.webcanvas`,
  `webcanvas:<nome>` na sessão), ao lado de `.md`. Isso dizia ao usuário que
  um workspace inteiro é um documento; disputava a barra superior, o editor e
  a lógica de abas, e escondia o modo atrás do cabeçalho de "arquivos".
- **Cromo de depuração**: `ui.button("novo quadro")`, `ui.button("arrumar")`,
  `ui.label` de contagem — fila de botões cinza em vez de uma ferramenta.
- **Um canvas só por vez e escondido**: não havia lista/criar/renomear/
  duplicar/excluir canvases na interface, só um prompt na paleta.
- **Sem resposta às perguntas centrais**: não se colavam várias URLs, não
  havia grade lado a lado, nem comparação fixa, nem notas por página ou por
  canvas, nem exportação da pesquisa inteira (só a trilha).
- **Estética egui crua**: bordas e fontes padrão, hierarquia fraca, estados
  vazios pobres, sem transição, sem sensação de estúdio.
- **Oclusão nativa**: controles flutuantes (minimapa, pílula) podiam ficar
  embaixo de uma WKWebView, que vive acima do egui na janela.

## 4. princípios de design do novo modo (aplicados)

- **Workspace, não aba**: o webcanvas é um modo de tela cheia do Ateliet, com
  cromo próprio (barra de comando, painel lateral colapsável, faixa de
  status). Entra pela ribbon ao lado do Ateliê; sai por `Esc`/botão; ao sair
  salva e esconde as views.
- **Uma ação primária por tela**: o omnibox no centro da barra superior.
  Cola várias URLs (vírgula/espaço/linha) e vê a contagem antes de confirmar;
  sem URL, vira busca no canvas. `⌘L`/`⌘F` focam.
- **Mapa, grade, comparação**: três modos explícitos (`mapa`, `grade`,
  `comparar`), com teclas `⌘1/2/3`. Mapa é o canvas espacial (pan/zoom,
  trilhas, zonas, minimapa); grade é o mural de páginas vivas lado a lado,
  reordenável pelo topo; comparar é a mesa de 2–4 páginas fixas com nota por
  coluna.
- **Chrome flutuante e silencioso**: barra e painel são cartões de papel com
  sombra suave e fio de 1 px; o canvas ocupa o resto e as views nativas são
  recortadas exatamente à área do canvas — nunca cobrem cromo, minimapa ou
  painel. Controles de página no topo do cartão; alça de redimensionar e nó
  de trilha ficam **fora** do corpo da view para não serem engolidos.
- **Espaço agrupa, linha separa só quando precisa**: hierarquia por tamanho,
  peso e cor (título 15–16 medium, corpo 13, metadado 11–11.5 faint/caps
  leves), acento usado em uma coisa por plano (modo ativo, seleção, pulso).
- **Movimento curto e funcional**: hover em ~120 ms só em cor/fundo; painel
  abre/fecha sem animação (gesto frequente, teclado); pulso de bifurcação
  ~700 ms com decaimento; nenhuma animação é o único sinal de estado.
- **Vazio que ensina**: o estado vazio desenha um pequeno diagrama de três
  cartões ligados e diz em uma linha o gesto principal; atalhos ficam no
  painel de ajuda (botão de ajuda na barra), não numa parede de texto.
- **Notas no lugar certo**: nota de cada página no detalhe do painel e na
  coluna da comparação; nota geral do canvas na aba "pesquisa"; exportar
  Markdown e salvar como nota em `Web/` no cofre.
- **Acessibilidade e teclado**: alvos ≥ 28–32 px, foco visível (campo com fio
  de acento), rótulos em português minúsculo, ações destrutivas com
  confirmação em dois passos (excluir canvas), contraste nos tokens do
  `Palette` do cofre.

## 5. arquitetura Rust

```
ateliet_core::webcanvas          modelo puro, sem janela
  Canvas { frames, trails, zones, view, closed, notes, layout, extra }
  Frame  { id, url, title, x, y, w, h, parent, state, used, note, pinned, extra }
  LayoutMode { Canvas, Tiles, Compare }
  normalize_url / navigation_allowed / parse_url_batch
  grid_cells / auto_columns / arrange_grid / reorder / duplicate
  live_set / live_set_with / evict (MAX_LIVE=8, MAX_WARM=14)
  export_markdown (trilha) / export_research_markdown (pesquisa completa)
  to_json / from_json (schema 1 tolerante, campos futuros em `extra`)

ateliet::webcanvas_ui           apresentação + posse das views nativas
  WebCanvasWorkspace            ciclo de vida do modo, arquivos de canvas
                                (listar/criar/renomear/duplicar/excluir),
                                dir `.anima/ateliet/webcanvas/`
  WebCanvasEditor               um canvas aberto: geometria, entrada, desenho,
                                persistência com debounce, backends vivos
  chrome.rs                     mini design system local (botões, cartões,
                                truncamento, sombra, campos) — sem editar kit.rs
  view.rs                       barra de comando/omnibox, painel, mapa/grade/
                                comparação/foco, minimapa, overlays
  native.rs                     FFI fina (macOS) / fallback honesto (outros)

ateliet/native/webcanvas.m      WKWebView por quadro, snapshot PNG, política
```

Decisões estruturais:

- **Workspace × editor**: o App tem `webcanvas_mode: bool` e um
  `WebCanvasWorkspace`; o workspace é dono do diretório e da lista de nomes,
  o editor é dono de um canvas aberto. Trocar de canvas salva o atual e abre
  o próximo; o estado de UI (painel, overlays) nasce limpo.
- **Comunicação por `Out`**: o editor devolve pedidos (toast, salvar nota,
  trocar/criar/renomear/duplicar/excluir canvas, fechar) e o workspace/App
  executa. Nada de borrow cruzado de `App` dentro do desenho.
- **`sync_native` no fim do quadro**: como o vídeo do App, as WKWebViews são
  posicionadas depois de todo o egui, com clip na área do canvas. Quando
  paleta/diálogo/configurações **ou** um overlay interno (gerenciador de
  canvas, ajuda, prompt) está aberto, todas são escondidas. Zoom/redimensionar
  esconde e mostra miniatura por ~140 ms (reflow de página é caro); pan
  translada barato.
- **Geometria por layout**: mapa usa coordenadas de mundo com pan/zoom; grade
  e comparação calculam retângulos de tela determinísticos via `grid_cells`
  sem sobrescrever as posições espaciais do canvas. A vivacidade em grade/
  comparação usa `live_set_with` sobre os retângulos visíveis (mesmo teto de
  8 vivas, 14 aquecidas, LRU).
- **Interação múltipla**: no mapa as views são mudas (`hitTest:` nil) fora do
  foco — o ponteiro pertence ao canvas; na grade e na comparação as views são
  **interativas** (todas as páginas visíveis navegam de verdade ao mesmo
  tempo) e o cartão é manipulado pelo topo. No foco, uma view interativa
  ocupa a área e o monitor local de `Esc` devolve ao canvas.
- **Segurança**: só `http`, `https`, `about:blank` no núcleo e no
  `decidePolicy`; downloads, câmera, microfone, upload e popups negados;
  cookies na sessão padrão do WebKit; nenhum pixel de página cruza a FFI
  (só JSON de snapshot e caminho de PNG temporário).
- **Migração de sessão**: `webcanvas:<nome>` na sessão antiga não vira mais
  `Tab`; o restore detecta o prefixo, abre o modo e grava a sessão nova sem
  aba falsa. `Tab.webcanvas` deixou de existir.

## 6. limitações honestas e plataformas

- **Página viva é macOS (WKWebView)**. Em Linux/Windows o canvas, a grade, a
  comparação, anotações, trilhas, zonas, exportação e persistência funcionam;
  o corpo mostra miniatura quando houver, título/URL e o botão de abrir no
  navegador do sistema. Não há WebKitGTK/WebView2 nesta entrega.
- O nativo macOS foi compilado com `cargo check`/build neste Mac; a validação
  visual/interativa real (latência, memória com 1/4/8 views, foco de teclado
  na página) continua sendo roteiro manual, não medida neste documento.
- Popups de OAuth (`window.open`) continuam fora: viram pedido de quadro
  filho quando a URL é permitida, e `window.open` devolve `null` na página.
- Sem IA, contas, sync, extensões ou histórico global — por decisão.
- Muitas páginas na grade viram miniaturas/LOD e no máximo 8 ficam vivas; a
  partir daí o gesto é focar/fixar algumas.

## 7. decisões desta rodada e roteiro

Entregue nesta rodada:

1. modo de tela cheia próprio, aberto pela ribbon ao lado do Ateliê e por
   comandos `webcanvas:*`; botão removido do cabeçalho de arquivos;
2. workspace com vários canvases (lista, criar, trocar, renomear, duplicar,
   excluir com confirmação), persistidos no mesmo diretório;
3. barra de comando com omnibox multi-URL + busca, seletor de canvas, modos
   mapa/grade/comparar (`⌘1/2/3`), salvar nota/copiar Markdown, ajuda e sair;
4. painel colapsável com mapa, lista de páginas (fixar/fechar/nota), zonas e
   aba de pesquisa (nota do canvas + exportação);
5. grade com páginas vivas interativas e reordenação por arrasto; comparação
   de 2–4 fixas com nota por coluna; foco com faixa própria; encaixe (snap)
   nas bordas/centros das outras páginas com linhas-guia no mapa;
6. modelo estendido (`note`, `pinned`, `notes`, `layout`, `parse_url_batch`,
   `grid_cells`, `arrange_grid`, `reorder`, `duplicate`, exportação de
   pesquisa), compatível com JSON antigo e preservando campos desconhecidos;
7. testes de núcleo e de app/UI (omnibox, grade, notas/exportação,
   roundtrip, migração de sessão, desenho headless em 1280×800).

Próximos passos possíveis (não feitos): miniatura sob demanda para páginas
nunca vivas, recorte de texto via JS com permissão explícita, WebView2/GTK
atrás da mesma FFI, pinça/gestos finos no mapa, colaboração local via
arquivos e uma mesa de comparação com até 6 colunas em monitores largos.
