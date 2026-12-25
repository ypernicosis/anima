# Ponte Godot 4 <-> Anima (`godot_ponte`)

Ponte de compatibilidade que importa um projeto **Godot 4 em texto**
(`project.godot`, `.tscn`, `.tres`, `.gd`, assets) para os formatos nativos do
Anima (`.tanima`, `.tcena`, `.tmat`) e exporta de volta um projeto Godot 4
válido.

- Crate: `techne/godot` (pacote `godot_ponte`, membro `godot` do workspace).
- Dependências: apenas `serde` e `serde_json`.
- Binário/CLI: `godot-ponte`.
- Não depende de `motor` nem de `techne_core`: a integração com a UI/runtime lê
  os mesmos arquivos JSON gerados aqui.

## Uso rápido

### Na UI (Dev Studio → Engine → Jogo 3D)

Na barra da cena, o menu **Godot…** tem:

- **importar projeto Godot…** — escolha a pasta que contém `project.godot`.
  A ponte cria o projeto Anima em `<cofre>/Dev/godot/<slug>` (pasta nova) e o
  abre editável no workspace Jogo 3D; o status mostra o `Relatorio` resumido.
- **exportar para Godot…** — salva o `.tanima`/`.tcena`/`.tmat` atuais e
  escolhe a pasta onde criar um projeto Godot novo
  `<pasta>/<slug>-godot`; a origem nunca é sobrescrita e o status mostra o
  relatório da exportação.

Na CLI:

```sh
cd techne
cargo run -p godot_ponte --bin godot-ponte -- importar <origem_godot> <destino_anima>
cargo run -p godot_ponte --bin godot-ponte -- exportar <origem_anima> <destino_godot>
```

Exemplo:

```sh
cargo run -p godot_ponte --bin godot-ponte -- importar ~/Documents/Lady\ of\ Steel/godot /tmp/lady-anima
cargo run -p godot_ponte --bin godot-ponte -- exportar /tmp/lady-anima /tmp/lady-godot
```

O destino precisa ser uma pasta inexistente ou vazia. A ponte nunca aceita o
destino igual à origem nem dentro dela e nunca escreve na origem — inclusive na
exportação.

Pela API Rust:

```rust
use std::path::Path;
use godot_ponte::{importar_godot, exportar_anima, exportar_anima_de};

let rel = importar_godot(Path::new("jogo_godot"), Path::new("jogo_anima"))?;
println!("{}", rel.resumo("importação"));
println!("{:?}", rel.avisos);

// Prefere projeto.tanima (ou o único .tanima da pasta)
let rel = exportar_anima(Path::new("jogo_anima"), Path::new("jogo_godot_exportado"))?;

// API explícita: usa exatamente este .tanima (absoluto ou relativo à origem),
// mesmo havendo projeto.tanima ou vários .tanima na pasta
let rel = exportar_anima_de(
    Path::new("jogo_anima"),
    Path::new("jogo_anima/custom.tanima"),
    Path::new("jogo_godot_exportado_custom"),
)?;
println!("{}", rel.resumo("exportação"));
```

`Relatorio` traz `cenas`, `nos`, `materiais`, `assets_copiados`,
`recursos_opacos`, `recursos_ignorados` e `avisos`.

`exportar_anima(origem, destino)` continua existindo e delega ao mesmo núcleo
depois de resolver `projeto.tanima` (ou o único `.tanima`); para um `.tanima` de
nome customizado ou quando há vários na pasta, a UI deve chamar
`exportar_anima_de(origem_anima, projeto_path, destino_godot)`.

## Formatos nativos do Anima

O JSON é exatamente o contrato lido pelo motor:

### Projeto — `projeto.tanima`

```json
{
  "format": "anima.projeto",
  "version": 1,
  "name": "Lady of Steel — Godot",
  "main_scene": "cenas/main.tcena",
  "scenes": ["cenas/main.tcena"],
  "assets_dir": "assets",
  "physics": { "gravity": 9.8 },
  "meta": {}
}
```

- `main_scene` e `scenes` são caminhos relativos à pasta do projeto Anima.
- `assets_dir` é sempre `"assets"`.
- `physics.gravity` vem de `[physics] 3d/default_gravity` do `project.godot`
  (padrão `9.8`).
- `meta.godot` guarda o `project.godot` original (seções, chaves, comentários e
  valores crus), o manifesto de assets (`anima` <-> `godot`) e a lista de `.res`
  opacos.

