# inspiração medida

> 16 imagens da biblioteca real, medidas em cor, valor, contraste e proporção.
> O objetivo não é copiar um estilo; é tirar decisões que a anima consiga
> executar em código.

## 1. o que foi medido

A amostra tem 16 imagens, escolhidas por variedade de acervo, proporção e
assunto:

| acervo | imagens | o que entra |
| --- | ---: | --- |
| caderno de ilustração | 5 | A1–A5: pintura digital, personagem, linha |
| arte de jogo | 5 | A6–A9, A16: textura, atlas, low-poly, placa técnica |
| paisagem da casa | 6 | A10–A15: a série de parallax do ateliet |

A biblioteca de livros foi conferida e é textual: 1.646 notas `.md`, nenhuma
imagem raster. Ela não entra na amostra visual; entra como voz e repertório.
Nenhum nome de arquivo ou caminho pessoal aparece neste documento. As imagens
não são copiadas para o repositório.

Método:

- **paleta:** 64 cores por imagem (median cut) e k-means ponderado em OKLab,
  k=7 reduzido a 5 cores perceptualmente distintas;
- **fundo chapado:** quando cobre mais de 22% do quadro e é neutro, sai da
  paleta de tinta; o `fundo` fica registrado no JSON;
- **saturação e valor:** HSV, média dos pixels amostrados; `tinta` exclui o
  fundo;
- **contraste:** p95/p05 da luminância relativa (sRGB linear);
- **proporção:** largura/altura.

O que o método não vê: composição, hierarquia, gesto. Essas decisões vêm de
olhar as imagens, não só de medir.

## 2. o que a amostra diz

| medida | valor | leitura |
| --- | ---: | --- |
| saturação média (imagem) | 0.24 | baixa; a cor não é o assunto |
| saturação média (tinta) | 0.33 | a cor está no sujeito, não no campo |
| valor médio (imagem) | 0.71 | claro; papel |
| valor médio (tinta) | 0.61 | meio-tom |
| contraste médio | 8.2:1 | alto; tinta sobre papel |
| fundo chapado | 8 de 16 | metade da amostra é campo |
| papel médio nesses 8 | 60% | o campo é grande |
| temperatura | 36% quente · 35% frio · 28% neutro | equilíbrio, não monotonia |

Famílias cromáticas, por peso:

| família | peso | de onde vem |
| --- | ---: | --- |
| neutro | 28.3% | papel, nanquim, umber |
| violeta | 24.2% | quase toda a série A10–A15 |
| laranja | 18.1% | pele, luz de palco, pêssego |
| vermelho | 10.2% | boca, tecido, ferrugem |
| amarelo | 8.0% | manteiga, trigo |
| rosa | 5.9% | céu, água |
| verde | 3.6% | A5, telhados |
| azul | 1.8% | A4, A14, sombra |

As cinco cores de tinta mais recorrentes (fundo chapado excluído):

| # | cor | peso | leitura |
| ---: | --- | ---: | --- |
| 1 | `#E3C4B8` | 28.6% | areia rosada; papel queimado |
| 2 | `#262025` | 21.2% | nanquim quente; quase preto, nunca preto |
| 3 | `#57566F` | 19.3% | ardósia; o azul que a biblioteca já usa |
| 4 | `#A597BA` | 18.2% | lilás seco; a sombra do violeta |
| 5 | `#8A7365` | 12.7% | umber; a ponte entre papel e tinta |

Acentos mais fortes, por croma ponderado:

| cor | origem | uso possível |
| --- | --- | --- |
| `#4F5F8C` | A4 | azul de sombra; estado secundário |
| `#3C469E` | A15 | índigo; conteúdo, não cromo |
| `#778BD8` | A14 | azul-lilás; conteúdo |
| `#FBC099` | A13 | pêssego; conteúdo |
| `#FAE39F` | A1 | manteiga; luz |
| `#B47C53` | A1 | ferrugem; acento quente |
| `#3C7F5E` | A5 | verde; conteúdo |
| `#79224D` | A8 | ameixa; acento raro |

A biblioteca não é pastel nem sombria: é papel com tinta. Metade das imagens
usa um campo chapado; quando a cor aparece, ela é mais saturada que a média
(0.33 contra 0.24). O violeta é a maior família cromática (24%), mas vem
quase todo da série de paisagens da casa — não da marca. O azul é só 1.8% da
amostra. Isso não é um defeito: é o espaço que a anima pode ocupar.

