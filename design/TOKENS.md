# tokens da anima

> valores concretos para os estúdios. três matizes no cromo; cores de conteúdo
> medidas na biblioteca; nada de gradiente decorativo.

## 1. cor

### 1.1 cromo

O cromo é papel, nanquim e azul. As outras linhas são o mesmo papel e o mesmo
azul em outros valores, não matizes novas.

| token | hex | rgba | uso | contraste |
| --- | --- | --- | --- | ---: |
| `papel` | `#F4F2EC` | `244,242,236,255` | campo padrão | — |
| `papel-2` | `#EAE7DD` | `234,231,221,255` | hover, campo alternado | 1.10 |
| `papel-3` | `#DDD7C9` | `221,215,201,255` | pressed, fio forte | 1.28 |
| `nanquim` | `#18181C` | `24,24,28,255` | texto, fio | 15.81 |
| `nanquim-2` | `#2B2B31` | `43,43,49,255` | superfície escura | 12.57 |
| `nanquim-3` | `#56555B` | `86,85,91,255` | texto mudo | 6.59 |
| `azul` | `#9BD3EA` | `155,211,234,255` | preenchimento ativo | 1.45 |
| `azul-guia` | `#86C6E3` | `134,198,227,255` | foco, guia | 1.67 |
| `azul-fundo` | `#DCEFF6` | `220,239,246,255` | seleção lavada | — |
| `azul-tinta` | `#3F6B80` | `63,107,128,255` | texto azul, se preciso | 5.17 |

Contraste medido contra `papel`, exceto `azul` e `azul-guia`, que são preenchimento/fio
e não texto. `nanquim` sobre `azul` = 10.87.

### 1.2 conteúdo

Cores medidas na biblioteca. Só entram em imagem, canvas ou dado; nunca em
botão, menu, aba ou navegação.

| token | hex | origem | uso |
| --- | --- | --- | --- |
| `areia` | `#E3C4B8` | agregado | fundo de imagem |
| `ferrugem` | `#B47C53` | A1 | acento quente de conteúdo |
| `ardosia` | `#57566F` | agregado | dado secundário |
| `ameixa` | `#79224D` | A8 | acento raro |
| `verde` | `#3C7F5E` | A5 | conteúdo |
| `pessego` | `#FBC2A1` | A10, A13 | conteúdo |
| `manteiga` | `#FAE39F` | A1 | luz de conteúdo |
| `azul-sombra` | `#4F5F8C` | A4 | dado, não cromo |
| `indigo` | `#3C469E` | A15 | conteúdo |

### 1.3 código

```rust
use eframe::egui::Color32;

pub mod cor {
    use super::Color32;

    pub const PAPEL: Color32       = Color32::from_rgb(0xF4, 0xF2, 0xEC);
    pub const PAPEL_2: Color32     = Color32::from_rgb(0xEA, 0xE7, 0xDD);
    pub const PAPEL_3: Color32     = Color32::from_rgb(0xDD, 0xD7, 0xC9);
    pub const NANQUIM: Color32     = Color32::from_rgb(0x18, 0x18, 0x1C);
    pub const NANQUIM_2: Color32   = Color32::from_rgb(0x2B, 0x2B, 0x31);
    pub const NANQUIM_3: Color32   = Color32::from_rgb(0x56, 0x55, 0x5B);
    pub const AZUL: Color32        = Color32::from_rgb(0x9B, 0xD3, 0xEA);
    pub const AZUL_GUIA: Color32   = Color32::from_rgb(0x86, 0xC6, 0xE3);
    pub const AZUL_FUNDO: Color32  = Color32::from_rgb(0xDC, 0xEF, 0xF6);
    pub const AZUL_TINTA: Color32  = Color32::from_rgb(0x3F, 0x6B, 0x80);
}
```

### 1.4 regras

1. Azul aparece em uma coisa por tela: o modo ativo, o foco ou um marcador.
   Não usar dois azuis no mesmo plano.
