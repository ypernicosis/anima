# Construção de cidades e cenários — engine de cenários do Techne (crate `cinematica`)

Ferramenta nativa em **Rust** (CPU, sem Blender, sem Python em tempo de execução) de **construção de cidades e cenários** dentro da techne engine no estúdio **dev**. A origem é o kit **cinematic-blender-shots** (skill/repositório de referência); a ideia de "cidade cinematográfica" pertence só à skill — no produto ela é um **construtor de mapas/cenários para jogos**: gera quarteirões, cidade, ruas, árvores (plantio `arvores`), pessoas, trânsito e módulos, importa modelos do modo **modelagem** do estúdio **visual**, pré-visualiza/renderiza e exporta `.tmodel`/`.obj` para usar nos jogos.

- Crate novo: `cinematica/` (membro do workspace, dependência do app `techne`).
- Documento de projeto: **`.tcidade`** (JSON, `format: "techne.tcidade"`): `shot` (câmera, sol, céu),
  `look` (névoa + grau) e `scene` (geradores + modelos `.tmodel` importados).
- Eixos da engine: **+Z para cima**, +X direita, +Y para longe, 1 unidade = 1 metro (os eixos do
  kit). O modo modelagem do visual é **Y-up**: `cinematica::io` converte na fronteira.

## De onde vem cada coisa (referência só de leitura)

| kit (skill `cinematic-blender-shots/library/`) | port em `cinematica/src/` |
|---|---|
| `lib/core.py` (MB, bevel, `_boxuv`, `T/S/R/frame/rng`) | `mesh.rs` (+ `math.rs`, que o lead já escreveu) |
| `lib/textures.py` (15 mapas sem cor) | `texture.rs` |
| `lib/mats/base.py` (49 materiais) + `lib/mats/kit_roof.py` (13 `kit_*`) | `material.rs` |
| `templates/shot.json`, `templates/look.json`, `templates/shot.py` | `project.rs` (lead + `from_kit`/`apply_kit`/`save_kit`), `render.rs: sky/Camera` |
| `templates/assets/example_block.py`, `assets/kit_roof.py` | `city.rs` (`quarteirao`, `cidade`), `assets/kit_roof*.rs` (kit de telhado) |
| `source/assets/{backdrop,blockout,casters,mid,r1,r1_roof,r2,r2_roof,signs,street,tower,tower_roof,traffic,trees,triple}.py` + `lib/mats/*.py` | `assets/*.rs` (um arquivo por módulo; `assets/mod.rs::build(id, &params, seed)`), expostos na UI *módulos do kit* |
| `examples/harbour/**`, `examples/village/**` | `assets/harbour*.rs`, `assets/village*.rs` (ports completos); presets `shot`/`look` em `cinematica/exemplos/kit/` e exemplos `.tcidade` em `cinematica/exemplos/` |
| `source/assets/people.py` + `lib/mats/people.py` | `city.rs` (`pessoas` — port fiel: CAST/poses/acessórios/crowd/aves/papel, materiais `ppl_*`/`bird_*`/`litter_*`; `street.py` também em `assets/street.rs`) |
| `source/assets/vehicles.py` + `lib/mats/vehicles.py` | `assets/vehicles.rs` (`veiculos`/`vehicles` — port fiel: biblioteca, faixas legadas e `kind`; card `veículos` e módulo `veiculos` na UI) |
| `source/assets/traffic.py` | `assets/traffic.rs` (`traffic`/`trafego` — snapshot por quadro com caminhos/IDM; módulo `tráfego` na UI) |
| `pipeline/atmos.py` (névoa froxel) | `atmos.rs` |
| `pipeline/comp.py` (grau de 8 passos, PNG) | `grade.rs` |
| `render_pass.py` (Cycles: beauty + sunmap) | `render.rs` (renderizador próprio) |
| `look_test.sh` / README do harbour (cadeia do still) | `still.rs`, `examples/still.rs` |

Caminhos: skill em `/Users/omena/.config/opencode/skills/cinematic-blender-shots/` (docs em
`docs/`, código em `library/`). Estudo de Londres (só referência, **não** vai para o repositório):
`/Users/omena/Documents/Projeto Padrão/cinematic-london/`.

Repositório oficial da skill (referência, MIT): **https://github.com/0xGoldTooth/cinematic-city-blender**
(`examples/harbour`, `examples/village`, `source/assets/people.py`, `source/assets/vehicles.py`).
O `cinematica` é um port independente em Rust: os arquivos de exemplo `harbour`/`village`
(`shot.json` + `look.json`) foram copiados sem alteração sob a licença MIT para
`cinematica/exemplos/kit/` (aviso completo em `cinematica/exemplos/kit/LEIA-ME.md` e em
`techne/THIRD_PARTY_NOTICES.md`); o código Python não é copiado nem executado.

## Compatibilidade direta com `shot.json` / `look.json` do kit

`cinematica::Project` ganhou o campo público `meta: serde_json::Value` (padrão `{}`, omitido ao
salvar quando vazio; `.tcidade` antigos sem `meta` e antigos `.tcena` de cidade com
`"format": "techne.tcena"` continuam carregando e migram ao salvar — `.tcena` é
hoje exclusivo das cenas nativas da engine 3D, `anima.cena`). As funções em
`project.rs`:

- `Project::from_kit(shot_path, look_path) -> Result<Project, String>` — lê o par do kit no
  esquema oficial (fps, frames, aspect, float, camera_keys, lens, ease, sun, sky, sunmap, clip,
  haze, grade), devolve um projeto com cena vazia e guarda as chaves extras desconhecidas em
  `meta["kit"] = {"shot": {...}, "look": {...}}` (`solve`, `modules`, `moving_collections`,
  `ridge_far`, `ridge_height` etc.). JSON mal formado ou arquivo ausente retorna `Err` claro.