## 3. as decisões

### 1. o papel é campo, não fundo

**referência:** A8 (93% de papel), A5 (73%), A4 (71%), A6 (60%).
**decisão:** a superfície canônica é papel `#F4F2EC`, com margem grande. O
tema escuro é uma sala noturna, não o padrão: nanquim `#18181C` com margens de
papel, como no lockup escuro da marca. Nada de preto puro.
**em código:** `bg = papel`; margem 64; `dark` só por escolha; nenhum
`#000000`.

### 2. uma fonte de luz, sombra dura

**referência:** A1 (luz de palco pela esquerda), A9 (luz única e sombra dura
no checker), A10 (sol baixo).
**decisão:** um brilho por tela; sombra é fio de 1 px ou deslocamento chapado,
não blur. Se houver glow, ele vem de uma imagem ou de uma luz, nunca de um
botão.
**em código:** `shadow = none`; `stroke = 1`; um único `azul` ativo.

### 3. aresta dura, não pílula

**referência:** A4, A5, A6 (campos retangulares, sem raio), A9 (placa técnica).
**decisão:** raio 0 para campos, imagens e chips; 2 px para botões e inputs;
4 px para painéis. Nunca 8/12/16. O botão-pílula é o sinal mais barato de UI
genérica.
**em código:** `radius.field = 0`, `radius.control = 2`, `radius.panel = 4`.

### 4. assimetria e corte, não card centralizado

**referência:** A1 (mão sai do quadro, rosto à esquerda), A3 (figura à direita,
64% de papel), A10 (horizonte baixo), A12 (massa à esquerda).
**decisão:** a anima não é duas ou três caixas iguais. É uma divisão 5/7: o
modo ativo ocupa 7 colunas, o outro 5; o vault é uma faixa, não um terceiro
card. O olho tem um lugar para pousar.
**em código:** `grid: 12; split: 7/5; vault: 1 row; no 3-up`.

### 5. micro tipografia é textura

**referência:** A9 (rótulos técnicos em caixa alta), A16 (rodapé
minúsculo), A6 (padrões densos).
**decisão:** 11–12 px em versalete com tracking 0.08em, fios de 1 px, 4/8 px
de grade. Uma linha de display e os nomes dos modos em `titulo`, ambos em
Newsreader Italic; o resto é Inter. Não usar 14 px para tudo.
**em código:** `micro = 11/14, tracking .08em`; `display-xl = 96/100`, `display = 64/68`, `titulo = 46/50`.

### 6. repetição com variação, não módulos idênticos

**referência:** A6 (motivos repetidos em escalas diferentes), A9 (a mesma
figura em dois estados), A16 (checker repetido com uma figura).
**decisão:** grades com um elemento grande e vários pequenos; o moodboard usa
A1 em 2×2. Listas podem repetir o componente, mas não o tamanho.
**em código:** `feature = span 2`; `item = span 1`; sem `3 × card`.

### 7. a temperatura oscila

**referência:** A1 quente, A5 frio, A10 quente, A11 frio, A14 frio, A15 quente.
**decisão:** base papel quente + um acento azul frio. O cromo não fica todo
bege nem todo azul; a imagem pode ser quente ou fria. Isso evita o "beige de
IA" e o "dark mode azul de dashboard".
**em código:** `papel` quente; `azul` frio; nenhum tint global.

### 8. textura localizada, não filtro

**referência:** A7 (dithering em blocos), A6 (motivos em blocos), A1 (blur só
no fundo), A9 (grão nas nuvens, não nos rótulos).
**decisão:** grão 3–5% só no campo; halftone 6–8% só em vazio ou ilustração.
Nunca sobre texto, nunca sobre a interface inteira.
**em código:** tile 64×64, alpha .04, multiply; halftone 4 px, dot 1.2 px.

### 9. evidência é estética

**referência:** A9 (placa com rótulos e dois estados), A16 (render de teste).
**decisão:** mostrar medidas reais (fps, dimensões, cores, tamanho) em mono
11 px; nada de painel falso ou número inventado. A interface parece uma
ferramenta que diz a verdade.
**em código:** `mono = 11/14`; `stat` só com dado real; sem sparkline fake.

### 10. dois regimes de contraste

