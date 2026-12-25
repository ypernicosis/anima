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

- **F1 — Builder/instancing + animação de câmera (parcial)**: `mesh.rs` já traz o MB completo
  (`_chamfer`, `ibeam`, `angle`, `cyl`, `ring`, `tube`/`_round`, `prism`, `quad`, `grid` com
  deslocamento, `stamp`) e `Collection`/instâncias são usados pelos módulos de assets (expandidos
  em `Part`/malhas no build). Animação de câmera feita em `cinematica/src/anim.rs`: leitura fiel
  de `source/matchmove/camera.json` (polyfit grau 2 por componente + helicóptero float de
  `shot.py`), `ref_frame`, `Timeline`, `pose_at`, `keys` por quadro; a UI tem transporte
  tocar/pausar/parar/loop/slider e aplica o `camera.json` do kit (cópia MIT em
  `exemplos/kit/camera.json`); na prévia, o `frame` da linha do tempo é injetado nos geradores
  `traffic`/`trafego` (o tráfego se move com o tempo; o projeto salvo não é alterado), e o
  render final usa o quadro escolhido. Pendente: animação real de objetos/instâncias em runtime
  (Geometry Nodes, keyframes de peças/rotores, steering), pessoas por quadro e reprodução em
  vídeo/sequência.
- **F2 — Materiais/texturas (feito o subconjunto do repo; pendências)**: 337 nomes `@material`
  registrados (base, kit_roof, backdrop, props, signs, street, tower, vehicles, people e
  exemplos) + os 15 mapas procedurais, `__const` e stub cinza determinístico. Pendente: PNGs de
  `source/textures/signs` (`letters.json`), decalques/UV de imagem e o grafo completo de shader
  exigido pelo Cycles-Rust (F7).
- **C5 — Color management AgX (feito em `agx.rs`)**: `agx_display`/`agx_display_slice` com
  exposição em stops lineares (`2^exposure`; default 0.35), pipeline AgX do Blender 5.3
  (Rec.709→E-Gamut, log2 25 stops, LUT 57³ tetraédrico, sigmoid, hue mix, outset, guard rail,
  OETF sRGB), 10 looks (`AgxLook`), `agx_display_fast`, helpers sRGB/quantização 8/16-bit e 10
  testes com tabela de referência extraída offline do OCIO/Blender (erro máx. 0.004 nível 8-bit no
  look default `None`; em cores típicas looks ≤0,01 nível; em primárias puras
  `MediumHighContrast` até ~1.9 níveis e `Punchy` até ~12 níveis em azul por omitir o LUT 37³ de
  compensação de luminância, documentado). Ainda não está ligado como opção de saída na UI/render
  final (o look de filme do kit continua no `grade.rs`).
- **M1–M5 — Solver + cache + render volumétrico + bake (API; UI pendente)**: `cinematica/src/smoke.rs` implementa
  grade MAC 3D não uniforme (+Z cima, `i` mais lento), advecção semi-Lagrangiana RK2 para
  velocidade e SL/MacCormack com limitador para escalares, projeção de pressão por CG
  pré-condicionado (Jacobi; Dirichlet nas faces abertas, Neumann nas fechadas, gauge zerado),
  buoyancy (alpha/beta), confinamento de vorticidade, turbulência por curl de ruído,
  dissolve/resfriamento, CFL com subpassos; emissor elipsoide com ruído *boiling*, flicker e
  rajadas de vento determinísticas (seed/frame), 3 variantes `SmokeConfig::village(variant)`,
  campos/estatísticas (`mass`, `centroid`, `energy`, `rms_divergence`, amostragem trilinear),
  snapshot por quadro e `SmokeCache` em `.tsteam` v1 (magic+versão+meta JSON+payload f32 LE de
  densidade/temperatura+checksum FNV-1a 64; só densidade/temp). 15 testes (estabilidade,
  projeção reduz divergência, empuxo, dissolve, vorticidade, determinismo bit a bit, roundtrip do
  cache). **M4/M5 (API)**: `VolumeRenderOpts`/`VolumeImage` e `render_volume` fazem ray marching
  trilinear com passo por célula, jitter determinístico, múltiplas amostras (`spp`), Beer-Lambert,
  single-scattering com fase HG 0.45, sombra solar marchada, luz ambiente por `SkyModel`/`Shot`,
  erode por `noise3` (densidade limitada) e glow térmico aproximado; helpers `composite_over`,
  `display_rgb` e `save_preview_png` (8/16 bits). `bake_frames(config, frames, fps, progress,
  cancel)` roda o solver e captura um `SmokeCache` com progresso e cancelamento
  (`SmokeError::Cancelled`), e `SmokeCache::render_frame`/`SmokeSim::render_volume` geram a prévia
  de um quadro. 25 testes em `smoke::` (10 novos: transmitância analítica `exp(-σ·L)`, vazio,
  emissão, nuvem/determinismo, sombra solar, erode sem NaN, composição/preview, bake/progresso/
  cancelamento). Pendente: ligar o bake/preview na UI (card de vapor no estúdio), **M6** validação
  contra estatísticas/frames offline do Mantaflow + benchmarks e **M7** fogo/FLIP/VDB.