### Cena — `cenas/...tcena`

```json
{
  "format": "anima.cena",
  "version": 1,
  "name": "Main",
  "nodes": [
    {
      "id": "n0",
      "name": "Main",
      "kind": "node3d",
      "parent": null,
      "transform": {
        "translation": [0.0, 0.0, 0.0],
        "rotation": [0.0, 0.0, 0.0, 1.0],
        "scale": [1.0, 1.0, 1.0]
      },
      "visible": true,
      "mesh": null,
      "material": null,
      "primitive": null,
      "script": "scripts/main.gd",
      "camera": null,
      "light": null,
      "collision": null,
      "body": null,
      "meta": {}
    }
  ],
  "meta": {}
}
```

Todos os campos de nó aparecem sempre (valores ausentes viram `null`). `kind` é
um de:

`node3d`, `mesh_instance`, `camera`, `directional_light`, `omni_light`,
`spot_light`, `static_body`, `character_body`, `rigid_body`, `area`,
`collision_shape`, `environment`, `marker`, `script`.

A rotação é um quaternion `[x, y, z, w]`. O `parent` é o `id` do nó pai (a
raiz tem `parent: null`).

Caminhos dentro do nó (`mesh`, `material`, `script`) são relativos à pasta do
projeto Anima (ex.: `assets/box.glb`, `materiais/materials/steel.tmat`,
`scripts/player.gd`). Malhas primitivas embutidas (`BoxMesh`, `SphereMesh`…)
ficam em `primitive`:

```json
{ "type": "BoxMesh", "properties": { "size": "Vector3(10, 0.2, 10)" } }
```

### Câmera, luz e colisão no `.tcena` (campos preservados pelo motor)

- `camera`: `fov`, `near`, `far`, `active`, `projection` e `size`. O motor lê
  `current` como alias de `active` e grava `active`; a ponte lê `active` como
  alias de `current` e grava `current`. `projection` é `"perspective"` (padrão),
  `"orthogonal"` ou `"frustum"` e `size` é o tamanho ortográfico (padrão `1.0`).
  Importar → salvar pelo `motor` → exportar preserva câmera ortográfica.
- `light`: `color`, `energy`, `range`, `angle`, `shadow_enabled` (padrão
  `false`) e, opcionalmente, `attenuation` e `spot_angle_attenuation`. O motor
  aceita `spot_angle` como alias de `angle` e serializa `angle`; a ponte aceita
  `angle` como alias de `spot_angle` e serializa `spot_angle`. Importar →
  salvar pelo `motor` → exportar preserva `spot_angle` (e `shadow_enabled`).
- `collision`: `shape` é um de `box`, `sphere`, `capsule`, `cylinder`,
  `world_boundary`, `convex_polygon`, `concave_polygon` ou `unknown` (mesmos
  nomes no JSON do `motor` e no `CollisionAnima.shape` da ponte), com
  `size`/`radius`/`height` opcionais e `trigger` booleano. O `motor` valida os
  campos opcionais e aceita todas essas formas; na física própria, `cylinder`
  vira cápsula equivalente e `world_boundary`/`convex_polygon`/
  `concave_polygon`/`unknown` são aproximadas por caixa (os vértices/plano
  originais continuam em `meta.godot`, usados ao exportar de volta). O tipo
  original do `[sub_resource]` Godot fica em `meta.godot.collision_shape_type`
  — inclusive para formas desconhecidas, que voltam ao Godot com o tipo e as
  propriedades originais.
- `collision.trigger = true` em `StaticBody`, `RigidBody` ou `CollisionShape`
  avulso torna o volume um gatilho **não sólido** no runtime: não colide, não
  cai e dispara `TriggerEvent` (entrada/saída) com o id do nó, como um `area`.
  Em `CharacterBody` (o controlador do jogador) o flag é ignorado.

Os dados específicos do Godot ficam em `meta.godot` e são usados na exportação
para o roundtrip fiel:

- `type`: tipo Godot original (ex.: `GPUParticles3D`, `Control`);
- `header_extra`: atributos extras do cabeçalho `[node ...]` (ex.: `groups`,
  `instance`, `node_paths`, `index`);
- `properties`: todas as propriedades originais com o texto bruto do valor
  (`[{ "key": "...", "raw": "..." }]`), inclusive desconhecidas;
