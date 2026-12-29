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
├── src/project.rs projeto `.tanima` (raiz do jogo, gravidade, cenas)
├── src/cena.rs    cena `.tcena` (`anima.cena`): nós, primitivas, luzes, corpos
├── src/material.rs material `.tmat` (`anima.material`)
├── src/mesh3d.rs  primitivas, `.glb` e `.tmodel` para o preview
├── src/world.rs   runtime + física 3D determinística + gatilhos + câmera
├── src/preview3d.rs preview software RGBA (z-buffer, luz direcional)
├── src/game.rs    bundle `anima.game` v2 (exportar/importar)
└── src/mod.rs     a API: `Engine`, `Compose`, `Frame`, `load_glb`, `card`, `World`, `Project`, `Cena`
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


## Engine de jogos 3D (`motor` como núcleo)

Além do render de filme (que continua intacto), o crate agora é o núcleo da
engine de jogos 3D própria do anima: formatos nativos em JSON, runtime com
física determinística, preview em CPU e bundle de jogo. **Nada aqui usa janela
nem GPU** no caminho de preview/física.

### Formatos nativos

Todos são JSON com `format`, `version` e `meta` livre (para preservar dados de
origem, por exemplo do Godot). Os loaders aplicam defaults nos campos
opcionais e validam o documento com mensagens claras.

**Projeto `.tanima`** (`src/project.rs`):

```json
{
  "format": "anima.projeto", "version": 1, "name": "Meu Jogo",
  "main_scene": "cenas/main.tcena", "scenes": ["cenas/main.tcena"],
  "assets_dir": "assets", "physics": { "gravity": 9.8 }, "meta": {}
}
```

Defaults: `name: "projeto"`, `main_scene: "cenas/main.tcena"`,
`scenes: [main_scene]`, `assets_dir: "assets"`, `physics.gravity: 9.8`,
`meta: {}`. Validação: formato/versão, nome e `main_scene` não vazios,
`main_scene` presente em `scenes`, gravidade finita.

**Cena `.tcena`** (`src/cena.rs`, `format: "anima.cena"`, `version: 1`):

```json
{
  "format": "anima.cena", "version": 1, "name": "main",
  "nodes": [{
    "id": "n0", "name": "Main", "kind": "node3d", "parent": null,
    "transform": { "translation": [0,0,0], "rotation": [0,0,0,1], "scale": [1,1,1] },
    "visible": true, "mesh": null, "material": null, "primitive": null,
    "script": null, "camera": null, "light": null, "collision": null,
    "body": null, "meta": {}
  }],
  "meta": {}
}
```

- `kind` exatos: `node3d`, `mesh_instance`, `camera`, `directional_light`,
  `omni_light`, `spot_light`, `static_body`, `character_body`, `rigid_body`,
  `area`, `collision_shape`, `environment`, `marker`, `script`.
- `rotation` é quatérnio `[x, y, z, w]`; `mesh`, `material` e `script` são
  caminhos relativos (resolvidos na raiz do projeto ou em `assets_dir`).
- `primitive`: `{ "type": "box", "size": [x,y,z] }` |
  `{ "type": "sphere", "radius": r }` | `{ "type": "plane", "size": [x,z] }` |
  `{ "type": "capsule", "radius": r, "height": h }`.
- `camera`: `{ "fov": 75.0, "near": 0.05, "far": 1000.0, "active": true }`.
- `light`: `{ "color": [r,g,b], "energy": 1.0, "range": 10.0, "angle": 45.0 }`.
- `collision`: `{ "shape": "box"|"sphere"|"capsule", "size": [x,y,z]?,
  "radius": r?, "height": h?, "trigger": false }`.
- `body`: `{ "mass": 1.0, "speed": 5.0, "run": 8.0, "jump": 4.5, "gravity": null }`.
- Validação: ids únicos e não vazios, `parent` existente ou `null`, sem
  ciclos, kinds válidos na desserialização, números finitos e dimensões
  positivas.

**Material `.tmat`** (`src/material.rs`, `format: "anima.material"`, `version: 1`):

