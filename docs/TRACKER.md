# Rotina: hábitos e tarefas no Ateliet

Este documento registra o estudo dos apps de hábitos e de tarefas que serviu
de base para a Rotina, as decisões de desenho, o formato dos dados e o que
ficou de fora. A funcionalidade é uma quarta visão de janela inteira, ao lado
da escrita, das imagens e do Journal (`Ctrl+Shift+T`).

## 1. O que foi estudado

Não foi copiado o produto de ninguém; foram tiradas as ideias que resistem ao
uso diário e descartadas as que transformam a rotina em cobrança.

### Hábitos

| App | O que ele faz bem | O que entrou | O que ficou de fora |
|---|---|---|---|
| **Loop Habit Tracker** | Interface mínima, agendas flexíveis (3x por semana, dia sim/dia não) e um *habit score* que pesa o recente sem apagar uma sequência longa por um dia ruim. Exporta os dados. | Cadências por dias da semana, por cota semanal/mensal e por intervalo; **força** com peso exponencial de meia-vida de 14 dias; exportação CSV. | A fórmula exata do score do Loop, notificações e widgets. |
| **Streaks** | Marcar em um toque, pular um dia sem quebrar a corrente, sequências visíveis. | **Pular** como registro neutro; o toque no círculo conclui; a sequência aparece em cada linha. | Integração com Saúde e Apple Watch. |
| **Habitica** | Gamificação (XP, ouro, masmorras) e o valor social de manter a corrente. | Nada de XP ou moeda. A única recompensa é o registro honesto e o mapa. | Gamificação extrínseca, que costuma virar dívida. |
| **Habitify / HabitKit / Everyday** | Visão do dia, notas por registro, gráficos limpos, widgets. | Cockpit do dia, nota por dia, heatmap e painel de detalhe. | Contas, sincronização em nuvem e lembretes. |
| **Way of Life** | Cor e intensidade para medir "quanto", não só "sim/não". | Meta numérica com unidade (páginas, minutos, litros), passo configurável e progresso parcial. | Escalas subjetivas de humor. |
| **GitHub contributions** | O heatmap torna um ano legível de relance. | Mapa de 26 semanas no resumo e mapa por hábito, com o dia clicável. | Métricas de "commits" sem sentido para hábitos. |

### Tarefas

| App | O que ele faz bem | O que entrou | O que ficou de fora |
|---|---|---|---|
| **Things 3** | A lista **Hoje** é uma decisão editorial, não um filtro burro; **Upcoming**, **Anytime**, **Someday**; entrada rápida; tipografia e espaçamento. | Hoje inclui atrasadas; amanhã, próximas e sem data; captura rápida numa nota de tarefas própria; agrupamento por quando. | Projetos, áreas, checklists e horários. |
| **Todoist / TickTick** | Listas inteligentes (Hoje, Próximos 7 dias, Caixa de entrada), prioridades, etiquetas, filtros. | Seis listas inteligentes, busca por texto/nota/tag, prioridades e matriz de Eisenhower. | Recorrência de tarefas, colaboração e notificações. |
| **Todoist Karma** | Feedback de progresso. | Métricas no painel, sem pontos arbitrários. | Karma e níveis. |
| **Sunsama / revisão semanal** | Fechar a semana olhando o que funcionou, o que atrapalhou e o que ajustar. | **Revisão da semana** em uma nota gerada, com a tabela de números e espaço para escrever. | Ritual diário guiado e time blocking. |
| **GTD** | Capturar tudo, decidir depois; separar o que é urgente do que é importante. | Captura rápida para a nota de tarefas e matriz importância × urgência. | O sistema completo de contextos e revisões. |
| **Beeminder** | Contratos de compromisso com dinheiro. | Nada. | Penalidades financeiras. |

### Métodos

- **Atomic Habits** (Clear): começar pequeno, ancorar no horário e no lugar,
  empilhar hábitos. Entrou como grupos livres (Manhã, Tarde, Noite), sugestões
  de dois minutos e a possibilidade de descrever o gatilho na nota do hábito.
- **Don't break the chain**: entrou como sequência, mas com pulo explícito e
  cota, para não punir uma vida real.
- **Implementation intentions**: o campo de descrição do hábito guarda o
  "quando, onde e como".
- **Loop's habit strength**: a força aqui é uma média ponderada das últimas
  12 semanas; não é uma probabilidade nem um diagnóstico.

## 2. Decisões de desenho

1. **O cofre é a fonte da verdade.** Nenhum banco de dados paralelo. Cada
   hábito é uma nota markdown; cada registro é uma linha de uma tabela. As
   tarefas da Rotina ficam numa nota própria, `Rotina/Tarefas.md`, e o tracker
   **não varre o resto do cofre** em busca de `- [ ]`: numa vault grande, isso
   transformaria listas de leitura e projetos em centenas de tarefas falsas.
   A nota de tarefas e as notas de hábito continuam legíveis no Obsidian, mas
   a Rotina não depende de um plugin nem de uma convenção global de tarefas.