**referência:** A2 (C 21:1, gráfico), A10 (C 3.7:1, atmosférico), A11 (C 3.9:1).
**decisão:** o cromo é gráfico: tinta sobre papel, contraste alto, fio de 1 px.
O conteúdo pode ser atmosférico: baixo contraste, pastel, profundidade. Não
misturar os dois no mesmo plano.
**em código:** `ui.contrast >= 7`; `image.contrast` livre; sem texto sobre
imagem pastel.

### 11. retrato e paisagem coexistem

**referência:** A4 e A5 em 9:16, A1–A3 em 16:9, A6 em 1.41:1, A7–A8 em 1:1,
A10–A15 em 3:4.
**decisão:** grade de 12 colunas que reflui; miniatura preserva proporção e
letterbox no papel; nunca cortar rosto. O lançador funciona em 16:9 e 4:3.
**em código:** `object-fit: contain`; `aspect-ratio` por item; sem crop cego.

## 4. o que evitar

- **gradiente roxo.** A15 é a prova: 24% dos pixels cromáticos da amostra são
  violeta, quase todos da série de paisagens. É bonito, mas é o oposto da
  marca. Se o lançador usar um gradiente lilás, vira mais um app de IA.
- **glow genérico.** O brilho de A1 é motivado por um palco; A9 não tem glow.
  Não colocar halo azul em botão.
- **três cards iguais.** A evidência antiga tinha dois cards iguais; o código
  já foi para 7/5. Três seria pior. A biblioteca ensina assimetria (A1, A3, A10).
- **tipografia sem intenção.** A9 tem rótulos porque eles são parte da placa;
  não usar 14 px em tudo nem três pesos na mesma tela.
- **excesso de simetria.** Centro é exceção, não regra. A1, A3, A10 e A12 são
  off-center.
- **pastel sem hierarquia.** A10–A15 têm o mesmo valor e saturação; se tudo é
  suave, nada é sujeito. Na UI, um elemento é nanquim ou azul; o resto é papel.
- **ícone de biblioteca.** O "a" do ateliet é construído; a engrenagem do
  techne precisa do mesmo corte de 13°, não um gear genérico.
- **texto morno.** "descubra", "eleve", "transforme", "experiência" não
  existem na biblioteca. Usar "abrir", "escolher", "revelar", "continuar".
- **sombra pesada e raio grande.** 16 px de raio e 24 px de blur são o
  vocabulário do card genérico. A biblioteca tem aresta e fio.

## 5. a paleta derivada

A paleta da anima parte da estrutura da biblioteca (papel, tinta, um acento)
e troca o violeta pelo azul da casa. O azul da casa (`#9BD3EA`) é mais claro
que o azul medido (`#4F5F8C`); a diferença é intencional: o acento precisa ser
visto de longe, e o azul de sombra fica para o conteúdo.

### 5.1 cromo (três matizes, dez valores)

| token | hex | uso | contraste |
| --- | --- | --- | ---: |
| papel | `#F4F2EC` | campo | — |
| papel-2 | `#EAE7DD` | hover, campo alternado | 1.10 |
| papel-3 | `#DDD7C9` | pressed, fio forte | 1.28 |
| nanquim | `#18181C` | texto, fio | 15.81 |
| nanquim-2 | `#2B2B31` | superfície escura | 12.57 |
| nanquim-3 | `#56555B` | texto mudo | 6.59 |
| azul | `#9BD3EA` | preenchimento ativo | 1.45 (só preenchimento) |
| azul-guia | `#86C6E3` | foco, guia | 1.67 (só fio) |
| azul-fundo | `#DCEFF6` | seleção lavada | — |
| azul-tinta | `#3F6B80` | texto azul, se preciso | 5.17 |

`papel-2`, `papel-3`, `azul-fundo` e `azul-tinta` não são matizes novas: são
o mesmo papel e o mesmo azul em outros valores. A matiz não muda. `azul-tinta`
é a ponte entre o azul da casa e o azul de sombra de A4.

### 5.2 conteúdo (medido, nunca no cromo)

| token | hex | origem | uso |
| --- | --- | --- | --- |
| areia | `#E3C4B8` | agregado | fundo de imagem, não UI |
| ferrugem | `#B47C53` | A1 | acento quente de conteúdo |
| ardosia | `#57566F` | agregado | dado secundário |
| ameixa | `#79224D` | A8 | acento raro |
| verde | `#3C7F5E` | A5 | conteúdo |
| pessego | `#FBC2A1` | A10 e A13 | conteúdo |

