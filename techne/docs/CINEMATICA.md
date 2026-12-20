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
| `templates/shot.json`, `templates/look.json`, `templates/shot.py` | `project.rs` (lead), `render.rs: sky/Camera` |
| `templates/assets/example_block.py`, `assets/kit_roof.py` | `city.rs` (`quarteirao` + gerador `cidade`) |
| `pipeline/atmos.py` (névoa froxel) | `atmos.rs` |
| `pipeline/comp.py` (grau de 8 passos, PNG) | `grade.rs` |
| `render_pass.py` (Cycles: beauty + sunmap) | `render.rs` (renderizador próprio) |
| `look_test.sh` / README do harbour (cadeia do still) | `still.rs`, `examples/still.rs` |

Caminhos: skill em `/Users/omena/.config/opencode/skills/cinematic-blender-shots/` (docs em
`docs/`, código em `library/`). Estudo de Londres (só referência, **não** vai para o repositório):
`/Users/omena/Documents/Projeto Padrão/cinematic-london/`.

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
- `project.rs` (do lead): `Project { format, version, name, shot, look, scene }`, `Shot`, `Look`,
  `CameraKey`, `Sun`, `Sky`, `Sunmap`, `Haze`, `Grade`, `SceneEntry { name, generator, model,
  seed, location, rotation, scale, visible, params }`.

## O modo "motor" no estúdio dev (ESTÚDIO)

Novo modo no seletor do estúdio dev (ao lado de jogo / código / placa), chave `motor`
(`TECHNE_DEV_MODE=motor`), rótulo **motor**. Abas:

1. **cena** — projeto aberto/salvo em `<cofre>/Dev/cenas/<slug>.tcena`; botões: *novo quarteirão*
   (exemplo do kit), *gerar cidade* (colunas, filas, andares mín/máx, semente), *importar do
   modelagem (.tmodel)…*, *abrir…*, *salvar*; lista de entradas da cena (nome, gerador/modelo,
   visível, remover, posição/rotação/escala).
2. **câmera & luz** — lente, posição/alvo da câmera, elevação/direção/força/cor do sol, força e
   saturação do céu, aspecto.
3. **look** — névoa (dens, hs, floor, lo, y0, y1, near, far, g, noise, sun, sky) e grau (exposure,
   contrast, pivot, sat, shadow, high, vig, glow, grain, lift, burn).
4. **texturas** — *gerar mapas procedurais* (15 mapas em thread), miniaturas, *exportar PNGs*.
5. **render** — largura, spp, frame; *prévia* (rápida) e *renderizar final* em thread de fundo
   com barra de progresso; imagem de prévia na aba; *salvar PNG 16-bit*.
6. **exportar** — PNG 16-bit; `.tmodel` (para abrir no modo modelagem do visual); `.obj` (+ `.mtl`);
   mapas PNG; *abrir no modelagem* (se simples de integrar pelo `App`).

Os frutos do motor precisam circular para os outros estúdios (jogos, filmes, artes 2D): PNGs e
mapas vão para a mídia do cofre (aparecem no cinema/visual), `.tmodel`/`.obj` vão para
`Modelos/` (modelagem e jogo), e o `.tcena` fica em `Dev/cenas/`. Reutilize o que o estúdio dev
já tem (chrome, palette, rfd, mpsc, botão de obra) em vez de inventar.

## Limpeza de `target/`

Os builds criam `target/` (Cargo). O agente **FAXINEIRO**, ao final, localiza e remove as pastas
`target/` e temporários de build gerados durante o trabalho, sem tocar em fontes, e reporta o que
removeu e quanto liberou. O dono aceita que um rebuild seja necessário depois.

## Estado (entrega desta rodada)

Tudo em Rust puro no crate `cinematica` (≈ 12,5 mil linhas) + modo **motor** no estúdio dev
(`src/studios/dev/cine.rs`, ≈ 2,3 mil linhas). `cargo test -p cinematica` → **57 ok, 0 falhas**
(2 benchmarks ignorados) + doctest; `cargo check -p techne` → ok.

| módulo | linhas | estado |
|---|---|---|
| `math.rs`, `project.rs` | 700 | matrizes/RNG/ruído; `.tcena` (shot/look/scene) com defaults do kit |
| `mesh.rs` | 908 | MB completo: bevel `_chamfer`, ibeam, angle, cyl, ring, tube `_round`, prism, quad, grid c/ deslocamento, stamp |
| `texture.rs` | 1851 | 15 mapas procedurais (1024²/512², streaks 512×1024); geração 1,0–1,6 s em release |
| `material.rs` | 1255 | 62 materiais (49 base + 13 `kit_*`), `__const`, stub cinza; `shade` ~418 ns |
| `city.rs` | 2242 | `quarteirao` (port do example_block, 844,9 mil tris) + gerador `cidade` (4×4 → ~838,6 mil tris) + 13 props de telhado |
| `io.rs` | 539 | importa `.tmodel` do modelagem (modificadores avaliados, Y-up→Z-up) e exporta `.tmodel` / `.obj`+`.mtl` |
| `render.rs` | 1221 | BVH SAH + ray tracer CPU (rayon), céu analítico dia/crepúsculo, Lambert+GGX-lite, SH L2, emissão, bump, AA |
| `atmos.rs` | 605 | névoa froxel (luz do sol por shadow rays, banco, grumos, fase, composição por `depth`) |
| `grade.rs` | 554 | grau de 8 passos fiel ao `comp.py` + PNG 16/8-bit |
| `still.rs` | 75 | cadeia mapas→cena→render→névoa→grau→PNG |

**Exemplos** (`cinematica/exemplos/`): `quarteirao.tcena` (quarteirão inicial, dia — parecido com a
primeira foto do kit), `cidade.tcena` (cidade 4×4 de dia), `cidade_hora_azul.tcena` (a mesma cidade
no crepúsculo, sol a oeste, céu azul profundo). Prévias em `previa_*.png` (1280×536, 16-bit,
32 spp; ~6–10 s cada em release). CLI:
`cargo run -p cinematica --release --example still -- --project cinematica/exemplos/cidade_hora_azul.tcena --out saida.png --width 1280 --spp 32`.

**Limites conhecidos (honestos):** o céu é analítico (aproxima o Nishita da Blender; não há
nuvens), ambiente por SH L2 (ganho 1,9 no crepúsculo), sem refração/inter-reflexão (vidros são
opacos com emissão/quartos por célula, sem `pane`/parallax/tilt), bump em passo de 3 cm, névoa em
grade fixa 384, `.tmodel` não guarda UV, props de telhado sem rotores animados, `avenida` só
alarga o vão central; o app não foi aberto graficamente (checks/testes + CLI exercitaram a engine).
