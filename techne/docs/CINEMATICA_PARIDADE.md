# Cinemática — port 100% da skill + Cycles e Mantaflow em Rust

> Fonte: `https://github.com/0xGoldTooth/cinematic-city-blender` (MIT), `HEAD e507bb43` (24/12/2026).
> Objetivo escolhido pelo dono: **tudo em Rust**, sem Python/Blender em runtime; paridade funcional
> completa com todos os scripts do repo e, depois, reimplementação própria de **Cycles** e
> **Mantaflow** dentro da engine. Nada de `low-poly inspirado` como entrega final: os portes
> simplificados existentes (`pessoas`/`veiculos` atuais) serão substituídos por portes fiéis.

## 0. Definição de "100%"

1. **Paridade funcional**: todo comportamento observável dos scripts da skill pode ser reproduzido
   manualmente na UI da Engine (criar/editar/remover peças, parâmetros, materiais, câmera, sol, céu,
   look, animação, steam, render, exportar, presets e exemplos).
2. **Paridade geométrica e de shading**: mesmos objetos, contagens/estatísticas, parâmetros,
   materiais e imagens de referência dentro de tolerância, sem depender de Python/Blender no app.
3. **Cycles e Mantaflow**: reimplementação nativa em Rust com os subconjuntos necessários para
   reproduzir o repo (e evoluindo para cobertura geral), com validação contra referências geradas
   offline pelo Blender — Blender/Python só podem aparecer em ferramentas de *desenvolvimento* se o
   dono autorizar; nunca no runtime do app.
4. **Sem simplificações silenciosas**: o que ainda não estiver portado fica listado como pendência
   explícita neste documento e na UI, não como substituto mudo.

## 1. Inventário do repositório (fonte da verdade)

| grupo no repo | conteúdo | linhas aprox. | destino Rust | estado inicial |
|---|---|---:|---|---|
| `source/lib/core.py` | `MB` builder (box/cbox/beam/ibeam/angle/cyl/ring/tube/prism/quad/grid/stamp), transforms `T/S/R/frame`, `_chamfer`, `_round`, `_boxuv`, `rng`, `collection`/`place`/`instances` (Geometry Nodes) | 249 | `mesh.rs`, `math.rs`, novo `instance.rs` | parcial: builder básico existe; instancing/coleções/animação faltam |
| `source/lib/materials.py` | registro `@material` / `mat(name)` + stub determinístico | 15 | `material.rs` | parcial |
| `source/lib/mats/*.py` | base (49), kit_roof (13), backdrop, people, signs, street, tower, tower_roof, vehicles, r1_roof, r2 (≈109 nomes extras; **171 `@material` no total**) | ~2008 | `material.rs` + `mats/*.rs` | parcial: só 62 (base + kit_roof), aproximados; faltam os extras e nós de shader |
| `source/lib/textures.py` | 15 mapas procedurais | 259 | `texture.rs` | completo |
| `source/lib/shot.py` + `source/matchmove/camera.json` | câmera/sol/céu/render settings; `camera.json` com estados `t/loc/euler_deg` | 50 + json | `project.rs`, `render.rs`, `shot.rs` | parcial: `.tcena`/shot.json ok; falta portar `camera.json`/animação por estados |
| `source/assets/*.py` (19) | `kit_roof` (2400), `street` (827), `backdrop` (787), `people` (773), `tower` (749), `tower_roof` (767), `r1` (590), `r1_roof` (470), `r2` (477), `r2_roof` (410), `vehicles` (484), `signs` (269), `traffic` (208), `triple` (183), `mid` (192), `trees` (134), `kit_test`/`lookdev_test`/`casters`/`blockout` | ~9910 | `assets/*.rs` | só `city.rs`: `quarteirao` + `cidade` + 13 props + pessoas/veículos simplificados (a substituir) |
| `examples/harbour/**` | cranes, far, greybox, quay, ship, stacks, warehouse + `mats/harbour.py` | ~? | `assets/harbour.rs` | só presets shot/look |
| `examples/village/**` | church, dressing, forest, growing, houses, sky_veil, smoke_spots, terrain + `lib/valley.py` + `mats/winter.py` | ~1256 | `assets/village.rs` | só presets shot/look |
| `source/pipeline/atmos.py` | névoa froxel | 48 | `atmos.rs` | portado |
| `source/pipeline/comp.py` | grade de 8 passos | 77 | `grade.rs` | portado |
| `source/pipeline/{cam_export,compact,common}.py` | exportação de câmera/compactação/utilidades | ~ | `project.rs`/`io.rs`/ferramentas | a auditar |
| `source/render_pass.py` | pass do Cycles + sunmap | ~ | `render.rs` (motor próprio) | reescrito; paridade na fase Cycles |
| `source/fx/steam.py`, `steam_sim.py` | Mantaflow gas/smoke + puffs VDB | 77 | novo `steam.rs` | não existe (plano Mantaflow abaixo) |
| `source/check.py`, `verify.py`, `pack.py`, `tools_preview.py` | checagens, pacote, preview | ~ | `validation.rs`/`pipeline.rs` | não existe |
| `source/textures/signs/*.png` | letreiros/placas PNG + `letters.json` | assets | `textures/` + mapas de imagem | renderer atual não lê texturas de imagem |
| `source/scene.py`, `assemble.sh` | montagem da cidade Manhattan (ordem dos módulos + câmera/luz) | 27+4 | `scene.rs`/`city.rs` | parcial (falta composição dos módulos completos) |
| `source/*.sh` (preview/look_test/motion_test/render_all/encode/status) | pipeline CLI de preview/render/encode | shell | UI + export/ffmpeg | parcial: render/PNG/OBJ/TMODEL; falta vídeo/anim-frame |
| `docs/00..14` | método (estudo, matchmove, sol, brief, revisão, entrega) | — | UI/help + validações | referência |