Regras:

1. O cromo usa só papel, nanquim e azul. As cores de conteúdo ficam dentro
   de imagem, canvas ou um dado; nunca em botão, menu ou navegação.
2. Azul é o único acento interativo. Se o azul aparece, ele é a única coisa
   azul da tela.
3. Nada de texto sobre azul claro sem nanquim em cima: `#9BD3EA` sobre papel
   tem 1.45:1 e não serve para texto.
4. Ferrugem, pêssego e areia não passam de 3:1 sobre papel: só gráfico grande,
   nunca corpo de texto.
5. No tema escuro, o azul continua um só; o papel vira margem, não fundo.

### 5.3 tradução do violeta

A série A10–A15 puxa para violeta e rosa. A tradução para a casa:

- manter a profundidade em 3 planos, a borda suave e o valor alto;
- girar a matiz para 200–220° (azul da casa), teto de saturação 0.35;
- usar papel como base; o resultado é "manhã azul", não "crepúsculo violeta";
- violeta só como conteúdo, nunca como fundo de UI.

## 6. como isso vira código

Tokens de cor (Rust/egui):

```rust
pub const PAPEL: Color32 = Color32::from_rgb(0xF4, 0xF2, 0xEC);
pub const PAPEL_2: Color32 = Color32::from_rgb(0xEA, 0xE7, 0xDD);
pub const PAPEL_3: Color32 = Color32::from_rgb(0xDD, 0xD7, 0xC9);
pub const NANQUIM: Color32 = Color32::from_rgb(0x18, 0x18, 0x1C);
pub const NANQUIM_2: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x31);
pub const NANQUIM_3: Color32 = Color32::from_rgb(0x56, 0x55, 0x5B);
pub const AZUL: Color32 = Color32::from_rgb(0x9B, 0xD3, 0xEA);
pub const AZUL_GUIA: Color32 = Color32::from_rgb(0x86, 0xC6, 0xE3);
pub const AZUL_FUNDO: Color32 = Color32::from_rgb(0xDC, 0xEF, 0xF6);
pub const AZUL_TINTA: Color32 = Color32::from_rgb(0x3F, 0x6B, 0x80);
```

Tokens de forma:

| token | valor | onde |
| --- | ---: | --- |
| raio.campo | 0 | imagem, chip, faixa |
| raio.controle | 2 | botão, input, aba |
| raio.painel | 4 | painel, diálogo |
| fio.hairline | 1.0 | divisor, borda |
| fio.icone | 1.5 | ícone |
| fio.foco | 2.0 | foco, modo ativo |
| espaco.1 | 4 | respiro mínimo |
| espaco.2 | 8 | grade |
| espaco.3 | 12 | linha |
| espaco.4 | 16 | bloco |
| espaco.6 | 24 | gutter |
| espaco.8 | 32 | seção |
| espaco.12 | 48 | seção grande |
| espaco.16 | 64 | margem |
| espaco.24 | 96 | margem de display |

Tokens de texto:

| token | px/linha | tracking | uso |
| --- | --- | --- | --- |
| display-xl | 96/100 | -0.01em | hero em ≥1440 |
| display | 64/68 | -0.01em | hero em 1080–1439 |
| titulo | 46/50 | -0.01em | nome do modo |
| secao | 32/36 | 0 | título de bloco |
| corpo-lg | 17/26 | 0 | texto de apoio |
| corpo | 15/22 | 0 | corpo |
| rotulo | 13/18 | 0.02em | botão, campo |
| micro | 11/14 | 0.08em | versalete, fio |
| mono | 11/14 | 0.02em | número, medida |

Textura:

- grão: tile 64×64, ruído de 1 px, alpha 0.04, multiply, só no papel;
- halftone: grade 4 px, ponto 1.2 px, alpha 0.06, só em vazio ou ilustração;
- nada de scanline, vinheta ou ruído sobre texto.

Para o resto (espaço, raio, foco, movimento, receitas), ver `TOKENS.md`.

## 7. contradições

### 7.1 a série de paisagens é violeta

