# Piloto real Lady of Steel ↔ Anima (`motor` + `godot_ponte`)

> Execução em 24/12/2026, em cópia temporária sob `${TMPDIR%/}/opencode/`.
> Projeto Godot original: `/Users/omena/Documents/Lady of Steel/godot` (somente leitura).
> Nenhum comando Godot foi executado no original; nenhum arquivo do original foi escrito.
> Evidência reproduzível: `techne/scripts/piloto-lady-of-steel.sh` e
> `techne/motor/examples/piloto_lady.rs`.

## Resultado

**Piloto completo (`PILOTO_COMPLETO`)**, com estas provas observadas na execução final:

| etapa | resultado observado |
|---|---|
| hashes SHA-256 do original | 191 arquivos; manifesto `9c4e75ff...cfcbef` antes = depois; `cmp` idêntico |
| importação Godot → Anima | 9 cenas, 9 nós, 0 materiais, 1.584 assets, 28 `.res` opacos, 0 ignorados; aviso só dos `.res` opacos |
| leitura pelo `motor` | `Project::load` + 9 `Cena::load`; `World` da `main` com 0 `missing_assets` |
| edição da `main` pelo `motor` | raiz `Main` → `MainPiloto`, translação `[0,0,0]` → `[1.5, 0.25, -2.0]`, rotação Y 20°; salva e relida |
| cena de bolso | `.tcena` próprio com 6 nós, `.tmat` próprio com textura real, 2 GLBs reais |
| edições do piloto | portal movido/rotacionado/escalado; câmera fov 65→60, near 0.1→0.2, far 1000→800; luz cor/energia 1.4→2.2; material albedo/roughness/metallic/emission editados; tudo relido com tolerância ≤1e-4 e quatérnio ≤1e-3 rad |
| preview CPU | PNG 960×540, 41.144 bytes, 515.672/518.400 pixels claros, 291 cores, média 143,6 |
| exportação Anima → Godot | 10 cenas, 15 nós, 1 material, 1.584 assets, 28 `.res` opacos |
| Godot headless `--import` | exit 0 em 88 s; 0 linhas `ERROR`/`SCRIPT ERROR` |
| Godot headless cena piloto | `--quit-after 2 res://piloto_bolso.tscn`: exit 0, sem erros |
| sonda GDScript temporária | 32 verificações `ok`, `PROBE_OK`, sem erros/leaks |
| `teste_core.gd` no exportado | exit 0, `CORE OK — 42 verificações`, `13 casas (13 kit, 0 fallback)`, 5 módulos ok |
| hashes do original depois | idênticos aos de antes (191 arquivos) |

## Como reproduzir

```sh
cd /Users/omena/anima
techne/scripts/piloto-lady-of-steel.sh
```

O script:

- usa `set -euo pipefail`, cria **um** temp com `mktemp -d "${TMPDIR%/}/opencode/piloto-lady-XXXXXX"` e só remove/valida esse prefixo no `trap EXIT`;
- se `TMPDIR/opencode/final-rust-path.txt` existir, usa a toolchain preparada (`RUSTUP_HOME`, `CARGO_HOME`, `PATH`), sem baixar nada;
- lê os hashes do original (nunca escreve lá), copia com `rsync -a --exclude='.godot' --exclude='.git'` e remove `[editor_plugins]` (addon `godot_mcp`, que abriria a porta 9080) **somente da cópia temp**;
- roda `godot-ponte importar`, `cargo run -p motor --example piloto_lady`, `godot-ponte exportar`, confere `.tscn`/`.tres` por `grep`, roda `Godot --headless --import`, carga `res://piloto_bolso.tscn`, executa uma sonda GDScript temporária dentro da pasta exportada temp e roda `teste_core.gd` nessa pasta;
- confere os hashes do original no fim e limpa o temp (para inspecionar artefatos: `PILOTO_MANTER=1`).