- `Project::apply_kit(shot_path, look_path) -> Result<(), String>` — troca só `shot` e `look`,
  preservando `scene`, `name` e demais chaves de `meta`; em erro nada é alterado.
- `Project::save_kit(dir) -> Result<(PathBuf, PathBuf), String>` — cria `dir` e grava
  `dir/shot.json` e `dir/look.json` com os campos conhecidos de `Shot`/`Look` + extras
  reinseridos de `meta["kit"]`; escrita atômica por arquivo (temporário + rename).
- `Project::load`/`save` leem `.tcidade` e o `.tcena` legado (pelo campo `format`), normalizam
  `format` para `"techne.tcidade"` e gravam o formato novo (com ou sem `meta`).

Presets reais em `cinematica/exemplos/kit/harbour/` e `cinematica/exemplos/kit/village/`, e um
exemplo novo `cinematica/exemplos/cidade_viva.tcidade` combinando `cidade` + `pessoas` + `veiculos`
(dois fluxos de veículos, leste-oeste e norte-sul, e pessoas na praça).

## Geradores novos em `city.rs`

- `pessoas` (`SceneEntry.generator = "pessoas"`), port fiel de `source/assets/people.py` e
  `source/lib/mats/people.py`: todos os 16 personagens de `CAST`, poses `walk` (20 fases),
  `idle`/`alt` (3 fases), `sit` (2 fases, `SITTERS`), corpo/roupas/cabelo/chapéus modelados com
  `loft`/`limb`/`ball`/`soft` como no script, acessórios e objetos (mochila, bolsa transversal,
  sacola/maleta/guarda-chuva/bengala, café, telefone, carrinho de bebê, mala, cachorro),
  pedestres, 30 gaivotas + 38 pombos em bando e 18 papéis/folhas. O posicionamento é o do
  `simulate` original: plano de ruas 0,25 m (`WALKABLE`/`LANE`), zonas/pesos (`ZONES`,
  `LANE_ZONES`, `VP`, `VW`, `GOALS`, `SITTERS`), obstáculos (`_solid` + `street.py`:
  `_furnish`, `PROPS`/pegadas, `TREEPITS`, cadeiras de café e `ground_z` portados como
  dados/constantes em `city.rs`), filas/aglomerações/casais/quality gate e a segunda multidão
  da viela evitando a primeira. O campo de objetivos usa o mesmo grid 0,5 m e o mesmo layout/
  colisões, convergido por varredura rápida (fast sweeping) equivalente em vez dos blocos
  Jacobi 60×14 (mais rápido, mesmo resultado de caminhabilidade). Como a cena Rust é estática,
  o resultado é o quadro 120 (24 fps) assado em malhas: um `Part` por pessoa (`pessoa_0`...),
  um por ave (`ave_*`) e um por papel (`papel_*`). Materiais com os nomes originais do kit
  (`ppl_*`, `bird_*`, `litter_*`), sem `__const`. Sem parâmetros, reproduz o script
  (`n = 1.0`: ~1.350 pessoas no plano + 30 gaivotas + 38 pombos + 18 papéis). Parâmetros
  opcionais: `n`/`escala` (multiplicador de caminhantes, padrão 1,0), `quantidade` (teto de
  pessoas no recorte determinístico: caminhantes/estáticas principais, depois viela),
  `area_x`/`area_y` + `centro_x`/`centro_y` (janela de recorte em coordenadas do plano de
  ruas, centro padrão 0,0), `quadro` 0..241 (padrão 120), `aves`/`papel` (`0`/`false`
  desliga). Determinismo por `seed`; a montagem das instâncias em paralelo preserva a ordem.
- `veiculos` (`SceneEntry.generator = "veiculos"`), card **veículos** apontando para o port
  fiel `assets/vehicles.rs` via `scene.rs`; params JSON opcionais:
  `quantidade` 12 (clamp 1..=80), `comprimento` 60 (4..=300) ao longo de X, `faixas` 2
  (1..=6), `largura_faixa` 3,2 (2,0..=5,0). Os modelos fiéis de `vehicles.py` (biblioteca
  completa, `kind`/`variant`, faixas legadas) são distribuídos ao longo de X em faixas de
  sentido alternado, um `Part` por corpo/rodas (`veiculo_0`, `veiculo_0_fl`, ...); o módulo
  `veiculos`/`vehicles` aceita ainda `{"kind":"taxi"}` ou `{"preview":true}`. Exportável por
  `.tmodel`/`.obj` como os demais geradores.
- `traffic` (`SceneEntry.generator = "traffic"`), port fiel de `traffic.py`: monta os veículos
  no quadro pedido (`frame`/`quadro` 0..=241, padrão 120) com caminhos/IDM, faróis/lanternas e
  estacionados (`estacionados`, padrão true; `quantidade` limita os móveis). É o módulo
  **tráfego** da UI.
- `arvores` (`SceneEntry.generator = "arvores"`, alias `"vegetacao"`): plantio urbano
  determinístico pela `seed` da entrada, usando as árvores detalhadas de `assets/trees.rs`
  (`variant`/`plant`: galhos `st_bark` + cachos de folhas `st_leaf` em `InstanceSet`, malhas
  compartilhadas; `trees::planting_collection`, `trees::build_planting`,
  `city::arvores_spots`/`city::arvores_collection`). O despacho de `scene::build_grouped` dá
  precedência a esse gerador sobre o antigo alias `"arvores"` do kit fixo `trees` (que continua
  sendo `trees::build` com `TREES`/sebes). Params JSON (números ou strings numéricas):
  `modo` `"calcadas"` (padrão) ou `"area"`/`"área"`; `quantidade` (omitido/0 calcula ~24 em
  área 60×60 ou ~1 árvore a cada 11 m nas calçadas, teto 64; explícito tem teto 200 e é limitado
  pelo espaçamento mínimo de ~4 m nas calçadas / ~3,5 m na área); `especie` `"mista"` (padrão),
  `0..=3` ou `"pequena"`/`"media"`/`"alta"`/`"grande"`; `escala` (padrão 1,0; clamp 0,4..=2,5);
  `area_x`/`area_y` (padrão 60×60 m, retângulo centrado na origem); `colunas`, `filas`,
  `quarteirao`, `rua`, `avenida`, `praca` (em `calcadas`, `colunas`/`filas` omitidos = 1×1,
  quarteirão 70 m/rua 16 m; os demais seguem os defaults/clamps de `cidade`). Em `calcadas` as
  árvores ficam no anel de calçada de 3 m, 1,25 m para dentro da borda, sem invadir lote/prédio/
  praça nem o leito da rua.

