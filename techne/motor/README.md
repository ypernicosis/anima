# motor

A engine do techne: um renderizador 3D em CPU com fluidos estáveis e volume,
sem GPU e sem janela. É ela que desenha a aba **motor** do estúdio dev e os
filmes que o estúdio exporta.

```
motor/
├── src/math.rs    as cinco matrizes que a engine precisa (V3, M4, quaternion)
├── src/gltf.rs    lê .glb: nós, skin, IBM, primitivas, animação, texturas
├── src/fluid.rs   Stable Fluids (Stam, 1999) + confinamento de vorticidade
├── src/render.rs  rasterizador do personagem, shadow map, raymarch do volume
├── src/scene.rs   cenas, caminho de câmera, composição do quadro
├── src/text.rs    a letra do ateliet (versalete, fio de cabelo)
├── src/film.rs    o filme de demonstração (cartão + três cenas pareadas)
└── src/mod.rs     a API: `Engine`, `Compose`, `Frame`, `load_glb`, `card`
```

## Por que em CPU

O estúdio dev precisa de uma simulação que **roda em qualquer máquina** e cujo
resultado seja reproduzível quadro a quadro — um filme, não uma demo de GPU. Em
CPU, o mesmo código que desenha a prévia exporta o vídeo, sem divergência entre
os dois. Custa ~0,3 s por quadro de 480×270 e ~1 s por quadro de 1280×720.

## O que já funciona

- **Leitura de `.glb`**: hierarquia de nós, skin com até 4 influências, texturas
  PNG/JPEG decodificadas e convertidas para linear, animações amostradas com
  interpolação linear (slerp nas rotações).
- **Rasterizador**: z-buffer, barycentricas com correção de perspectiva, Gouraud,
  recorte de alfa (máscara) para o rosto e o cabelo.
- **Shadow map** ortográfico a partir do sol, consultado pelo chão e pelo volume.
- **Fluidos estáveis**: advecção semi-lagrangiana, difusão implícita, projeção de
  pressão por Gauss-Seidel e confinamento de vorticidade. A grade é a pegada da
  névoa no chão; o raymarcher a extrusa.
- **Volume**: marcha de 44 passos com jitter por pixel, espalhamento, extinção,
  autossombra, sombra do personagem e perspectiva aérea.
- **Composição**: dois painéis, rótulos em versalete, fio, grão e vinheta.
- **Filme**: `film::render_film` escreve PPMs; o ffmpeg monta o MP4.

## A API

```rust
use motor::{load_glb, Compose, Engine};

let mut engine = Engine::new(load_glb(Path::new("Andromeda_Kid.glb")));
engine.set_scene(0);
for _ in 0..180 { engine.update(1.0 / 60.0); }   // três segundos de simulação
let frame = engine.frame(1280, 720, &Compose { split: true, labels: true, exposure: 1.0 });
frame.write_ppm(Path::new("quadro.ppm"))?;
```

No estúdio dev, a aba **motor** roda `Engine` numa linha de execução própria e
sobe o último quadro como textura — a interface nunca espera um quadro.

## Exportar o filme

```sh
cargo run -p motor --release --example film -- \
  "../arte/andromeda/modelos/Andromeda_Kid.glb" /tmp/film 0 663 1280 720
ffmpeg -framerate 30 -i /tmp/film/%05d.ppm -c:v libx264 -pix_fmt yuv420p \
  -crf 19 -movflags +faststart andromeda-motor.mp4
```

O botão **exportar filme** da aba motor faz exatamente isso e deixa o MP4 onde
você escolher.

## Convenções

- **+Y** para cima, **+Z** para frente, **+X** = esquerda do personagem — o mesmo
  do `.glb` da Andrômeda.
- Matrizes: `M4` é **linha-maior** com vetor coluna (`p' = M p`). O glTF guarda
  matrizes em **coluna-maior**, então `gltf.rs` transpõe ao ler.
- Um quadro é sempre função do tempo: `Engine::update(dt)` avança o fluido em
  passos fixos de 1/60 e a animação junto.

## GPU (Metal)

`motor/src/gpu.rs` + `shaders.rs` rodam a parte pesada na GPU pelo `wgpu`:

| passa | o quê |
| --- | --- |
| compute `fluid` | advecção semi-lagrangiana, divergência, 20 iterações de Jacobi, subtração do gradiente, advecção da densidade, emissor |
| compute `volume` | densidade (fbm 3D + campo de fluidos + perfil) e visibilidade do sol assada em duas texturas 3D RGBA8 |
| fragment `comp` | traço do terreno, sombreamento do chão, raymarch do volume, tonemap ACES e vinheta |

O personagem também está na GPU: vertex shader com skinning (4 ossos por
vértice), duas saídas (cor e **distância**), e um passe de profundidade do sol
para a sombra cair na fumaça.

Medido a **1280×720: 9,8 ms por quadro (102 fps)**. O filme continua no caminho
CPU, que é o que exporta PPM/MP4 sem depender de GPU.

## A gameplay

O `play` tem um roteiro de teste (`--demo --dump`) que anda, vira, corre e pula
sozinho e grava quadros — foi assim que achei os erros:

- **o tempo ficava parado no mundo**: a caixa do volume e o raio do banco eram
  fixos na origem, então bastava andar para sair da névoa. Agora a caixa e o
  banco seguem o personagem.
- **a câmera não virava com ela**: ficava presa no ângulo do mundo e ela saía
  andando de lado no quadro. Agora assenta atrás do rumo dela (o mouse manda).
- **pé deslizando**: a velocidade do clipe era um chute. Agora vem do passo real
  de cada clipe (1,39 m/s no walk, 3,47 no run).
- **pulo sem antecipação**: o impulso vinha antes do agachar. Agora o clipe roda
  0,21 s de antecipação e só então a física empurra.
- **o fluido rodava duas vezes** (CPU e GPU). No caminho GPU só a animação anda.

## O volume

A densidade não é uma mancha: é uma **isossuperfície** de ruído 3D modulada pelo
campo de fluidos, com `clamp` (é o clamp que faz a borda e os buracos). A luz
integra quatro amostras em direção ao sol, o shadow map do personagem e a fase
de Henyey-Greenstein — é o que dá topo claro e miolo escuro. O passo a passo,
com os números, está em [VOLUME.md](VOLUME.md).

## O que a engine ainda deve

- **grade de froxéis** para a luz: hoje cada pixel paga quatro taps por passo; o
  Godot calcula a luz num volume 3D e depois só amostra.
- **reprojeção temporal** e filtro bilateral para sumir com a banda dos degradês.
- **textura 3D de ruído** em vez do fbm procedural.
- sombra suave por PCF no mapa do sol e um piso de mármore de verdade.