Variáveis opcionais: `LOS_GODOT` (padrão `~/Documents/Lady of Steel/godot`), `GODOT` (padrão `/Applications/Godot_mono.app/Contents/MacOS/Godot`), `PILOTO_MANTER=1`.

Antes de tudo: `cargo test -p godot_ponte`, `cargo test -p motor --test piloto_lady`, `cargo check -p motor --example piloto_lady` (resultados ao final). O script exige `Godot 4.7.stable.mono.official.5b4e0cb0f` e `rustc/cargo 1.100.1` preparados.

## 1. Integridade do original (antes e depois)

Lista de arquivos do original (fora `.godot`/`.git`): `project.godot`, todos `*.tscn` (inclui o painel do addon), `*.gd`, `*.gdshader`, `*.res`, `*.glb`, `*.gltf`, `*.bin` — **191 arquivos**. O `script` calcula `shasum -a 256` de todos antes e depois e compara os manifestos com `cmp`.

```text
hashes antes: 191 arquivos (manifesto SHA-256 9c4e75ffad742c97236c4eecb40951f534a8b0b3cfa9563e7d248353c3cfcbef)
ORIGEM_INTACTA: 191 hashes SHA-256 idênticos antes/depois (manifesto 9c4e75ff...cfcbef / 9c4e75ff...cfcbef)
```

Exemplos do manifesto (arquivos completos em `sha_antes.txt`/`sha_depois.txt` no temp):

```text
cdc65b10b5a95f50ffb85c623543224cb0171b3f9d9b8c02621adff3c2019909  ./project.godot
182b3989c0f1b29435d36fa0ac4bb525b93596d2f092514c2f361bf4a7790299  ./main.tscn
7c42c38426bf933a3b0a47f773977a203355a7fb640163bee3605c173e3a3a48  ./scenes/themyscira/ferradura.tscn
199a082faad909da56f5a7d10779410f6fcb18b6ab1eeba310c49e142238f3db  ./main.gd
ed5d9c5bb2a77f2d7a1c6589811924bd4d089b764cc5b22ab3f31c12958ce6a2  ./scenes/themyscira/ferradura/natureza_grama_bermuda_a.res
6d892b1d18030c04281fec6f1ef1912db0bed638e3db7ac3766a4895216f4351  ./fog/fog_mask.gdshader
e2a34f9eee6b2f3205d27c36258084bca624f3ec3a97a5cea175462404e18330  ./Andromeda_Kid.glb
4a5c1cc448a84bdfbea776c58bccbcb1063a0a4790cd4c7b20dc8a3c47490ae1  ./assets/themyscira_ferradura/casas/casa_comum.glb
29916509784d5f5d54906f759c6cd5255af094486c5c59596b4e71fdc874d2f4  ./assets/themyscira_ferradura/estacoes/portal_pilar.glb
49e489642eaf8631672fa1d3a07b2ef562f6d9e45d6c5fe3c2c33ff6029ce3ff  ./scenes/themyscira/ferradura/terreno_p02.bin
```

O `project.godot` original tem `[editor_plugins]`; ele foi removido só em `$TMP/godot_copia/project.godot`. O original nunca foi passado ao Godot.

## 2. Cópia temp e importação

```sh
rsync -a --exclude='.godot' --exclude='.git' \
  "$HOME/Documents/Lady of Steel/godot/" "$TMP/godot_copia/"
cargo run -q -p godot_ponte --bin godot-ponte -- importar \
  "$TMP/godot_copia" "$TMP/anima"
```

Saída real (≈1 s, código 0):

```text
importação: 9 cena(s), 9 nó(s), 0 material(is), 1584 asset(s) copiado(s), 28 recurso(s) opaco(s), 0 ignorado(s)
avisos:
  - 28 recurso(s) .res binário(s) copiado(s) sem decodificação
```

O exemplo `motor` releu o resultado:

```text
projeto: nome="Lady of Steel — Godot" format=anima.projeto version=1 main_scene=cenas/main.tcena cenas=9 assets_dir=assets gravidade=9.8
manifesto: assets=1584 recursos_opacos=28
cena_importada: cenas/main.tcena nome="Main" nos=1
cena_importada: cenas/scenes/themyscira/base.tcena nome="ThemysciraBase" nos=1
cena_importada: cenas/scenes/themyscira/ferradura.tcena nome="ThemysciraFerradura" nos=1
cena_importada: cenas/scenes/themyscira/testes/teste_{atmosfera,benchmark,estacoes,natureza,texturas,vegetacao}.tcena ... nos=1 cada
cenas_importadas_ok: 9 cenas, 9 nós
world_principal: nos=1 malhas=0 missing_assets=0
```

As 9 cenas são **shells** (1 `Node3D`/`Node` + 1 script `.gd`), como esperado; o mundo real é gerado em GDScript em runtime. Todas carregam em `motor::cena::load`; a `World` da `main` não tem asset ausente.

## 3. Edição da cena `main` pelo `motor`

No exemplo, com `Project::load` + `Cena::load`, o nó raiz (`parent == null`) de `cenas/main.tcena` é editado, gravado com `motor::cena::save` e relido com `motor::cena::load`:

```text
main_editada: nome "Main" -> "MainPiloto"; translacao [0.0, 0.0, 0.0] -> [1.5, 0.25, -2.0]; rotacao_y=20°; escala=[1.0, 1.0, 1.0]
```

A conferência usa `≤1e-4` para translação/escala e `≤1e-3 rad` para o quatérnio. A exportação leva isso ao Godot (`main.tscn` → `MainPiloto`, `Transform3D(..., 1.5, 0.25, -2.0)`, script `res://main.gd` preservado), confirmado por `grep` e pela sonda.

## 4. Cena de bolso estática (criada só com APIs do `motor`)

**Decisão de `main_scene`:** a `main_scene` original (`cenas/main.tcena` → `res://main.tscn`) foi preservada; a cena de bolso foi adicionada como cena extra em `scenes` (`cenas/piloto_bolso.tcena` → `res://piloto_bolso.tscn`). Assim o projeto exportado mantém a cena principal original e o piloto é aberto/validado explicitamente; o `main.tscn` original continua com o script e só teve a raiz renomeada/transformada intencionalmente.

Arquivos gerados no projeto Anima temp:

- `materiais/piloto_chao.tmat` (próprio): `albedo=[0.55, 0.62, 0.45, 1.0]`, `albedo_texture="assets/cidades-gregas/texturas/terra_alb.jpg"` (real, 78.346 B), `metallic=0.05`, `roughness=0.85`, `emission=[0,0,0]`.
- `cenas/piloto_bolso.tcena` (6 nós, `meta.godot.path="res://piloto_bolso.tscn"`):

| id | nome | kind | conteúdo inicial |
|---|---|---|---|
| n0 | PilotoFerradura | `node3d` | raiz |
| n1 | Chao | `mesh_instance` | `primitive: {"type":"plane","size":[40,40]}`, material `materiais/piloto_chao.tmat` |
| n2 | Casa | `mesh_instance` | `mesh: assets/themyscira_ferradura/casas/casa_comum.glb` (187.076 B), em `(-9,0,-4)` |
| n3 | Portal | `mesh_instance` | `mesh: assets/themyscira_ferradura/estacoes/portal_pilar.glb` (42.732 B), em `(0,0,-1)`, escala 1,5 |
| n4 | Camera | `camera` | `fov=65, near=0.1, far=1000, active=true`, em `(0,4,15)`, pitch −0,20 rad |
| n5 | Sol | `directional_light` | cor `[1,0.95,0.85]`, energia 1,4, em `(0,8,0)`, rotação X −50° |

Trecho real do `.tcena` (esquema nativo do `motor`):

```json
"primitive": { "type": "plane", "size": [40.0, 40.0] },
"material": "materiais/piloto_chao.tmat"
```

