# Lady of Steel × Anima — inventário Godot e piloto

> Leitura em 24/12/2026, somente leitura em `/Users/omena/Documents/Lady of Steel` (não é repositório git).
> `$LOS = /Users/omena/Documents/Lady of Steel` · `$ANIMA = /Users/omena/anima`.
> Nenhum arquivo do projeto Godot foi alterado. Os testes desta pesquisa rodaram em cópia temporária descartada.

## 0. Achados que decidem o piloto

| # | fato verificado | consequência |
|---|---|---|
| 1 | `project.godot` aponta `run/main_scene="res://main.tscn"`, mas a cena da ilha é `scenes/themyscira/ferradura.tscn` (aberta por `Abrir Ferradura.command` e pelo README). `main.gd` não carrega `ferradura.tscn`. | São duas cenas independentes: `main` é o demo antigo de névoa/Andrômeda; `ferradura` é o mundo P02+C05. |
| 2 | Todos os `.tscn` do jogo (fora o painel do addon) têm **6 linhas, 1 nó raiz e 1 script**. Nenhum tem filho, `sub_resource` ou instância. | Abrir `ferradura.tscn` no editor/importador mostra só `Node3D` + script. O mundo só existe depois de executar GDScript. |
| 3 | O mundo é majoritariamente **gerado em tempo de execução** por ~16 mil linhas de GDScript, mas usa dados estáticos (JSON, grades float32, 83 GLB/8 glTF, 15 shaders, 28 `.res`). Não é “só procedural” nem “dados de cena”. | “Abrir e renderizar o jogo” em Rust exige runtime Godot/GDScript ou snapshot assado; preservar estrutura é viável e barato. |
| 4 | No snapshot desta leitura (24/12/2026) apareceram no working tree, ainda **untracked** e não declarados em `techne/motor/src/mod.rs`: `project.rs` (`.tanima`, `anima.projeto`), `cena.rs` (`.tcena`, `anima.cena`) e `material.rs` (`.tmat`, `anima.material`). | O piloto deve mirar esses schemas, mas revalidar integração/compilação/testes: eles podem mudar por outro agente. |
| 5 | Existe colisão de extensão `.tcena`: cinema usa `techne.tcena` (`techne/cinematica/src/project.rs`); a engine 3D nova usa `anima.cena` (`techne/motor/src/cena.rs`). | Roteamento **nunca** pode ser só por extensão; inspecionar `format` e o contexto. |
| 6 | O addon `godot_mcp` é ativado no `project.godot`, é `@tool EditorPlugin` e abre `TCPServer` na porta 9080. Jogo/testes não o usam. Removendo `[editor_plugins]` do `project.godot` da cópia, import limpo + `teste_core.gd` passaram (`CORE OK — 42 verificações`). | Excluir/desativar o addon no piloto e em exportações; evita porta aberta, ruído e dependência desnecessária. |

## 1. Inventário do projeto Godot

Raiz: `/Users/omena/Documents/Lady of Steel/godot` (`project.godot` em `$LOS/godot/project.godot`).

### 1.1 `project.godot` e contagens

- `config_version=5`; `config/features=PackedStringArray("4.7", "Forward Plus")`; `run/main_scene="res://main.tscn"`; `window/size/viewport 1280×720`; `msaa_3d=2`; `volumetric_fog/volume_size=64`, `volume_depth=64`; `[dotnet] project/assembly_name="Lady of Steel — Godot"`; **sem `[autoload]`**, sem `[input]`; `[editor_plugins] enabled=PackedStringArray("res://addons/godot_mcp/plugin.cfg")`. Godot instalado: `4.7.stable.mono.official.5b4e0cb0f`.
- Fora de `.godot`: **1.594 arquivos, ~335 MB** (inclui 27 `.orig` de backup em `scenes/themyscira/testes/_backup_otim` e capturas). `.godot` local: ~398 MB; import limpo em temp gerou ~367 MB.

