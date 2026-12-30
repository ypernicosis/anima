# Ateliê: projetos, hábitos e tarefas no Ateliet

O Ateliê é a quarta visão de janela inteira do Ateliet, ao lado da escrita,
das imagens e do Journal (`Ctrl+Shift+T`). Ele nasceu da Rotina — o tracker de
hábitos — e cresceu para o problema que um polimata realmente tem: **muitos
projetos diferentes ao mesmo tempo**, cada um num estágio, cada um pedindo um
tipo de atenção.

Um álbum, um jogo, uma placa, um livro, um app, uma pesquisa. O Ateliê não
transforma isso numa lista de tarefas sem fim. Ele mostra o que está em obra,
o que parou, o que está quase pronto e quanto tempo cada frente recebeu.

## 1. As decisões

1. **O projeto é a unidade.** Uma tarefa é um passo; um hábito é um ritmo; um
   projeto é uma obra que leva semanas ou meses. O Panorama é a primeira tela
   do modo, não a lista de hábitos.
2. **O cofre é a fonte da verdade.** Cada projeto é uma nota markdown. Cada
   etapa é uma linha `- [ ]`; cada sessão é uma linha de uma tabela. Nada
   fica num banco paralelo. A nota abre no Anima e o Dataview pode
   consultá-la.
3. **Progresso é uma lista curta, não uma nota de satisfação.** As etapas de um
   projeto são marcos de verdade. O progresso sai delas. Só quando um projeto
   não tem etapas é que um número manual é usado.
4. **Tempo é sinal, não cobrança.** As sessões registram minutos. Elas viram
   pulso, última sessão e tempo por frente. Não há XP, moedas, badges nem
   sequência que quebra por um dia ruim.
5. **O quadro é espacial.** Arrastar um cartão de "Em obra" para "Polindo" é
   a edição de estágio. As lentes (Retomar, Quase lá, Pausados, Concluídos)
   respondem às perguntas de um portfólio, sem virar filtros escondidos.
6. **A tela não briga com a escrita.** O Ateliê é um modo separado, fecha com
   `Esc`, e abrir uma nota sai dele. O cronômetro de foco continua no
   cabeçalho enquanto o modo está aberto.
7. **Sem conta, sem nuvem, sem notificação.** O app é local. A revisão mensal
   e o CSV são a saída; o arquivo é a entrada.

## 2. O projeto

`Rotina/Projetos/Noite Clara.md`:

```markdown
---
tracker: projeto
id: noite-clara
nome: "Noite Clara"
frente: "Música"
estagio: construindo
cor: "#b07a7a"
icone: musica
prioridade: alta
prazo: 2027-03-01
progresso:
criado: 2026-10-12
arquivado: false
descricao: "Um disco sobre o que fica depois que a noite passa."
---

# Noite Clara

Um disco sobre o que fica depois que a noite passa.

## Etapas

- [x] Definir o conceito
- [x] Compor o repertório
- [x] Pré-produção
- [ ] Gravar as bases
- [ ] Mixar as faixas
- [ ] Masterizar
- [ ] Lançar

## Sessões

| Data | Min | Nota |
| --- | --- | --- |
| 2026-12-03 | 95 | Bases da faixa 3 |
| 2026-11-28 | 60 | Referências |
```

- `tracker: projeto` (ou `project`) identifica a nota. `id` é estável quando o
  nome muda.
- `frente` é a área: Música, Jogos, Eletrônica, Escrita, Software, Pesquisa,
  Arte, Vídeo, Curso, Pessoal — ou qualquer outra. A cor e o ícone padrão vêm
  da frente; o projeto pode trocar os dois.
- `estagio`: `ideia`, `explorando`, `construindo`, `polindo`, `publicando`,
  `pausado`, `concluido`. Também são aceitos os nomes em inglês e os rótulos
  da tela ("Em obra", "Quase lá"…).
- `prioridade`: `alta`, `media`, `baixa`, `nenhuma`.
- `prazo` é opcional e aparece no cartão quando chega perto.
- `progresso` só é usado quando não há etapas; é um número de 0 a 100.
- `arquivado: true` tira o projeto do panorama sem apagar nada.