2. Texto sobre azul é nanquim. Azul sobre papel nunca é texto: 1.45:1.
3. Cores de conteúdo não são interativas e não entram no cromo.
4. No tema escuro, o campo é `nanquim`; o papel vira margem, não fundo.
5. Nada de `#000000` nem `#FFFFFF` na interface.

## 2. tipografia

| família | uso | pesos |
| --- | --- | --- |
| Newsreader Italic | display e titulo | 400 |
| Inter | interface, corpo, rótulo | 400, 500, 600 |
| monoespaçada do sistema | números, medidas | 400 |

| token | px/linha | tracking | uso |
| --- | --- | --- | --- |
| `display-xl` | 96/100 | -0.01em | hero em ≥1440 |
| `display` | 64/68 | -0.01em | hero em 1080–1439 |
| `titulo` | 46/50 | -0.01em | nome do modo |
| `secao` | 32/36 | 0 | título de bloco |
| `corpo-lg` | 17/26 | 0 | texto de apoio |
| `corpo` | 15/22 | 0 | corpo |
| `rotulo` | 13/18 | 0.02em | botão, campo |
| `micro` | 11/14 | 0.08em | versalete, fio |
| `mono` | 11/14 | 0.02em | número, medida |

Regras:

- uma linha de display por tela; nomes de modo usam `titulo`, não `display`;
- a escala acima é para 1440 px; em 1080, usar `display` 64 e `titulo` 46;
- `micro` é sempre versalete; nunca parágrafo em caixa alta;
- corpo máximo de 68ch; no lançador, 52ch;
- não usar 14 px como padrão; escolher entre 13, 15 e 17;
- não usar três pesos na mesma tela;
- não justificar texto.

## 3. espaço e grade

Base 4 px.

| token | px | uso |
| --- | ---: | --- |
| `espaco.1` | 4 | respiro mínimo |
| `espaco.2` | 8 | grade de ícone |
| `espaco.3` | 12 | linha de texto |
| `espaco.4` | 16 | bloco |
| `espaco.6` | 24 | gutter |
| `espaco.8` | 32 | seção |
| `espaco.12` | 48 | seção grande |
| `espaco.16` | 64 | margem de página |
| `espaco.24` | 96 | margem de display |

Grade:

- 12 colunas, gutter 24, margem 64 em ≥1280 px;
- margem 48 em 960–1279 px; 32 em <960 px;
- lançador: 5/7; o modo ativo fica com 7;
- vault: uma faixa de 1 linha, não um card;
- altura de controle: 32 px (desktop), 40 px (toque);
- alvo mínimo: 32×32; 44×44 em toque.

## 4. raio, fio, foco

| token | valor | uso |
| --- | ---: | --- |
| `raio.campo` | 0 | imagem, chip, faixa |
| `raio.controle` | 2 | botão, input, aba |
| `raio.painel` | 4 | painel, diálogo |
| `raio.status` | 999 | só ponto circular, nunca pílula |
| `fio.hairline` | 1.0 | divisor, borda |
| `fio.icone` | 1.5 | ícone |
| `fio.foco` | 2.0 | foco, modo ativo |

Foco: anel de 2 px em `azul`, offset de 2 px, sem glow. Separador: 1 px de
`nanquim` a 12% sobre papel. Modo ativo: fio de 2 px em `azul` no topo do
campo, não uma borda em volta.

## 5. opacidade e textura

| token | alpha | uso |
| --- | ---: | --- |
| `grao` | 0.04 | ruído de papel |
| `halftone` | 0.06 | vazio, ilustração |
| `fio` | 0.12 | divisor |
| `desabilitado` | 0.38 | controle inativo |
| `mudo` | 0.48 | texto secundário |
| `secundario` | 0.72 | texto de apoio |
| `texto` | 1.00 | texto |

Receita de grão:

- tile 64×64, ruído de 1 px, `multiply`, alpha 0.04;
- só sobre `papel` ou `papel-2`; nunca sobre texto ou imagem;
- em telas de alta densidade, gerar o tile em 2× e reduzir.

Receita de halftone:

- grade 4 px, ponto de 1.2 px, alpha 0.06;
- só em estado vazio ou fundo de ilustração;
- nunca em cima de conteúdo.

Proibido: scanline, vinheta, ruído sobre texto, textura animada.

## 6. movimento

| token | ms | uso |
| --- | ---: | --- |
| `mov.hover` | 120 | hover, foco |
| `mov.painel` | 180 | abrir painel |
| `mov.modo` | 240 | trocar de modo |

easing: `cubic-bezier(0.2, 0, 0, 1)`. Sem quique, sem mola, sem parallax de
scroll. Com `prefers-reduced-motion`, tudo em 0 ms. A troca de modo é um
corte, não um zoom.

## 7. ícone

- caixa 20 ou 24 px; traço 1.5 px; ponta e junta quadradas; sem preenchimento;
- grade de 24 px com 2 px de respiro;
- a engrenagem do techne leva o corte de 13° da marca; não usar gear de
  biblioteca;
- o símbolo do ateliet é o SVG da marca; não redesenhar;
- tamanho mínimo do símbolo: 16 px; abaixo disso, usar a versão small.

## 8. receitas

### 8.1 lançador

- campo `papel`, margem 64, cabeçalho de 96 px;
- linha 1: marca + `micro` "a suíte";
- linha 2: display "escolha o modo." em uma linha;
- linha 3: corpo 17, 52ch;
- modos em 5/7: ativo 7, inativo 5; cada um é um campo com fio de 1 px, não
  um card com sombra;
- vault: faixa de 1 px em cima e embaixo, 16 px de padding;
- rodapé: `mono` 11 com atalhos; sem caixa.

### 8.2 campo de modo

- sem raio; fio de 1 px em `nanquim` a 12%;
- padding 24;
- nome do modo em `titulo` (Newsreader Italic);
- rótulo em `micro` versalete;
- hover: `papel-2`;
- ativo: fio de 2 px em `azul` no topo; um único azul na tela;
- ação: botão de 32 px, raio 2, preenchimento `azul`, texto `nanquim`, 13 px;
- nada de pílula, nada de gradiente, nada de ícone dentro de círculo.

### 8.3 faixa do vault

- 1 px em cima e embaixo, sem card;
- rótulo `micro` "vault";
- nome em 17/24, caminho em `mono` 11, cor `nanquim-3`;
- ações como texto sublinhado, não botões;
- um único azul: o foco.

### 8.4 estado vazio

- uma frase de 15/22 e uma ação;
- halftone 6% no canto, não no centro;
- sem ilustração de robô, sem mascote, sem "bem-vindo".

### 8.5 painel de ferramenta

- 11/12 px, 1 px de separador, grade 4/8;
- cabeçalho em `micro`;
- sem sombra, sem card, sem raio maior que 4;
- número em `mono`, alinhado à direita.

## 9. proibições

- gradiente decorativo;
- violeta ou roxo no cromo;
- glow em botão, card ou foco;
- botão-pílula;
- três cards iguais;
- `#000000` ou `#FFFFFF`;
- raio 8/12/16;
- sombra com blur > 8 px;
- textura sobre texto;
- ícone de biblioteca para a engrenagem;
- painel falso, número inventado, minigráfico decorativo;
- texto morno: "descubra", "eleve", "transforme", "experiência".

## 10. contraste

| par | razão | uso |
| --- | ---: | --- |
| `nanquim` / `papel` | 15.81 | texto |
| `nanquim-2` / `papel` | 12.57 | texto |
| `nanquim` / `azul` | 10.87 | texto sobre preenchimento |
| `nanquim-3` / `papel` | 6.59 | texto mudo |
| `azul-tinta` / `papel` | 5.17 | texto azul |
| `verde` / `papel` | 4.27 | gráfico grande |
| `ferrugem` / `papel` | 3.15 | gráfico grande |
| `azul` / `papel` | 1.45 | só preenchimento |
| `azul-guia` / `papel` | 1.67 | só fio |

Regra: texto de corpo ≥ 4.5:1; texto grande ≥ 3:1; preenchimento e fio não contam.