**Fora do repo**: scripts de matchmove (`track.py`, `solve.py`, etc.) são citados nos docs, mas os
`.py` não existem neste clone (só `camera.json`). Se forem necessários, pedir o repositório certo.

## 2. Arquitetura Rust alvo

```
cinematica/src/
  mesh.rs        MB/Builder completo (paridade com lib/core.py)
  instance.rs    Collection/InstanceSet/place/instances (geometria nodal) + animação de instâncias
  shot.rs        camera.json + shot/look + animação de câmera/luz
  material.rs    registry + Shade; mats/ (um módulo por arquivo Python de mats)
  shaders/       grafo de shading estilo Blender para Cycles-Rust
  texture.rs     15 mapas procedurais + textura de imagem (PNG/JPEG)
  assets/        um arquivo Rust por módulo Python (people, vehicles, street, ...)
  city.rs        gerador cidade/quarteirao + composição scene.py
  harbour.rs / village.rs   exemplos completos
  steam.rs       simulação de fumaça + cache + sampling volumétrico
  render.rs      path tracer Cycles-Rust (BVH, BSDFs, NEE/MIS, passes, volumes)
  atmos.rs/grade.rs  névoa e grau (já existentes; validar paridade)
  validation.rs  check/verify/pack equivalentes
```

## 3. Fases do port (ordem de execução)

- **F0 — Auditoria e fixtures**: congelar estatísticas de referência do Python (por módulo:
  objetos, vértices, faces, triângulos, materiais usados, bounds) e exportar fixtures pequenas;
  sem runtime Python no app. (*em andamento*)
- **F1 — Builder/instancing 100%**: paridade API de `core.py`: `frame`, `_chamfer`, `_round`,
  `_boxuv`, `rnd` por parte/material, `collection`/`place`/`instances` (expansão ou instância real),
  animação de objetos/instâncias; testes de equivalência geométrica.
