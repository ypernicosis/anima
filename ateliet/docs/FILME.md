# Filme — pré-produção no Ateliet

O **Filme** é um modo de tela cheia do Ateliet dedicado à pré-produção de um
filme: do roteiro ao call sheet. Ele fica ao lado do **Ateliê** e do
**WebCanvas** na ribbon (ícone de claquete), e não cria abas de nota no topo.

O desenho parte dos hábitos de pré-produção estudados nos vídeos de
referência: primeiro os documentos que **antes de gravar** organizam a
produção (roteiro, decupagem, orçamento, lista de planos, storyboard,
cronograma, call sheet, equipamentos, acordos e releases, equipe), depois a
**pesquisa e indústria** reunida na seção **fontes**.

## Os doze documentos de produção

O vídeo de referência apresenta onze documentos legendados; o décimo segundo
— **referências / lookbook** — é o documento de visão que já existia no modo.
O estudo completo de cada um (para que serve, quem cuida, quando, fluxo,
erros comuns e como foi aplicado) está em
[FILME_DOCUMENTOS.md](FILME_DOCUMENTOS.md).

O modo é organizado num **índice lateral** por fase, com estado derivado dos
dados reais de cada documento (vazio / iniciado / pronto):

| Fase | Documento | O que faz |
|------|-----------|-----------|
| desenvolvimento | **roteiro** | Texto livre opcional e cenas com número, cabeçalho (INT/EXT, local, dia/noite), sinopse, corpo, páginas em oitavos e notas. É a fonte da decupagem. |
| desenvolvimento | **decupagem** | Elementos por cena: elenco, objetos, figurino, maquiagem, extras, stunts, veículos, animais, som, equipamento extra, notas e "concluída". |
| desenvolvimento | **referências** | Lookbook visual: direção em texto, paleta `#rrggbb`, cartões de moodboard (legenda, categoria, fonte, imagem do cofre, nota). |
| pré-produção | **orçamento** | Top sheet por grupo (previsto × real), detalhe por linha (`qtd × dias × valor`), contingência %, gasto real, pago e notas; alerta se passar do teto da ficha. |
| pré-produção | **lista de planos** | Planos agrupados por cena (`1A`, `1B`, `2A`…), com tamanho, lente, movimento, descrição, som, locação, `int/ext`, dia/noite, páginas em oitavos, tempo, prioridade, status e referência. Filtros, agrupamento, reordenação e vínculo com diárias. |
| pré-produção | **storyboard** | Quadros importados do Techne, com imagem renderizada e escrita inline de cena, tamanho do plano (`wide shot`, `close shot`, `close-up`…), descrição, diálogo, câmera, som e vínculo com planos. |
| pré-produção | **cronograma** | Diárias (`ShootDay`) com data, chamada, locação, equipe e notas; stripboard ligando planos às diárias; timeline de carga, alertas de 8 h/10 h e planos sem dia. |
| pré-produção | **equipamentos** | Itens por categoria com quantidade, origem, valor unitário, dias, custo, retirada, devolução, responsável, conferido e notas. |
| pré-produção | **locações & acordos** | Scouting por locação (endereço, contato, avaliação 1–5, custo, status, luz, ruído, energia, estacionamento, alvarás, referências) + **acordo de locação** (proprietário, datas, horários, áreas, restrições, valor, caução, seguro, restauração, termos, assinatura). |
| produção | **call sheet** | Uma página por diária: chamadas (geral, filmagem, almoço, encerramento, versão), locação, base, estacionamento, contatos, clima e sol, hospital e emergência, cuidados, notas, ordem dos planos, elenco convocado (com release pendente), equipe convocada e equipamentos. |
| elenco & jurídico | **autorizações de imagem** | Elenco com personagem, contato, agente, cachê, cenas, diárias, menor/responsável, termos e release assinado/data. |
| elenco & jurídico | **memorandos de equipe** | Equipe com função, contato, cachê, dias, início/fim, atribuições, crédito, equipamento próprio, notas e memorando assinado/data. |