2. **Uma nota por hábito, não um arquivo gigante.** O hábito pode ser movido,
   renomeado e consultado pelo Dataview. O tracker descobre pelo frontmatter,
   não pela pasta, então uma nota pode morar em qualquer lugar.
3. **A nota continua sendo do usuário.** A gravação troca apenas as chaves do
   tracker no frontmatter, o título do hábito e a tabela `## Registros`; o
   resto do texto, comentários e chaves desconhecidas ficam como estavam.
4. **O dia não é uma dívida.** O dia em curso não quebra a sequência antes de
   terminar; pular é neutro; a cota semanal é medida na semana, não no dia.
5. **Ícones, não emojis.** A interface usa o conjunto Lucide que o app já
   embute. O formato dos tarefas aceita a sintaxe de emoji do plugin Tasks
   para ler o que já existe, mas **escreve** campos inline sem emoji.
6. **Sem conta, sem nuvem, sem notificação.** É um app local. A revisão da
   semana e o CSV são a saída; o arquivo é a entrada.
7. **Nada de gamificação.** Sem XP, moedas, badges ou "streak freeze" pago.
   Os números são descritivos.
8. **A tela não briga com a escrita.** A Rotina é um modo separado, fecha com
   `Esc`, e abrir uma nota sai dele. O timer de um hábito de tempo fica no
   cabeçalho enquanto o modo está aberto.

## 3. O formato

### 3.1 Um hábito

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
| 2026-11-30 | 15 |  |
| 2026-11-29 | pular | Viagem |
```

- `tracker: hábito` é o que identifica a nota. `habit` e `habito` também são
  aceitos na leitura.
- `id` é estável quando o nome muda. `nome`, `grupo`, `cor` (`#rrggbb`),
  `icone` (nome semântico: `livro`, `agua`, `caminhada`, `meditacao`…),
  `meta`, `unidade`, `passo` e `inicio` são os campos do formulário.
- `arquivado` tira o hábito do dia sem apagar o histórico.
- `descricao` é o "quando, onde e como"; aparece no painel e na lista.
- A tabela é ordenada do dia mais recente para o mais antigo. `Valor` aceita
  número inteiro ou decimal (vírgula ou ponto), `pular`/`skip`, `feito`/`sim`.
  A coluna `Nota` é livre e usa `\|` para a barra vertical.
- A seção pode se chamar `## Registros`, `## Histórico`, `## Log` ou
  `## History`; a gravação usa `## Registros`.

### 3.2 Cadências

| Campo | Significado | Exemplo |
|---|---|---|
| `diaria` | todos os dias | |
| `dias:1,3,5` | dias da semana ISO (1 = segunda … 7 = domingo) | seg/qua/sex |
| `dias úteis` | atalho para `dias:1,2,3,4,5` | |
| `semanal:3` | três dias quaisquer na semana | |
| `mensal:8` | oito dias quaisquer no mês | |
| `intervalo:2` | a cada dois dias, ancorado em `inicio` | |

A cota semanal é uma **semana ISO** (segunda a domingo). A cota mensal é o mês
do calendário. O dia em curso nunca quebra a sequência antes de acabar.

### 3.3 Sequência, consistência e força

- **Sequência atual**: dias (ou semanas/meses) consecutivos em que a meta foi
  atingida. Um dia pulado é neutro. O dia de hoje, ainda incompleto, não
  quebra a sequência.
- **Recorde**: a maior sequência desde `inicio`.
- **Consistência**: registros feitos ÷ períodos esperados na janela (30 dias,
  4 semanas ou 3 meses, conforme a cadência). Pulos saem do denominador; o
  período em curso só entra quando é atingido.
- **Força**: média ponderada das últimas 12 semanas, com peso que cai pela
  metade a cada 14 dias. Uma semana ruim pesa menos que a média do trimestre,
  mas não é apagada.

### 3.4 Tarefas

A Rotina tem uma nota de tarefas própria, `Rotina/Tarefas.md`. Só ela é
lida. Uma lista de leitura, um projeto com checkboxes ou uma nota diária cheia
de `- [ ]` não entram no tracker, mesmo que existam no cofre.

A tarefa é uma linha dessa nota:

```markdown
- [ ] Ligar para Ana [due:: 2026-12-01] [priority:: alta] #pessoal
```

O tracker lê:

- `due`, `vencimento` ou `prazo` (data ISO) e a sintaxe de data com emoji
  do plugin Tasks (apenas para ler; o tracker não escreve emoji);
- `scheduled`/`agendado`, `start`/`inicio`, `completion`/`concluido`;
- `priority`/`prioridade` como `alta`, `media`, `baixa` ou `1`, `2`, `3`;
- tags `#p1`, `#p2`, `#p3`, `#importante` como prioridade;
- o caminho da nota e a seção em que a tarefa está.