```json
{
  "format": "anima.material", "version": 1, "name": "parede",
  "albedo": [0.8, 0.8, 0.8, 1.0], "albedo_texture": null,
  "normal_texture": null, "roughness_texture": null,
  "ao_texture": null, "height_texture": null,
  "metallic": 0.0, "roughness": 0.8, "emission": [0, 0, 0], "meta": {}
}
```

Os quatro mapas além de `albedo_texture` são opcionais (o padrão é `null`):
são os mapas que a aba **peel** do dev studio grava ao lado da textura
(`_normal`, `_roughness`, `_ao`, `_height`). O preview software amostra o
albedo com filtragem bilinear; os demais mapas ficam no `.tmat` e são
copiados pelo bundle `anima.game`.

**Assets**: `.glb` (glTF 2.0, via `gltf.rs`) e `.tmodel` (leitura mínima do
JSON `techne.tmodel`: objetos com `verts`, `faces`, `location`, `rotation`
Euler em graus, `scale`, `color`, `visible`). A cena referencia
`"mesh": "modelos/caixa.glb"` ou `"modelos/peca.tmodel"`; o caminho é
procurado na raiz do projeto e depois em `assets_dir`. As malhas carregam UV:
primitivas (caixa, plano, esfera, cápsula), `TEXCOORD_0` do `.glb` e projeção
planar por eixo dominante no `.tmodel`.

**Bundle `anima.game` v2** (`src/game.rs`): pasta com `manifest.json`:

```json
{
  "format": "anima.game", "version": 2, "engine": "anima-engine-3d",
  "name": "Meu Jogo", "main_scene": "cenas/main.tcena", "nodes": 4,
  "project": "jogo.tanima", "scenes": ["cenas/main.tcena"],
  "materials": ["assets/materiais/parede.tmat"],
  "assets": ["assets/modelos/caixa.glb"], "scripts": [],
  "missing": [], "meta": {}
}
```

`export_game(project_path, out_dir)` copia o `.tanima` normalizado, as cenas,
os materiais, as texturas de material, os assets e os scripts referenciados
preservando os caminhos relativos dentro da raiz do projeto. Referências que
não existem (ou estão fora da raiz) não quebram a exportação: entram em
`missing`. `import_game(dir)` devolve `ImportedGame { manifest, project, world,
root }`; `import_project(dir)` e `import_world(dir)` leem só uma das partes.

### API pública nova

```rust
use motor::{export_game, import_game, render_preview, PlayerInput, Project, World};
use std::path::Path;

// carregar e rodar o jogo (passo fixo de 1/60 s com acumulador)
let mut world = World::from_project(Path::new("jogo.tanima"))?;
let input = PlayerInput { frente: 1.0, direita: 0.0, pular: false, yaw: 0.0, pitch: 0.2 };
for _ in 0..120 {
    world.update(1.0 / 60.0, &input);
}
let frame = render_preview(&world, 480, 270); // Frame RGBA em CPU, sem janela/GPU
frame.write_png(Path::new("preview.png"))?;

// exportar e reimportar o bundle de jogo
let manifest = export_game(Path::new("jogo.tanima"), Path::new("saida/jogo"))?;
let imported = import_game(Path::new("saida/jogo"))?;
let _ = (imported.project, imported.world, manifest);
```

Módulos e pontos de entrada:

- `project`: `Project` (`load`/`save`/`from_json`/`validate`), `PhysicsConfig`,
  `resolve_existing`, `safe_relative`.
- `cena`: `Cena`, `Node`, `NodeKind`, `Transform`, `PrimitiveDef`,
  `CameraDef`, `LightDef`, `CollisionDef`, `CollisionShape`, `BodyDef`
  (`load`/`save`/`from_json`/`validate`).
- `material`: `Material` (`load`/`save`/`from_json`/`validate`).
- `mesh3d`: `Mesh3d`, `Vertex3d`, `box_mesh`, `sphere_mesh`, `plane_mesh`,
  `capsule_mesh`, `primitive_mesh`, `load_mesh`, `load_mesh_resolved`.