- **F3/F4 — Assets base + exemplos (feito)**: todos os módulos de `source/assets/*.py` do kit e
  os dois exemplos do repo foram portados para `cinematica/src/assets/`: `backdrop`, `blockout`,
  `casters`, `kit_roof`, `harbour` (7 módulos), `village` (terrain/valley/houses/church/forest/
  dressing/sky_veil/smoke_spots/greybox), `mid`, `r1`, `r1_roof`, `r2`, `r2_roof`, `signs`,
  `street`, `tower`, `tower_roof`, `traffic`, `trees`, `triple`, `vehicles`, com
  `assets/mod.rs::build(id, &params, seed)` despachando por id (aliases PT aceitos). `pessoas`
  segue fiel em `city.rs`; o card `veículos` e o módulo `traffic` usam os ports fiéis de
  `vehicles.py`/`traffic.py`. O renderer passou a consumir alpha/transmission/coat/sheen/
  subsurface/translucency e imagens PNG do repo (ver `render.rs`/`assets/textures`). A UI de
  `cine.rs` foi **redesenhada seguindo `docs/UX/LEIS.md` e `design/TOKENS.md`**: a área Engine
  ocupa a folha inteira (dock inferior oculto por padrão; botão **painéis** e o menu de painéis
  o reabrem), seletor de área e de workspace na mesma linha, barra do projeto enxuta com menus
  `arquivo ▾`/`kit ▾` e um único primário **salvar**, cartões de cenário e inspetor, tipografia
  11–13 px, alvos 28–32 px, ajustes avançados recolhidos, tabela de atalhos no inspetor vazio e
  diálogo *adicionar peça* centralizado (cidade, quarteirão, pessoas, veículos e *módulos do
  kit* com params JSON validados). A **prévia 3D ao vivo** (`cinematica/src/viewport.rs`) tem
  câmera livre orbital (orbitar/mover/zoom/enquadrar), câmera do shot com barra de transporte
  (tocar/pausar/parar/loop/slider), sombras do sol por shadow map ortográfico com PCF e cache,
  ambiente hemisférico, céu analítico reaproveitado, névoa aproximada, grau rápido, picking por
  buffer de ids, arrasto de peças no chão, caixa de seleção projetada, olho/remover/duplicar e
  inspetor de nome/semente/posição/rotação/escala/params JSON; atualiza sozinha em thread de
  fundo (a cena só é remontada quando a estrutura/params mudam; transformações são aplicadas no
  quadro). **Animação**: `cinematica/src/anim.rs` lê `camera.json` do kit (polyfit grau 2 +
  helicóptero float de `shot.py`), expõe `Timeline`/`ref_frame`/`pose_at`/`keys`; o menu *kit ▾*
  e a aba câmera aplicam `exemplos/kit/camera.json` (cópia MIT); o transporte toca o movimento
  e o quadro é injetado nos geradores `traffic`/`trafego` na prévia. **Mantaflow-Rust M1–M7**:
  `smoke.rs` tem o solver de grade MAC (advecção SL/MacCormack, CG, buoyancy, vorticidade,
  turbulência/vento, emissor boiling/flicker, cache `.tsteam` v1/v2), fogo/combustão opcional,
  render volumétrico CPU M4 (ray marching trilinear, Beer-Lambert, HG 0.45, sombra solar, erode,
  glow, `steam_style` do `steam.py`), `bake_frames`, `SmokeConfig::steam_sim_frames` com
  `resolution_max` real, `PyRandom` MT19937 do CPython, keyframes exatas de emissor/vento e
  `density_noise` 2× procedural; `smoke_mesh.rs` faz superfície iso (marching tetrahedra), OBJ/Mesh
  e domínio adaptativo; `liquid.rs` traz um núcleo FLIP/PIC 3D determinístico; `steam_ref.rs`
  embute as referências **reais** do `steam_sim.py`/Blender 5.3.1 (resolution 32, 16 frames, as 3
  variantes, `density` e `density_noise`, keyframes Bézier); `smoke_validate.rs` tem fixtures M6
  (gás controlado + village) e benchmarks. **Paridade medida contra o `steam_ref` real**: rodada 2
  portou F-curves Bézier auto-clamped do Blender e a textura CLOUDS original (validada contra
  amostras offline), inflow Mantaflow com mesh UV-sphere/subframes e empuxo 9.81; no frame 1
  massa/pico/temperatura/térmica ficaram em 0,993–1,001×, `dz` do centroide ≤0,014 m e V2 X f1
  exato (−0,664 m). Resíduos: massa/térmica tardias (V0 f16 0,665/0,754; V2 f16 0,762/0,800),
  pico V1 f16 1,317×, cinética convertida 0,746–1,200×, centroides X/Y 0,04–0,18 m,
  `density_noise` ainda procedural 2× (não wavelet advectado).
  **Cycles-Rust**: `render.rs` tem path tracing multi-bounce (total 6 / diffuse 3 / glossy 3 /
  transmission 4), GGX por importância, Russian roulette, clamp indireto 8, caustics off,
  NEE+MIS (sol em disco 0,53° + emissores CDF), `render_passes` (beauty/depth/mist/sunmap),
  **C6** `AdaptiveOpts`/`render_adaptive` (determinístico; ~52% do orçamento com erro menor que
  fixo equivalente no teste) e `DenoiseOpts`/`denoise` (À-Trous cor+profundidade; variância ~48×
  menor, borda ~99% preservada; não é OIDN); `agx.rs` implementa AgX fiel ao OCIO/Blender 5.3
  (10 looks, erro ≤0.004 nível 8-bit no look padrão). `cycles_validate.rs` (**C8**) valida offline
  contra Blender 5.3.1/Cycles em 5 cenas controladas + sondas de céu: após a rodada 2 de
  paridade (correção do bug de auto-oclusão do NEE de emissores, novo `SkyModel` calibrado,
  céu difuso por BSDF com `sky()`, GGX/F0/budget e tint de vidro), os erros de luminância caíram
  para ~0,02–4,5% nos patches (céu 1,2–2,8%; S2 furnace 0,3%; vidro 0,67%) e ficam 8,5%/17,7%
  no `veh_chrome` (poeira procedural vs nominal do Blender); passes/sunmap/silhueta coerentes
  (IoU 0,9888) e adaptive/denoise com erro 0,046 vs Cycles/0,030 vs fixo Rust. `agx`,
  `render_adaptive`, `render_passes`, `cycles_validate` e volumes ainda não estão ligados à UI/
  render final. **Suíte verde nesta rodada**: **305** testes em `cinematica` (3 ignorados;
  smoke 41, smoke_validate 12, smoke_mesh 8, liquid 15, agx 10, render 26, steam_ref 6,
  cycles_validate 5, anim 14, viewport 6) + doctest ok; `cargo check -p cinematica
  --all-targets` ok; `cargo fmt -p cinematica -- --check` ok. (A suíte `techne` estava 370
  verdes; a última tentativa esbarrou em erro de compilação externo em `vendor/kelvin` de outra
  sessão, não tocado por mim.) **Pendente / honestidade**: **não há paridade 100% com o
  Mantaflow/Cycles/Blender original** — os números acima mostram o que ainda difere (Mantaflow:
  massa/térmica tardias, pico V1, centroides X/Y, density_noise procedural, solver/forças não
  idênticos, turbulent noise determinístico diferente; M7 FLIP é núcleo simplificado sem tensão
  superficial/spray/foam/obstáculos/VDB; falta ligar bake/preview de vapor na UI e validar
  frames visualmente). Cycles-Rust ainda falta C2 completo (grafo de shader/UVs finos),
  `veh_chrome`/poeira, denoise neural/temporal/AOVs (C6 completo), C7 SIMD/GPU, validação visual
  em cenas complexas e integração UI/render final; também pendentes: animação de
  objetos/instâncias (fans/rotores, steering, keyframes de peças, pessoas por quadro, vídeo
  MP4), undo/redo global e ajuda com o método. A prévia 3D é rascunho interativo (flat/sun-lit
  + sombras rasterizadas, névoa aproximada, grau rápido sem glow/grão), não o render final;
  animação de câmera e tráfego por quadro já rodam.