O `projeto.tanima` foi salvo de novo com `scenes` = as 9 originais + `cenas/piloto_bolso.tcena` (`main_scene` inalterada). O `.tmat` e o `.tcena` acima foram gravados com `Material::save`/`cena::save` (e relidos).

## 5. Edições do piloto, reabertura e preview

Aplicadas com as APIs do `motor`, salvas e relidas do disco (valores observados na releitura):

- **Portal (n3):** translação `[2.5, 0.0, -3.0]`, quatérnio Y 30° `[0.0, 0.25881904, 0.0, 0.9659258]`, escala `[1.8, 1.2, 1.8]` (antes `(0,0,-1)`, identidade, 1,5).
- **Câmera (n4):** `fov=60`, `near=0.2`, `far=800`, `active=true`.
- **Luz (n5):** cor `[0.8, 0.9, 1.0]`, energia `2.2`.
- **Material:** `albedo=[0.42, 0.56, 0.3, 1.0]`, `roughness=0.38`, `metallic=0.3`, `emission=[0.06, 0.04, 0.02]`, mesma textura `terra_alb.jpg`.

O exemplo confere translação/escala com `TOL=1e-4`, quatérnio com `TOL_ANG=1e-3 rad` (ângulo `2·acos(|dot|)`), e os campos de câmera/luz/material com `≤1e-4`; qualquer divergência encerra com código ≠0.

`World::from_project_and_scene` do piloto e `render_preview`:

```text
world_bolso: nos=6 malhas=2 missing_assets=0 camera_eye=(0.000,4.000,15.000) fovy=60
preview: .../preview.png 960x540 41144 bytes claros=515672/518400 verdes=262921 cores=291 media=143.6
PILOTO_OK
```

O PNG (SHA-256 `7472bc3f...48b34b5`) tem assinatura PNG, >5.000 B, >50% de pixels claros e >100 cores; a checagem também exige que o `World` tenha as 2 malhas GLB e `missing_assets` vazio.

## 6. Exportação e validação no Godot headless

```sh
cargo run -q -p godot_ponte --bin godot-ponte -- exportar "$TMP/anima" "$TMP/godot_export"
# exportação: 10 cena(s), 15 nó(s), 1 material(is), 1584 asset(s) copiado(s), 28 recurso(s) opaco(s), 0 ignorado(s)
```

Saída nova (`$TMP/godot_export`, ≈323 MB sem cache; 751 MB depois do `.godot` de 428 MB gerado pelo Godot), exportação em ≈1 s. SHA-256 dos artefatos exportados:

```text
1163737387e2ac9327842175c4afa5221359e4cd0da3fef94a147fbcb59baf5e  piloto_bolso.tscn
b6ffce3911405f3bc8cf0c4a438a91ba9bd0857ac980f520a69fc5b9262ad8b2  materiais/piloto_chao.tres
e088d11b7eb949697eb928142b4ac7d0009c7f80f279babaa104ab049c827204  main.tscn
```

Trechos reais exportados:

```ini
# piloto_bolso.tscn
[gd_scene load_steps=5 format=3]
[ext_resource type="Material" path="res://materiais/piloto_chao.tres" id="1"]
[ext_resource type="PackedScene" path="res://assets/themyscira_ferradura/casas/casa_comum.glb" id="2"]
[ext_resource type="PackedScene" path="res://assets/themyscira_ferradura/estacoes/portal_pilar.glb" id="3"]
[sub_resource type="PlaneMesh" id="PlaneMesh_1"]
size = Vector2(40.0, 40.0)
[node name="Chao" type="MeshInstance3D" parent="."]
mesh = SubResource("PlaneMesh_1")
material_override = ExtResource("1")
[node name="Casa" parent="." instance=ExtResource("2")]
transform = Transform3D(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, -9.0, 0.0, -4.0)
[node name="Portal" parent="." instance=ExtResource("3")]
transform = Transform3D(1.5588456, 0.0, 0.9000001, 0.0, 1.2, 0.0, -0.9000001, 0.0, 1.5588456, 2.5, 0.0, -3.0)
[node name="Camera" type="Camera3D" parent="."]
fov = 60.0
near = 0.2
far = 800.0
current = true
[node name="Sol" type="DirectionalLight3D" parent="."]
light_color = Color(0.8, 0.9, 1.0, 1.0)
light_energy = 2.2
```

