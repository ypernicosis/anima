# MapSynth — materiais procedurais para o modelo

A aba **mapsynth** vive na área **Engine** do dev studio, dentro do workspace
**Jogo 3D**, ao lado de `cena 3d`, `prévia de filme` e `peel`. Ela usa o
[MapSynth](https://github.com/xirtus/Mapsynth) (MPL-2.0): em vez de extrair
uma textura de uma foto, o material é **crescido por simulação** — casca que
se abre conforme o tronco engrossa, folhas que caem e apodrecem, rocha que
fratura e sofre intemperismo, alvenaria assentada e gasta — e assado em cinco
mapas PBR no mesmo `.tmat` que o motor já usa.

O MapSynth é vendorizado em `techne/vendor/mapsynth` (revisão
`8b407c5f54c63415d3c180255ff3d35b8b10f9b9`), sem a feature `gpu`: a geração
roda em CPU, sem rede, e não precisa de placa de vídeo.

## Como usar

1. Na aba **mapsynth**, escolha um **preset** no seletor (são ~120 materiais
   compilados: cascas, rochas, chãos e alvenarias; o campo de busca filtra por
   nome ou motor). O rótulo ao lado de cada preset mostra o motor que o cresce
   (`bark`, `ground`, `rock` ou `masonry`).
2. Ajuste a **seed** (número inteiro; o botão **aleatório** sorteia outra) e a
   **resolução** (`256`, `512`, `1024` ou `2048`, padrão `1024`). A mesma seed
   com o mesmo preset e resolução sempre produz os mesmos bytes.
3. Clique em **gerar mapas**. A geração roda numa thread de fundo e o
   resultado volta por um canal mpsc; a interface continua respondendo e o
   MapSynth pede um repaint quando termina. A barra de status mostra preset,
   tamanho, seed e tempo.
4. As fichas `cor | normal | rugos. | oclusão | altura` trocam o mapa exibido
   no palco. As vistas `textura` (`1`) e `telha` (`2`) mostram o mapa uma vez
   ou repetido 2×2 — a telha é onde uma emenda apareceria; os materiais do
   MapSynth já nascem repetíveis.
5. Em **aplicar no modelo**, escolha o nó alvo (primitivas, malhas e
   `mesh_instance`), o nome da textura e o caminho do `.tmat` (por padrão o
   material que o nó já usa, ou `assets/materiais/<slug>.tmat`, como no peel).
   **aplicar no nó selecionado** grava os cinco PNGs em `assets/texturas/`,
   cria ou atualiza o `.tmat` e aponta o nó para ele.
6. **exportar PNGs…** grava os mesmos arquivos numa pasta qualquer:
   `<nome>.png`, `<nome>_normal.png`, `<nome>_roughness.png`,
   `<nome>_ao.png` e `<nome>_height.png`.

O `.tmat` gerado fica com `albedo` branco `[1, 1, 1, 1]` (a cor vem da
textura) e os campos `albedo_texture`, `normal_texture`, `roughness_texture`,
`ao_texture` e `height_texture` apontando para os arquivos relativos seguros em
`assets/texturas/`. Aplicar no nó marca a cena como suja (`dirty_scene`) e
recarrega a prévia 3D, como o peel.

## Mapas e limites honestos

- **Cinco mapas RGBA8** em `<resolução> × <resolução>`: albedo em sRGB (a cor
  linear do MapSynth passa por `to_srgb`), normal em convenção **OpenGL**
  (verde para cima, RGB8), rugosidade em cinza, oclusão ambiente em cinza e
  altura normalizada em cinza 8-bit.
- **Geração em CPU**: 256 é rápida, 1024 leva alguns segundos e 2048 é bem
  mais caro (dezenas de segundos e centenas de MB de RAM, porque a oclusão
  amostra vários raios por pixel). A interface avisa ao escolher 2048; o
  tamanho pedido é respeitado exatamente, sem geração em resolução menor.
- **Determinismo**: a seed é aplicada ao preset e o gerador é determinístico;
  a mesma trinca preset + seed + resolução reproduz os mesmos pixels e os
  mesmos PNGs. Trocar a seed varia o padrão.
- **Preview do motor**: a prévia 3D em CPU do `motor` amostra apenas a textura
  de albedo. Normal, rugosidade, oclusão e altura ficam gravados no `.tmat` e
  no bundle `anima.game` v2 para os consumidores do material, mas não alteram
  o sombreamento do preview software.
- **Sem `gpu`**: a feature `gpu` do MapSynth (wgpu/bytemuck) não é ativada;
  nada é enviado para a rede.
- O trabalho da aba (preset, seed, resultado e prévias) é preservado ao trocar
  de projeto enquanto o app está aberto; o projeto em si continua no `.tanima`.

## Onde vive

- `techne/vendor/mapsynth/` — cópia vendorizada do MapSynth (MPL-2.0):
  `Cargo.toml`, `build.rs`, `src/`, `presets/`, `fits/`, `LICENSE` e
  `README.md` (sem `docs/`, `examples/`, `tests/` ou `scripts/`).
- `techne/core/src/synth.rs` — funções puras: `presets()`, `preset_names()`,
  `preset_info()`, `grow_maps()` (preset + seed + tamanho → cinco `Bitmap`),
  `save_synth_textures()` e `write_synth_textures()` (grava PNGs e devolve o
  `TextureSet` com caminhos relativos seguros).
- `techne/src/studios/dev/synth.rs` — estado e interface da aba: seletor com
  busca, seed, resolução, geração em thread + mpsc, palco textura/telha,
  chips de mapas, aplicar no `.tmat`/nó e exportar.
- `techne/src/studios/dev/jogo3d.rs` — `JogoTab::Synth` (índice 3, chave
  `mapsynth`/`synth`/`superficies`), `Jogo3D::synth` preservado em
  `replace_with` e `apply_texture_set` compartilhado com o peel.

## Testes

`techne_core` testa presets, dimensões, determinismo, PNGs carregáveis,
caminhos seguros e `.tmat` compatível; `techne` testa a thread de geração, a
exportação, aplicar num tempdir e desenhar a aba sem janela. Os testes usam
64/128 px para não pesar.