- `materials`: mapa `propriedade -> .tmat` para `material_override` e
  `surface_material_override/N`;
- `mesh_ref`, `primitive_id`, `collision_sub_id`, `collision_shape_type`,
  `script_ext`, `primary_material_property`.

`meta.godot` da cena guarda `path` (o `res://...tscn` original), `header_attrs`
(como `uid`), `ext_resources`, `sub_resources`, `extra_blocks` (`[connection]`,
`[editable]`, …) e `preamble`.

### `run/main_scene` na importação

- Se `run/main_scene` casa com um `.tscn` convertido, ele vira a `main_scene`.
- Se é um `uid://...` e algum `.tscn` convertido tem esse `uid` no cabeçalho
  `[gd_scene uid="uid://..."]`, a cena correspondente é usada (aviso no
  relatório).
- Se está ausente, não casa com nenhum `.tscn` (ou é um `uid://` desconhecido),
  usa a primeira cena convertida em ordem determinística e registra aviso.
- Se o projeto **não tem nenhum `.tscn`**, gera `cenas/main.tcena` mínima válida
  (`format: "anima.cena"`, `version: 1`, um único nó `node3d` raiz chamado
  `Main`), lista essa cena em `scenes` e a define como `main_scene`, com aviso.
  O `Jogo3D::load_project`/`motor` abre o projeto normalmente.

### Material — `materiais/...tmat`

```json
{
  "format": "anima.material",
  "version": 1,
  "name": "steel",
  "albedo": [0.7, 0.1, 0.1, 1.0],
  "albedo_texture": "assets/steel_albedo.png",
  "metallic": 0.85,
  "roughness": 0.3,
  "emission": [0.2, 0.05, 0.0],
  "meta": {}
}
```

- `albedo_color` -> `albedo` (RGBA);
- `albedo_texture` (quando é `ExtResource`) -> caminho relativo do asset;
- `metallic` e `roughness` -> campos de mesmo nome;
- `emission_enabled` + `emission` -> `emission` (RGB; zeros quando desligado);
- `meta.godot` guarda `resource_type` (`StandardMaterial3D`, `ORMMaterial3D`…),
  `path` do `.tres` original ou `inline_scene`/`inline_id` de um
  `[sub_resource]`, os `ext_resources` e as propriedades brutas (ex.:
  `uv1_scale`, `orm_texture`).

Materiais `.tres` externos viram `materiais/<caminho>.tmat`; materiais
`[sub_resource]` referenciados por nós viram
`materiais/<cena>__<id>.tmat` e voltam como `[sub_resource]` na cena de origem.

## Mapeamento Godot -> Anima

| Godot | Anima (`kind`) | Observações |
| --- | --- | --- |
| `Node3D` | `node3d` | transform/visible/script |
| `Node` | `node3d` (ou `script` se tiver script) | sem transform/visible |
| `MeshInstance3D` | `mesh_instance` | `mesh` (ExtResource) ou `primitive` (SubResource) e materiais |
| `Camera3D` | `camera` | `projection`, `fov`, `near`, `far`, `current`, `size` |
| `DirectionalLight3D` | `directional_light` | `light_color`, `light_energy`, `shadow_enabled` |
| `OmniLight3D` | `omni_light` | + `omni_range`, `omni_attenuation` |
| `SpotLight3D` | `spot_light` | + `spot_range`, `spot_angle`, `spot_attenuation`, `spot_angle_attenuation` |
| `StaticBody3D` | `static_body` | `body: {}` |
| `CharacterBody3D` | `character_body` | `body` com `motion_mode`, `up_direction`, `floor_snap_length`, `max_slides` |
| `RigidBody3D` | `rigid_body` | `body` com `mass`, `gravity_scale`, `freeze`, `freeze_mode`, `lock_rotation`, `linear_damp`, `angular_damp` |
| `Area3D` | `area` | `body` com `monitoring`, `monitorable`, `priority`, `gravity` |
| `CollisionShape3D` | `collision_shape` | `collision` a partir do shape `BoxShape3D`/`SphereShape3D`/`CapsuleShape3D`/`CylinderShape3D`/`WorldBoundaryShape3D`/`ConvexPolygonShape3D`/`ConcavePolygonShape3D`; outros shapes viram `unknown` preservando o tipo em `meta.godot.collision_shape_type` |
| `WorldEnvironment` | `environment` | `environment` e propriedades brutas em `meta.godot` |
| `Marker3D` | `marker` | |
| outros tipos | `node3d` | tipo original em `meta.godot.type`, propriedades preservadas e aviso no relatório |