```ini
# materiais/piloto_chao.tres
[gd_resource type="StandardMaterial3D" load_steps=2 format=3]
[ext_resource type="Texture2D" path="res://assets/cidades-gregas/texturas/terra_alb.jpg" id="1"]
[resource]
albedo_color = Color(0.42, 0.56, 0.3, 1.0)
albedo_texture = ExtResource("1")
metallic = 0.3
roughness = 0.38
emission_enabled = true
emission = Color(0.06, 0.04, 0.02, 1.0)
```

```ini
# main.tscn
[ext_resource type="Script" path="res://main.gd" id="1"]
[node name="MainPiloto" type="Node3D"]
script = ExtResource("1")
transform = Transform3D(0.9396926, 0.0, 0.34202018, 0.0, 1.0, 0.0, -0.34202018, 0.0, 0.9396926, 1.5, 0.25, -2.0)
```

`project.godot` exportado mantém nome, `run/main_scene="res://main.tscn"`, features 4.7/Forward Plus, display, dotnet, rendering e `[physics] 3d/default_gravity=9.8`; **não** tem `[editor_plugins]` (addon excluído só na cópia temp).

Validação Godot (sempre na pasta exportada temp):

1. `Godot --headless --path "$TMP/godot_export" --import`: **exit 0** (88 s na execução final; 0 ocorrências de `ERROR`/`SCRIPT ERROR` no log; foram importados os 1.584 assets/642 `.import`).
2. `Godot --headless --path "$TMP/godot_export" --quit-after 2 res://piloto_bolso.tscn`: **exit 0**, log só com a linha de versão, sem `ERROR`/`Parse Error`/`Failed loading`.
3. Sonda GDScript temporária `res://probe_piloto.gd` (criada só em `$TMP/godot_export`): **32 ok / 0 falhas / `PROBE_OK`**, sem erros nem leaks no log. Ela confere:
   - cena carrega como `PackedScene`; raiz `PilotoFerradura`/`Node3D` com 5 filhos;
   - `Chao` é `MeshInstance3D`, `mesh` é `PlaneMesh` `size=Vector2(40,40)`, `material_override` é `StandardMaterial3D` com albedo `(0.42,0.56,0.30,1)`, metallic `0.30`, roughness `0.38`, emission `(0.06,0.04,0.02)` ligado e `albedo_texture` real `res://assets/cidades-gregas/texturas/terra_alb.jpg`;
   - `Casa` e `Portal` são instâncias de GLB com `MeshInstance3D` de malha não nula dentro (1 cada), origens `(-9,0,-4)` e `(2.5,0,-3)`, escala do portal `(1.8,1.2,1.8)`, rotação Y 30° (0,52360 rad);
   - `Camera` `fov=60`, `near=0.2`, `far=800`, `current=true`, origem `(0,4,15)`;
   - `Sol` cor `(0.8,0.9,1.0)`, energia `2.2`, origem `(0,8,0)`;
   - `main.tscn` `MainPiloto`/`Node3D`, origem `(1.5,0.25,-2.0)`, rotação Y 20° (0,34907 rad), script presente.
4. `Godot --headless --path "$TMP/godot_export" -s res://scenes/themyscira/testes/teste_core.gd` (sobre o projeto exportado): **exit 0** em 12 s, `CORE OK — 42 verificações`, `FERRADURA: 13 casas (13 kit, 0 fallback)` e `["EstacoesC05: ok", "Vegetacao: ok", "Natureza: ok", "Atmosfera: ok", "TexturasPBR: ok"]`, sem `ERROR`/`SCRIPT ERROR`. O `--import` e o teste rodaram só na cópia exportada temp; o original não recebeu Godot.

