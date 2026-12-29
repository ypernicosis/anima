# Tipagem nativa de arquivos — Godot → techne (motor)

A engine 3D do `techne` (crate `motor`) tem **tipagem própria** para projeto,
cenas, recursos, materiais, scripts e sidecars de importação. A semântica é
equivalente à do Godot (seções, `Variant`, `UID`, `NodePath`,
`ExtResource`/`SubResource`, hierarquia de nós, `pack`/`instantiate`,
`get_setting`/`set_setting`), mas **sem interoperabilidade com Godot** e sem
depender de `godot_ponte`/Godot instalado.

- Nenhum formato novo é JSON: o motor grava **texto determinístico** em seções
  (`[tipo attr=valor]` + `chave = Variant`), com escrita atômica (tmp + rename).
- JSON legado (`format:"anima.projeto"`, `anima.cena`, `anima.material` v1) é
  aceito na leitura e migrado ao salvar. `to_json_pretty`/`from_json` continuam
  existindo para compatibilidade e testes.
- `.tcena` é **exclusivo do motor** (`anima.cena`). Um JSON
  `format:"techne.tcena"` (projeto de construção de cidade/cenários) é recusado com
  erro claro apontando `.tcidade`; a ferramenta de cidade/cenários migra para `.tcidade`/JSON
  `techne.tcidade`.

## Matriz Godot → techne