- `material_override` / `surface_material_override/N` apontando para `.tres`
  `StandardMaterial3D`/`ORMMaterial3D`/`BaseMaterial3D` ou `SubResource` de
  material viram `.tmat`.
- `script = ExtResource(...)` vira o caminho Anima do script (ex.:
  `scripts/player.gd`); o script é copiado como texto e **nunca executado**.
- A hierarquia é preservada por `parent` (id do nó pai).
- `instance=ExtResource(...)` (cena instanciada) é preservado em
  `meta.godot.header_extra`; a cena referenciada também é convertida quando é
  um `.tscn` do projeto.

### Assets, scripts e plugins

- `.gd` (e `.gd.uid`) vão para `scripts/...`; demais arquivos vão para
  `assets/...` (arquivos que já começam com `assets/` mantêm o caminho).
- `addons/` (plugins) é copiado inteiro sob `assets/addons/` sem conversão,
  inclusive `.tscn`/`.tres`/`.gd` internos do plugin.
- `.import`, `.uid`, `.json`, `.cfg`, `.gdshader`, modelos (`.glb`, `.gltf`,
  `.bin`, `.obj`…), texturas e áudio são copiados. Os caminhos originais
  (`res://...`) ficam no manifesto `meta.godot.assets` do projeto.
- `.res` binário é **opaco**: é copiado como está, contado em
  `recursos_opacos`, listado em `meta.godot.recursos_opacos` e gera aviso — não
  é decodificado.
- `.godot/`, `.git/`, `.DS_Store` e `Thumbs.db` são ignorados.
- `.tres` que não são materiais `BaseMaterial3D` (ex.: `Environment`,
  `ShaderMaterial`) são copiados como assets texto, sem virar `.tmat`.

## Exportação

1. Lê `projeto.tanima`, as cenas de `scenes` e todos os `.tmat` da pasta.
2. Restaura os assets do manifesto nos caminhos `res://` originais; arquivos
   extras em `assets/`, `scripts/` ou `addons/` de projetos escritos à mão vão
   para o mesmo caminho relativo.
3. Escreve materiais externos como `.tres` (em `meta.godot.path` ou no caminho
   derivado do `.tmat`) e materiais inline como `[sub_resource]` da cena.
4. Escreve cada `.tscn` com `[gd_scene ... format=3]`, `[ext_resource]`,
   `[sub_resource]`, `[node ...]`, propriedades e blocos extras
   (`[connection]`, `[editable]`…). `load_steps` é recalculado.
   - Nós `mesh_instance` escritos à mão apontando para `.glb`/`.gltf`/`.scn`/
     `.tscn`/`.fbx`/`.dae`/`.blend` sem primitiva/script viram instância
     `PackedScene` (`instance=ExtResource(...)`), não `mesh=ExtResource`.
   - Malhas com extensão não exportável para o Godot (`.tmodel`, `.obj`, ou
     extensão desconhecida sem `ExtResource` original no manifesto) são
     **omitidas** do nó com aviso no `Relatorio`; o nó e seu `transform`
     continuam no `.tscn`, sem gerar `type="Mesh"` nem `PackedScene` inválido.
     O motor lê `.glb` e `.tmodel` (não `.obj`); `.tmodel` não é importável
     pelo Godot.
5. Gera `project.godot` preservando o original de `meta.godot` e atualizando
   `application/config/name`, `application/run/main_scene` e
   `physics/3d/default_gravity`. Projetos Anima escritos à mão ganham um
   `project.godot` mínimo (`config_version=5`, features `4.3`/`Forward Plus`).

Cenas `.tcena` em `cenas/main.tcena` exportam para `res://main.tscn` (o prefixo
`cenas/` sai); se `.tcena` veio de uma importação, `meta.godot.path` manda.
Materiais em `materiais/foo.tmat` exportam para `res://materiais/foo.tres`.

Regras de propriedades na exportação:

- `transform`, `visible`, `script`, `mesh`, `primitive`, `material`,
  `camera`, `light`, `collision` e `body` do Anima têm precedência sobre o
  valor bruto guardado em `meta.godot`;
