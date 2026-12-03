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
   fica num banco paralelo. A nota abre no Obsidian e o Dataview pode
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
`feitas ÷ total`. A primeira etapa aberta é o **próximo passo** mostrado no
cartão, no painel e no Hoje; concluí-la avança o olho para a seguinte.

Outros títulos aceitos: `## Marcos`, `## Milestones`, `## Passos`,
`## Checklist`. O restante do texto da seção é preservado.

### 2.2 Sessões e ritmo

A seção `## Sessões` aceita `| Data | Min | Nota |` (também `Sessões de
trabalho`, `Trabalho`, `Horas`, `Log`). Várias sessões no mesmo dia são
mantidas. A nota é livre e usa `\|` para a barra vertical.

- **Última sessão** e **há quantos dias** saem do maior dia registrado.
- **Pulso**: minutos por semana nas últimas 12 semanas.
- **Tempo por frente**: minutos por área nos últimos 30 dias.
- **Pedindo atenção**: projeto ativo sem sessão há 14 dias ou mais.
- **Foco**: o botão de play no cartão ou no painel inicia um cronômetro. Ao
  parar, os minutos entram como sessão do dia.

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
- O cartão traz ícone, nome, frente, prazo, progresso, próximo passo,
  última sessão, tempo total e etapas feitas. Ele é arrastável entre colunas;
  o menu de contexto permite mover, editar, abrir a nota, iniciar o foco,
  registrar 30 min, pausar, concluir e arquivar.
- Abaixo de cada coluna, **Projeto nesta etapa** cria um projeto já com
  aquele estágio e a frente filtrada.
- O botão de livro no cabeçalho escreve a **revisão do mês**.

### Projeto (painel)

Em janelas largas, o painel direito mostra o projeto selecionado; em janelas
estreitas, clicar num cartão abre o mesmo painel ao lado do quadro.

- Anel de progresso, etapas feitas, tempo total e última sessão.
- **Próximo passo** em destaque: clicar conclui e avança.
- **Registrar** +15, +30 ou +60 min, outro tempo com nota, e **Focar**.
- Pulso de 12 semanas e aviso de projeto parado.
- Checklist de etapas (clique marca; menu remove) e campo para nova etapa.
- Sessões recentes (menu remove), editar, abrir a nota, pausar/retomar e
  arquivar.
- Cada projeto tem uma nota normal: nada é copiado para um banco.

### Hoje

O dia por extenso, anel de progresso e tira da semana continuam. Abaixo do
anel, a faixa **Projetos** mostra até três projetos que merecem o dia, com o
próximo passo, o progresso, o botão de foco e **+30 min**. O resto da tela
continua sendo o cockpit de hábitos e tarefas.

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
- `Esc`: fecha o modo; com um formulário aberto, fecha o formulário.
- `B` / `L`: quadro / lista no Panorama.
- `N`: novo projeto no Panorama.
- `←` / `→`: dia anterior/próximo em Hoje e Semana.
- `Ctrl+Z`: desfaz a última mudança feita pelo tracker, seja num projeto ou
  num hábito.
- O botão do alvo na barra lateral, ao lado do Journal e das Imagens.
- Cada projeto e cada hábito é uma nota normal: abre no editor, aparece no
  explorador, nos backlinks, na busca e no Dataview.
- O cronômetro do projeto fica no cabeçalho do modo. Sair do modo encerra o
  cronômetro e registra os minutos.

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
- projeto: parsing, etapas, progresso por etapas e manual, sessões no mesmo
  dia, pulso semanal, tempo por frente, projeto parado, estágios, modelos e
  revisão mensal;
- leitura de tarefas pelo índice, listas inteligentes, quadrantes, ordenação
  e captura na seção `## Tarefas`;
- geração da revisão semanal de hábitos e exportação CSV.

A interface é compilada com `cargo check --bin ateliet --no-default-features`
e inspecionada com um cofre de exemplo (`ATELIET_TRACKER=1`). Os testes da
interface cobrem criar um projeto por modelo, mover de estágio, registrar
sessão, concluir etapa, exportar CSV e escrever a revisão mensal.