| tipo | qtd. | MB aprox. | observação |
|---|---:|---:|---|
| `.gd` | 36 | 0,80 | 21.206 linhas: 13 produção (16.002), 9 testes (2.797), 14 addon (2.407) |
| `.tscn` | 10 | <0,01 | 9 do jogo (shells) + 1 painel do addon (20 nós) |
| `.gdshader` | 15 | 0,07 | 12 `spatial`, 2 `canvas_item`, 1 `fog`; há ainda 1 shader embutido em `estacoes_geo.gd` |
| `.tres` | 0 | — | materiais são criados em GDScript; os `.res` existentes são malhas derivadas |
| `.res` | 28 | 0,98 | binários `RSCC` (comprimidos), todos `scenes/themyscira/ferradura/natureza_*.res` |
| `.glb` | 83 | 28,62 | ver 1.4 |
| `.gltf` | 8 | 0,08 | `assets/nature/`; acompanhados de 8 `.bin` (47,7 MB) |
| `.png` | 257 | 160,78 | 61 em `assets/` (7,41 MB); 196 capturas/testes/raiz (153,37 MB) |
| `.jpg` | 350 | 80,76 | texturas PBR/PSX em `assets/` |
| `.hdr` | 2 | 11,62 | `assets/psx/sky/DAYSKY.hdr`, `PSX_NIGHTSKY.hdr` |
| `.bin` | 10 | 49,57 | 2 grades P02 (`terreno_p02.bin`, `mar_dist_p02.bin`, 933.156 B cada) + 8 buffers glTF |
| `.import` | 642 | 0,68 | remaps para `.godot/imported` (1.496 arquivos, ~394 MiB no cache local) |
| `.json` | 41 | 0,45 | layout P02, catálogo grego, `plano-v001.json`, saídas de benchmark etc. |
| `.orig` | 27 | 0,35 | backup antigo em `scenes/themyscira/testes/_backup_otim/`, não carregado em runtime |

### 1.2 Cenas `.tscn`

Caminhos relativos a `godot/`. Nenhuma cena do jogo tem `sub_resource` nem instância; a única `ext_resource` é o próprio script.

| cena | linhas | nós | ext/sub/inst | raiz → script |
|---|---:|---:|---|---|
| `main.tscn` | 6 | 1 | 1/0/0 | `Node3D` `Main` → `res://main.gd` |
| `scenes/themyscira/base.tscn` | 6 | 1 | 1/0/0 | `Node3D` `ThemysciraBase` → `res://scenes/themyscira/base.gd` |
| `scenes/themyscira/ferradura.tscn` | 6 | 1 | 1/0/0 | `Node3D` `ThemysciraFerradura` → `res://scenes/themyscira/ferradura.gd` |
| `scenes/themyscira/testes/teste_{atmosfera,estacoes,natureza,texturas,vegetacao}.tscn` | 6 cada | 1 cada | 1/0/0 | `Node3D` → `teste_*.gd` |
| `scenes/themyscira/testes/teste_benchmark.tscn` | 6 | 1 | 1/0/0 | `Node` → `teste_benchmark.gd` |
| `addons/godot_mcp/ui/mcp_panel.tscn` | 96 | 20 | 1/0/0 | `Control` → `mcp_panel.gd`; filhos `VBoxContainer`, `HBoxContainer`, `HSeparator`, `Label`, `SpinBox`, `Button`, `TextEdit` |

### 1.3 Scripts `.gd` de produção (13 arquivos, 16.002 linhas)

Caminhos relativos a `godot/`.

| script | linhas | papel e dependências principais |
|---|---:|---|
| `main.gd` | 1.124 | Demo isolado antigo: terreno sintético 128 m (40×40 células de 3,2 m), 34 rochas, caminho, textura de fluido 96×96×24, `SubViewport` de simulação/máscara, `FogVolume` + raymarch, `Andromeda_Kid.glb`, câmera, painel. Lê `tune.cfg`; **escreve `telemetry.txt`** e capturas `cap_*.png`. |
| `scenes/themyscira/ferradura.gd` | 3.067 | Cena real da ilha P02+C05: carrega `altimetria.gd`, monta ambiente/céu/materiais/mar/terreno/pisos/rotas/córrego/13 casas/marcos/rótulos/jogador/câmera/HUD/mapa e chama os 5 módulos em `_build_modules()`. Modos `--shots`, `--selftest`, `--bench`, `--sem-kit`, `--sem-natureza`, `--sem-texturas`. |
| `scenes/themyscira/ferradura_estacoes.gd` | 2.288 | Módulo `EstacoesC05`: 16 GLBs de `assets/themyscira_ferradura/estacoes/` (com fallback de primitivas), 87 instâncias conforme README da cena; usa `ferradura/estacoes_geo.gd`. |
| `scenes/themyscira/ferradura/estacoes_geo.gd` | 338 | Helpers de geometria, materiais, fitas animadas e colisão; contém shader inline. |
| `scenes/themyscira/ferradura_vegetacao.gd` | 3.252 | Vegetação: `assets/psx/{forest/psx_forest.glb,trees/trees.glb}` + 8 GLBs de `assets/cidades-gregas/vegetacao/`, `shaders/psx_foliage.gdshader`, `casca_{alb,nrm,rough}.jpg`; MultiMeshes, LODs e colisores. |
| `scenes/themyscira/ferradura_natureza.gd` | 2.418 | Grama/rocha/areia: 8 glTF + texturas de `assets/nature/`, 28 `.res` derivados, 5 GLBs calcários de `assets/cidades-gregas/rochas/`, shaders `natureza_terreno.gdshader`/`natureza_grama.gdshader`. |
| `scenes/themyscira/ferradura_texturas.gd` | 473 | Aplica acabamento PBR triplanar em casas/estações/marcos/pisos usando `assets/cidades-gregas/texturas/` e `ferradura_piso.gdshader`; preserva materiais de água/bronze/etc. |
| `scenes/themyscira/coastal_atmosphere.gd` | 559 | Névoa costeira: modula `Environment.volumetric_fog`, 3 `FogVolume` + `fog_volume.gdshader`, quad `fog_raymarch.gdshader`, `fog/ground_fog.gd`. **Sem** shader de câmera PSX (removido por D15). |
| `scenes/themyscira/ferradura/altimetria.gd` | 119 | `RefCounted`: lê `ferradura_p02.json`, `terreno_p02.bin` e `mar_dist_p02.bin` (529×441, passo 0,5 m, float32 little-endian); expõe `h`, `mar_dist`, `g`, `gz`, `normal`, `costa`. |
| `scenes/themyscira/ferradura/ferradura_mapa.gd` | 242 | `Control`: desenha o mapa 2D (`M`) com setores, rotas e jogador. |
| `scenes/themyscira/base.gd` | 1.369 | Estudo neutro v001 preservado: lê `plano-v001.json`, gera terreno/rotas/13 caixas/94 árvores, Andrômeda, usa `map_overlay.gd` e `foliage/copa_oliveira_*.png`. |
| `scenes/themyscira/map_overlay.gd` | 85 | Overlay 2D do `base.tscn`. |
| `fog/ground_fog.gd` | 668 | `GroundFog` drop-in: `fog_mask.gdshader`, `fog_trail.gdshader`, `fog/ground_fog.gdshader`; bake de altura/máscara e `_physics_process`. |