- o que não é mapeado (ex.: `metadata/_edit_group_`, `cast_shadow`,
  `directional_shadow_mode`, propriedades de `Environment`, `custom_unknown`)
  é reemitido como em `meta.godot.properties`;
- nós de tipos desconhecidos mantêm o `type` original e as propriedades;
- propriedades de câmera/luz/corpo só são escritas quando o campo Anima
  correspondente existe (`camera: Some(...)`, `light: Some(...)`, etc.).

## O que NÃO é suportado

- **GDScript não é executado** nem interpretado: `.gd` é copiado byte a byte.
- **`.res` binário é opaco**: copiado, contado e avisado; sem decodificação.
- **Shaders e plugins** (`addons/`, `.gdshader`) são copiados sem conversão.
- **`ShaderMaterial` e outros `.tres`** não viram `.tmat` (copiados como
  recurso texto; referências são preservadas cruas em `meta.godot`).
- **UI/2D** (`Control`, `Label`, `Button`…): o tipo e as propriedades brutas
  são preservados em `meta.godot`, mas o nó vira `node3d` e não há mapeamento de
  layout/âncoras nem transform 2D.
- **Cenas instanciadas** não são expandidas: o `instance=ExtResource(...)` é
  preservado e o `.tscn` referenciado é convertido como cena separada.
- **Formas de colisão** fora de box/sphere/capsule/cylinder/world_boundary/
  convex/concave (ex.: `SeparationRayShape3D`, `HeightMapShape3D`) viram
  `collision.shape = "unknown"` com o tipo original em
  `meta.godot.collision_shape_type`, e voltam ao Godot com o tipo e as
  propriedades originais; o motor não simula a geometria exata dessas formas
  (aproxima por caixa). Shapes em `.res`/`.tres` externos continuam crus em
  `meta.godot`.
- **Malhas `.tmodel`/`.obj`**: o motor lê `.glb` e `.tmodel` (não `.obj`); a
  exportação Godot omite referências `.tmodel`/`.obj` com aviso (mantendo nó e
  `transform`), pois não geram recurso Godot válido.
- **Animações, partículas, física avançada, malhas procedurais** etc. só
  sobrevivem como propriedades brutas em `meta.godot` (e sub-recursos crus da
  cena), sem campos nativos no `.tcena`.
- **Exportar por cima** de um projeto existente não é permitido: o destino deve
  ser novo ou vazio. Para atualizar um projeto Godot existente, exporte para
  uma pasta nova e compare/mescle depois.
- O destino não pode estar dentro da origem (nem a origem dentro do destino
  quando ele existe).

## Testes

Do diretório `techne/`:

```sh
cargo test -p godot_ponte
cargo clippy -p godot_ponte --all-targets -- -D warnings
cargo fmt -p godot_ponte -- --check
```

- `src/*.rs`: testes unitários de `Variant`, `Documento` (`.tscn`),
  `ProjetoGodot` (`project.godot` com comentários/seções desconhecidas),
  `Transform3D` <-> quaternion/escala, `formato` (JSON exato), `fs_util`.
- `tests/roundtrip.rs`: fixture Godot com todos os tipos de nó mapeados,
  primitivas, materiais externos/inline, `.tres` de ambiente, `.res` opaco,
  plugin, shaders, conexão/editable, nó desconhecido e instância;
  importar -> exportar -> reimportar; projeto Anima escrito à mão; CLI;
  proteções de destino; fixture `colisoes` (todas as formas de colisão,
  câmera ortográfica e spot, incluindo o roundtrip pelo esquema do motor);
  fallback de `main_scene` (uid, ausente e projeto sem `.tscn`);
  `exportar_anima_de` com `.tanima` customizado coexistindo com
  `projeto.tanima`; omissão de malhas `.tmodel`/`.obj` com aviso.
- `tests/lady_of_steel.rs`: integração real com
  `~/Documents/Lady of Steel/godot`; **só roda se a pasta existir/for legível**
  (senão imprime `skip`), sempre copia o projeto para um temporário antes de
  usar a ponte. A pasta original nunca é usada para escrita nem para rodar o
  Godot.
- Validação manual de fumaça no projeto Lady of Steel (Godot 4.7 headless em
  cópia temporária): 9 cenas convertidas/exportadas, 9 nós, 0 materiais `.tres`,
  1.584 assets copiados, 28 `.res` opacos; `Godot --headless --path <export>
  --import` e `--editor --quit` terminaram com código 0.