### 2.1 Etapas e progresso

A seção `## Etapas` aceita uma lista de checkboxes. O progresso é
`feitas ÷ total`. A primeira etapa aberta é a **etapa atual**; se ela tem
tarefas abertas, a primeira delas é o **agora** mostrado no cartão, no painel,
na obra e no Hoje. Concluir a etapa avança o olho para a seguinte. Uma etapa
pode ter data opcional (`📅 AAAA-MM-DD`) e link para a nota própria
(`[[caminho|nome]]`).

Outros títulos aceitos: `## Marcos`, `## Milestones`, `## Passos`,
`## Checklist`. O restante do texto da seção é preservado.

### 2.2 Sessões e ritmo

A seção `## Sessões` aceita `| Data | Min | Nota |` (também `Sessões de
trabalho`, `Trabalho`, `Horas`, `Log`). Várias sessões no mesmo dia são
mantidas. A nota é livre e usa `\|` para a barra vertical. Quando alguma
sessão foi registrada em foco numa etapa, a tabela ganha a coluna `Etapa`:
`| Data | Min | Etapa | Nota |`.

- **Última sessão** e **há quantos dias** saem do maior dia registrado.
- **Pulso**: minutos por semana nas últimas 12 semanas.
- **Tempo por frente**: minutos por área nos últimos 30 dias.
- **Pedindo atenção**: projeto ativo sem sessão há 14 dias ou mais.
- **Foco**: o botão **Focar** pergunta a intenção da sessão ("o que você vai
  fazer agora?"); ao parar, os minutos entram como sessão do dia, com essa
  nota e, quando o foco foi numa etapa, com a etapa. O botão de play do
  cartão e do painel usa o mesmo cronômetro.

### 2.3 Estágios

| Estágio | O que significa | Coluna do quadro |
| --- | --- | --- |
| Ideia | ainda uma semente | sim |
| Explorando | referências e protótipo | sim |
| Em obra | o corpo do trabalho | sim |
| Polindo | fechando as pontas | sim |
| Lançando | quase no mundo | sim |
| Pausado | guardado com carinho | lente própria |
| Concluído | no mundo | lente própria |

### 2.4 Modelos

Ao criar um projeto, seis modelos preenchem as etapas iniciais:

| Modelo | Frente | Etapas |
| --- | --- | --- |
| Álbum | Música | conceito, repertório, pré-produção, gravação, mixagem, masterização, lançamento |
| Jogo | Jogos | conceito, protótipo, sistemas, arte e som, níveis, polimento, demo |
| Placa (PCB) | Eletrônica | esquema, componentes, layout, revisão, fabricação, montagem, firmware, teste |
| Livro | Escrita | estrutura, primeiro rascunho, revisão, edição, leitura crítica, capa, publicação |
| Software | Software | problema, protótipo, núcleo, interface, testes, documentação, publicação |
| Pesquisa | Pesquisa | pergunta, levantamento, método, coleta, análise, escrita, publicação |

"Em branco" cria um projeto sem etapas; o progresso passa a ser manual.

### 2.5 O caderno, as tarefas e a mesa

A nota do projeto cresce com seções opcionais, todas legíveis no Anima:

```markdown
## Brief

### Problema
O disco precisa caber na noite.

### Pronto quando
As sete faixas soarem como uma só.

## Etapas

- [ ] Gravar as bases 📅 2027-01-15
- [ ] Mixar as faixas

## Caderno

### Gravar as bases

A fita primeiro, o digital depois.

## Tarefas

- [ ] Reservar o estúdio [etapa:: Gravar as bases] [due:: 2027-01-10]
    Confirmar o horário com o técnico.
    Levar os cabos extras.
- [ ] Afinar o piano

## Materiais

- [[Referências/Noite]] [etapa:: Gravar as bases]
- [Ensaio](https://exemplo.com/ensaio)

## Decisões

| Data | Decisão | Por quê |
| --- | --- | --- |
| 2027-01-05 | Gravar em fita | O calor importa |

## Questões abertas

- Fita ou digital?

## Check-ins

| Data | Estado | Nota |
| --- | --- | --- |
| 2027-01-07 | atencao | O estúdio atrasou |
```

- O **Brief** é texto livre; use `###` para os subtítulos (o `##` é das
  seções da nota).
- O **Caderno** guarda o texto curto de cada etapa em `### <etapa>`. Quando a
  etapa cresce, **Aprofundar** move o texto para uma nota própria e a linha
  da etapa vira um link `[[...]]`; o caderno fica só com as etapas curtas.
- As **Tarefas** usam `- [ ] texto` com os campos inline `[etapa:: …]`,
  `[due:: AAAA-MM-DD]` e `[prioridade:: alta]`. Elas são da obra, não do
  arquivo global `Rotina/Tarefas.md`. Cada tarefa pode ter **detalhes** em
  texto livre nas linhas recuadas abaixo dela (quatro espaços); na tela, a
  seta abre o editor de detalhes, o menu de contexto **Renomear** edita o
  nome e as setas ↑/↓ (ou o menu) mudam a ordem dentro da mesma etapa.
- Os **Materiais** são uma lista de `[[notas]]` ou `[links](url)`; o campo
  `[etapa:: …]` pendura o material numa etapa.
- As **Decisões** são uma tabela `Data | Decisão | Por quê`; as **Questões**
  são uma lista; os **Check-ins** são uma tabela `Data | Estado | Nota`, com
  `em-dia`, `atencao` ou `travado`.
- A tabela de **Sessões** ganha a coluna `Etapa` quando alguma sessão foi
  registrada em foco numa etapa; sem isso, continua `Data | Min | Nota`.
- Seções vazias não são escritas. Chaves desconhecidas, texto fora das seções
  e o resto da nota continuam intactos.

## 3. As telas

### Panorama

A tela inicial do Ateliê.

- Cabeçalho com o total de projetos, os que estão em obra, as frentes e
  quantos pedem atenção.
- Busca por nome, frente ou etapa.
- Lentes: **Panorama** (ativos), **Retomar** (sem sessão há duas semanas),
  **Quase lá** (70% ou mais), **Pausados**, **Concluídos**, **Tudo** e
  **Arquivados**.
- Filtro por frente (Música, Jogos, Eletrônica…), com contagem.
- **Quadro** em cinco colunas (Ideia, Explorando, Em obra, Polindo,
  Lançando) e **Lista** alinhada em colunas. `B` e `L` alternam.
- O cartão traz ícone, nome, frente, prazo, progresso, o próximo passo (a
  primeira tarefa da etapa, quando existe), última sessão, tempo total e
  etapas feitas. **Clicar entra na obra**; arrastar move de estágio. O menu de
  contexto permite entrar, mover, editar, abrir a nota, iniciar o foco,
  registrar 30 min, pausar, concluir e arquivar.
- Abaixo de cada coluna, **Projeto nesta etapa** cria um projeto já com
  aquele estágio e a frente filtrada.
- O botão de livro no cabeçalho escreve a **revisão do mês**.

### A obra (entrar no projeto)

Clicar num cartão **entra na obra**: o quadro sai de cena e o projeto ocupa a
tela, com o breadcrumb `Ateliê / projeto` e `Esc` para voltar. As laterais do
Panorama somem; a obra é uma superfície só.

- **Mesa da obra**: cabeçalho com anel, tempo, última sessão e prazo; o bloco
  **Agora** mostra a última etapa aberta (ou a etapa em foco, se o cronômetro
  está rodando) e a primeira tarefa aberta dela, com **Focar nesta etapa** e
  **Abrir etapa**.
- **Etapas** em cartões: título, próxima tarefa (ou o começo do texto da
  etapa), data, tarefas feitas e uma barra fina. A etapa atual tem a borda e a
  pílula `AGORA`. Clicar abre o capítulo.
- **Mesa**: atalhos para Materiais, Tarefas, Decisões, Questões e Sessões,
  com contagem e uma prévia.
- **Brief**: um extrato; clicar abre o texto inteiro.
- **Check-in**: o último estado (em dia, atenção, travado) e um formulário
  curto para registrar o próximo.

### A etapa (o capítulo)

Clicar numa etapa abre uma nota organizada, não um formulário:

- Cabeçalho com status, número, prazo, etapa anterior/próxima e menu.
- **Superfície de escrita** com o mesmo editor Live Preview das notas: texto
  livre sobre a etapa, com Markdown, links e listas.
- **Tarefas desta etapa**, com marcação e campo para acrescentar.
- **Materiais desta etapa**, com busca no cofre ou link externo.
- As **decisões** recentes da obra e o tempo já gasto naquela etapa.
- **Aprofundar em nota própria** move o texto para
  `Rotina/Projetos/<projeto>/<etapa>.md` e deixa o link na lista de etapas.
  O capítulo passa a editar essa nota; o resto da obra continua na nota do
  projeto.

### Painel rápido

O painel direito do Panorama continua mostrando o último projeto aberto como
visita rápida, mas o cartão agora entra na obra; o painel não é mais o lugar
de trabalhar. Ele mostra o anel, o próximo passo, o foco, o pulso, as etapas
e as sessões recentes, e continua útil para editar, arquivar e abrir a nota.

### Hoje

O dia por extenso, anel de progresso e tira da semana continuam. Abaixo do
anel, a faixa **Projetos** mostra até três projetos que merecem o dia, com a
primeira tarefa aberta da etapa atual, o progresso, o botão de foco e
**+30 min**. Clicar no nome entra na obra. O resto da tela continua sendo o
cockpit de hábitos e tarefas.

### Semana

A grade hábitos × sete dias, com feito, parcial, pendente, pulado e fora da
cadência. O resumo tem o anel da semana, o CSV e a revisão semanal dos
hábitos. Clicar num dia leva ao dia.

### Tarefas

As tarefas do Ateliê vivem numa nota própria, `Rotina/Tarefas.md`; o tracker
não varre o resto do cofre. Listas inteligentes: Hoje (inclui atrasadas),
Atrasadas, Próximas, Sem data, Em aberto e Concluídas. A visão Matriz cruza
importância e urgência. A captura rápida cria a nota e grava
`[due:: AAAA-MM-DD]`; marcar grava a linha.

### Ritmo

O painel do portfólio e dos hábitos:

- Projetos ativos, tempo em 30 dias, frentes e quantos pedem atenção.
- **Pulso do ateliê**: minutos por frente nas últimas 12 semanas (barras
  empilhadas por área).
- **Tempo por frente** nos últimos 30 dias.
- **Projetos em movimento**: progresso e última sessão.
- Em seguida, os números dos hábitos: consistência, sequência, recorde,
  registros no mês, mapa do ano, 12 semanas e o detalhe por hábito.

### Hábitos

A lista completa por grupo, com editar, arquivar, abrir a nota, exportar CSV
e a explicação do formato. O formulário tem nome, grupo, ícone Lucide, cor,
cadência (diária, dias da semana, 3× por semana, 8× por mês, a cada N dias),
meta, unidade, passo, início e intenção.

## 4. O hábito

`Rotina/Leitura.md`:

```markdown
---
tracker: hábito
id: leitura
nome: Leitura
grupo: Noite
cor: "#7c8f6a"
icone: livro
cadencia: diaria
meta: 20
unidade: páginas
passo: 5
inicio: 2026-11-01
arquivado: false
descricao: Vinte páginas antes de dormir.
---

# Leitura

## Registros

| Data | Valor | Nota |
| --- | --- | --- |
| 2026-12-01 | 20 | Terminei o capítulo |
| 2026-11-30 | pular | Viagem |
```

- Cadências: `diaria`, `dias:1,3,5`, `dias úteis`, `semanal:3`, `mensal:8`,
  `intervalo:2`. A cota semanal é uma semana ISO (segunda a domingo).
- **Sequência atual** e recorde; **consistência** (feitos ÷ esperados, pulos
  fora do denominador); **força** com peso exponencial de meia-vida de 14
  dias; mapa de 26 semanas; melhor dia da semana.
- Pular é neutro: não conta e não quebra. O dia em curso não quebra a
  sequência antes de terminar.
- Hábitos de tempo (`min`, `horas`) ganham um cronômetro no cabeçalho.
- A gravação troca só as chaves do tracker e a tabela; o resto da nota e as
  chaves desconhecidas ficam como estavam.

## 5. A revisão

- **Revisão do mês do ateliê**: `Rotina/Revisões/AAAA-MM-atelie.md`, com
  frontmatter (`tracker: revisão`, `tipo: ateliê`), o retrato do mês (tabela
  por projeto com frente, estágio, progresso, tempo e última sessão), o que
  avançou, o que está parado (inclui pausados), o próximo passo de cada
  projeto e as seções "O que entra no próximo mês" e "O que sai da fila".
  Se a nota já existe, ela é aberta e não é sobrescrita.
- **Revisão da semana dos hábitos**: `Rotina/Revisões/AAAA-Www.md`, com a
  tabela por hábito e as seções "O que funcionou", "O que atrapalhou" e
  "Ajustes para a próxima semana".

## 6. Integração e atalhos

- `Ctrl+Shift+T` (ou `Cmd+Shift+T`): abre/fecha o Ateliê.
- `Esc`: dentro de uma obra, fecha a seção aberta; de novo, volta à mesa da
  obra; de novo, volta ao Panorama; com um formulário aberto, fecha o
  formulário; no Panorama, fecha o modo.
- `B` / `L`: quadro / lista no Panorama.
- `N`: novo projeto no Panorama.
- `←` / `→`: dia anterior/próximo em Hoje e Semana.
- `Ctrl+Z`: desfaz a última mudança estrutural do tracker, seja num projeto
  ou num hábito; dentro de um texto, o desfazer é o do editor.
- O botão do alvo na barra lateral, ao lado do Journal e das Imagens.
- Cada projeto e cada hábito é uma nota normal: abre no editor, aparece no
  explorador, nos backlinks, na busca e no Dataview.
- O cronômetro do projeto fica no cabeçalho do modo. **Focar** pergunta a
  intenção da sessão; ao parar, os minutos entram na tabela com essa nota e,
  quando o foco foi numa etapa, com a etapa. Sair do modo encerra o
  cronômetro e registra os minutos.
- Clicar num cartão do Panorama, ou no nome de um projeto em Hoje, entra na
  obra.

## 7. O que ficou de fora

- Notificações e lembretes do sistema.
- Sincronização, contas e colaboração.
- Integração com Apple Health, Google Fit ou sensores.
- Dependências entre projetos e gráficos de Gantt.
- Gamificação (XP, moedas, badges) e hábitos negativos.
- Recorrência de tarefas dentro do tracker; o plugin Tasks continua sendo o
  lugar disso, e o tracker lê o resultado.

## 8. Verificação

Os testes do núcleo (`cargo test -p ateliet_core --no-default-features
tracker`) cobrem:

- ida e volta do frontmatter de hábito e de projeto preservando chaves
  desconhecidas e o corpo;
- tabela de registros, valores com vírgula, pulos e notas;
- todas as cadências, dias devidos e âncoras;
- sequência diária, semanal, mensal, pulos e o dia em curso;
- consistência e força;
- projeto: parsing, etapas com data e link de nota, progresso por etapas e
  manual, sessões no mesmo dia e por etapa, pulso semanal, tempo por frente,
  projeto parado, estágios, modelos e revisão mensal;
- brief, caderno, tarefas da obra, materiais, decisões, questões e check-ins,
  com ida e volta preservando o resto da nota;
- leitura de tarefas pelo índice, listas inteligentes, quadrantes, ordenação
  e captura na seção `## Tarefas`;
- geração da revisão semanal de hábitos e exportação CSV.

A interface é compilada com `cargo check --bin ateliet --no-default-features`
e inspecionada com um cofre de exemplo (`ATELIET_TRACKER=1`,
`ATELIET_TRACKER_PROJECT=<id>`, `ATELIET_TRACKER_STAGE=<etapa>`,
`ATELIET_TRACKER_SECTION=brief|tasks|materials|decisions|questions|sessions`;
para uma captura sem janela em primeiro plano, compile com
`--features screenshot` e defina `ATELIET_SCREENSHOT=<png>`). Os testes
da interface cobrem criar um projeto por modelo, mover de estágio, registrar
sessão, concluir etapa, entrar na obra, escrever e aprofundar uma etapa,
exportar CSV e escrever a revisão mensal.