Testes (9 `.gd`, 2.797 linhas) em `godot/scenes/themyscira/testes/`: `teste_core.gd` (fumaça headless), `teste_altimetria.gd`, `teste_benchmark.gd`, `teste_atmosfera.gd`, `teste_estacoes.gd`, `teste_natureza.gd`, `teste_texturas.gd`, `teste_vegetacao.gd`, `vegetacao_catalogo.gd`; scripts auxiliares `bench_rodar.sh`, `bench_mediana.py`, saídas em `bench_saida/` e diretórios `shots_*` (~120 MB na pasta de testes).

### 1.4 Assets, dados e shaders

- **GLB (83 / 28,62 MB)**: `Andromeda_Kid.glb` 1 (29 nós, 1 mesh, 2 materiais, 2 texturas, 1 skin, animações `idle/walk/run/jump`); `assets/themyscira_ferradura/casas/` 18 + `.../estacoes/` 16 (34 / 2,24 MB; a maioria 1 nó/1 mesh, materiais sem textura embutida); `assets/cidades-gregas/` 44 (22,51 MB; 13 arquitetura, 12 modular, 6 estradas, 5 rochas, 8 vegetação); `assets/psx/` 2 (`forest/psx_forest.glb` 11 nós/11 meshes/14 materiais, `trees/trees.glb` 8/8/14); `assets/armas/` 2 (espada + colisor, 1,78 MB).
- **glTF + natureza**: `assets/nature/` 202 arquivos / 107,89 MB: 8 `.gltf` (2 grama, 5 rocha, 1 areia), 8 `.bin` (47,7 MB), 72 `.jpg`, 16 `.png`, 2 `.md`.
- **Texturas**: 350 `.jpg` + 61 `.png` em `assets/`; `assets/cidades-gregas/texturas/` tem 70 arquivos (21 conjuntos PBR = 63 JPG `_alb/_nrm/_rough` + 6 PNG de folhagem 512 px + 1 JSON de créditos; o kit inteiro repete 271 JPG e 15 PNG somando cópias por modelo); `assets/psx/` tem 27 PNGs PSX 64–128 px + 7 JPG + 2 HDR de céu.
- **Dados P02**: `godot/scenes/themyscira/ferradura/ferradura_p02.json` (22.113 B): 7 zonas, 13 casas (10 H01–H10 + Casa comum/Oficina/Lavadouro), 7 rotas R1–R7, 1 lane, 4 pisos, 2 muros, bosque de 12 pontos/120 árvores, 3 polígonos de olival, 6 pontos de córrego, 1 nascente, bloco `estacoes_c05` com 30 âncoras de olival e 22 pontos de verificação. `plano-v001.json` (9.404 B) pertence ao `base.tscn`.
- **`.res` (28)**: `natureza_grama_{bermuda,media}_{a,b,c}.res` (6) + `natureza_rocha_*.res` (14) + `natureza_seixo_{a..h}.res` (8). Cabeçalho `RSCC` = recurso binário comprimido do Godot; opaco.
- **Shaders (15 `.gdshader`)**: `fog/{fog_mask,fog_trail,ground_fog}.gdshader`; raiz `fog_mask`, `fog_plane`, `fog_raymarch`, `fog_sim`, `fog_surface`, `fog_volume`; `scenes/themyscira/ferradura/{agua,ferradura_piso,ferradura_terreno,natureza_grama,natureza_terreno}.gdshader`; `shaders/psx_foliage.gdshader`. Total ~70 KB, muitos uniforms (ex.: 74 em `natureza_terreno.gdshader`, 38 em `fog_surface.gdshader`).
- **Addon**: `godot/addons/godot_mcp/` (14 `.gd`, 1 `.tscn`, `plugin.cfg`; 164 KB). `mcp_server.gd` é `@tool extends EditorPlugin`, inicia `TCPServer` em `_enter_tree` na porta 9080. Não há C#/`.cs` no projeto.
- **Cache**: `.godot/imported` tem 1.496 arquivos gerados a partir dos 642 `.import`; não versionar/copiar no piloto. Importar do zero funcionou em cópia limpa.