| Godot | techne (extensão) | Tipos/funções públicas | Migração / leitura legada | Testes |
|---|---|---|---|---|
| `project.godot` | **`.tanima`** (projeto) | `project::Project` (`format="anima.projeto"`, `version=2`, `uid: Uid`, `name`, `main_scene`, `scenes`, `assets_dir`, `physics.gravity`, `meta`, `settings: BTreeMap<String, Variant>`, `autoloads`, `input_map`, `layer_names`, `rendering`, `extra_sections`); `Project::new/load/from_json/from_text/to_text/to_json_pretty/save/normalize/validate/resolve`; `get_setting(&str) -> Option<Variant>` / `set_setting(&str, Variant) -> Result<(), String>` | `load` detecta `{` (JSON v1 → migra para v2), `[tanima` (texto) ou erro claro para `[tcena`/outro. `save` grava texto atômico; `from_json`/`to_json_pretty` seguem aceitando JSON legado. UID ausente em arquivo antigo vira determinístico (tipo+caminho/nome) e é gravado ao salvar. | `motor/src/project.rs` (unit), `motor/tests/engine3d.rs` (`projeto_tanima_roundtrip_e_defaults`, bundle) |
| `PackedScene` / `.tscn` | **`.tcena`** (cena) | `cena::Cena` (`format="anima.cena"`, `version=2`, `uid`, `name`, `root: Option<String>`, `nodes`, `meta`, `ext_resources: Vec<ExtResource>`, `sub_resources: Vec<SubResource>`, `extra_sections`); `Cena::new/load/from_json/from_text/to_text/to_json_pretty/save/validate/normalize/pack/instantiate/instantiate_in`; `root_id()`, `ext_resource(id)`, `sub_resource(id)`, `resolve_ext_path(id)` | `from_text` usa `[tcena]`, `[ext_resource]`, `[sub_resource]`, `[node]`; `[node]` usa `type="Node3D"` etc (`NodeKind::godot_name/parse` aceitam nomes Godot e snake_case). JSON legado `anima.cena` v1 aceita e migrado. `save` grava texto atômico; `pack` alias de `to_text`; `instantiate`/`instantiate_in(root)` expandem `instance` de subcena. | `motor/src/cena.rs` (unit), `motor/tests/engine3d.rs` |
| `Resource` / `.tres` | **`.trec`** (recurso tipado) | `resource::ResourceDoc` (`format="anima.resource"`, `version=1`, `uid`, `type_`, `properties: BTreeMap<String, Variant>`, `ext_resources`, `sub_resources`, `extra_sections`); `ResourceDoc::new/from_text/to_text/load/save/from_json/to_json_pretty/get/set/ext_resource/sub_resource`; `ResourceType` = `String`/constantes (`Material`, `Mesh`, `Environment`, `Texture`, `Animation`, `Script`, ...) | Texto `[trec format=1 uid="..." type="..."]`; seções `[ext_resource]`/`[sub_resource]` e propriedades tipadas. Seções desconhecidas preservadas em `extra_sections`. | `motor/src/resource.rs` (unit) |
| `Material` / `.tres` Material | **`.tmat`** (alias legado) → **`.trec`** | `material::Material` (campo novo `uid: Uid`); `Material::load/from_json/from_text/to_json_pretty/save/to_text/to_resource_doc/from_resource_doc`; `ResourceSaver::save_material` | `.tmat` é alias legado de Material: aceita JSON `anima.material` v1 e texto `[trec ... type="Material"]`/`[tmat ...]`; `save` grava sempre `.trec` textual atomicamente, mesmo mantendo a extensão `.tmat`. Albedo vira `Color`, emissão `Vector3`, texturas viram `ExtResource("tex_N")` + `[ext_resource type="Texture" path="res://..."]`. `World`/`preview3d`/`game` seguem via `Material::load`. | `motor/src/material.rs` (unit), `motor/tests/engine3d.rs` (`material_tmat_roundtrip_e_defaults`, `material_com_mapas_de_relevo...`, bundle) |
| `Script` / GDScript `.gd` | **`.tscript`** (metadado tipado) | `script::ScriptDoc` (`uid`, `extends`, `class_name`, `signals: Vec<SignalDef>`, `exports: Vec<ExportDef>`, `methods: Vec<MethodDef>`, `extra`), `SignalDef { name, params }`, `ExportDef { name, type_, default, hint }`, `MethodDef { name, params, return_type, body, is_static }`; `ScriptDoc::parse_source/to_source/from_text/to_text/load/save/to_json_pretty/from_json/to_resource_doc/from_resource_doc` | Parser GDScript-like básico (linhas `extends`, `class_name`, `signal`, `@export [anotação] var`, `func`/`static func` com corpo por indentação; comentários `#` preservados no corpo; `var`/`const` legados em `extra`). `load` aceita `[tscript`, JSON ou `.gd`/GDScript puro (migra ao salvar). `Node.script` aceita `.tscript` e `.gd` (caminho validado; execução não existe — ver lacunas). | `motor/src/script.rs` (unit) |
| `.import` | **`.timport`** (sidecar de importação) | `import::ImportSidecar` (`uid`, `source`, `importer`, `options: BTreeMap<String, Variant>`, `dest`, `hash: String`, `needs_reimport: bool`); `for_source/for_source_at`, `current_hash/current_hash_at`, `check_reimport/check_reimport_at`, `from_text/to_text/load/save`, `to_resource_doc/from_resource_doc` | Texto `[timport format=1 uid="..."]` com propriedades (inclusive `options` como dicionário). Hash determinístico FNV-1a 64 duplo sobre caminho + opções + conteúdo do arquivo (se existir). `load` de arquivo ausente/corrompido devolve `Err` sem panic. | `motor/src/import.rs` (unit) |
| `Variant` | texto `Variant` em qualquer arquivo | `variant::Variant`: `Nil`, `Bool`, `Int(i64)`, `Float(f64)`, `String`, `NodePath`, `Vector2/3/4`, `Color`, `Quaternion`, `Transform3D(Transform3D { basis: [[f32;3];3], origin })`, `Aabb`/`AABB`, `Rect2`, `Array`, `Dictionary(BTreeMap<String,Variant>)`, `PackedByteArray/Int32Array/Int64Array/Float32Array/Float64Array/StringArray/Vector2Array/Vector3Array/ColorArray`, `ExtResource(id)`, `SubResource(id)`, `Object(type, props)`. `Variant::parse(&str) -> Result<Variant, ParseError>`, `format()/to_text()`, `from_json(&Value)`/`to_json()`, `as_*`. `ParseError { line, column, message }` | Sintaxe estilo Godot (`Vector3(1, 2, 3)`, `Transform3D(...)`, `AABB(...)`, `Rect2(...)`, `Packed*(...)`, `ExtResource("id")`, `SubResource("id")`). Floats sempre saem com ponto/expoente (`format_f64` usa a representação curta de `f32` quando exata, garantindo roundtrip). Comentários `;`/`#` fora de strings; números negativos/científicos/`_`; escapes `\n \t \" \\ \u{...}`/`\uXXXX`. Dicionário formata chaves ordenadas por `BTreeMap`. | `motor/src/variant.rs` (unit) |
| `NodePath` | `Variant::NodePath(String)` + `Node.node_paths: Vec<String>` | `Variant::NodePath` em strings `NodePath("...")`; em nó, `node_paths` como `PackedStringArray(...)`/`NodePath`/array | Preservado em `extra_properties`/`node_paths`; não é resolvido em runtime (sem grafo de cena executável completo). | `motor/src/variant.rs`, `motor/src/cena.rs` |
| `ResourceUID` / `uid://` | `uid::Uid` | `Uid::parse/is_valid/from_seed/generate/as_str/key/validate`, `Display`, `Default`, serde como string. UID em `Project`, `Cena`, `Material`/`ResourceDoc`, `ScriptDoc`, `ImportSidecar`, `ExtResource`/`SubResource` | Geração determinística sem relógio/`rand` (FNV-1a 64 duplo → `uid://` + 32 hex). Renomear/mover arquivo preserva o UID interno; `ResourceLoader::rename_path` atualiza cache/índice; arquivos antigos sem UID recebem UID derivado de tipo+caminho/nome e o gravam ao salvar. | `motor/src/uid.rs` (unit), `motor/src/resource.rs` |
| `ResourceLoader` / `ResourceSaver` | APIs Rust | `resource::ResourceLoader::new(root: PathBuf)`, `load(&Path) -> Result<Arc<ResourceDoc>, String>`, `load_by_uid(&str) -> Result<(PathBuf, Arc<ResourceDoc>), String>`, `resolve_uid_or_path(Option<&str>, Option<&str>)`, `rename_path(old, new)`, `save(doc, path)`, `save_document`, `invalidate(path)`, `clear()`, `root()`; `resource::ResourceSaver::save(doc, path)` (atômico), `save_with_loader`, `save_material` | Cache `HashMap<PathBuf, Arc<ResourceDoc>>` + índice de UID; `load_by_uid` varre a raiz procurando `.trec`/`.tmat`/`.tcena`/`.tscript`/`.timport` cujo cabeçalho tenha o UID; fallback por caminho em `resolve_uid_or_path`. `load` aceita `.trec`, `.tmat` (JSON legado ou texto), `.tcena` (tipo `Scene`), `.tscript` (tipo `Script`), `.timport` (tipo `Import`). | `motor/src/resource.rs` (unit), `motor/tests/engine3d.rs` |
| `Node` (árvore, `parent`, `owner`, `groups`, `unique_name_in_owner`) | `cena::Node` | Campos existentes (`id`, `name`, `kind`, `parent: Option<String>`, `transform`, `visible`, `mesh`, `material`, `primitive`, `script`, `camera`, `light`, `collision`, `body`, `meta`) + novos `owner: Option<String>`, `groups: Vec<String>`, `unique_name_in_owner: bool`, `instance: Option<String>`, `node_paths: Vec<String>`, `extra_properties: BTreeMap<String, Variant>` | `parent` é o id do nó (não caminho Godot); `owner="."`/id/nome; raiz `root_id()` usa `root` explícito ou primeiro nó sem `parent`. Validação rejeita parent/owner inexistente, ciclo, grupo/path vazio e caminho inseguro. `extra_properties` preserva propriedades desconhecidas no roundtrip. | `motor/src/cena.rs` (unit), `motor/tests/engine3d.rs` |
| `ExtResource` / `SubResource` | `resource::ExtResource` / `SubResource` | `ExtResource { id, type_, path, uid, properties }`, `SubResource { id, type_, path, uid, properties }`; usados em `Cena` e `ResourceDoc`; `Cena::resolve_ext_path(id)`; `ResourceDoc::ext_resource/sub_resource` | `[ext_resource type="..." path="res://..." id="..." uid="..."]` e `[sub_resource type="..." id="..."]` com propriedades tipadas. Em nós, `mesh/material/script` aceitam `ExtResource("id")`, `SubResource("id")` (guardado como `sub://id`) ou string legada; `instance` aceita `ExtResource`, `res://`/relativo ou `uid://`. `World` resolve `ExtResource` por caminho e `SubResource` de material/malha embutidos. | `motor/src/cena.rs`, `motor/src/resource.rs`, `motor/src/world.rs`, `motor/tests/engine3d.rs` |
| Subcena / `instance` / `pack()` / `instantiate()` | `Cena::instance`, `Cena::pack`, `Cena::instantiate`, `Cena::instantiate_in` | `Node.instance: Option<String>`; `Cena::pack(&self) -> Result<String, String>`; `Cena::instantiate(&self) -> Result<Cena, String>` (resolve no diretório atual) e `instantiate_in(root)` (usado por `World`) | `instantiate` clona sem instâncias; com instâncias carrega a subcena (por caminho relativo/`res://` ou UID via `ResourceLoader`) e insere os nós como filhos (`<id>_<id>`), limpando `instance` no nó pai; preserva `uid`/`ext_resources`/`sub_resources` (dedup/renomeia conflitos). `World::from_project_and_scene` expande automaticamente. | `motor/src/cena.rs` (unit), `motor/tests/engine3d.rs` |
| `ProjectSettings.get_setting/set_setting` | `Project::get_setting` / `Project::set_setting` | Caminhos: `application/config/name`, `application/run/main_scene`, `application/config/scenes`, `application/config/assets_dir`, `application/config/features`, `physics/3d/default_gravity`, `autoload/<Nome>`, `input/<acao>`, `layer_names/...`, `rendering/...`, e caminhos desconhecidos | Campos conhecidos ficam sincronizados com `name/main_scene/scenes/assets_dir/physics.gravity/autoloads/input_map/layer_names/rendering`; `set_setting` valida tipo/caminho antes de mutar (valor inválido retorna `Err` sem corromper). Caminhos desconhecidos vão para `settings` (seção `[settings]` preservada). | `motor/src/project.rs` (unit) |
| Bundle `anima.game` v2 | pasta com `manifest.json` | `game::export_game(project_path, out_dir)`, `import_game(dir)`, `import_project(dir)`/`load_bundle_project(dir)`, `import_world(dir)`, `GameManifest` (campos novos `resources`, `imports` com default) | Export grava `.tanima`/`.tcena`/`.tmat`/`.trec`/`.tscript`/`.timport` em texto novo (não `to_json_pretty`), inclui recursos referenciados por `ExtResource`/nós, texturas de material, cenas extras/instâncias e varre `.timport` do projeto. Import lê bundles antigos (JSON) e novos (texto) via `load`/`from_text`. | `motor/tests/engine3d.rs` (bundle) |