## Módulos de assets portados (`cinematica/src/assets/`) e UI manual

Todos os módulos de assets do repo oficial (MIT) foram portados para `cinematica/src/assets/`
(um arquivo por módulo Python, com submódulos `*_props`/`*_runs`/`*_geom` etc.) e os materiais
foram completados (337 nomes `@material` do kit + exemplos); `assets/mod.rs::build(id, &params,
seed) -> Option<Vec<Part>>` despacha por id (aliases PT aceitos):

| id | origem | params JSON opcionais |
|---|---|---|
| `backdrop` | `backdrop.py` | — |
| `blockout` | `blockout.py` | — |
| `casters` | `casters.py` | — |
| `kit_roof` | `kit_roof.py` | `kind` (ex.: `tank_wood`), `all`, `variant`, params do kind |
| `harbour` | `examples/harbour` | `module` (ex.: `cranes`), `modules`/`only`, flags `quay`/`stacks`/`cranes`/`ship`/`warehouse`/`far`/`greybox` |
| `mid` | `mid.py` | — |
| `r1` | `r1.py` | `roof_pipes_on` (bool) |
| `r1_roof` | `r1_roof.py` | `pigeons`/`seed` |
| `r2` | `r2.py` | — |
| `r2_roof` | `r2_roof.py` | `pigeons` (bool) |
| `signs` | `signs.py` | — |
| `street` | `street.py` | `ground`/`plaza`/`furnish` (bool, padrão true) |
| `tower` | `tower.py` | — |
| `tower_roof` | `tower_roof.py` | — |
| `traffic` | `traffic.py` | `frame`/`quadro` (0..=241, padrão 120), `quantidade`, `estacionados` (bool) |
| `trees` | `trees.py` | `trees`/`hedges` (bool, padrão true); módulo de kit fixo (o id de cena `arvores` é o plantio urbano novo, acima) |
| `triple` | `triple.py` | — |
| `veiculos`/`vehicles` | `vehicles.py` | faixas legadas (`quantidade`, `comprimento`, `faixas`, `largura_faixa`) ou `kind` único (`kind`/`tipo`, `variant`, `x`/`y`/`z`/`rot`/`escala`) ou `preview` |
| `village` | `examples/village` | `module`/`modules`/`only`/`apenas`, flags por módulo, `greybox` |

`assets/mod.rs::build_collection(id, &params, seed)` entrega geradores com malhas `Arc`
compartilhadas e `InstanceSet` antes do registry `Vec<Part>`: `village`/`vila` usa
`village::build_collection` (a floresta real com ~28 mil instâncias em 3 `InstanceSet`/14
malhas-fonte, além de terreno/casas/igreja/figurino/céu — não as 14 peças de `village::build`) e
`arvores`/`vegetacao` usa `city::arvores_collection`. O gerador embutido `cidade` também usa
`city::cidade_collection`: `ruas`/quarteirões em `Arc<Mesh>` e as árvores de rua detalhadas
(galhos + cachos de `trees.rs`, variantes compactas compartilhadas) num `InstanceSet`; a API
`city::cidade(...) -> Vec<Part>` continua existindo e estampa as mesmas árvores em `ruas`.

### UI: *adicionar peça → módulos do kit*

O botão **«+ adicionar peça…»** (painel *cenário* da aba **cena**) abre o diálogo
*adicionar peça à cidade*, com o seletor `cidade | quarteirão | pessoas | veículos | módulos do
kit` (o antigo formulário gigante sempre aberto saiu da aba):

- `cidade`: colunas, filas, lado do quarteirão, rua, andares mín/máx, altura do andar, recuo,
  avenida, semente e praça;
- `quarteirão`: semente (o bloco inicial do kit);
- `pessoas`: quantidade (1..=400), área x/y em m, semente — gera a multidão fiel recortada;
- `veículos`: quantidade (1..=80), comprimento no eixo X, faixas, largura da faixa, semente —
  port fiel `assets/vehicles.rs` via `scene.rs`;
- `módulos do kit`: `ComboBox` com nome amigável + descrição de cada gerador de assets
  (`backdrop`, `blockout`, `casters`, `kit_roof`, `harbour`, `mid`, `r1`, `r1_roof`, `r2`,
  `r2_roof`, `signs`, `street`, `tower`, `tower_roof`, `traffic`, `veiculos`, `trees`,
  `triple`, `village`), semente (padrão 7) e **params JSON** opcional (TextEdit; vazio/`null` →
  `Value::Null`; inválido ou não-objeto → `Value::Null` + aviso claro no status, sem panic).

Cada adição cria `SceneEntry { name: id, generator: Some(id), model: None, seed,
location: [0,0,0], rotation: [0,0,0], scale: [1,1,1], visible: true, params }`, seleciona a
peça nova e marca o projeto como não salvo. Exemplos de params:

- kit_roof: `{"kind":"tank_wood"}` (caixa-d'água de cedro) ou `{"all":true}` (prancha de preview);
- harbour: `{"module":"cranes"}` (só gruas), `{"modules":["ship","quay"]}`, `{"greybox":true}`;
- traffic: `{"frame":120,"quantidade":8,"estacionados":true}`;
- street: `{"furnish":false}`;
- village: `{"module":"church"}` ou `{"modules":["terrain","houses"]}`.

O card **veículos** mantém quantidade/comprimento/faixas/largura da faixa e aponta para o port
fiel `assets/vehicles.rs` via `scene.rs`; o módulo **tráfego** (`traffic`) usa o snapshot fiel de
`traffic.py` por quadro. `pessoas` segue o port fiel de `city.rs`. Modelos `.tmodel` do modo
modelagem continuam entrando por **importar .tmodel…** no painel *cenário* (copiados para
`modelos/` ao lado do `.tcidade`; posição/rotação/escala editáveis no inspetor ou arrastando na
prévia).

## Donos (um dono por arquivo; ninguém edita arquivo de outro)

| artista | arquivos | tarefa |
|---|---|---|
| **lead** | `cinematica/src/{lib,math,project}.rs`, `cinematica/Cargo.toml`, `docs/CINEMATICA.md`, `Cargo.toml` da raiz | esqueleto, contratos, integração, revisão |
| **GEOMETRIA** | `cinematica/src/{mesh,scene,city,io}.rs` | MB completo, cena, kit da cidade, importa/exporta `.tmodel` e `.obj` |
| **SUPERFÍCIES** | `cinematica/src/{texture,material}.rs` | 15 mapas procedurais, 337 materiais procedurais |
| **IMAGEM** | `cinematica/src/{render,atmos,grade,still}.rs` | renderizador BVH em CPU, céu analítico, névoa, grau, still |
| **ESTÚDIO** | `src/studios/dev/cine.rs`, `cinematica/src/viewport.rs` (viewport 3D interativo), edições mínimas em `src/studios/dev.rs`, `cinematica/examples/*.rs` | modo **motor** no estúdio dev (UI, threads, prévia 3D ao vivo), CLI, exemplos `.tcidade` |
| **FAXINEIRO** | — (só apaga `target/` e temporários) | limpeza das pastas `target` de build ao final |

## Regras (todas valem)

1. **Só edite os arquivos que são seus.** Se precisar de algo em outro arquivo, peça ao lead no
   relatório. `src/studios/home.rs` e `src/studios/literature.rs` têm alterações do dono: nunca toque.
2. **Git:** sem commit, sem push — tudo fica no working tree (decisão do dono).
3. **Sem Blender, sem Python** em tempo de execução. O port é Rust; o kit em Python é só leitura.
4. **Sem crates novos** (o workspace compila offline com o que já está em `Cargo.toml`:
   `serde`, `serde_json`, `image` (png), `rayon`, `techne_core`). Precisa de outro? Peça ao lead.
5. **Determinismo:** nada de `rand` global, relógio ou ordem de thread afetando o resultado;
   sementes explícitas (`math::Rng`, `rng(seed)`).
6. **Sempre compile antes de terminar:** `cargo check -p cinematica` (e `cargo test -p cinematica`
   quando houver testes). O ESTÚDIO roda também `cargo check -p techne`. Rode do diretório
   `/Users/omena/anima/techne`. Builds podem demorar (o `target/` é grande): use
   timeout generoso; não rode `cargo` dentro de outro `cargo`.
7. **Testes** ficam dentro dos seus próprios módulos (`#[cfg(test)] mod tests`), sem criar arquivos
   em `tests/` de outros.
8. **Orçamento:** gerar a cidade exemplo + mapas + render de prévia (960 px, 8 spp) em release
   deve ficar em segundos a poucos minutos; cidade ≤ ~900 mil triângulos únicos; build da cena < 5 s;
   a prévia 3D interativa deve ficar abaixo de ~150 ms por quadro em dev (opt-level 2 em `cinematica`).
9. **Relatório final** (≤ 200 palavras): o que implementou, resultados de `cargo check/test`,
   o que ficou de fora ou simplificado, honestamente.

## Contratos (mantenha as assinaturas; pode acrescentar coisas)

- `mesh.rs`: `Builder::{new, rnd, add, boxm, boxx, cbox, beam, quad, grid, build}`, `Mesh { verts,
  faces, slots }`, `Face { v, uv, mat, rnd, smooth }`, `Part { name, mesh, rnd }`, `box_uv`.
  Acréscimos esperados: `ibeam`, `angle`, `cyl`, `ring`, `tube`, `prism`, `grid` com `fn` de
  deslocamento, `stamp(&Mesh, &[Mat4])`.
- `scene.rs`: `build(&Project, root: &Path, progress) -> Scene`, `build_grouped(...) -> (Scene,
  Vec<EntrySpan>)`; `Scene { objects, errors }`; `Object { name, mesh: Arc<Mesh>, matrix, obj_rnd }`.
  Cada `Part` de um gerador/importação é um `Object` com a matriz da entrada (`trs(location,
  rotation, scale)`). Geradores que devolvem `Collection` (`assets::build_collection`) seguem o
  mesmo contrato: cada `Placed`/instância expandida vira um `Object` com `matriz da entrada ×
  matriz da instância` e `Arc<Mesh>` compartilhado; `EntrySpan` cobre todos os objetos/instâncias
  da entrada e bounds/picking/exportação `.tmodel`/`.obj` funcionam igual.
- `io.rs`: `import_tmodel(path, seed) -> Result<Vec<Part>, String>`,
  `export_tmodel(&Scene, path) -> Result<(), String>`, `export_obj(&Scene, path) -> Result<(), String>`,
  `yup_to_zup/zup_to_yup`.
- `texture.rs`: `NAMES`, `tile(name)`, `Map { w, h, px }` com `sample(u,v)` e `write_png(path)`,
  `Maps { generate(), get(name), lookup(name, p, tile_m, aspect, shift, rot), write_pngs(dir) }`.
- `material.rs`: `ShadeCtx { uv, pos, normal, rnd, obj_rnd, flat, maps }`, `Shade { col, rough,
  metal, emit, emit_s, bump, bump_s, spec, ... }`, `shade(name, &ShadeCtx) -> Shade`,
  `shade_with(name, &ShadeCtx, &ShadeAttrs) -> Shade`, `has(name)`, `names()`, `BUILTIN`.
  Nomes `__const:r,g,b` (cor constante vinda de `.tmodel` sem material do kit) são entendidos por
  `shade`. Material desconhecido → stub cinza determinístico.
- `render.rs`: `Camera { loc, fwd, right, up, lens, aspect }` (`from_pose`, `from_shot`, `ray`),
  `sky(dir, &Shot) -> [f32;3]` (radiância HDR analítica), `Frame { w, h, rgb, depth, cam, frame }`,
  `render(&Scene, &Shot, &Project, &Maps, frame, width, spp, progress) -> Frame`,
  `render_passes(...) -> RenderPasses { beauty, depth, mist, sunmap }`,
  `render_adaptive(..., &AdaptiveOpts, &DenoiseOpts, progress) -> AdaptiveOutput` (C6, determinístico)
  e `denoise`/`denoise_rgb` (À-Trous determinístico cor+profundidade).
- `viewport.rs`: `ViewCamera { loc, look, lens, aspect }` (`basis`, `ray`, `project`),
  `ViewportScene::build/from_scene/render -> ViewFrame { w, h, rgba, ids, bounds, cam, ms }`,
  `ground_hit(...)`, `project_bounds(...)` — rasterizador rápido do editor com sombras do sol
  (shadow map + PCF, cache interno), céu analítico, névoa aproximada e grau rápido (não é o
  render final).
- `anim.rs`: `CameraJson { lens, states }` (`from_str`, `from_path`, `validate`, `lens`, `pose_at`,
  `keys`), `Timeline { frames, fps }` (`frame_at`, `u_at`, `clamp`), `ref_frame`, `polyfit_quadratic`,
  `polyval2`, `forward_from_euler_deg`, `pose_from_loc_euler` — port de `matchmove/camera.json` +
  `setup_camera`/`ref_frame` de `shot.py` (polyfit grau 2 + float do shot).
- `agx.rs` (Cycles-Rust C5): `AgxLook` (`None` é o default do Blender 5.3/`shot.py`; `BaseContrast`,
  `MediumLow/Low/VeryLow/MediumHigh/High/VeryHighContrast`, `Punchy`), `agx_display(rgb, exposure,
  look)`, `agx_display_fast`, `agx_display_slice(&mut [[f32;3]], w, h, exposure, look)` (rayon),
  `srgb_encode/decode`, `quantize_srgb8/16`, `DEFAULT_EXPOSURE = 0.35` — view transform AgX fiel ao
  OCIO/Blender (exposição em stops lineares `2^exposure`; LUT 57³ por interpolação tetraédrica) com
  tabela de referência offline do Blender; looks com erro até ~2 níveis 8-bit em cores típicas
  (em primárias puras `MediumHighContrast` até ~1.9; `Punchy` até ~12 níveis em azul puro por
  omitir o LUT 37³ de compensação de luminância — documentado).
- `smoke.rs`: solver de fumaça Mantaflow-Rust (M1–M5 + fogo M7): `SmokeConfig`/`FireConfig`/`EmitterConfig`/`Boundaries`,
  `SmokeSim::{new, step, advance_to, project_velocity, fields, sample_*, stats, snapshot,
  load_frame, render_volume}`, `SmokeFrame`, `SmokeCache::{capture, write, read, to_bytes,
  from_bytes, render_frame}`, `bake_frames(config, frames, fps, progress, cancel)`,
  `VolumeRenderOpts`/`VolumeImage`/`render_volume` (ray marching trilinear, Beer-Lambert, HG
  0.45, glow/emissão por temperatura, sombra solar, erode por ruído), `VolumeImage::{composite_over,
  display_rgb, save_preview_png}` — grade MAC 3D, advecção semi-Lagrangiana/MacCormack, projeção
  de pressão (CG Jacobi), buoyancy, vorticidade, turbulência/vento, emissor elipsoide com ruído
  *boiling*/flicker e cache `.tsteam` v1 com checksum (ver docs/CINEMATICA_PARIDADE.md §5; falta
  ligar o bake/preview na UI e validar contra o Mantaflow offline).
- `smoke_mesh.rs` (M7): `extract_smoke_surface`/`extract_smoke_surface_from_cache` (marching
  tetrahedra determinístico), `SmokeMesh::{to_mesh, to_part, to_obj_string, save_obj}`,
  `adaptive_bounds`, `crop_config`, `crop_frame`, `crop_smoke`.
- `liquid.rs` (M7): `LiquidConfig`/`LiquidSim` FLIP/PIC 3D determinístico (grade MAC, P2G/G2P
  trilinear, projeção CG com superfície livre, colisão, snapshot serde) — núcleo simplificado.
- `smoke_validate.rs` (M6): fixtures `MANTAFLOW_GAS_CONTROLADO`/`MANTAFLOW_VILLAGE` extraídas
  offline do Blender 5.3.1/Mantaflow; `run_reference_checks`, `run_benchmarks` (step/bake/render).
- `steam_ref.rs`: referências reais do `steam_sim.py` (Blender 5.3.1, resolution 32, 16 frames,
  variantes 0/1/2) — `STEAM_REF_V0/V1/V2` com massa/centroide/energias/`density_noise` por frame,
  keyframes Bézier exatas; `SmokeConfig::steam_sim_frames` + `PyRandom` (MT19937) em `smoke.rs`.
- `atmos.rs`: `apply(&mut Frame, &Shot, &Haze, &Scene, &Project, &Maps)`.
- `grade.rs`: `filmic(f32)`, `grade(&mut [[f32;3]], w, h, &Grade, frame_index)`, `save_png(path, w,
  h, rgb, bits)`.
- `still.rs`: `StillOpts { width, spp, frame, haze, grade, bits }`, `Still { w, h, rgb }` (`save_png`),
  `render_still(&Project, root, &StillOpts, progress) -> Result<Still, String>`.
- `examples/still.rs`: `--project cena.tcidade --out saida.png [--width 1280] [--spp 16] [--frame 120]
  [--no-haze] [--no-grade] [--bits 16] [--maps DIR] [--progress]`.
- `project.rs` (do lead): `Project { format, version, name, shot, look, scene, meta }`, `Shot`,
  `Look`, `CameraKey`, `Sun`, `Sky`, `Sunmap`, `Haze`, `Grade`, `SceneEntry { name, generator,
  model, seed, location, rotation, scale, visible, params }`; `Project::{from_kit, apply_kit,
  save_kit}` para o par `shot.json`/`look.json` do kit.

## A ferramenta de construção de cidade na Engine do estúdio dev

Workspace da área **Engine** do estúdio dev (ao lado de *jogo 3d*, dentro do seletor
`engine | ide | techne eda`): `TECHNE_DEV_MODE=cidade` (ou a chave antiga `TECHNE_DEV_MODE=motor`),
`mode: "engine"` + `engine_workspace: "cidade"` no `dev.json`, ou `TECHNE_DEV_TAB=cidade`.

### Prévia 3D ao vivo (editor manual)

A aba **cena** tem três colunas em cartões: **cenário** (esquerda), **prévia 3D ao vivo**
(centro, dominante) e **inspetor** (direita). A prévia é um viewport 3D interativo de verdade,
renderizado em CPU pelo rasterizador rápido `cinematica/src/viewport.rs` numa thread de fundo:
ele projeta as malhas com cores de material, sombras do sol por shadow map ortográfico (depth
map adaptativo 1024²/768², PCF 3x3, bias por normal/profundidade, cache invalidado por
transformação/sol), luz hemisférica ambiente, céu analítico reaproveitado (`SkyModel`), névoa
aproximada pelo depth buffer e o grau de filme rápido (sem glow/grão). As transformações atuais
das entradas são aplicadas no quadro (sem remontar a cena) e o render devolve um buffer de ids
por pixel para picking exato (as sombras não alteram os ids). Não é o render final: a aba
**render** continua com o path tracer completo (`render_still` + froxels + grau de oito passos).

- A prévia aparece automaticamente ao abrir a cidade e **atualiza sozinha** depois de qualquer
  edição (adicionar/remover/esconder peça, arrastar, semente, params JSON, câmera, lente, sol,
  céu, névoa ou grau), com debounce natural pelo worker (só um quadro em voo; a cena só é
  remontada quando a estrutura/params mudam, nunca ao orbitar ou mover).
- **Câmera livre** (padrão, enquadrada na pose do shot): arrastar no vazio orbita; botão
  direito, botão do meio ou shift+arrastar no vazio move a vista; roda do mouse aproxima/afasta;
  `F` ou **enquadrar** enquadra a cena inteira; duplo clique numa peça enquadra a peça.
- **Câmera do shot**: o seletor `livre | câmera do shot` troca para a câmera das chaves no
  quadro atual. Nesse modo aparece a **barra de transporte** abaixo da imagem: tocar/pausar,
  parar (volta ao quadro 1), slider de quadros, contador `q N / total` e repetir (loop). O play
  avança a `shot.fps` e a cada quadro a câmera segue `Project::camera_at(frame)`. Começar a
  orbitar/zoom converte automaticamente para a câmera livre (e pausa o play). O menu **kit ▾**
  e o cabeçalho de *chaves de câmera* têm **usar camera.json…**: lê `source/matchmove/camera.json`
  do kit (cópia MIT em `cinematica/exemplos/kit/camera.json`), faz o fit polinomial grau 2 dos
  estados + helicopter float de `shot.py` e recria as chaves por quadro (e a lente), numa
  implementação em `cinematica/src/anim.rs` (também expõe `Timeline`, `ref_frame`, `pose_at`,
  `keys` e `CameraJson`).
- **Selecionar e mover**, como num editor de cidade: clique numa peça na prévia (picking pelo
  buffer de ids) ou na lista *cenário* para selecionar (a caixa 3D da peça é desenhada sobre a
  imagem); arrastar uma peça selecionada move a entrada no plano do chão (`z = location.z`;
  shift fixa em metros inteiros). Clique no vazio limpa a seleção.

O **inspetor** edita a peça selecionada: nome, semente, posição/rotação/escala (além do arrasto
na prévia), um resumo dos params atuais e o editor **parâmetros do gerador (JSON)** com
**aplicar parâmetros** (JSON inválido/não-objeto mostra o erro e não altera nada; vazio/`null`
→ `Value::Null` = padrão do gerador). Botões: **enquadrar**, **duplicar** (cópia deslocada +6 m
em X) e **remover**. Sem seleção, o inspetor mostra os atalhos do viewport e o resumo da última
construção.

O painel **cenário** lista as entradas (nome, gerador/modelo, semente e resumo curto; olho
liga/desliga, lixeira remove), com os botões **adicionar peça…** e **importar .tmodel…**.

### Abas e barra do projeto

**Layout (redesenho de UX, leis aplicadas):** a área **Engine** (Jogo 3D e Construção de cidade)
trabalha em tela inteira — o dock inferior de obras/cofre/notas/atalhos fica **oculto por
padrão** e só aparece pelo botão **painéis** (ou pelo menu de painéis do topo, que o reabre).
O seletor `engine | ide | techne eda` e o seletor `jogo 3d | construção de cidade` dividem a mesma linha.
Na Construção de cidade: barra do projeto enxuta (nome + estado de salvamento à esquerda; menus
`arquivo ▾` e `kit ▾` + um único botão primário **salvar** à direita); cartões laterais com
fundo próprio; tipografia 11–13 px (nada de parágrafos em 8–9 px); alvos de clique 28–32 px;
um primário por tela (salvar quando sujo, adicionar no diálogo, renderizar final na aba render,
enviar para obra no exportar); ações destrutivas afastadas e separadas no inspetor; ajustes
avançados recolhidos em *avançados* nas abas look/render; estados vazios explicam o próximo
passo; o inspetor sem seleção mostra o resumo da cena e os atalhos em tabela em vez de texto
corrido; o diálogo *adicionar peça* é centralizado, com cabeçalho, cancelar/fechar (Esc) e uma
única ação primária.

Barra do projeto: nome editável + `não salvo`/caminho curto; menu **arquivo ▾** (*novo
quarteirão*, *abrir cena…*, *salvar como…*, *importar .tmodel…*); menu **kit ▾** (exemplos
`.tcidade` do kit, presets `shot.json`+`look.json` de `cinematica/exemplos/kit/` ou
`TECHNE_CINE_KIT`, *aplicar shot+look do kit…*, *abrir projeto do kit (shot+look)…*, *exportar
shot+look do kit…*, *usar camera.json do kit…*); botão **salvar** (preenchido só quando há
mudanças). Aplicar um preset troca só câmera/sol/céu/névoa/grau preservando nome/cena; abrir
com mudanças não salvas mostra uma faixa de confirmação acima das abas (nunca descarta sozinho).
O menu **kit** pede o `shot.json` e usa o `look.json` irmão; sem o irmão, status de erro claro e
nada muda. *exportar shot+look do kit…* escolhe uma pasta e chama `Project::save_kit` (funciona
sem `.tcidade` salvo).

1. **cena** — descrita acima (cenário + prévia 3D + inspetor).
2. **câmera & luz** — à esquerda: lente, aspecto (proporções), quadros/fps, float, ease, chaves
   de câmera (`at`, posição, alvo, adicionar/remover), sol (elevação, direção da sombra, força,
   cor; botões *hora azul* e *dia do kit*), céu (força, saturação); à direita: a prévia 3D ao
   vivo (mudanças aparecem enquanto se arrasta).
3. **look** — à esquerda: névoa volumétrica (densidade, base, altura, início/fim do alcance,
   luz do sol/céu; *ajustes avançados da névoa* colapsáveis com floor/lo/y0/y1/x_clear/g/noise/
   célula) e grau de filme (exposição, contraste, saturação, vinheta; *ajustes avançados do
   grau* com pivô/shadow/high/burn/grão/glow/lift/black); à direita: a prévia 3D ao vivo (a
   prévia aproxima a névoa e aplica o grau rápido; o render final usa os oito passos completos).
4. **texturas** — *gerar mapas procedurais* (15 mapas em thread), miniaturas e *exportar PNGs*.
5. **render** — render final (path tracer): largura, spp, quadro, ligar/desligar névoa e grau;
   **render de teste** e **renderizar final** em thread de fundo com barra de progresso e imagem
   do último render; *salvar PNG 16-bit*. (O render final é lento em comparação com a prévia 3D;
   use a aba cena para editar.)
6. **exportar** — PNG 16-bit; `.tmodel` (abre no modo modelagem do visual); `.obj` (+ `.mtl`);
   mapas PNG; *abrir no modelagem*; projeto/obra e *enviar para obra*.

Variáveis de desenvolvimento da UI: `TECHNE_CINE_TAB` (`cena`, `camera`, `look`, `texturas`,
`render`, `exportar`), `TECHNE_CINE_OPEN` (`.tcidade` a abrir), `TECHNE_CINE_SELECT` (índice da
entrada a selecionar), `TECHNE_CINE_ADD=1` (abre o diálogo *adicionar peça*),
`TECHNE_CINE_SHOT=1` (abre na câmera do shot) e `TECHNE_CINE_FRAME=N` (quadro inicial).

### Honestidade sobre os ports e a prévia

`pessoas`, `veiculos`/`vehicles` e `traffic` são ports fiéis de `people.py`, `vehicles.py` e
`traffic.py`; os demais geradores de `assets/` e os exemplos `harbour`/`village` também foram
portados. Limitações conhecidas: a cena é estática (pessoas no quadro 120, tráfego no `frame`
pedido; sem steering/animação/motion blur em tempo real), as instâncias são assadas em malhas
(sem Geometry Nodes no runtime) e os atributos de cor por cópia (`c_out`, `c_in`, `c_bot`,
`c_shoe`, `c_hair`, `c_skin`, `c_acc`) não existem no `Mesh`/`Material` atuais. A prévia 3D é um
rascunho interativo (iluminação flat/sun-lit com sombras rasterizadas por shadow map, ambiente
hemisférico aproximado, sem GI/reflexos reais; névoa aproximada; grau rápido sem glow/grão) — a
fidelidade visual completa é do render final/Cycles-Rust. Animação de câmera (`camera.json`,
chaves, transporte/play) já roda; animação de objetos/instâncias (fans, tráfego por quadro,
steering), Cycles-Rust e Mantaflow-Rust (solver M1–M3 pronto, UI M5 pendente) continuam em
andamento (ver `CINEMATICA_PARIDADE.md`); não há pipeline de fumaça/steam/VDB no render ainda.

## Limpeza de `target/`

Os builds criam `target/` (Cargo). O agente **FAXINEIRO**, ao final, localiza e remove as pastas
`target/` e temporários de build gerados durante o trabalho, sem tocar em fontes, e reporta o que
removeu e quanto liberou. O dono aceita que um rebuild seja necessário depois.

## Estado (entrega desta rodada)

Tudo em Rust puro no crate `cinematica` + modo **motor** no estúdio dev
(`src/studios/dev/cine.rs`). `cargo test -p cinematica` → **164 passed, 2 ignored** + doctest;
`cargo check -p cinematica --all-targets` → ok. `cargo fmt -p cinematica -- --check` → ok.

| módulo | linhas | estado |
|---|---|---|
| `math.rs`, `project.rs` | 1248 | matrizes/RNG/ruído; `.tcidade` (shot/look/scene/`meta`) com defaults do kit e leitura/migração de `.tcena` antigo; `from_kit`/`apply_kit`/`save_kit` para `shot.json`/`look.json` |
| `mesh.rs` | 1463 | MB completo: bevel `_chamfer`, ibeam, angle, cyl, ring, tube `_round`, prism, quad, grid c/ deslocamento, stamp |
| `texture.rs` | 2169 | 15 mapas procedurais (1024²/512², streaks 512×1024); geração 1,0–1,6 s em release |
| `material.rs` | 2226 | materiais completos do kit + exemplos (337 nomes `@material`), `__const`, stub cinza; `shade` ~418 ns |
| `city.rs` | ~13,5 mil | `quarteirao` (port do example_block) + `cidade` (4×4) + 13 props de telhado + `pessoas` (port fiel de `people.py`: multidão/CAST/poses/acessórios/aves/papel sobre o plano de ruas) |
| `assets/*.rs` | — | módulos de assets portados fielmente (`backdrop`, `blockout`, `casters`, `kit_roof`, `harbour`, `mid`, `r1`, `r1_roof`, `r2`, `r2_roof`, `signs`, `street`, `tower`, `tower_roof`, `traffic`, `trees`, `triple`, `vehicles`, `village` em andamento); `assets::build(id, &params, seed)` |
| `io.rs` | 707 | importa `.tmodel` do modelagem (modificadores avaliados, Y-up→Z-up) e exporta `.tmodel` / `.obj`+`.mtl` |
| `render.rs` | 1551 | BVH SAH + ray tracer CPU (rayon), céu analítico dia/crepúsculo, Lambert+GGX-lite, SH L2, emissão, bump, AA |
| `atmos.rs` | 742 | névoa froxel (luz do sol por shadow rays, banco, grumos, fase, composição por `depth`) |
| `grade.rs` | 663 | grau de 8 passos fiel ao `comp.py` + PNG 16/8-bit |
| `still.rs` | 113 | cadeia mapas→cena→render→névoa→grau→PNG |

**Exemplos** (`cinematica/exemplos/`): `quarteirao.tcidade` (quarteirão inicial, dia — parecido com a
primeira foto do kit), `cidade.tcidade` (cidade 4×4 de dia), `cidade_hora_azul.tcidade` (a mesma cidade
no crepúsculo, sol a oeste, céu azul profundo), `cidade_viva.tcidade` (cidade 2×2 com praça, 100
pessoas e dois fluxos de veículos) e os presets reais do kit em `kit/harbour/` e `kit/village/`
(apenas `shot.json` + `look.json`, com atribuição MIT em `kit/LEIA-ME.md`). Prévias em
`previa_*.png` (1280×536, 16-bit, 32 spp; ~6–10 s cada em release). CLI:
`cargo run -p cinematica --release --example still -- --project cinematica/exemplos/cidade_hora_azul.tcidade --out saida.png --width 1280 --spp 32`.

**Limites conhecidos (honestos):** o céu é analítico (aproxima o Nishita da Blender; não há
nuvens), ambiente por SH L2 (ganho 1,9 no crepúsculo), sem refração/inter-reflexão (vidros são
opacos com emissão/quartos por célula, sem `pane`/parallax/tilt), bump em passo de 3 cm, névoa em
grade fixa 384, `.tmodel` não guarda UV, props de telhado sem rotores animados, `avenida` só
alarga o vão central; o app não foi aberto graficamente (checks/testes + CLI exercitaram a engine).


## Cinema studio unificado (fora do crate `cinematica`)

O estúdio **cinema** do app agora cobre também animação 3D, animação 2D quadro
a quadro e edição NLE, reaproveitando os motores existentes:

- **motor de chaves**: `core/src/anim.rs` é o único lugar das curvas (linear,
  suave, constante e Bézier com alças `x1,y1,x2,y2`); `model/anim.rs` reexporta
  para o `.tmodel`, e `anim3d` usa `Track<T>`/`AnimTrack` no palco 3D.
- **3D**: `core/src/anim3d.rs` carrega `.tmodel`/`.glb`/`.gltf`/OBJ, importa
  animações de transform e de pesos, **skins/armature** (`JOINTS_0`/`WEIGHTS_0`
  + inverse bind) e **shape keys** (morph targets), mantém trilhas de objeto,
  câmera, luz, ossos e pesos, actions selecionáveis, e renderiza com o
  rasterizador do `model` (`StageRenderer`) aplicando skinning CPU e morphs.
  O crate `cinematica` (construção de cidade em CPU, `.tcidade`, `still`) continua
  independente: o palco 3D do cinema **não** lê `.tcidade` hoje; a ponte é
  exportar `.tmodel`/`.obj` do gerador ou usar o modelo direto no visual.
- **2D**: `core/src/anim2d.rs` lê `.storyboard`, `.clip`, PSD/PSB e imagens
  como folha de exposição (holds, loop A/B, papéis de camada, onion/light
  table), renderiza com o compositor do `board` e exporta sequência PNG, GIF
  e MP4; fontes importadas podem virar `.storyboard` editável.
- **NLE/cor**: `core/src/nle.rs` e `core/src/color.rs` montam a linha do tempo
  unificada (motion + 3D + 2D + vídeo + áudio + títulos), fazem corte/trim/
  ripple/velocidade/transições, cor/curvas (editor gráfico master/R/G/B)/LUT
  `.cube`, mixagem de áudio pelo decoder do DAW (inclusive som de clipes de
  vídeo), cache de quadros da timeline e export MP4 configurável
  (h264/h265/vp9/mpeg4) pela fila persistente com retomada.
- **formato**: `.tcinema` v2 (`techne.tcinema/2`) no pacote `.t*`; ver
  [FORMATOS.md](FORMATOS.md), [ESTUDIOS.md](ESTUDIOS.md) e
  `evidencia/cinema-paridade.md` para provas e lacunas.