## 2. O que `main.tscn` e `ferradura.tscn` fazem

- **`main.tscn` + `main.gd`**: demo técnico de terreno e névoa (Andrômeda, 128 m, 34 rochas, fluido/fog). É a `main_scene` do projeto, mas não é a ilha. `_ready()` abre `telemetry.txt` para escrita, carrega `tune.cfg` e cria tudo por código; o modo demo só termina após ~13 s e pode salvar `cap_*.png`. Rodar na pasta original pode escrever nela.
- **`ferradura.tscn`**: shell de 1 nó. `ferradura.gd._ready()` (linhas 168–228) executa, nesta ordem: `_build_materials`, `_build_environment`, `_build_water`, `_preparar_pads`, `_build_terrain`, `_build_paving`, `_build_paths`, `_build_rio`, `_build_casas`, `_build_marcos`, `_build_labels`, `_build_player`, `_build_camera`, `_build_hud`, `_build_map`, posiciona o jogador e chama `_build_modules()`.
- **`_build_modules()`** (linhas 2393–2482) cria em runtime cinco filhos `Node3D` com `set_script`: `EstacoesC05` (`ferradura_estacoes.gd`), `Vegetacao` (`ferradura_vegetacao.gd`), `Natureza` (`ferradura_natureza.gd` + `aplicar_terreno`), `AtmosferaCosteira` (`coastal_atmosphere.gd`) e `TexturasPBR` (`ferradura_texturas.gd`, aplicado por último sobre os nós já criados).
- **Procedural × dados**: a distribuição/regras e a geometria de terreno, mar, pisos, fitas, vegetação e MultiMeshes são procedurais em GDScript; a altimetria, distância do mar, layout de zonas/casas/rotas/C05 vêm de JSON/bin; casas, marcos, estações, veículos e vegetação vêm de GLBs. O runtime tem ~1.170 nós (medição existente em `testes/bench_saida/depois_mediana.json`, 3 rodadas em M3, **não reexecutada aqui**), 40–805 draw calls, 311 mil–1,49 milhão de primitivas por estação, 328,7–346,9 MB de VRAM e ~4,53 s de carga somada (módulos = 4,02 s; Vegetação 1,92 s, Natureza 1,39 s, Atmosfera 0,37 s).
- **Para “abrir e renderizar o jogo” em Rust**: seria preciso recriar runtime de cena, interpretador GDScript (ou transpilador), execução de todos os módulos, renderer Forward+ com névoa volumétrica/FogVolume, shaders Godot (15 + inline), MultiMesh/LOD, animação esquelética, física `CharacterBody3D`/raycasts/colisões, UI (`CanvasLayer`/`Control`/`Label3D`) e formatos `.res`/`.import`/GLB com texturas. Não é um port de dados; é portar um subset da engine Godot. O `motor` atual cobre só personagem glTF + fluido/volume; `cinematica` cobre cidade procedural própria. Para o piloto, o caminho é **preservar estrutura e opacos** e, se precisar de prévia do mundo, usar snapshot estático simplificado ou chamar o Godot original como runtime externo.

## 3. `engine` Rust em Lady of Steel

`$LOS/engine` é um esboço inerte, **não** é o motor do Anima:

| arquivo | tamanho | conteúdo |
|---|---:|---|
| `engine/Cargo.toml` | 198 B | pacote `lady-of-steel-engine` 0.1.0, edition 2021; deps `serde_json` e `rayon` |
| `engine/src/main.rs` | 33 B (1 linha) | `fn main() { println!("hello"); }` |
| `engine/src/math.rs` | 10.226 B | `V3`, `M4` linha-maior/vetor coluna, TRS, `look_at`, `inverse`, `perspective`, `ortho`, `quat_slerp` |
| `engine/core_engine_gltf.rs` | 16.450 B | parser glTF/GLB com nós, skin, IBM, primitivas, texturas, animações e amostragem |

`main.rs` não declara `mod math` nem `mod core_engine_gltf`; `core_engine_gltf.rs` está fora de `src/` e não é compilado. O crate só imprimiria `hello` (não executei para não criar `target/` em `Documents`). O conteúdo de `math.rs`/`core_engine_gltf.rs` é da mesma linhagem do que hoje existe em `techne/motor/src/{math,gltf}.rs` e `$LOS/engine` não participa do projeto Godot nem do Anima. Pode ser tratado como referência histórica/descartável, não como base de integração.

## 4. Piloto recomendado

### 4.1 Formatos nativos encontrados no working tree

| extensão | `format` | struct/arquivo | campos principais |
|---|---|---|---|
| `.tanima` | `anima.projeto` | `techne/motor/src/project.rs` | `name`, `main_scene` (default `cenas/main.tcena`), `scenes`, `assets_dir`, `physics.gravity`, `meta` |
| `.tcena` | `anima.cena` | `techne/motor/src/cena.rs` | `name`, `nodes[]` planos com `id`, `kind`, `parent`, `transform{translation,rotation[4],scale}`, `visible`, `mesh`, `material`, `primitive`, `script`, `camera`, `light`, `collision`, `body`, `meta`; 14 kinds (`node3d`, `mesh_instance`, `camera`, `directional_light`, `omni_light`, `spot_light`, `static_body`, `character_body`, `rigid_body`, `area`, `collision_shape`, `environment`, `marker`, `script`) |
| `.tmat` | `anima.material` | `techne/motor/src/material.rs` | `name`, `albedo[4]`, `albedo_texture`, `metallic`, `roughness` (default 0,8), `emission[3]`, `meta` |

Observações do snapshot: `.tcena`/`anima.cena` é Y-up (mesma convenção de Godot/glTF/`motor`), enquanto `techne.cinematica` é Z-up; `environment` e `marker` existem como `kind`, mas não têm bloco tipado próprio (só `meta`); `mod.rs` ainda não exporta os três módulos. O cinema continua dono de `techne.tcena` (mesma extensão `.tcena`).

### 4.2 Escopo do piloto

**Entra (editável, persistido e reexportável):**

1. **Documento de projeto `.tanima`**: importa de `project.godot` só `name`, `main_scene`, `scenes`, `assets_dir` (mapear `res://`), `physics.gravity` (default Godot 9,8) e guarda o resto em `meta` (features, viewport, render, plugin etc.). Não reescrever `project.godot` original.
2. **Cenas shell**: `main.tscn`, `scenes/themyscira/ferradura.tscn`, `scenes/themyscira/base.tscn` → `.tcena` com 1 `node3d` + `script` opaco. Exportar para **novo** `.tscn` com o mesmo script e caminho; servem para provar roundtrip de estrutura e de referência opaca.
3. **Cena de bolso estática com assets reais** (o entregável visual do piloto): um `.tcena` autoral montado a partir de peças reais do projeto, por exemplo:
   - `MeshInstance3D` “Chao” com primitiva `Plane` (ex.: 40×40 m) e `.tmat` próprio usando textura `res://assets/cidades-gregas/texturas/terra_alb.jpg`;
   - duas instâncias de GLB referenciadas por caminho (`res://assets/themyscira_ferradura/casas/casa_comum.glb`, `res://assets/themyscira_ferradura/estacoes/portal_pilar.glb`), marcadas como `meta.opaque_source` e movidas por transform;
   - `Camera3D` (fov/near/far/active), `DirectionalLight3D` (cor/energia/rotação/transform), opcionalmente `OmniLight`/`SpotLight`;
   - edições no Anima: mover/rotacionar/escalar nó, câmera e luz; editar `albedo`, `albedo_texture`, `roughness`, `metallic`, `emission`; adicionar/remover nó da whitelist; undo/redo; salvar `.tanima` + `.tcena` + `.tmat` (escrita atômica).