24% dos pixels cromáticos são violeta; o azul é 1.8%. A série A10–A15 é
bonita e coerente, mas puxa a anima para "app pastel". Se ela virar fundo de
UI, a marca desaparece. Tradução: usar a estrutura (camadas, borda suave,
valor alto) e trocar a matiz pelo azul da casa; violeta só como conteúdo.

### 7.2 o que ainda contradiz a biblioteca

A evidência `docs/evidencia/anima-escuro.png` é anterior ao split 7/5; o
código já usa 58/42 e raio 2–4. O que ainda não fecha:

- o tema escuro usa `#121215`, quase preto; a marca define nanquim `#18181C`;
- o azul aparece em dois pontos de status, na borda do card selecionado, no
  botão e no foco: pelo menos quatro ocorrências;
- o vault ainda é um card de 66 px com borda e raio, não uma faixa de 1 px;
- o card selecionado usa borda completa em azul, não um fio no topo;
- o tema claro já está perto (`#ECE9E1` de fundo, `#F4F2EC` de painel), mas o
  papel ainda não é o campo.

Proposta:

- papel como padrão; escuro com nanquim `#18181C` e margem de papel;
- manter o 58/42;
- vault como faixa de 1 px, sem card;
- um único azul: fio de 2 px no topo do modo ativo; status em `nanquim-3`;
- botão 2 px de raio, preenchimento azul, texto nanquim (já está perto).

### 7.3 o preto da interface não é o nanquim da marca

O tema escuro usa `#121215`. A marca define nanquim `#18181C`. A
diferença é pequena no olho e grande na impressão: preto puro achata a
superfície. Usar `#18181C` e deixar o papel aparecer nas margens.

## 8. limites

- 16 imagens é uma amostra pequena; não é estatística, é direção.
- A paleta é dominante, não exaustiva: um acento de 2% pode sumir.
- A exclusão de fundo chapado remove campos deliberados (A4 e A5); o JSON
  registra `fundo` para não perder o fato.
- Cor não é composição; as decisões de assimetria vêm de olhar, não de medir.
- A biblioteca de livros não tem capas raster; se entrar, a paleta muda.
- Não há CLIP nem análise semântica; as categorias são manuais.

## 9. ficha da amostra

| id | categoria | proporção | S tinta | V tinta | C | cor dominante | fundo |
| --- | --- | --- | ---: | ---: | ---: | --- | ---: |
| A1 | ilustração | 16:9 | 0.51 | 0.70 | 13.1 | `#FAE39F` | 3% |
| A2 | ilustração | 16:9 | 0.24 | 0.56 | 21.0 | `#B7A09B` | 36% |
| A3 | ilustração | 16:9 | 0.40 | 0.46 | 5.2 | `#473334` | 64% |
| A4 | ilustração | 9:16 | 0.35 | 0.48 | 6.5 | `#4F5F8C` | 71% |
| A5 | ilustração | 9:16 | 0.23 | 0.32 | 6.7 | `#1F2021` | 73% |
| A6 | textura | 1.41:1 | 0.36 | 0.40 | 16.9 | `#7B746A` | 60% |
| A7 | textura | 1:1 | 0.28 | 0.48 | 17.4 | `#0F0E0E` | 56% |
| A8 | textura | 1:1 | 0.43 | 0.42 | 6.1 | `#191326` | 93% |
| A9 | arte de jogo | 16:9 | 0.22 | 0.38 | 7.4 | `#4D453D` | 17% |
| A10 | paisagem | 3:4 | 0.36 | 0.81 | 3.7 | `#FBC2A1` | 9% |
| A11 | paisagem | 3:4 | 0.32 | 0.88 | 3.9 | `#A6B9E7` | 2% |
| A12 | paisagem | 3:4 | 0.32 | 0.81 | 4.4 | `#E2B7CD` | 3% |
| A13 | paisagem | 3:4 | 0.36 | 0.87 | 3.5 | `#FBC099` | 5% |
| A14 | paisagem | 3:4 | 0.40 | 0.85 | 7.2 | `#CBD9F6` | 6% |
| A15 | paisagem | 3:4 | 0.37 | 0.77 | 5.2 | `#AC87BA` | 8% |
| A16 | arte de jogo | 16:9 | 0.14 | 0.57 | 2.9 | `#6F685C` | 24% |

O moodboard completo está em `design/moodboard.png` (local, gitignored). A
paleta medida, com os 16 registros, está em `design/paletas.json`.