- **F2 — Materiais/texturas 100%**: todos os 171 nomes `@material` + `mat()` stub; portar os
  arquivos de `lib/mats/` restantes e `examples/*/lib/mats/`; suporte a PNGs de `source/textures/signs`
  (e `letters.json`), decalques/UV; features de shader necessárias (ver §4).
- **F3 — Assets base 100%**: `kit_roof` completo (todos os props, não só 13), `trees`, `casters`,
  `mid`, `triple`, `street`, `signs`, `backdrop`, `r1`, `r1_roof`, `r2`, `r2_roof`, `tower`,
  `tower_roof`, `people`, `vehicles`, `traffic`; cada um como gerador + parâmetros expostos.
  Substituir os `pessoas`/`veiculos` simplificados atuais.
- **F4 — Exemplos**: portar `examples/harbour` e `examples/village` completos (geometria, materiais,
  valley.py, fx smoke) como geradores `harbour` e `village`; presets shot/look já existem.
- **F5 — Montagem e animação**: `scene.py` → gerador `cinematic_city` com toggles/ordem; animação
  de objetos/instâncias (fans, tráfego, oscilações), `camera.json`, reprodução por frame e export de
  sequência/vídeo.
- **F6 — UI manual 100%**: galeria de módulos/assets, formulários de parâmetros, lista de
  objetos/coleções com transform/visibilidade, materiais, câmera/sol/céu/look/névoa/grau, mapa de
  texturas, render, exportações (.tcena, shot/look, .tmodel/.obj/.glb, PNG, sequência/vídeo),
  presets, undo; ajuda com o método dos capítulos.
- **F7 — Cycles-Rust** (§4).
- **F8 — Mantaflow-Rust** (§5).
- **F9 — Validação/performance/pacote**: suíte de regressão, orçamentos de tempo/memória, docs.

Critério de aceite de cada fase: `cargo test -p cinematica` verde + relatório de paridade por
módulo (contagens/estatísticas/hashes) + doc atualizada; nenhum item simplificado marcado como
"completo".

## 4. Plano completo — reimplementar Cycles em Rust

Alvo: reproduzir o subconjunto do Cycles usado pela skill (cena estática + câmera animada, sol +
céu Nishita, materiais nodais, vidro/transmissão, volume/fumaça, passes beauty/depth/mist/sunmap,
AgX, denoise) e depois expandir.

- **C0 — Auditoria de features**: extrair dos `.py` todos os tipos de nó usados (mapear
  `ShaderNode*`: TexCoord/Mapping/Noise/Voronoi/Wave/Brick/Checker/ColorRamp/Mix/Math/Bump/
  Principled/Glass/Transparent/Emission/Attribute/ImageTexture/LightPath/Fresnel/LayerWeight…),
  parâmetros e combinações; gerar tabela de cobertura.
- **C1 — Núcleo de cena**: BVH SAH + traversal; malhas/instâncias; atributos `rnd`, UV, normais
  suaves/planas; triângulos duplos/planos; luzes (sun + emissivos); motion blur/câmera por frame se
  necessário; amostragem estruturada determinística.
- **C2 — Grafo de shader**: interpretador de nós/closure; avaliação de texturas procedurais
  (Noise/Voronoi/Musgrave/Magic/Wave/Brick/Checker/Gradient/Geometry), mapeamentos, ColorRamp,
  MixRGB/Math, Bump/Normal, Image Texture (PNG/JPEG, sRGB), transparência/alfa, Attribute/Object.
- **C3 — BSDFs e luz**: Principled (base, metallic, roughness, IOR, transmission, coat, sheen,
  emission), Glass/Refraction, Transparent, Diffuse, Glossy, Translucent, Mix/Add; microfacet GGX,
  Next-Event Estimation + MIS, sampled sun (diâmetro angular) e céu múltiplo-espalhamento compatível
  com `ShaderNodeTexSky` (elevação/rotação/air/aerosol, sun disc off/on conforme shot).