4. **Exportação para novo `.tscn` + `.tres`**: gravar em pasta nova (ex.: `res://piloto_export/piloto_ferradura.tscn`), nunca sobre `main.tscn`/`ferradura.tscn`/scripts. `node3d → Node3D`; `mesh_instance` com primitiva → `MeshInstance3D` + `BoxMesh`/`SphereMesh`/`PlaneMesh`/`CapsuleMesh` embutido ou `ext_resource`; `mesh` GLB → `ext_resource type="PackedScene"` + nó instanciado; `material` → `StandardMaterial3D` em `.tres` ou `sub_resource`; `camera → Camera3D`; luzes → `DirectionalLight3D`/`OmniLight3D`/`SpotLight3D`; `script → script=ExtResource(...)` sem tocar no `.gd`.
5. **Corpos/colisão** (`static_body`, `character_body`, `rigid_body`, `area`, `collision_shape` box/sphere/capsule) podem entrar só se sobrar tempo; não são necessários para o critério visual do piloto.

**Fica opaco (referência + SHA-256, nunca parsear/reescrever/executar):** todos os `.gd`, `.gdshader`, `.res`, `.orig`, `.hdr`, `.cfg`, `.bin` de terreno/mar e JSONs procedurais; GLB com skin/animação (`Andromeda_Kid.glb`) e cenas geradas por script; `MultiMeshInstance3D`, `FogVolume`, `SubViewport`, `WorldEnvironment`, `Label3D`, `AnimationPlayer`, `CharacterBody3D` do jogador, `StandardMaterial3D` triplanar com normal/ORM, `ShaderMaterial`. O importador deve listar o que ficou opaco e **bloquear exportação destrutiva** se algum nó opaco não tiver origem reemitível.

**Fora do piloto:** assar o mundo inteiro (`ferradura.tscn` em runtime: ~1.170 nós, MultiMeshes, terreno e shaders) para `.tcena`; executar GDScript no Anima; traduzir `.gdshader`; importar `.godot/imported`; reescrever `project.godot` inteiro; addon `godot_mcp`.

### 4.3 Como preservar o Godot original e validar

1. Exportar sempre para **caminho novo**; nunca sobrescrever os arquivos-fonte. Manter manifesto SHA-256 antes/depois de `project.godot`, `.tscn`, `.gd`, `.gdshader`, `.res`, `.glb/.gltf/.bin`, `.hdr`, `.cfg`.
2. Em cópia temporária do projeto, desativar/remover o addon no `project.godot` da cópia e validar com Godot headless. O teste abaixo foi executado nesta pesquisa (cópia sem `.godot`, sem `[editor_plugins]`, limpa ao final):

```sh
GODOT="/Applications/Godot_mono.app/Contents/MacOS/Godot"
# $TMP/godot = cópia de $LOS/godot sem .godot e sem [editor_plugins]
"$GODOT" --headless --path "$TMP/godot" --import
"$GODOT" --headless --path "$TMP/godot" -s res://scenes/themyscira/testes/teste_core.gd
# resultado observado: import rc=0; teste rc=0; "CORE OK — 42 verificações";
# "13 casas (13 kit, 0 fallback)"; módulos EstacoesC05, Vegetacao, Natureza, Atmosfera, TexturasPBR = ok
```

3. Para o `.tscn` exportado, validar na mesma cópia: `"$GODOT" --headless --path "$TMP/godot" --quit-after 2 res://piloto_export/piloto_ferradura.tscn` (esperado rc=0 e nenhum `ERROR`/`SCRIPT ERROR`), preferencialmente com uma sonda GDScript temporária que carrega a cena e confere nomes, hierarquia, `Transform3D`, `Camera3D.fov/near/far`, luz e material.
4. Para o mundo original completo, os testes já existentes são `testes/teste_core.gd` (fumaça headless), `ferradura.tscn -- --selftest` (7 rotas) e `-- --shots` (16 capturas; **escreve** em `capturas_ferradura/`) — sempre em cópia. Não reexecutei `--selftest`/`--shots` nesta pesquisa.

## 5. Matriz de suporte, riscos e critérios de aceite

### 5.1 Godot → Anima