## 7. Bugs encontrados e correções no escopo

O piloto real expôs incompatibilidades que não apareciam nos shells da Lady of Steel (9 cenas de 1 nó, sem primitiva/câmera/GLB):

| achado no ensaio | correção pequena e segura |
|---|---|
| `PrimitiveAnima` da ponte só lia `{"type":"BoxMesh","properties":{...}}`; a primitiva nativa do `motor` (`{"type":"plane","size":[40,40]}`) virava `sub_resource type="plane"` e o Godot falhava com `Cannot get class 'plane'` | `godot/src/formato.rs`: `Deserialize` próprio de `PrimitiveAnima` aceita `box/plane/sphere/capsule` do `motor` e normaliza para `BoxMesh`/`PlaneMesh` (`Vector2`)/`SphereMesh`/`CapsuleMesh` + propriedades de texto; mantém o formato da ponte |
| câmera do `motor` usa `active`; a ponte só lia `current`, então `current` saía `false` | `godot/src/formato.rs`: `#[serde(alias = "active")]` em `CameraAnima.current` (e alias `angle`→`spot_angle` em `LightAnima`); `motor/src/cena.rs`: alias `current` em `CameraDef.active` |
| nó `mesh_instance` escrito no Anima com `mesh: *.glb` exportava `ext_resource type="ArrayMesh"` + `mesh = ...`; o Godot carregava a cena com `mesh` **nulo** | `godot/src/exportar.rs`: para nó escrito à mão (sem `meta.godot.mesh_ref`) com modelo de cena (`.glb/.gltf/.scn/.tscn/...`), emite `ext_resource type="PackedScene"` + `[node ... instance=ExtResource(...)]`; nós vindos de importação Godot (`mesh_ref` presente, como no fixture) continuam no caminho antigo |
| `motor` não lia `.tcena` da ponte com primitiva `PlaneMesh`/`BoxMesh`+`properties` | `motor/src/cena.rs`: `Deserialize` próprio de `PrimitiveDef` aceita também o esquema da ponte e serializa no esquema nativo do `motor`; teste novo `motor/tests/piloto_lady.rs` |

Testes adicionados: 3 testes em `godot/src/formato.rs` (primitiva do motor ↔ Godot, câmera `active`) e `motor/tests/piloto_lady.rs` (cena da ponte lida pelo motor e serializada de volta no esquema nativo).

## 8. Verificação dos crates

- `cargo test -p godot_ponte`: **tudo verde** — 23 testes de `lib` (inclui os novos), 9 de `tests/roundtrip.rs` (inclui os fixtures de colisões/câmera/spot, fallback de `main_scene`, `exportar_anima_de` e omissão de `.tmodel`/`.obj`), 1 de `tests/lady_of_steel.rs`, 1 doc-test e o teste do binário; 0 falhas.
- `cargo test -p motor --test piloto_lady`: **1 passou**, 0 falhas.
- `cargo check -p motor --example piloto_lady`: **ok** (só o aviso pré-existente de `gltf.rs` sobre `num` não usado, arquivo de outro fluxo de trabalho).
- `cargo test -p motor` (suíte inteira): **33 passaram, 0 falhas** — 27 testes em `tests/engine3d.rs`, 1 em `tests/piloto_lady.rs` e 5 em `tests/smoke.rs`. A falha antiga de `glb_matrix_em_raiz_e_filho_indices_sequenciais_e_material_branco` não ocorre mais no working tree atual; os testes novos cobrem formas de colisão da ponte lidas pelo motor, câmera ortográfica/`spot_angle`, `main_scene` mínima de fallback, trigger em corpos e recusa de destino não vazio no `export_game`.