- `world`: `World`, `PlayerInput`, `GameCamera`, `Shape`, `NodeState`,
  `CharacterController`, `RigidBodyState`, `AreaState`, `TriggerEvent`,
  `FIXED_DT`, `resolve_mover`.
  - `World::from_project(path)` / `World::from_project_and_scene(project,
    cena, root)`; `update(dt, &input)` (acumulador, máx. 8 passos),
    `update_running(dt, &input, correr)`, `step_fixed(dt, &input)`,
    `update_camera(&input)`, `camera() -> GameCamera`,
    `take_events() -> Vec<TriggerEvent>`, `character_pos()`,
    `set_character_pos(pos)`, `node_state(id)`, `node_position(id)`,
    `missing_assets`.
  - `PlayerInput { frente, direita, pular, yaw, pitch }`; `yaw = 0` olha para
    **+Z**; `direita` positiva anda para a direita do personagem (frente × cima).
  - Física: gravidade do projeto (ou `body.gravity`), `CharacterBody` com
    andar/correr/pular (cápsula; caixa vira cápsula equivalente), `StaticBody`
    imóvel, `RigidBody` com gravidade simples, `Area` como gatilho de
    entrada/saída (eventos `{ area, node, entered }`), colisão
    cápsula/esfera/caixa contra caixa/esfera/cápsula. O primeiro
    `character_body` da cena é o controlador ativo.
  - Câmera: primeiro nó `camera` com `active: true` (olha para o **-Z** local,
    convenção Godot); sem câmera, acompanhamento em terceira pessoa atrás do
    personagem usando `yaw`/`pitch` do último input.
- `preview3d`: `render_preview(&world, w, h) -> Frame` e `preview_frame`
  (atalho). Rasterizador CPU com z-buffer, corte no plano próximo, luz
  direcional (primeiro `directional_light`, ou sol padrão), piso quadriculado
  e eixos. Desenha primitivas, malhas `.glb`/`.tmodel` e uma cápsula/caixa de
  depuração para corpos sem malha (personagem em laranja).
- `game`: `export_game`, `import_game`, `import_project`, `import_world`,
  `load_manifest`, `GameManifest`, `ImportedGame`.

### Limitações honestas

- **Física**: colisores são AABB/esferas/cápsulas verticais alinhados aos eixos
  do mundo; rotação de nó é ignorada na colisão e escala de nó não é aplicada
  ao colisor (as dimensões vêm de `collision`). Não há corpo rígido com
  rotação/angular, colisão entre dois `RigidBody`, juntas, ragdoll nem
  colisão de personagem com outros personagens (só um `character_body` ativo).
  `Area` só reage ao personagem.
- **Personagem**: o controlador é uma cápsula vertical; um `collision` do tipo
  caixa é aproximado por cápsula (raio = metade do maior lado XZ). Pular
  segurado pula de novo ao aterrissar (não há trava de borda). `body.run` só é
  usado via `update_running`.
- **Preview**: é um rasterizador de triângulos opaco e simples — sem
  transparência, sem texturas (de `.glb` nem `albedo_texture` de `.tmat`), sem
  skinning/animação (`.glb` é desenhado na pose de repouso), sem sombras e
  com apenas uma luz direcional (as outras luzes são ignoradas). O piso
  quadriculado e os eixos são auxiliares fixos do preview (o piso fica em
  `y = -0.02`; o piso da cena deve ficar em `y = 0`).
- **Malhas**: `.tmodel` é lido de forma mínima (sem modificadores, instâncias,
  UVs ou animação). `.glb` usa o parser existente (`gltf.rs`), agora também
  mapeando nó→malha para montar a pose de repouso. `.gltf` separado não é lido.
- **Bundle**: só copia arquivos que estejam dentro da raiz do projeto (ou
  resolvidos por `assets_dir`); caminhos absolutos/fora da raiz e arquivos
  ausentes são registrados em `missing` e não são copiados. Scripts são
  apenas copiados, não executados. O bundle é a pasta v2 da engine 3D; não
  recria o runner 2D antigo.
- **`.tcena`**: é exclusivo da cena da engine 3D (`anima.cena`). A ferramenta
  de construção de cidade/cenários (crate `cinematica`) usa `.tcidade`
  (`techne.tcidade`); um `.tcena` antigo com `format: "techne.tcena"` é lido e
  migrado ao salvar, e `Cena::load` o recusa com erro claro apontando
  `.tcidade`.
- **Câmera de nó**: usa a transformação de mundo do nó (translação e rotação
  dos pais são compostas até a raiz).