| elemento Godot | destino Anima | status piloto | observação |
|---|---|---|---|
| `project.godot` (nome, main scene, cenas, física) | `.tanima` | suportado | resto em `meta`; não reescrever o original |
| `.tscn` texto: raiz, pais, `Node3D` + transform | `.tcena` (`node3d`) | suportado | decompor `Transform3D` em translação/quatérnio/escala; quatérnio `[x,y,z,w]` |
| `Camera3D` perspectiva (`fov`, `near`, `far`, `current`) | `camera` | suportado | ortográfica e atributos extras ficam em `meta`/avisos |
| `DirectionalLight3D`/`OmniLight3D`/`SpotLight3D` | `directional_light`/`omni_light`/`spot_light` | suportado (subconjunto) | cor, energia, range/ângulo; sombras e flags em `meta` |
| `MeshInstance3D` com `BoxMesh`/`SphereMesh`/`PlaneMesh`/`CapsuleMesh` + `StandardMaterial3D` | `mesh_instance` + `primitive` + `.tmat` | suportado | mapear `albedo_color`, `roughness`, `metallic`, `emission`, textura albedo |
| `StandardMaterial3D` PBR completo (normal, ORM, triplanar, vertex color, alpha) | `.tmat` + `meta` | parcial/opaco | só o subset cabe em `.tmat`; resto não é traduzido |
| GLB/glTF estático (casas, estações, kit) | `mesh_instance` com `mesh`/`meta.opaque_source` | parcial | manter referência ao `res://...glb`; importar para `.tmodel` só para prévia perde textura/anim/skin |
| `Andromeda_Kid.glb` (skin + 4 animações) | opaco / `motor` | parcial | `motor` renderiza personagem; `techne_core::model::gltf` ignora animação/skin/textura |
| `.gd` (`script=ExtResource`) | `script` opaco + SHA-256 | opaco | não interpretar nem reescrever |
| `.gdshader`, `ShaderMaterial` | `meta` opaco + SHA-256 | opaco | 15 shaders + 1 inline; sem tradução |
| `.res` (`ArrayMesh` comprimido), `MultiMesh`, `FogVolume`, `SubViewport`, `WorldEnvironment`, `Label3D`, `AnimationPlayer` | `meta` opaco / não exportável | opaco | não há bloco tipado para eles no `.tcena` atual |
| `.godot/imported`, `.import`, `.uid`, addon `godot_mcp` | não importar | fora | cache/ruído; regenerar no Godot |

### 5.2 Anima → Godot

| elemento Anima | saída Godot | status piloto | observação |
|---|---|---|---|
| `.tanima` | `project.godot`/fragmento de projeto | parcial | exportar só projeto novo/fragmento; nunca sobrescrever o original |
| `node3d` | `Node3D` | suportado | nome e hierarquia por `parent`; chaves `id` estáveis |
| `mesh_instance` + `primitive` + `.tmat` | `MeshInstance3D` + mesh primitiva + `StandardMaterial3D` (`.tres`/subresource) | suportado | `albedo[3] < 1` → `transparency = ALPHA`; textura vira `ext_resource` |
| `mesh` referenciando GLB do projeto | `ext_resource type="PackedScene"` + instância | suportado (referência) | caminho `res://` deve existir; não copiar/reescrever GLB |
| `camera` | `Camera3D` | suportado | `fov`, `near`, `far`, `current` |
| `directional_light`/`omni_light`/`spot_light` | `DirectionalLight3D`/`OmniLight3D`/`SpotLight3D` | suportado (subconjunto) | `light_color`, `light_energy`, range/ângulo; defaults explícitos |
| `script` (path) | `script = ExtResource(...)` | opaco | só reemitir o caminho; hash confere com a origem |
| `static_body`/`character_body`/`rigid_body`/`area` + `collision_shape` | corpo + `CollisionShape3D` + shape | parcial | implementar só após o fluxo visual; layers/masks em `meta` |
| `environment`, `marker` | `WorldEnvironment`/`Node3D` | não suportado | sem campos tipados no schema atual; bloquear ou manter opaco |
| `mesh_instance` com `mesh` `.tmodel` | precisa virar `.glb`/`.obj`/malha Godot | fora | Godot não lê `.tmodel` diretamente |
| mundo procedural completo de Lady of Steel | — | fora | exportar cena estática nova, não reconstruir o gerador |

### 5.3 Riscos e mitigação

| risco | impacto | mitigação |
|---|---|---|
| confundir shell `.tscn` com o mundo real | importador “abre” a cena e mostra 1 nó vazio; expectativa furada | deixar explícito na UI/relatório; piloto usa cena de bolso + shell; snapshot do mundo só em fase futura |
| sobrescrever `.tscn`/`.gd`/`project.godot` originais | perda de função do jogo | escrita só em caminho novo + manifesto de hash + validação em cópia temp |
| formatos `anima.*` ainda em voo | API/schema muda; módulos nem declarados em `mod.rs` | tratar snapshot como contrato provisório; congelar schema do piloto com testes de roundtrip antes de integrar |
| colisão `.tcena` cinema × engine | arquivo do cinema aberto como cena de jogo ou vice-versa | despachar por `format` (`techne.tcena` vs `anima.cena`), nunca só pela extensão |
| eixos/unidades/quatérnio | objeto deslocado/rotacionado ao voltar ao Godot | Godot e `motor`/`.tcena` são Y-up; `cinematica` é Z-up; testar transform conhecido e tolerâncias; normalizar quatérnio |
| `.res` binário, shaders e GDScript | tentativa de tradução gera perda/falha | marcar opaco por hash e nunca parsear; bloquear exportação destrutiva |
| material triplanar/PBR rico → `.tmat` pobre | perda visual no roundtrip | manter material original como opaco quando não for editado; `.tmat` só para materiais do subset |
| cena de bolso não parecer o jogo | avaliação visual frustrada | rotular como “subconjunto estático”; para o mundo real, usar Godot como runtime ou snapshot simplificado futuro |
| addon MCP e efeitos colaterais de runtime | porta 9080 aberta; `main.gd` escreve `telemetry.txt`/PNGs; `--shots` grava capturas | excluir addon; rodar sempre em cópia temp; validar hash dos originais |
| cache/imports grandes | cópia lenta e ruído no pacote | excluir `.godot`; importar do zero no destino (~367 MB gerados); nunca empacotar `.godot/imported` |

