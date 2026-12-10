# ux — o hub e o cromo dos estúdios

> regra da casa: abrir no último trabalho em uma ação; nada de wizard; o cofre
> é a fonte da verdade. este documento mede o antes e o depois, não promete o
> que não foi feito.

## 1. princípios

1. **uma continuação, uma tecla.** o hub abre com uma faixa `continuar` para a
   última obra ou o último estúdio. `enter` (ou `c`) abre; um clique na faixa
   faz o mesmo. sem menu, sem wizard.
2. **o índice é o atalho.** os cinco estúdios aparecem como `1`..`5`; o número
   é desenhado como keycap, não como enfeite. a mesma tecla funciona no
   cabeçalho de um estúdio, para trocar sem voltar ao hub.
3. **estado vazio com uma saída.** sem produto, a linha do estúdio diz
   `nada ainda · comece por aqui`; sem obra, a faixa diz o que fazer e o botão
   `nova obra` está no mesmo lugar. o primeiro uso cabe em duas linhas.
4. **dados reais.** contagem do cofre, `mtime` do último arquivo e
   `Work::missing()` são as únicas fontes. nenhum progresso é inventado.
5. **o teclado respeita o texto.** nenhum atalho dispara com campo de texto
   focado, diálogo aberto ou popup aberto. no editor de modelo, `1`/`2`/`3`
   continuam sendo vértice/aresta/face; ali a troca por número fica desligada.
6. **três cores, fios de cabelo.** papel, nanquim e o azul não-fotográfico.
   sem emoji, sem sombra pesada, tudo minúsculo.
7. **a barra de status ensina.** o rodapé mostra só os atalhos que funcionam
   naquela tela, em keycaps pequenos.

## 2. mapa de atalhos

| tecla | onde | o que faz | guarda |
| --- | --- | --- | --- |
| `1` | hub e cabeçalho de estúdio | abre o letter studio | sem texto/diálogo; desligado no editor de modelo |
| `2` | hub e cabeçalho de estúdio | abre o visual studio | idem |
| `3` | hub e cabeçalho de estúdio | abre o cinema studio | idem |
| `4` | hub e cabeçalho de estúdio | abre o audio studio | idem |
| `5` | hub e cabeçalho de estúdio | abre o dev studio | idem |
| `enter` ou `c` | hub | abre a faixa `continuar` | sem texto/diálogo |
| `n` | hub | abre `nova obra` | sem texto/diálogo |
| `esc` | obra aberta | volta para o hub | sem texto/diálogo |
| `enter` | diálogo `nova obra` | cria a obra com o título digitado | título não vazio |
| `⌘⇧e` | qualquer tela | entra/sai dos estúdios (atalho existente) | — |
| `⌘p` | qualquer tela | paleta de comandos (existente) | — |
| clique em `notas` | hub e estúdios | fecha o estúdio e volta às notas | — |
| clique em `ateliet` | hub e estúdios | abre o ateliet no mesmo cofre | — |

o botão `notas` existe no hub e em todos os cinco estúdios; `ateliet` usa o
mesmo ícone e a mesma voz nos dois lugares (`chrome::notes` e
`chrome::ateliet`).

## 3. fricção medida

contagem: **1 ação = 1 clique ou 1 tecla**. digitação não entra na conta;
varredura visual (procurar a obra na lista) entra como observação, porque é
tempo real de fricção mesmo quando o número de cliques é igual.

| fluxo | antes | depois | ganho |
| --- | --- | --- | --- |
| abrir o último trabalho, app recém-aberto no hub | 1 clique na obra + varrer a lista `as obras` | `enter` (1 tecla) ou 1 clique na faixa `continuar`; sem varrer | mesma contagem, zero varredura e uma tecla |
| abrir o último trabalho de dentro de um estúdio | 1 clique em `techne` + 1 clique na obra + varredura = **2 ações** | 1 clique em `techne` + `enter` = **2 ações**, sem varredura | mesma contagem, menos leitura |
| abrir o último estúdio quando ainda não há obra | 1 clique em `techne` + 1 clique na linha = **2 ações** | `enter` na faixa `continuar` = **1 tecla** | 2 → 1 |
| criar obra a partir do hub | 1 clique em `nova obra` + digitar + 1 clique no tipo + 1 clique na opção + 1 clique em `criar` = **4 cliques + digitação** | `n` + digitar + `enter` = **2 teclas + digitação** (tipo padrão: livro; trocar o tipo custa +2 cliques) | 4 → 2 |
| trocar de estúdio a partir do hub | 1 clique na linha | `1`..`5` = **1 tecla** | mesma contagem, sem mira |
| trocar de estúdio de dentro de outro estúdio | 1 clique em `techne` + 1 clique na linha = **2 cliques** | `1`..`5` = **1 tecla** | 2 → 1 |
| voltar às notas a partir de um estúdio | `⌘⇧e` (2 teclas, atalho não visível) | 1 clique em `notas` (ou `⌘⇧e`) | descoberta: 0 → 1 botão visível |
| ver o que falta numa obra | abrir a obra e contar os nós do pipeline | a linha da obra diz `falta ...` e `done/total` no hub | 1 clique + leitura → 0 cliques |

observações honestas:

- `1`..`5` não trocam de estúdio no editor de modelo, porque lá `1`/`2`/`3`
  são modos de seleção do blender. é uma exceção deliberada, não um bug.
- a faixa `continuar` guarda o último toque em
  `.obsidian/techne/hub.json`. sem esse arquivo, ela cai na obra com `updated`
  mais recente e, sem obra, no arquivo de estúdio com `mtime` mais recente.
- a contagem de ações não mede o tempo de mira; por isso a coluna de ganho
  registra quando a varredura sumiu, mesmo com o mesmo número de cliques.

## 4. o que mudou no cromo

- cabeçalho de estúdio de 54 px para 46 px, com breadcrumb `techne / estúdio`
  e as portas `notas` e `ateliet` no mesmo lugar em todos os estúdios;
- barra de status fixa no hub e na obra, com keycaps contextuais;
- a obra aberta mostra `falta ...` e `done/total` já na lista do hub;
- o diálogo `nova obra` foca o título ao abrir e cria com `enter`;
- o hub inteiro em minúsculas, com os cinco nomes (`letter`, `visual`,
  `cinema`, `audio`, `dev`) no lugar de `Literature studio` etc.

## 5. o que ficou de fora

- trocar de estúdio por número dentro do editor de modelo (conflito com
  `1`/`2`/`3` do blender);
- arrastar a faixa `continuar` para fixar outra obra (o registro já tem
  `updated`, mas não há gesto de fixar);
- onboarding em mais de duas linhas: a casa não quer wizard.