A **visão geral** mostra a ficha do filme, o checklist de quatro hábitos, os
doze documentos com progresso e os alertas de validação. A seção **fontes**
guarda o catálogo dos sete sites (StudioBinder, ShotDeck, IMDb, The Black
List, FilmFreeway, No Film School, Filmmaker Magazine) e os links de pesquisa
do projeto.

## Storyboard: Techne → Filme sem atrito

O desenho continua no **Techne** (estúdio visual, `.storyboard`); o Filme não
desenha. Fluxo:

1. No Techne, desenhar os quadros e preencher as notas do plano (Cena,
   Enquadramento, Câmera, Ação, Diálogo, Som).
2. No Filme, abrir **storyboard** → **importar do Techne** → escolher o
   `.storyboard` do cofre. Cada quadro é renderizado em
   `Filme/<slug>/storyboard/` e vira um cartão na prancha.
3. Escrever/ajustar no Filme os campos de texto (nome do projeto, cena,
   tamanho do plano com sugestões `wide shot`/`medium shot`/`close shot`/
   `close-up`/`insert`, rótulo, descrição, diálogo, câmera, som, notas),
   sem tocar no desenho.
4. **Atualizar do Techne** reimporta os desenhos e só preenche campos vazios:
   cena, duração, textos e vínculo com planos já escritos no filme são
   preservados. As imagens renderizadas levam hash da fonte no nome e não são
   apagadas automaticamente, para o undo e a duplicação de filmes continuarem
   válidos (duplicar um filme copia a pasta `storyboard/` para o novo slug).
5. **Levar para a lista de planos** cria planos para quadros sem vínculo e
   atualiza cena, tamanho, descrição, som e referência dos planos ligados.

## Navegação e fluxo

- No desktop, o índice lateral fica sempre visível (botão `painel esquerdo`
  no cabeçalho alterna). Em janelas estreitas, ele vira o seletor de seção no
  cabeçalho.
- O **inspetor** à direita é contextual: guia do documento (para que serve,
  quem cuida, quando, fluxo, próximo documento), checklist de prontidão (call
  sheet), estado e botão de exportar; nas listas (orçamento, equipamentos,
  elenco, equipe, planos, locações, referências, cronograma) edita o item
  selecionado.
- Roteiro, decupagem, storyboard e call sheet são editados **inline** no
  centro, com o texto como foco.
- O bloco de texto de cada item é isolado por id de projeto/seção/item, para
  o desfazer de escrita não vazar entre cenas, quadros ou filmes; autosave
  com debounce de ~650 ms; falha de gravação mantém o modo aberto e avisa.

## Dados e persistência

- Modelo no núcleo: `ateliet/core/src/film.rs` (`FilmProject`, `Shot`,
  `FilmLocation` + `LocationAgreement`, `Lookbook`, `ShootDay` + `CallSheetInfo`,
  `ScriptDoc`, `ScriptScene`, `SceneBreakdown`, `BudgetDoc`, `BudgetItem`,
  `EquipmentDoc`, `EquipmentItem`, `CastMember`, `CrewMember`,
  `StoryboardDoc`, `StoryboardFrame`, `Strip`, `Research`, `DocKind`,
  `DocProgress`, `SOURCES`).
- Cada filme vive em **`Filme/<slug>/filme.json`** (JSON versionado com
  `schema`; campos novos têm `#[serde(default)]`, então arquivos antigos
  abrem sem migração manual). Imagens do storyboard ficam em
  **`Filme/<slug>/storyboard/`**.
- `FilmProject::sanitize` corrige ids vazios/duplicados, valores fora de
  faixa, listas de decupagem repetidas, paths inseguros, strips/quadros
  órfãos; `FilmProject::validate` gera alertas sem mutar o projeto.
- `FilmProject::import_storyboard` lê o `.storyboard` (zip com `board.json`),
  renderiza os quadros em PNG com o mesmo compositor do Techne e atualiza a
  prancha; `sync_storyboard_to_shots` liga/cria planos.
- Vários filmes convivem no cofre: o seletor no cabeçalho lista, abre, cria,
  duplica e exclui (confirmação em dois passos).