- **C4 — Integrador**: unidirectional path tracing com limites do repo (total 6, diffuse 3,
  glossy 3, transmission 4, clamp indireto 8, caustics off), Russian roulette, MIS, raios de sombra,
  emissivos, volume homogêneo/heterogêneo (ray marching, fase HG), passes depth/mist/sunmap.
- **C5 — Color management/film**: exposição 0.35, view transform AgX (matrizes/curvas do OCIO
  equivalentes), film transparent/alpha, PNG 8/16-bit.
- **C6 — Adaptive sampling & denoise**: adaptive threshold 0.02; denoiser nativo em Rust
  (variance-guided à la OIDN, reproduzível), com opção de desligar; validar com referências.
- **C7 — Performance/paralelismo**: tiling + rayon; SIMD; opcionalmente backend wgpu/Metal para
  BVH traversal; orçamento-alvo: 1 frame 1920×1080 em máquina Apple similar ao repo (30–40 s no
  Blender com GPU) em segundos–minutos na CPU; progresso/cancelamento.
- **C8 — Validação**: cenas de referência do repo (harbour, village, quarteiro, cidade) renderizadas
  offline no Blender 5.3 para métricas (PSNR/SSIM/erro perceptual), com tolerâncias por gate;
  nenhum Blender no runtime.

## 5. Plano completo — reimplementar Mantaflow em Rust (steam)

Alvo inicial = só o que `fx/steam_sim.py`/`fx/steam.py` usam: domínio de gás/smoke fixo em caixa
(3 variantes de tamanho), resolução configurável, `alpha=.35`, `beta=1.5`, `vorticity=.18`,
`use_dissolve_smoke`/velocidade 78, `noise_scale=2`, `noise_strength=1.6`, `noise_pos_scale=1.6`,
emitter esfera achatada com densidade/temperatura/velocidade e textura de ruído "boiling",
`density` flicker, vento e turbulência; cache por frame; render volumétrico com material
Principled Volume + erode/glow do `steam.py`.

- **M1 — Solver de grade**: grid MAC 3D (velocidade face, densidade, temperatura), advecção
  semi-Lagrangiana/MacCormack com limite, projeção de pressão (Jacobi/multigrid ou CG), buoyancy
  (temp/densidade), confinamento de vorticidade, dissipação/dissolve, fronteiras abertas/fechadas
  conforme `use_collision_border_*`, passo adaptativo CFL; paralelismo rayon.
- **M2 — Emissor e forças**: injeção de densidade/temperatura/velocidade na esfera (escala/rotação
  do `steam_sim.py`), textura de ruído animada (boil), wind field e turbulência (ruído curl 3D),
  seeds determinísticas; parâmetros expostos na UI.
- **M3 — Cache**: formato próprio `.tsteam` (cabeçalho + frames de grade densidade/temp zstd),
  streaming/incremental, timeline/export; leitura/escrita opcional VDB (subconjunto densidade)
  para interoperar com o pipeline original.
- **M4 — Render de volume**: sampler trilinear + jitter, transmittância por marcha, emissão/glow,
  fase HG 0.45, sombra do sol/shadow map, erode por noise + fórmula de densidade/emissão do
  `steam.py`, integração com atmos/grade; bounces múltiplos aproximados (planejar equação de
  transporte/ORDEM 1–2) até paridade.
- **M5 — UI/ferramentas**: card de steam no estúdio (variante, domínio, resolução, frames, seed,
  hotspots), bake em segundo plano com progresso, preview/play, repro, combinação com `steam.json`.
- **M6 — Validação**: capturar estatísticas de frames do Mantaflow (massa/centroide/energia/
  sequência) offline, comparar tendências/estatísticas; validação visual por frame; benchmarks.
- **M7 — Futuro**: fire, FLIP/liquid, malhas de fumaça, domínio adaptativo — fora do alvo inicial,
  documentado como extensão.

## 6. Validação e referências

