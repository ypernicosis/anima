# Fundo e papel

O Ateliet desenha o papel de parede na camada de fundo do egui, antes de
qualquer painel. O sistema vem do [Zeron](https://github.com/zeronsh/zeron):
uma cena desenhada pelo app, uma imagem, um GIF ou um vídeo cobre a janela,
fica parado enquanto as barras abrem e fecham, segue o ponteiro um pouco,
recebe um efeito de impressão e entra e sai com uma transição suave.

Por cima do fundo, os painéis são **papel**: uma lavagem uniforme da cor do
tema, sem desfoque, sem refração, sem bisel e sem rim. O papel pode ser mais
ou menos opaco; em 100% ele é sólido e o fundo aparece só nos vãos dos layouts
de ilhas e de coluna.

## O que veio do Zeron

O `ds/wallpaper.luau` do Zeron define o comportamento que o Ateliet segue:

- **Ancorado na janela**: a arte é disposta na largura da janela e não se move
  quando uma barra lateral abre ou fecha; só as bordas da caixa mudam.
- **Enquadramento**: a imagem cobre a caixa, com zoom de 1× a 4× e o excesso
  cortado em `pan_x`/`pan_y` (0 a 1, 0,5 no centro).
- **Transição**: uma arte nova entra em crossfade sobre a que sai; o mesmo vale
  para um efeito novo.
- **Efeitos**: dither, ASCII, retícula e scanlines, com intensidade e
  densidade, aplicados sobre a grade de pixels da própria imagem.
- **Esmaecer**: a arte some no rodapé, como uma impressão.
- **Ponteiro**: a arte responde de leve ao mouse e volta ao centro quando ele
  sai.
- **Guardar**: a imagem escolhida é copiada para o cofre, para o arquivo
  original poder mudar de lugar (`wallpaper.keep`/`forget`).

O `ds/effects.luau` do Zeron informa as receitas: a tela de Bayer 8×8, os
glifos de 5×7, a tela de quadrados arredondados e as linhas de CRT, sempre
misturadas com a imagem original pela intensidade.

## Fontes do fundo

- **Cenas** (`src/wallpaper/scene.rs`): 22 cenas, entre desenhos originais
  (Condado, Lago de carpas, Dunas, Colina, Aurora, Vale) e as camadas do Zeron
  (`z-violet-dusk`, `z-aurora`, `z-lighthouse`…), além das cenas oficiais
  Halftone Dawn do `theme-examples`. As originais são desenhadas em 384 px
  (512 no Condado) e ampliadas com NEAREST; as do Zeron usam o módulo
  `parallax.rs` e as imagens em camadas. 12 fps.
- **Imagem/GIF**: o crate `image`; GIF animado com os atrasos do arquivo. A
  imagem escolhida é copiada para `.obsidian/ateliet/wallpaper/` (como o
  `wallpaper.keep` do Zeron), para o original poder mudar de lugar ou sumir;
  a cópia antiga é apagada quando outra imagem a substitui ou o fundo é
  removido.
- **Vídeo (macOS)**: `native/wallpaper_video.m` usa `AVAssetReader` numa fila
  de utilidades, escala com vImage (máximo 960 px), publica o quadro mais
  recente (12 fps) e repete no fim. O Rust copia, troca BGRA→RGBA e sobe a
  textura. Sem áudio e sem bloquear a thread da janela; nos outros sistemas, o
  `ffmpeg` do sistema faz o mesmo. Vídeos ficam onde estão e são guardados como
  `vault:caminho` quando dentro do cofre.

## Efeitos de impressão

Sobre qualquer fundo, quatro tratamentos são aplicados ao quadro antes de ele
virar textura:

| Efeito | O que faz |
| --- | --- |
| Dither | Matriz de Bayer 8×8 em células de 2,5 px da imagem, dois tons da cor da célula. |
| ASCII | Glifos de uma fonte 5×7 em células de 6×8, com densidade esparsa, média ou densa. |
| Retícula | Quadrados arredondados em uma tela de 7 px, área pela luminância. |
| Scanlines | Linhas de CRT de 4 px, 55% acesas. |

Cada um aceita **intensidade** (sutil, média, forte), **esmaecer até a base** e,
no ASCII, **densidade**. O papel do efeito segue o tema: claro no modo claro,
escuro no escuro. Como o ajuste é feito na CPU em `effects::apply`, ele
funciona igual em cenas, imagens, GIFs e vídeos, e aparece tanto no fundo
nítido quanto através do papel.

## Enquadramento

Para imagens e vídeos, **Ajustar…** abre um quadro na proporção da janela:
arraste para mover, use a roda ou o controle para aproximar (1× a 4×),
**Centralizar** volta ao meio. O recorte é o mesmo que o desenho usa.

## Transição

Toda troca de fundo (cena, imagem, GIF, vídeo) e toda troca de efeito,
intensidade, densidade, esmaecimento ou tema claro/escuro reimprime o quadro e
faz um crossfade de 320 ms sobre o quadro anterior. Durante a animação normal
da cena, do GIF ou do vídeo não há crossfade: só o quadro novo entra, para não
borrar o movimento.

## O papel por cima

Os painéis não repetem o fundo nem o desfocam. Eles pintam um retângulo de
papel:

- **Contínuo**: o papel cobre a janela inteira, com uma margem fina nas barras
  laterais; o fundo aparece por trás do papel translúcido.
- **Ilhas**: cada painel é um cartão de papel com 6 px de recuo, canto de 14 px
  e uma sombra discreta; os vãos mostram a arte nítida.
- **Coluna**: o centro é uma coluna de papel com 18 px de canto, recuada das
  laterais; a arte fica nítida em volta.

O controle **Papel sobre o fundo** (0–100%) decide quanto da cor do tema cobre
a imagem. Em 100% o papel é sólido; abaixo disso, a cena aparece através de uma
lavagem uniforme. As barras usam um pouco mais de papel que a página, para o
texto miúdo continuar legível.

## Presets

Os presets de Aparência juntam tema, cena, papel e layout:

| Preset | Tema | Cena |
| --- | --- | --- |
| Papel | claro | nenhuma |
| Condado | claro | `shire`, coluna, dither sutil |
| Condado, noite | escuro | `shire`, coluna, dither sutil |
| Lago de carpas | claro | `koi`, coluna |
| Dunas | claro | `dunes`, coluna |
| Crepúsculo | claro | `z-violet-dusk`, coluna |
| Farol | escuro | `z-lighthouse`, coluna |
| Aurora | escuro | `z-aurora`, coluna |
| Alvorada em retícula | claro | `theme-halftone-dawn`, coluna |
| Crepúsculo em retícula | escuro | `theme-halftone-dusk`, coluna |

## Onde ficam as configurações

`.obsidian/ateliet/wallpaper.json`:

```json
{
  "kind": "scene",
  "scene": "colina",
  "path": "",
  "paper": 0.90,
  "dim": 0.03,
  "follow_time": true,
  "parallax": true,
  "animate": true,
  "effect": "none",
  "intensity": "medium",
  "density": "medium",
  "fade": true,
  "pan_x": 0.5,
  "pan_y": 0.5,
  "zoom": 1.0,
  "layout": "continuous",
  "preset": ""
}
```

- `kind`: `none`, `scene`, `image` ou `video`;
- `paper`: quanto da cor do tema cobre o fundo (0 é a imagem inteira; 1 é
  papel sólido);
- `dim`: uma lavagem escura sobre o papel de parede;
- `follow_time`: a cena segue o relógio;
- `parallax`: o fundo responde ao ponteiro;
- `animate`: desligado, cena/GIF/vídeo repousam num quadro;
- `effect`, `intensity`, `density`, `fade`: o tratamento de impressão;
- `pan_x`, `pan_y`, `zoom`: o enquadramento de uma imagem ou vídeo;
- `layout`: `continuous`, `islands` ou `column`.

As configurações são por cofre, como o tema. O app grava só as chaves que
conhece (`VaultConfig::merge`), preservando o resto. Um arquivo antigo que
ainda tenha as chaves do material removido é lido com uma opacidade de papel
equivalente e, ao salvar, essas chaves são apagadas.

## Como usar

1. Abra **Configurações → Aparência**.
2. Em **Estilo do Ateliet**, escolha um preset.
3. Em **Fundo da janela**, escolha uma cena, imagem, GIF ou vídeo.
4. Em **Tratamento da imagem**, escolha o efeito e sua intensidade.
5. Em **Janela**, escolha **Contínuo**, **Ilhas** ou **Coluna**.
6. Ajuste **Papel sobre o fundo**, **Escurecer o fundo**, **Mover com o
   ponteiro** e **Animar o fundo**. Para imagens e vídeos, **Ajustar…**
   enquadra.
7. Na paleta de comandos: `Aparência: Alternar o efeito de impressão do fundo`
   e `Aparência: Próxima cena de fundo`.

## Limites e custo

- O vídeo de fundo usa AVFoundation no macOS e, nos outros sistemas, o
  `ffmpeg` do sistema, a 20 fps e no máximo 960 px de largura.
- A cena é 12 fps; o fundo é uma textura por quadro e o papel é um único
  retângulo pintado por painel, sem shader de material.
- Os efeitos são aplicados na CPU a cada quadro novo de uma cena, GIF ou
  vídeo; numa imagem parada, só quando o efeito muda.
- Os layouts de ilhas e de coluna mostram a arte nítida nos vãos; o contínuo
  mostra a arte através do papel translúcido.
- Os modos de tela cheia (Journal, Imagens, Scriptorium, Leitor) têm
  superfícies de papel próprias em grande parte; o modo Imagens já usa o mesmo
  papel dos painéis.

## Referências

- [Zeron](https://github.com/zeronsh/zeron): `apps/zgx/ui/ds/wallpaper.luau`
  (enquadramento ancorado na janela, crossfade, ponteiro, guardar a imagem) e
  `apps/zgx/ui/ds/effects.luau` (dither, ASCII, retícula, scanlines).
- Anthropic, `theme-examples`: as cenas oficiais Halftone Dawn e a composição
  com a coluna de leitura.