## 9. Limitações honestas

- **Mundo procedural/GDScript:** o jogo real da ilha é construído em runtime por ~16 mil linhas de GDScript (mais módulos, MultiMeshes, shaders, `FogVolume`, `WorldEnvironment`, etc.). O piloto **não executa GDScript** nem assa o mundo inteiro; as 9 cenas importadas são shells de 1 nó + script e o `.gd` é copiado byte a byte.
- **Cena de bolso é um subconjunto estático:** 1 piso primitivo, 2 GLBs reais (casa e portal), câmera e luz direcional; não é a ilha jogável. O `.res` binário (28 `RSCC`) é opaco: copiado e contado, sem decodificação; `.gdshader` e `addons/` são copiados sem tradução.
- **Preview opaco:** o `render_preview` do `motor` é rasterizador CPU de triângulos opaco, sem amostrar texturas, sem skinning/animação, sem sombras e com uma luz direcional; o PNG serve como prova de geometria/câmera/luz/material (tingimento por albedo/emissão), não como paridade visual com Forward+ do Godot. A textura `terra_alb.jpg` é referenciada no `.tmat`/`.tres` e verificada no Godot, mas não aparece no PNG CPU.
- **`main.tscn` intencionalmente editada:** a raiz virou `MainPiloto` e ganhou transform; `main_scene` continua `res://main.tscn`. O script do jogo (`main.gd`) não foi executado nesse fluxo; a prova de que o projeto exportado não quebrou é o `teste_core.gd` na `ferradura` (13 casas, 5 módulos) e o `--import`.
- **Roundtrip de nós instanciados:** GLBs exportados como `PackedScene` + `instance` não são expandidos ao reimportar (o `header_extra` `instance` fica em `meta.godot`), como documentado em `GODOT.md`; a ponte também mantém seu esquema próprio para primitivas/câmera em `.tcena`, agora aceito pelo `motor` na leitura.
- **Addon MCP:** removido apenas da cópia temp antes da importação (e ausente do `project.godot` exportado); o projeto original continua com `[editor_plugins]` intacto. Nenhum comando Godot foi rodado no original nem com o addon ativo no piloto.
- **Tempos:** importação/exportação do `godot-ponte` ficaram em ~1 s cada (cópia de 1.584 assets); o `Godot --import` limpo levou 88 s nesta execução e gera ~428 MB de `.godot` na pasta exportada temp; varia conforme cache/máquina. Um rerun de verificação com o script em modo limpeza padrão (sem `PILOTO_MANTER`) confirmou `PILOTO_COMPLETO` e remoção do temp; nesse rerun, com contenção de outros processos `cargo`, os tempos de `cargo` subiram (200 s/152 s/9 s) e o `--import` levou 52 s (`teste_core` 22 s), com os mesmos hashes de artefatos exportados (`1163737...`, `b6ffce3...`, `e088d11...`) e os mesmos 191 hashes do original. O temp é apagado no fim por padrão (nada é versionado além de `docs/LADY_OF_STEEL_PILOTO.md`, `scripts/piloto-lady-of-steel.sh`, `motor/examples/piloto_lady.rs`, `motor/tests/piloto_lady.rs` e das correções em `godot/src/{formato,exportar}.rs`/`motor/src/cena.rs`).

## Arquivos entregues

- `techne/scripts/piloto-lady-of-steel.sh` — piloto reproduzível completo (hash, cópia sem `.godot`, importação, `motor`, exportação, `grep`, Godot headless, sonda, `teste_core`, hash final, limpeza segura).
- `techne/motor/examples/piloto_lady.rs` — edições via `motor`, criação da cena de bolso/material, tolerâncias, `World` + preview PNG.
- `techne/motor/tests/piloto_lady.rs` — compatibilidade de primitiva/câmera ponte → motor.
- `techne/docs/LADY_OF_STEEL_PILOTO.md` — este relatório.
