# Filme — pré-produção no Ateliet

O **Filme** é um modo de tela cheia do Ateliet dedicado à pré-produção de um
filme: do roteiro à diária de gravação. Ele fica ao lado do **Ateliê** e do
**WebCanvas** na ribbon (ícone de claquete), e não cria abas de nota no topo.

O desenho parte dos hábitos de pré-produção estudados em dois vídeos de
referência:

1. **antes de gravar**: lista de planos, reconhecimento de locações,
   comunicação da visão (moodboard) e cronograma de diárias;
2. **pesquisa e indústria**: sete sites úteis a cineastas, reunidos na seção
   **fontes** com catálogo embutido e links extras do projeto.

## As seis ferramentas

| # | Seção | O que faz |
|---|-------|-----------|
| 1 | **visão geral** | Ficha do filme (título, logline, gênero, formato, aspecto, duração-alvo, status, orçamento, equipe, datas) e checklist de quatro passos com progresso derivado dos dados reais: lista de planos, locações, visão/referências e cronograma/diárias. Também mostra alertas de consistência e carga. |
| 2 | **lista de planos** | Planos agrupados por cena (`1A`, `1B`, `2A`…), com número, tamanho, lente, movimento, descrição, som, locação, `int/ext`, dia/noite, páginas em oitavos, tempo estimado, prioridade, status e referência. Filtros por texto, cena, status e agrupamento; reordenar, mudar de cena e remover (com confirmação). |
| 3 | **locações** | Scouting por locação: nome, endereço, avaliação 1–5, custo, status, janela de luz, notas, referências e ordenação. |
| 4 | **referências** | Lookbook visual: direção em texto, paleta com validação `#rrggbb`, cartões de moodboard (legenda, categoria, fonte, imagem do cofre, nota) e links de referência. |
| 5 | **cronograma** | Diárias (`ShootDay`) com data, chamada, locação, equipe e notas; stripboard ligando planos às diárias com ordenação; tempo somado, alertas de excesso e planos não agendados; gera **call sheet** por diária. |
| 6 | **fontes** | Catálogo embutido dos sete sites (abre no navegador externo) e links de pesquisa extras do projeto, com notas. Exporta fontes + checklist. |

### Catálogo de fontes

- **StudioBinder** — lista de planos, stripboard, call sheets e cronograma.
- **ShotDeck** — referências visuais de cenas filtráveis por luz, lente,
  enquadramento e cor.
- **IMDb** — equipe, elenco, filmografias e dados de produção.
- **The Black List** — roteiros avaliados, lista anual e oportunidades.
- **FilmFreeway** — festivais, prazos e regulamentos de inscrição.
- **No Film School** — notícias e guias práticos de produção.
- **Filmmaker Magazine** — cinema independente, festivais e ofício.

## Dados e persistência

- Modelo de domínio no núcleo: `ateliet/core/src/film.rs` (`FilmProject`,
  `Shot`, `FilmLocation`, `Lookbook`, `LookCard`, `ShootDay`, `Strip`, `Research`,
  `ResearchLink`, `SOURCES`, `FilmSummary`, `Alert`, `CheckStep`).
- Cada filme vive em **`Filme/<slug>/filme.json`** (JSON versionado com campo
  `schema`; versão mais nova que a suportada é recusada), gravado de forma
  atômica via `Vault::write`/escrita atômica.
- `FilmProject::sanitize` corrige ids vazios/duplicados, valores fora de faixa
  (notas, custos, páginas, minutos), cores inválidas, strips órfãos e referências
  a cenas/dias inexistentes; `FilmProject::validate` produz alertas de erro/aviso
  sem mutar o projeto.
- Autosave com debounce de ~650 ms no modo; indicador `salvando… / salvo / erro
  ao salvar`, `Ctrl/Cmd+S` força a gravação e `Esc` salva e devolve ao Ateliet.
- Vários filmes podem conviver no cofre: o seletor no cabeçalho lista, abre,
  cria, duplica e exclui (confirmação em dois passos).
- Desfazer/refazer por snapshots JSON (até 24 entradas) para ações
  destrutivas: `Ctrl/Cmd+Z`.

## Exportações

O menu **exportar** grava em **`Filme/<slug>/exports/`**:

- lista de planos em Markdown e CSV;
- locações em Markdown;
- visão e referências em Markdown;
- cronograma completo em Markdown;
- call sheet da diária em foco em Markdown;
- fontes e checklist em Markdown.

Os exporters são determinísticos (mesma entrada → mesma saída) e escapam
Markdown/CSV (aspas, quebras de linha, campos vazios). Nomes de arquivo são
saneados para não escaparem da pasta de exportação.

## Atalhos

| Tecla | Ação |
|-------|------|
| `1`–`6` | troca de seção |
| `N` | novo item na seção (ou novo filme na visão geral) |
| `Delete` / `Backspace` | remove o item selecionado (pede confirmação) |
| `Ctrl/Cmd+Z` | desfaz a última ação destrutiva |
| `Ctrl/Cmd+S` | grava agora |
| `Esc` | fecha diálogo/confirmação, ou salva e sai do modo |

O painel inspetor é alternado pelo botão no cabeçalho do modo.

## Estrutura do código

- `ateliet/core/src/film.rs` — modelo, cálculos (paginação, totais, carga de
  diária, checklist, validação, sanitation), persistência, exporters e testes.
- `ateliet/src/film_mode.rs` — estado do modo (`FilmMode`), ciclo de vida
  (`open`, `flush`, `reload`), undo, confirmação de exclusão, atalhos e
  orquestração.
- `ateliet/src/film_ui/` — telas: `mod.rs` (barra, seções, overlays), `overview.rs`,
  `shots.rs`, `locations.rs`, `lookbook.rs`, `schedule.rs`, `sources.rs`,
  `widgets.rs`.

## Estado honesto e limites

- O modo foi compilado/testado neste Mac com testes de núcleo e testes de UI
  headless em 1280×800 (desenho sem pânico, seções e ações básicas); a
  validação visual em janela real é manual.
- É uma ferramenta de **planejamento**: não captura, edita nem reproduz vídeo,
  não faz breakdown automático de roteiro e não mede tempo real de gravação.
- Cartões de referência guardam caminho de imagem do cofre/URL/fonte como
  texto; o moodboard do Filme não substitui o editor de referências do
  Visual Studio.
- O call sheet é um Markdown de planejamento; não há envio por e-mail nem
  integração com serviços externos.
- O catálogo dos sete sites é estático (links abrem no navegador do sistema);
  não há scraping nem verificação de disponibilidade.
- **Não há runtime GDScript/GUI do Godot envolvido aqui**; este modo é parte
  do Ateliet e independente do `techne` e do `godot_ponte`.
