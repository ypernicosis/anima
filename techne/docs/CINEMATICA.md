# Cinemática — a engine de cidade cinemática no estúdio dev

Port nativo em **Rust** (CPU, sem Blender, sem Python em tempo de execução) do kit
**cinematic-blender-shots** — o repositório que o dono mandou. O objetivo é que ele mesmo crie
uma cidade cinemática pelo estúdio **dev**, importe modelos do modo **modelagem** do estúdio
**visual**, renderize, exporte, e use o que criou em **jogos, filmes e artes 2D**.

- Crate novo: `cinematica/` (membro do workspace, dependência do app `techne`).
- Documento de projeto: **`.tcena`** (JSON, `format: "techne.tcena"`): `shot` (câmera, sol, céu),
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
| `examples/harbour/**`, `examples/village/**` | `assets/harbour*.rs`, `assets/village.rs` (em andamento), presets `shot`/`look` em `cinematica/exemplos/kit/` |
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
salvar quando vazio; `.tcena` antigos sem `meta` continuam carregando). As funções em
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
- `Project::load`/`save` continuam lendo/gravando `.tcena` (com ou sem `meta`).

Presets reais em `cinematica/exemplos/kit/harbour/` e `cinematica/exemplos/kit/village/`, e um
exemplo novo `cinematica/exemplos/cidade_viva.tcena` combinando `cidade` + `pessoas` + `veiculos`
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
| `trees` | `trees.py` | `trees`/`hedges` (bool, padrão true) |
| `triple` | `triple.py` | — |
| `veiculos`/`vehicles` | `vehicles.py` | faixas legadas (`quantidade`, `comprimento`, `faixas`, `largura_faixa`) ou `kind` único (`kind`/`tipo`, `variant`, `x`/`y`/`z`/`rot`/`escala`) ou `preview` |
| `village` | `examples/village` | port em andamento (módulo já listado na UI) |

### UI: *adicionar gerador → módulos do kit*

Na aba **cena**, o segmento *módulos do kit* (ao lado de cidade/quarteirão/pessoas/veículos)
tem um `ComboBox` com todos os ids acima (nome amigável + descrição curta), campo de semente
(padrão 7), campo opcional de **params JSON** (TextEdit multilinha; objeto JSON) e o botão
*adicionar módulo*. O JSON é validado sem panic: vazio/`null` → `Value::Null` (padrão do
módulo); inválido ou não-objeto → `Value::Null` + aviso claro no status (a entrada entra com
params vazios). Exemplos:

- kit_roof: `{"kind":"tank_wood"}` (caixa-d'água de cedro) ou `{"all":true}` (prancha de preview);
- harbour: `{"module":"cranes"}` (só gruas) ou `{"modules":["ship","quay"]}`; `{"greybox":true}` inclui greybox;
- traffic: `{"frame":120,"quantidade":8,"estacionados":true}`;
- street: `{"furnish":false}`.

Cada adição cria `SceneEntry { name: id, generator: Some(id), model: None, seed,
location: [0,0,0], rotation: [0,0,0], scale: [1,1,1], visible: true, params }`, marca o projeto
como não salvo e a construção como pendente; o status confirma o módulo (ou o aviso de JSON).
Na lista de cenário, cada módulo mostra resumo de `kind`/`módulo`/`módulos`/`quadro` e dos
demais params (ou “params padrão do módulo”); posição, rotação e escala continuam editáveis
como nas demais entradas, e o olho liga/desliga.

O card **veículos** mantém os campos quantidade/comprimento/faixas/largura da faixa e o
gerador `veiculos` agora aponta para o port fiel `assets/vehicles.rs` via `scene.rs`; o módulo
**tráfego** (`traffic`) acrescenta os veículos de `traffic.py` no quadro escolhido (snapshot
animado/estático, incluindo estacionados). O card **pessoas** segue o port fiel de `city.rs`.

**Honestidade sobre os ports:** `pessoas` é port fiel da geometria, poses, acessórios, zonas,
regras de colocação e materiais de `people.py`/`mats/people.py`; `veiculos` é o port fiel de
`vehicles.py` e `traffic` o snapshot fiel de `traffic.py` por quadro. Limitações conhecidas: a
cena é estática (snapshots de quadro — pessoas no quadro 120, tráfego no `frame` pedido —, sem
steering/animação/motion blur em tempo real), as instâncias são assadas em malhas (sem
Geometry Nodes/instancing no runtime) e os atributos de cor por cópia (`c_out`, `c_in`,
`c_bot`, `c_shoe`, `c_hair`, `c_skin`, `c_acc`) não existem no `Mesh`/`Material` atuais — os
materiais usam os nomes originais `ppl_*`/`vehicle_*` e o `rnd` por face/objeto. `village`
completo, animação por quadro/`camera.json`, Cycles-Rust e Mantaflow-Rust continuam pendentes
(ver `CINEMATICA_PARIDADE.md`); não há pipeline de fumaça/steam/VDB (`.vdb`) ainda.

## Donos (um dono por arquivo; ninguém edita arquivo de outro)

| artista | arquivos | tarefa |
|---|---|---|
| **lead** | `cinematica/src/{lib,math,project}.rs`, `cinematica/Cargo.toml`, `docs/CINEMATICA.md`, `Cargo.toml` da raiz | esqueleto, contratos, integração, revisão |
| **GEOMETRIA** | `cinematica/src/{mesh,scene,city,io}.rs` | MB completo, cena, kit da cidade, importa/exporta `.tmodel` e `.obj` |
| **SUPERFÍCIES** | `cinematica/src/{texture,material}.rs` | 15 mapas procedurais, 49 + 13 materiais procedurais |
| **IMAGEM** | `cinematica/src/{render,atmos,grade,still}.rs` | renderizador BVH em CPU, céu analítico, névoa, grau, still |
| **ESTÚDIO** | `src/studios/dev/cine.rs` (novo), edições mínimas em `src/studios/dev.rs`, `cinematica/examples/*.rs` | modo **motor** no estúdio dev (UI, threads), CLI, exemplos `.tcena` |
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
   `/Users/omena/Documents/Projeto Padrão/techne`. Builds podem demorar (o `target/` é grande): use
   timeout generoso; não rode `cargo` dentro de outro `cargo`.
7. **Testes** ficam dentro dos seus próprios módulos (`#[cfg(test)] mod tests`), sem criar arquivos
   em `tests/` de outros.
8. **Orçamento:** gerar a cidade exemplo + mapas + render de prévia (960 px, 8 spp) em release
   deve ficar em segundos a poucos minutos; cidade ≤ ~900 mil triângulos únicos; build da cena < 5 s.
9. **Relatório final** (≤ 200 palavras): o que implementou, resultados de `cargo check/test`,
   o que ficou de fora ou simplificado, honestamente.

## Contratos (mantenha as assinaturas; pode acrescentar coisas)

- `mesh.rs`: `Builder::{new, rnd, add, boxm, boxx, cbox, beam, quad, grid, build}`, `Mesh { verts,
  faces, slots }`, `Face { v, uv, mat, rnd, smooth }`, `Part { name, mesh, rnd }`, `box_uv`.
  Acréscimos esperados: `ibeam`, `angle`, `cyl`, `ring`, `tube`, `prism`, `grid` com `fn` de
  deslocamento, `stamp(&Mesh, &[Mat4])`.
- `scene.rs`: `build(&Project, root: &Path, progress) -> Scene`; `Scene { objects, errors }`;
  `Object { name, mesh: Arc<Mesh>, matrix, obj_rnd }`. Cada `Part` de um gerador/importação é um
  `Object` com a matriz da entrada (`trs(location, rotation, scale)`).
- `io.rs`: `import_tmodel(path, seed) -> Result<Vec<Part>, String>`,
  `export_tmodel(&Scene, path) -> Result<(), String>`, `export_obj(&Scene, path) -> Result<(), String>`,
  `yup_to_zup/zup_to_yup`.
- `texture.rs`: `NAMES`, `tile(name)`, `Map { w, h, px }` com `sample(u,v)` e `write_png(path)`,
  `Maps { generate(), get(name), lookup(name, p, tile_m, aspect, shift, rot), write_pngs(dir) }`.
- `material.rs`: `ShadeCtx { uv, pos, normal, rnd, obj_rnd, flat, maps }`, `Shade { col, rough,
  metal, emit, emit_s, bump, bump_s, spec }`, `shade(name, &ShadeCtx) -> Shade`, `has(name)`,
  `names()`, `BUILTIN`. Nomes `__const:r,g,b` (cor constante vinda de `.tmodel` sem material do kit)
  são entendidos por `shade`. Material desconhecido → stub cinza determinístico.
- `render.rs`: `Camera { loc, fwd, right, up, lens, aspect }` (`from_pose`, `from_shot`, `ray`),
  `sky(dir, &Shot) -> [f32;3]` (radiância HDR analítica), `Frame { w, h, rgb, depth, cam, frame }`,
  `render(&Scene, &Shot, &Project, &Maps, frame, width, spp, progress) -> Frame`.
- `atmos.rs`: `apply(&mut Frame, &Shot, &Haze, &Scene, &Project, &Maps)`.
- `grade.rs`: `filmic(f32)`, `grade(&mut [[f32;3]], w, h, &Grade, frame_index)`, `save_png(path, w,
  h, rgb, bits)`.
- `still.rs`: `StillOpts { width, spp, frame, haze, grade, bits }`, `Still { w, h, rgb }` (`save_png`),
  `render_still(&Project, root, &StillOpts, progress) -> Result<Still, String>`.
- `examples/still.rs`: `--project cena.tcena --out saida.png [--width 1280] [--spp 16] [--frame 120]
  [--no-haze] [--no-grade] [--bits 16] [--maps DIR] [--progress]`.
- `project.rs` (do lead): `Project { format, version, name, shot, look, scene, meta }`, `Shot`,
  `Look`, `CameraKey`, `Sun`, `Sky`, `Sunmap`, `Haze`, `Grade`, `SceneEntry { name, generator,
  model, seed, location, rotation, scale, visible, params }`; `Project::{from_kit, apply_kit,
  save_kit}` para o par `shot.json`/`look.json` do kit.

## O workspace "cidade cinemática" na Engine do estúdio dev (ESTÚDIO)

Workspace da área **Engine** do estúdio dev (ao lado de *jogo 3d*, dentro do
seletor `engine | ide | pcb`): `TECHNE_DEV_MODE=cidade` (ou a chave antiga
`TECHNE_DEV_MODE=motor`, também traduzida), ou `mode: "engine"` +
`engine_workspace: "cidade"` no `dev.json`. Abas:

1. **cena** — projeto aberto/salvo em `<cofre>/Dev/cenas/<slug>.tcena`; barra do projeto com
   *novo quarteirão* (exemplo do kit), *abrir…*, *salvar*, *salvar como…* e o menu **kit**
   (`icons::GLOBE`): *aplicar shot+look do kit…*, *abrir projeto do kit (shot+look)…* e
   *exportar shot+look do kit…*; painel esquerdo com as cenas do cofre, os exemplos
   (`cidade`, `cidade_hora_azul`, `cidade_viva`, `quarteirao`) e os **presets do repo da skill**
   (`harbour — amanhecer`, `village — crepúsculo`, achados em `cinematica/exemplos/kit/` ou
   `TECHNE_CINE_KIT`); painel direito *adicionar gerador* com o seletor segmentado
   `cidade | quarteirão | pessoas | veículos | módulos do kit`:
   - `cidade` (colunas, filas, lado do quarteirão, rua, andares mín/máx, altura do andar, recuo,
     avenida, semente, praça) e `quarteirão` (semente) como antes;
   - `pessoas` (quantidade 1..=400, área x/y em m, semente 11+): cria uma entrada com gerador
     `pessoas` e params `{quantidade, area_x, area_y}` (o seed vai em `SceneEntry.seed`) — na
     nova implementação `quantidade` limita o número de pessoas e `area_x/area_y` recortam a
     janela do plano de ruas em torno da origem; sem params o gerador reproduz a multidão
     completa do script `people.py`;
   - `veículos` (quantidade 1..=80, comprimento em x, faixas 1..=6, largura da faixa, semente
     12+): cria entrada com gerador `veiculos` (port fiel `assets/vehicles.rs` via `scene.rs`)
     e params `{quantidade, comprimento, faixas, largura_faixa}`; os veículos ficam em z=0 em
     torno da origem e as pessoas seguem o `ground_z` do plano (use posição/rotação da entrada
     na lista de cenário para encaixar na cidade), marcam o projeto como não salvo e a
     construção como pendente;
   - `módulos do kit`: `ComboBox` com nome amigável + descrição de cada gerador de assets
     (`backdrop`, `blockout`, `casters`, `kit_roof`, `harbour`, `mid`, `r1`, `r1_roof`, `r2`,
     `r2_roof`, `signs`, `street`, `tower`, `tower_roof`, `traffic`, `veiculos`, `trees`,
     `triple`, `village`), campo de semente (padrão 7), campo opcional de **params JSON**
     (vazio/`null`/inválido → `Value::Null`, com aviso claro no status ou validação ao vivo; sem
     panic) e botão *adicionar módulo* — cria a entrada com `generator: Some(id)`, `seed` e
     `params`, e o resumo na lista mostra `kind`/`módulo`/`quadro`/demais params; exemplos
     `{"kind":"tank_wood"}` (kit_roof), `{"module":"cranes"}` (harbour) e
     `{"frame":120,"quantidade":8}` (traffic);
   lista de entradas da cena (nome, gerador/modelo, visível, semente, resumo dos params, remover,
   posição/rotação/escala editáveis), *importar do modelagem (.tmodel)…* e *construir cena*.
2. **câmera & luz** — lente, posição/alvo da câmera, elevação/direção/força/cor do sol, força e
   saturação do céu, aspecto.
3. **look** — névoa (dens, hs, floor, lo, y0, y1, near, far, g, noise, sun, sky) e grau (exposure,
   contrast, pivot, sat, shadow, high, vig, glow, grain, lift, burn).
4. **texturas** — *gerar mapas procedurais* (15 mapas em thread), miniaturas, *exportar PNGs*.
5. **render** — largura, spp, frame; *prévia* (rápida) e *renderizar final* em thread de fundo
   com barra de progresso; imagem de prévia na aba; *salvar PNG 16-bit*.
6. **exportar** — PNG 16-bit; `.tmodel` (para abrir no modo modelagem do visual); `.obj` (+ `.mtl`);
   mapas PNG; *abrir no modelagem* (se simples de integrar pelo `App`).

**Uso da UI do kit e geradores novos:** clicar num preset da lista esquerda chama
`Project::apply_kit` e troca só câmera/sol/céu/névoa/grau, preservando nome, cena e entradas
(fica *não salvo* e os renders antigos são limpos; status `shot+look do kit '<nome>' aplicados;
cena preservada`; o botão *construir cena* não é necessário porque a geometria não mudou). O menu
**kit** da barra do projeto:
- *aplicar shot+look do kit…* pede um `shot.json` e usa o `look.json` irmão (mesma pasta); sem o
  irmão, status de erro claro e nada muda;
- *abrir projeto do kit (shot+look)…* pede `shot.json` + `look.json` irmão, chama
  `Project::from_kit` e abre um projeto novo em memória (`dirty`, sem `.tcena` salvo), com o nome
  da pasta do preset (`harbour`, `village`), cena vazia e os extras preservados em `meta["kit"]`;
  se houver edições não salvas, pede confirmação na lista à esquerda antes de descartar;
- *exportar shot+look do kit…* escolhe uma pasta e chama `Project::save_kit`, gravando
  `shot.json` + `look.json` do projeto atual (funciona sem o `.tcena` salvo; nada é escrito fora
  da pasta escolhida; status mostra os dois caminhos ou o erro).

Os cards `pessoas` e `veículos` criam entradas com os params em português (`quantidade`,
`area_x`, `area_y` / `quantidade`, `comprimento`, `faixas`, `largura_faixa`) e o painel
**módulos do kit** cria qualquer gerador de `assets` com a semente e os params JSON validados
(`add_module`/`add_selected_module` em `CineState`); o card de veículos e o módulo `traffic`
usam os ports fiéis (`vehicles.py`/`traffic.py`). Cada adição avança a semente dos cards em 1
(como o quarteirão) e o resumo na lista de cenário mostra quantidade, área/faixas, `kind`,
`módulo` ou `quadro`, além de o fato de as pessoas seguirem o relevo do plano (`ground_z`) e os
veículos ficarem em z=0. O exemplo `cidade_viva.tcena` já traz os geradores de pessoas e dois
fluxos de veículos.

Os frutos do motor precisam circular para os outros estúdios (jogos, filmes, artes 2D): PNGs e
mapas vão para a mídia do cofre (aparecem no cinema/visual), `.tmodel`/`.obj` vão para
`Modelos/` (modelagem e jogo), e o `.tcena` fica em `Dev/cenas/`. Reutilize o que o estúdio dev
já tem (chrome, palette, rfd, mpsc, botão de obra) em vez de inventar.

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
| `math.rs`, `project.rs` | 1248 | matrizes/RNG/ruído; `.tcena` (shot/look/scene/`meta`) com defaults do kit; `from_kit`/`apply_kit`/`save_kit` para `shot.json`/`look.json` |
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

**Exemplos** (`cinematica/exemplos/`): `quarteirao.tcena` (quarteirão inicial, dia — parecido com a
primeira foto do kit), `cidade.tcena` (cidade 4×4 de dia), `cidade_hora_azul.tcena` (a mesma cidade
no crepúsculo, sol a oeste, céu azul profundo), `cidade_viva.tcena` (cidade 2×2 com praça, 100
pessoas e dois fluxos de veículos) e os presets reais do kit em `kit/harbour/` e `kit/village/`
(apenas `shot.json` + `look.json`, com atribuição MIT em `kit/LEIA-ME.md`). Prévias em
`previa_*.png` (1280×536, 16-bit, 32 spp; ~6–10 s cada em release). CLI:
`cargo run -p cinematica --release --example still -- --project cinematica/exemplos/cidade_hora_azul.tcena --out saida.png --width 1280 --spp 32`.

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
  animações de transform do glTF como actions, mantém trilhas de objeto,
  câmera e luz, e renderiza com o rasterizador do `model` (`StageRenderer`).
  O crate `cinematica` (cidade cinemática em CPU, `.tcena`, `still`) continua
  independente: o palco 3D do cinema **não** lê `.tcena` hoje; a ponte é
  exportar `.tmodel`/`.obj` do gerador ou usar o modelo direto no visual.
- **2D**: `core/src/anim2d.rs` lê `.storyboard`, `.clip`, PSD/PSB e imagens
  como folha de exposição (holds, loop A/B, papéis de camada, onion/light
  table) e renderiza com o compositor do `board`.
- **NLE/cor**: `core/src/nle.rs` e `core/src/color.rs` montam a linha do tempo
  unificada (motion + 3D + 2D + vídeo + áudio + títulos), fazem corte/trim/
  ripple/velocidade/transições, cor/curvas/LUT `.cube`, mixagem de áudio pelo
  decoder do DAW e export MP4 configurável pela fila persistente.
- **formato**: `.tcinema` v2 (`techne.tcinema/2`) no pacote `.t*`; ver
  [FORMATOS.md](FORMATOS.md), [ESTUDIOS.md](ESTUDIOS.md) e
  `evidencia/cinema-paridade.md` para provas e lacunas.