Listas inteligentes: **Hoje** (inclui atrasadas), **Atrasadas**, **Próximas**
(sete dias), **Sem data**, **Em aberto** e **Concluídas**. A visão **Matriz**
cruza importância (prioridade média/alta ou `#importante`) com urgência (vence
em até dois dias ou já atrasou).

A captura rápida grava em `Rotina/Tarefas.md`, criando a nota quando ela ainda
não existe, com `[due:: AAAA-MM-DD]` e `[created:: AAAA-MM-DD]`.

### 3.5 Revisão

O botão **Escrever revisão** cria `Rotina/Revisões/2026-W49.md` com:

- frontmatter (`tracker: revisão`, semana, início, fim);
- a tabela por hábito (feitos, esperado, consistência, sequência);
- as seções **O que funcionou**, **O que atrapalhou** e **Ajustes para a
  próxima semana**.

Se a nota já existe, ela é aberta e não é sobrescrita.

## 4. As telas

### Hoje

- Data por extenso, navegação por dia, botão **Hoje**.
- Anel de progresso do dia e uma tira com os sete dias da semana.
- Grupos (Manhã, Tarde, Noite, Geral…) recolhíveis, com contagem.
- Linha do hábito: círculo de conclusão com progresso parcial, ícone, nome,
  cadência/meta, sequência (ou cota da semana), passos `-`/`+`, cronômetro
  para hábitos de tempo, menu de contexto.
- Pular, registrar valor exato, limpar o dia, editar e abrir a nota.
- Estado vazio com sugestões reais (Leitura, Água, Caminhada, Meditação,
  Escrita, Alongamento), cada uma vira uma nota.

### Semana

- Grade hábitos × sete dias. Cada célula mostra feito, parcial, pendente,
  pulado ou fora da cadência; o dia de hoje fica contornado.
- Clique marca; clique direito registra valor/observação; o cabeçalho do dia
  leva ao dia.
- Resumo com anel de consistência da semana, exportação CSV e revisão.

### Tarefas

- A nota `Rotina/Tarefas.md` é a única fonte; o resto do cofre não é varrido.
- Listas inteligentes com contagem, busca, captura rápida.
- Lista agrupada por atrasadas, hoje, amanhã, esta semana, depois e sem data.
- Matriz 2×2 para decidir o que fazer agora, agendar, delegar ou deixar para
  quando sobrar.
- O texto é o da nota de tarefas; abrir leva à linha e marcar grava a linha.

### Insights

- Consistência média, sequência atual, recorde, registros no mês e força.
- Mapa do ano com todos os hábitos que venciam no dia.
- Doze semanas de ritmo em barras.
- Por hábito: mapa de 26 semanas, sequência, consistência, força, melhor dia
  da semana e total.

### Hábitos

- Lista completa por grupo, com sequência, consistência, editar, arquivar e
  abrir a nota.
- Exportação CSV e explicação do formato.
- O formulário permite nome, grupo, ícone, cor, cadência, meta, unidade,
  passo, data de início e descrição.

## 5. Atalhos e integração

- `Ctrl+Shift+T` (ou `Cmd+Shift+T`): abre/fecha a Rotina.
- `Esc`: fecha a Rotina.
- `←`/`→`: dia anterior/próximo (Hoje e Semana).
- `Ctrl+Z`: desfaz a última mudança feita pelo tracker.
- O botão de alvo na barra lateral, ao lado do Journal e das Imagens.
- A nota do hábito é uma nota normal: abre no editor, aparece no explorador,
  nos backlinks, na busca e no Dataview.
- O timer de um hábito com unidade `min`/`horas` fica no cabeçalho do modo.
  Sair do modo encerra o timer e registra os minutos.

## 6. O que ficou de fora

- Notificações e lembretes do sistema.
- Sincronização, contas e colaboração.
- Integração com Apple Health, Google Fit ou sensores.
- Metas de longo prazo, badges e gamificação.
- Hábitos negativos ("não fazer") e escalas subjetivas.
- Recorrência de tarefas dentro do tracker (o plugin Tasks continua sendo o
  lugar disso; o tracker lê o resultado).

## 7. Verificação

Os testes do núcleo (`cargo test -p ateliet_core tracker`) cobrem:

- ida e volta do frontmatter preservando chaves desconhecidas e o corpo;
- tabela de registros, valores com vírgula, pulos e notas;
- todas as cadências, dias devidos e âncoras;
- sequência diária, semanal, mensal, pulos e o dia em curso;
- consistência e força;
- leitura de tarefas pelo índice (campos inline e emoji), listas
  inteligentes, quadrantes, ordenação e captura na seção `## Tarefas`;
- geração da revisão semanal e exportação CSV.

A interface foi compilada com `cargo check --bin ateliet --no-default-features`
e inspecionada com um cofre de exemplo (`ATELIET_TRACKER=1`). Na última
verificação, `cargo test -p ateliet_core --no-default-features` passou 239
testes e `cargo test --bin ateliet --no-default-features` passou 115, além do
teste de integração que grava um check-in e cria um hábito no cofre.