## Exemplos curtos dos formatos

`.tanima` (projeto):

```text
[tanima format=2 uid="uid://..."]
[application]
config/name = "Meu Jogo"
run/main_scene = "res://cenas/main.tcena"
config/scenes = PackedStringArray("res://cenas/main.tcena", "res://cenas/extra.tcena")
config/assets_dir = "assets"
[autoload]
Player = "*res://scripts/player.tscript"
[input]
pular = {"deadzone": 0.5, "events": []}
[layer_names]
3d_physics/layer_1 = "mundo"
[physics]
3d/default_gravity = 9.8
[meta]
data = {}
```

`.tcena` (cena):

```text
[tcena format=2 uid="uid://..." name="mundo" root="mundo"]
[ext_resource type="Material" path="res://materiais/parede.tmat" id="mat_1" uid="uid://..."]
[sub_resource type="BoxMesh" id="Box_1"]
size = Vector3(1, 1, 1)
[node name="Mundo" type="Node3D" id="mundo" groups=["level"] unique_name_in_owner=true]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)
visible = true
[node name="Caixa" type="MeshInstance3D" id="caixa" parent="mundo" owner="mundo"]
material = ExtResource("mat_1")
primitive = {"size": Vector3(1, 2, 3), "type": "box"}
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)
visible = true
```

