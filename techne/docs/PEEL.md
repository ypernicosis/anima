# Peel — texturas de fotos para o modelo

A aba **peel** vive na área **Engine** do dev studio, dentro do workspace
**Jogo 3D** (ao lado de `cena 3d` e `prévia de filme`). Ela faz o percurso da
ferramenta de referência [Peel](https://github.com/cobanov/peel), em Rust e sem
rede: tira uma textura de uma foto, fecha a emenda para o padrão repetir e
assenta o resultado no material `.tmat` de um nó da cena.

## Como usar

1. Abra uma foto pelo botão **abrir foto…** (ou arraste um PNG/JPEG/WebP para a
   janela). A foto fica no palco com quatro cantos numerados.
2. Arraste os quatro cantos sobre a superfície (TL, TR, BR, BL na ordem 1–4).
   **Proporções reais** estima a proporção do retângulo pelos pontos de fuga da
   perspectiva; desligue para forçar uma saída quadrada. O tamanho máximo da
   saída é escolhido em `resolução` (256 a 2048 px).
3. **Stitch (costura automática)** procura onde o padrão se repete nas duas
   direções, sobrepõe as bordas e mistura a faixa de encontro. A textura
   encolhe o que foi sobreposto (a barra de status mostra o resultado e a
   sobreposição em pixels). Sem stitch, o corte reto fica do tamanho pedido.
4. **Relevo** deriva quatro mapas do brilho da textura: normal (OpenGL, verde
   para cima), rugosidade, oclusão e altura. Claro = alto, escuro = fundo; o
   controle de força regula a intensidade dos mapas. As fichas `cor | normal |
   rugos. | oclusão | altura` trocam o mapa exibido no palco.
5. As vistas `foto` (`1`), `textura` (`2`) e `telha` (`3`) mostram a foto, o
   corte retificado e o corte repetido 2×2 — a telha é onde uma emenda ruim
   aparece.
6. Em **aplicar no modelo**, escolha o nó alvo e o caminho do `.tmat` (por
   padrão o material que o nó já usa, ou `assets/materiais/<nome>.tmat`).
   **aplicar no nó selecionado** grava os PNGs em `assets/texturas/`, cria ou
   atualiza o `.tmat` e aponta o nó para ele.
7. **exportar PNGs…** grava os mesmos arquivos numa pasta qualquer:
   `<nome>.png` e, com relevo, `<nome>_normal.png`, `<nome>_roughness.png`,
   `<nome>_ao.png` e `<nome>_height.png`.

## O que o material ganha

O `.tmat` (`anima.material` v1) aceita, além de `albedo_texture`, os mapas
opcionais `normal_texture`, `roughness_texture`, `ao_texture` e
`height_texture`. Todos são caminhos relativos seguros, validados como os
demais assets, e aparecem no inspetor do material com seletor de arquivo. O
exportador de bundle `anima.game` v2 e o `salvar como` copiam todos eles. O
preview software da Engine amostra a textura de albedo nos modelos e
primitivas (UVs de caixa, plano, esfera, cápsula, `.glb` e projeção planar do
`.tmodel`); os mapas de relevo ficam gravados no material (e no bundle
`anima.game` v2) para os consumidores do `.tmat`. A exportação para Godot
continua levando a textura de albedo.

## Onde vive

- `techne/core/src/peel.rs` — algoritmos puros, sem janela:
  homografia e retificação em perspectiva (`homography`, `warp_quad`,
  `estimate_aspect`, `proposed_size`), costura repetível
  (`stitch_seamless`, com busca de sobreposição e mistura), relevo
  (`relief_maps`) e `Bitmap` RGBA com PNG.
- `techne/src/studios/dev/peel.rs` — estado e interface da aba: palco com
  cantos arrastáveis, vistas, controles, aplicar/exportar.
- `techne/motor` — material `.tmat` com os mapas, UVs nas malhas e preview
  com amostragem bilinear da textura do material.

## Limites honestos

- O relevo é uma leitura do brilho, não uma medida de profundidade: pintura
  escura pode virar buraco. Não há modelo de profundidade (IA) embutido; o
  *Shapes (AI)* do Peel original não é replicado.
- A costura funciona melhor em padrões que realmente se repetem; numa foto
  sem repetição ela mistura as bordas, mas o resultado é uma transição, não
  mágica.
- A prévia 3D amostra o albedo; normal/rugosidade/oclusão/altura não alteram
  o sombreamento do preview software (o `.tmat` guarda os mapas para quem os
  consumir).
- Nada é enviado para a rede. O trabalho da aba é preservado ao trocar de
  projeto enquanto o app está aberto; o projeto em si continua no `.tanima`.