- Estatísticas de referência dos `.py` (offline, dev-only) gravadas em `cinematica/exemplos/kit/`
  ou fixtures JSON; testes Rust comparam contagens/materiais/bounds/tolerâncias.
- Imagens de referência do Blender/`source/media` para comparação visual por métricas.
- Nenhuma chamada a Blender/Python no app; se alguma validação de fumaça/render precisar de
  referência nova, usar ferramenta dev separada documentada.
- Critérios: sem stubs mudos, sem "inspirado" em módulos marcados completos; limites de tempo e
  memória registrados por fase.

## 7. Riscos e decisões em aberto

- **Escopo de Cycles/Mantaflow** é grande; orçamentos por fase acima; paridade visual absoluta só
  após C8/M6. Em caso de dependência inevitável de Blender/Python em runtime, parar e perguntar.
- **Ffmpeg** continua externo para MP4 (como no repo e no techne); aceitável salvo decisão contrária.
- `.blend`/OpenVDB lidos/escritos? Só se necessário; o formato nativo da engine continua `.tcena`/
  `.tmodel`/`.tsteam`.
- Matchmove scripts ausentes no clone; pedir repositório se forem necessários.

## 8. Status do port (24/12/2026)

- **F1 — Builder/instancing (parcial)**: `mesh.rs` já traz o MB completo (`_chamfer`, `ibeam`,
  `angle`, `cyl`, `ring`, `tube`/`_round`, `prism`, `quad`, `grid` com deslocamento, `stamp`) e
  `Collection`/instâncias são usados pelos módulos de assets (expandidos em `Part`/malhas no
  build). Pendente: animação real de objetos/instâncias em runtime (Geometry Nodes, keyframes,
  steering) e reprodução por quadro.
- **F2 — Materiais/texturas (feito o subconjunto do repo; pendências)**: 337 nomes `@material`
  registrados (base, kit_roof, backdrop, props, signs, street, tower, vehicles, people e
  exemplos) + os 15 mapas procedurais, `__const` e stub cinza determinístico. Pendente: PNGs de
  `source/textures/signs` (`letters.json`), decalques/UV de imagem e o grafo completo de shader
  exigido pelo Cycles-Rust (F7).
- **F3/F4 — Assets base + exemplos (feito)**: todos os módulos de `source/assets/*.py` do kit e
  os dois exemplos do repo foram portados para `cinematica/src/assets/`: `backdrop`, `blockout`,
  `casters`, `kit_roof`, `harbour` (7 módulos), `village` (terrain/valley/houses/church/forest/
  dressing/sky_veil/smoke_spots/greybox), `mid`, `r1`, `r1_roof`, `r2`, `r2_roof`, `signs`,
  `street`, `tower`, `tower_roof`, `traffic`, `trees`, `triple`, `vehicles`, com
  `assets/mod.rs::build(id, &params, seed)` despachando por id (aliases PT aceitos). `pessoas`
  segue fiel em `city.rs`; o card `veículos` e o módulo `traffic` usam os ports fiéis de
  `vehicles.py`/`traffic.py`. O renderer passou a consumir alpha/transmission/coat/sheen/
  subsurface/translucency e imagens PNG do repo (ver `render.rs`/`assets/textures`). A UI de
  `cine.rs` expõe *módulos do kit* (seletor com nomes amigáveis/descrição, semente padrão 7,
  params JSON validados sem panic com fallback `Value::Null`, resumo `kind`/`módulo`/`quadro` na
  lista de cenário e posição/rotação/escala editáveis). **Suíte verde**: 177 testes em
  `cinematica` (2 ignorados) + 347 em `techne` + 612 em `techne_core` + motor/godot/cinemática.
  Pendente: **animação** (câmera `camera.json`, instâncias/keyframes, steering, sequência e
  vídeo), **Cycles-Rust** (F7), **Mantaflow-Rust** (F8), paridade visual offline e UI completa
  de animação/undo (F5/F6/F9).