`.trec` (recurso/Material):

```text
[trec format=1 uid="uid://..." type="Material"]
albedo = Color(0.2, 0.3, 0.8, 1.0)
albedo_texture = ExtResource("tex_1")
metallic = 0.25
name = "parede"
roughness = 0.6
[ext_resource type="Texture" path="res://texturas/ladrilho.png" id="tex_1" uid="uid://..."]
```

`.tscript` (script):

```text
[tscript format=1 uid="uid://..."]
extends = "Node3D"
class_name = "Player"
signals = [{"name": "morreu", "params": [{"name": "motivo", "type": "String"}]}]
exports = [{"name": "vida", "type": "int", "default": 100}]
[method name="_ready" return_type="void"]
params = []
body = "print(\"oi\")"
```

`.timport` (sidecar):

```text
[timport format=1 uid="uid://..."]
source = "assets/texturas/grama.png"
importer = "Texture"
dest = "importados/grama.tres"
hash = "0123456789abcdef0123456789abcdef"
needs_reimport = false
options = {"compress": true}
```

## Lacunas honestas

- **Sem runtime GDScript**: `.tscript` é metadado tipado (declarações, exports,
  assinaturas e corpo textual); o motor **não executa** scripts nem emite
  sinais/chamadas. `Node.script` só guarda/valida o caminho.