### 5.4 Critérios de aceite testáveis

1. **Integridade da origem**: antes/depois de importar/editar/exportar em cópia, todos os SHA-256 de `project.godot`, `*.tscn`, `*.gd`, `*.gdshader`, `*.res`, `*.glb`, `*.gltf`, `*.bin` originais são idênticos; nenhum arquivo novo é criado fora da pasta de exportação.
2. **Roundtrip de estrutura**: importar `main.tscn`, `ferradura.tscn`, `base.tscn` para `.tanima`/`.tcena`, salvar e exportar para novos `.tscn`; reimportar o exportado produz o mesmo modelo (mesmo nome/tipo/script/hash) e o `.tscn` reabre no Godot sem erro. Para cenas shell sem edição, o texto normalizado é equivalente ao original.
3. **Roundtrip completo do piloto**: criar/importar cena de bolso com 1 primitiva + `.tmat` + 2 GLBs reais + câmera + luz; salvar; reabrir; verificar `.tanima`, `.tcena` e `.tmat` semanticamente iguais (e canônicos byte a byte após normalização). Exportar `.tscn` + `.tres` e carregar no Godot headless com rc=0, sem `ERROR`/`SCRIPT ERROR`.
4. **Edições refletem no Godot**: após mover/rotacionar/escalar um nó, alterar `fov/near/far` da câmera, `color/energy` da luz e `albedo/roughness/metallic/emission/albedo_texture` do `.tmat`, a sonda no `.tscn` exportado lê os novos valores dentro de tolerância (`≤ 1e-4` para floats/translação/escala; ângulo de rotação `≤ 1e-3 rad`; mesma textura `res://`).
5. **Opacos preservados**: `.gd`, `.gdshader` e `.res` referenciados aparecem no relatório de importação como opacos com SHA-256; exportar mantém o mesmo caminho/hash; tentar marcar um nó gerado por script como editável ou exportar cena não suportada retorna erro explícito e **não** grava `.tscn` parcial.
6. **Projeto original continua funcional**: na cópia temp com os arquivos exportados, `Godot --headless --path "$TMP/godot" --import` retorna 0 e `teste_core.gd` imprime `CORE OK — 42 verificações`, `13 casas (13 kit, 0 fallback)` e os 5 módulos `ok` (já observado nesta pesquisa sem exportação; repetir após exportar).
7. **Isolamento e limpeza**: `.godot` não entra no pacote; `godot_mcp` não é habilitado na cópia do piloto; a validação não abre a porta 9080 e não deixa arquivos temporários fora de `${TMPDIR%/}/opencode/`.
8. **Determinismo**: duas importações/exportações seguidas da mesma cena geram os mesmos ids/ordenação/hashes (sem timestamps/aleatoriedade no `.tscn`/`.tmat`/`.tcena` exportados).

## 6. Verificações feitas nesta pesquisa

- Inventário e leitura estática de `$LOS/godot`, `$LOS/engine` e `$ANIMA/techne/{motor,core,cinematica}/src` (somente leitura).
- Cópia limpa de `$LOS/godot` (sem `.godot`) para `mktemp -d` em `${TMPDIR%/}/opencode/`, descartada com `trap`: `--headless --import` com addon ativo retornou 0; segunda cópia sem `[editor_plugins]` importou (rc=0) e `teste_core.gd` retornou 0 com `CORE OK — 42 verificações`, 13 casas kit/0 fallback e 5 módulos ok; cache `.godot` gerado = 367 MB.
- Não executei `cargo` em `$LOS/engine` (evitar `target/` em `Documents`), nem `--shots`/`--selftest`/`--bench` (escrevem no projeto); os números de desempenho citados são do arquivo existente `testes/bench_saida/depois_mediana.json`.
- Limitação: os arquivos `techne/motor/src/{cena,project,material}.rs` são untracked e mudaram durante a leitura; não foram compilados/rodados aqui. Revalidar após a integração de outro agente.