- Desfazer/refazer por snapshots JSON (até 24 entradas) para ações
  destrutivas e importação de storyboard: `Ctrl/Cmd+Z`.

## Exportações

O menu **exportar** grava em **`Filme/<slug>/exports/`**:

- roteiro, decupagem e orçamento (top sheet + detalhe) em Markdown;
- lista de planos em Markdown e CSV;
- storyboard (quadros, textos, links e caminho das imagens) em Markdown;
- cronograma completo e call sheet da diária em foco em Markdown;
- equipamentos, acordos de locação, autorizações de imagem e memorandos de
  equipe em Markdown (com textos padrão e linhas de assinatura);
- locações em Markdown; visão e referências em Markdown; fontes e checklist
  em Markdown.

Os exporters são determinísticos (mesma entrada → mesma saída) e escapam
Markdown/CSV. Nomes de arquivo são saneados para não escaparem da pasta de
exportação.

## Atalhos

| Tecla | Ação |
|-------|------|
| `1`–`9` | vai aos nove primeiros itens do índice (visão geral, roteiro, decupagem, referências, orçamento, planos, storyboard, cronograma, equipamentos) |
| `[` / `]` | documento anterior / próximo em todo o índice |
| `N` | novo item na seção (ou novo filme na visão geral; seletor de storyboard na seção storyboard) |
| `Delete` / `Backspace` | remove o item selecionado (pede confirmação) |
| `Ctrl/Cmd+Z` | desfaz a última ação destrutiva |
| `Ctrl/Cmd+S` | grava agora (funciona mesmo com um campo focado) |
| `Esc` | fecha diálogo/confirmação, ou salva e sai do modo (se a gravação falhar, não sai) |

O painel inspetor é alternado pelo botão no cabeçalho do modo.

## Estrutura do código

- `ateliet/core/src/film.rs` — modelos, sanitização, validação, progresso
  dos documentos, importação de storyboard, persistência, exporters e testes.
- `ateliet/src/film_mode.rs` — estado do modo (`FilmMode`), `Section`,
  ciclo de vida (`open`, `flush`, `reload`), undo, confirmação, seleções e
  orquestração.
- `ateliet/src/film_ui/` — telas:
  - `mod.rs`: cabeçalho, índice/seletor, inspetor, dispatch, modais e chaves;
  - `documents.rs`: índice lateral, guias e editores de roteiro, decupagem,
    orçamento, storyboard, call sheet, equipamentos, elenco e equipe;
  - `overview.rs`, `shots.rs`, `locations.rs`, `lookbook.rs`, `schedule.rs`,
    `sources.rs`, `widgets.rs` (telas existentes e seus inspetores).

Ver também: [FILME_DOCUMENTOS.md](FILME_DOCUMENTOS.md) para o estudo dos
documentos e o mapa de cada tela.

## Estado honesto e limites

- O modo foi compilado/testado neste Mac com testes de núcleo e testes de UI
  headless (desenho sem pânico em 1280×800 e 900×700, com documentos vazios e
  preenchidos, inclusive storyboard com imagem); a validação visual em janela
  real é manual.
- É uma ferramenta de **planejamento**: não captura, edita nem reproduz vídeo,
  não faz breakdown automático de roteiro (a decupagem é escrita manualmente)
  e não mede tempo real de gravação.
- O storyboard é importado do `.storyboard` do Techne por leitura direta do
  arquivo no mesmo cofre; o Filme não desenha nem edita o `.storyboard`
  original. Reimportar preserva os textos já preenchidos no filme.
- O call sheet é um Markdown de planejamento; não há envio por e-mail nem
  integração com serviços externos. Avisos legais (acordos, releases, deal
  memos) são modelos para preencher e assinar; não substituem revisão jurídica.
- O catálogo dos sete sites é estático (links abrem no navegador do sistema);
  não há scraping nem verificação de disponibilidade.
- **Não há runtime GDScript/GUI do Godot envolvido aqui**; este modo é parte
  do Ateliet e independente do `techne` e do `godot_ponte`.