- **Sem interoperabilidade com Godot**: os formatos são próprios do `motor`;
  não há leitura/escrita direta de `.tscn`/`.tres`/`project.godot` aqui. A
  conversão histórica vive em `techne/godot` (fora deste escopo) e arquivos
  `.gd` legados são apenas migrados como texto/metadado.
- **Física/colisão/recursos embutidos**: `SubResource` de material/malha cobre
  os tipos simples usados pelo preview/play (`Material`, `BoxMesh`,
  `SphereMesh`, `CapsuleMesh`, `PlaneMesh`); ambientes/shapes avançados ficam
  preservados como dados, sem renderização completa.
- **NodePath**: preservado como dado (`node_paths`/`Variant::NodePath`); não há
  resolução automática de caminhos relativos na árvore em runtime.
- **`instantiate()` sem raiz**: `Cena::instantiate()` resolve instâncias a
  partir do diretório atual; para caminhos relativos ao projeto use
  `instantiate_in(root)` (o `World` já usa a raiz do projeto).
- **Scripts/recursos referenciados por UID em cena**: `ExtResource` aceita
  `uid`, mas a resolução automática de `path` por UID em `Cena::load` não
  consulta o `ResourceLoader` (o `ResourceLoader` faz a resolução por UID via
  `load_by_uid`/`resolve_uid_or_path`).
- **Mudança de versão**: projeto/cena passam de `version:1` (JSON legado) para
  `version:2` (texto); `validate` ainda aceita `version:1` para compatibilidade
  de estruturas antigas, mas `normalize`/`load` migram para 2 e `save` grava 2.
- **`.tmat` não é formato separado**: é alias legado; ao salvar vira texto
  `.trec` com `type="Material"` mesmo mantendo a extensão `.tmat`.
- **Integrações**: a UI do Jogo 3D (`techne/src/studios/dev/jogo3d.rs`) já usa
  `Project::load/save`, `Cena::load/save` e `Material::load/save` (portanto
  grava texto novo), com seletores para `.trec/.tmat` e `.tscript/.gd` e
  resumo de UID/autoloads/input/camadas no painel do projeto. A ponte opcional
  `techne/godot` lê texto novo via `motor` (ver `GODOT.md`), mas continua
  externa: o motor não depende dela. `techne/cinematica/**` segue no seu
  documento próprio `.tcidade` (JSON `techne.tcidade`).

## Notas de migração

1. Arquivos JSON antigos (`anima.projeto`, `anima.cena`, `anima.material`) abrem
   normalmente em `Project::load`, `Cena::load`, `Material::load`; o `load`
   detecta o conteúdo por `{` vs `[` e migra para a versão 2.
2. Ao salvar, o texto novo é escrito atomicamente (`.tmp-<pid>` + rename). Não
   há mais JSON na saída de `save`; para exportar JSON legado use
   `to_json_pretty`.
3. Arquivos antigos sem `uid` recebem um UID determinístico do tipo+caminho/nome
   na carga e passam a gravá-lo; mover/renomear depois preserva o UID
   (use `ResourceLoader::rename_path` ou mova o arquivo com o UID já gravado).
4. `Cena::load` recusa `format:"techne.tcena"` (cidade/cenário) com erro explícito:
   migre o projeto de cidade/cenários para `.tcidade` / `format:"techne.tcidade"`.
5. Bundles `anima.game` v2 antigos (com `.tanima`/`.tcena`/`.tmat` JSON) ainda
   importam; bundles novos saem em texto e incluem `.tscript`/`.timport` quando
   referenciados ou presentes no projeto.
6. Testes de formato em `techne/motor/tests/engine3d.rs` foram ajustados para
   ler o texto novo via `load`/`from_text`; os testes de JSON legado usam
   `from_json`/`to_json_pretty`.
