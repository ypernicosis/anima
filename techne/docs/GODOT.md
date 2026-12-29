# Ponte Godot 4 <-> Anima (`godot_ponte`)

Ponte de compatibilidade que importa um projeto **Godot 4 em texto**
(`project.godot`, `.tscn`, `.tres`, `.gd`, assets) para os formatos nativos do
Anima (`.tanima`, `.tcena`, `.tmat`) e exporta de volta um projeto Godot 4
válido.

- Crate: `techne/godot` (pacote `godot_ponte`, membro `godot` do workspace).
- Dependências: `serde`, `serde_json` e `motor` (só para **ler** os formatos
  nativos em texto novo; a direção engine → Godot continua sem depender da
  ponte: `motor` não conhece `godot_ponte`).
- Binário/CLI: `godot-ponte`.
- **Ponte opcional**: a tipagem nativa da engine (`.tanima`/`.tcena`/`.trec`/
  `.tmat`/`.tscript`/`.timport`) funciona sem Godot e sem `godot_ponte`. A UI
  expõe estas ações no menu `ponte Godot (opcional)` da barra da cena.
- Leitura: a ponte aceita tanto o JSON legado (`format:"anima.cena"` etc.)
  quanto o texto novo do `motor` (`[tanima format=2]`, `[tcena format=2]`,
  `[trec ... type="Material"]`, inclusive `.tmat`). Ao registrar uma cena ou
  origem num `.tanima` que já está em texto novo, a ponte regrava em texto
  preservando `uid`, `settings`, `autoloads`, `input_map` e `rendering`.
  Arquivos novos criados por importação/exportação da ponte ainda saem em JSON
  legado (o `motor` lê e migra ao salvar).

## Uso rápido

### Na UI (Dev Studio → Engine → Jogo 3D)

Na barra da cena, o menu **ponte Godot (opcional)** tem:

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
cargo run -p godot_ponte --bin godot-ponte -- assar <origem_godot> <destino_anima> res://cena.tscn
```

## Assar cena de runtime (bake) — mundos gerados por GDScript

Muitos projetos Godot têm `.tscn` shells de um nó só e constroem o mundo em
`_ready()` (o caso do Lady of Steel: ~16 mil linhas de GDScript geram terreno,
casas, estações, vegetação, jogador, câmera e HUD). O `importar_godot` comum
não executa GDScript, então a cena importada abre vazia. Para esses casos,
`assar_cena_godot(origem_godot, destino_anima, "res://cena.tscn")` executa o
projeto **em uma cópia temporária** (nunca no original) e grava o mundo
resultante nos formatos nativos:

1. copia o projeto para `${TMPDIR}/opencode/anima-assar-*` (no macOS usa
   `cp -Rc`, clonefile do APFS; se não houver cache `.godot`, roda
   `Godot --headless --path <copia> --import` antes);
2. roda `Godot --headless --path <copia> -s res://.anima_bake.gd -- <cena>`
   (script embutido em `src/bake_anima.gd`): instancia a cena, espera 10
   frames + 2 de física, percorre a árvore e grava `.anima_bake/out.json`,
   exportando malhas procedurais (`ArrayMesh`, primitivas não suportadas,
   `.res`) em GLB via `GLTFDocument.append_from_scene` e texturas de runtime
   (`ImageTexture`) em PNG;
3. converte o JSON para `cenas/<stem>_assado.tcena` (`anima.cena`):
   - `Node3D`/`Node` → `node3d`;
   - `MeshInstance3D` → `mesh_instance` com `primitive` (`BoxMesh`,
     `PlaneMesh`, `SphereMesh`, `CapsuleMesh`), `mesh` GLB de instância (casas,
     estações, `Andromeda_Kid.glb`, etc.) ou GLB assado em
     `<assets_dir>/assados/<stem>/glb/`;
   - `Camera3D` → `camera` (`fov/near/far/current/projection/size`);
   - `DirectionalLight3D`/`OmniLight3D`/`SpotLight3D` → luzes com cor, energia,
     sombra, alcance/ângulo;
   - `StaticBody3D`/`CharacterBody3D`/`RigidBody3D`/`Area3D`/`CollisionShape3D`
     → corpos/colisões (box, sphere, capsule, cylinder; trimesh/convex viram
     `concave_polygon`/`convex_polygon` e o motor aproxima);
   - `WorldEnvironment` → `environment`; `Marker3D`/`Label3D` → `marker` (texto
     em `meta.godot_assado.extra`);
   - `MultiMeshInstance3D` (vegetação/LOD) vira `node3d` com
     `meta.godot_assado.multimesh` (instâncias e malha), fora do preview;
     HUD/`CanvasLayer`/`Control`/`SubViewport` são contados como ignorados;
   - materiais viram `assets/materiais/assados/<stem>_<id>.tmat`: `BaseMaterial3D`
     leva albedo, textura, normal, rugosidade, oclusão, metálica, emissão e
     `meta.godot_assado` (triplanar, vertex color, transparência, shader);
     `ShaderMaterial` gera um `.tmat` de fallback com a cor de um uniforme
     comum e preserva shader + parâmetros em `meta.godot_assado`;
4. registra a cena nova em `projeto.tanima` (`scenes`), sem alterar a cena
   original nem o `project.godot`.

No dev studio (Engine → Jogo 3D), depois de `importar projeto Godot…`, o menu
**Godot… → assar cena em runtime…** executa o bake da cena ativa (que precisa
ter `meta.godot.path`) em segundo plano e abre a cena assada; o caminho do
projeto Godot original é lembrado da importação na sessão (ou pedido de novo).
A CLI `godot-ponte assar <origem_godot> <destino_anima> <res://cena.tscn>`
faz o mesmo.

Limites honestos do bake: GDScript não roda no motor (lógica, input, HUD,
mapa e animações de script ficam de fora), MultiMesh/LOD não são desenhados
no preview, `ShaderMaterial` não é traduzido (fallback de cor), skinning/
animação de GLB não é reproduzida no `.tcena` e o preview CPU continua com
uma luz direcional e sem névoa volumétrica. O original Godot continua sendo a
fonte da verdade; o bake é um retrato navegável/editável do mundo gerado.
O `projeto.tanima` gerado mantém a `main_scene` original; a cena assada entra
como cena extra selecionável no combo de cenas.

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

O contrato histórico da ponte é JSON, ainda aceito pelo `motor` e por esta
crate. A engine também grava o texto tipado novo descrito em
`docs/TIPAGEM_ARQUIVOS.md`; a ponte lê os dois. O JSON abaixo é exatamente o
contrato DTO interno usado na importação/exportação:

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
  Para mundos gerados em runtime, use o bake (`assar_cena_godot` / CLI `assar`
  / menu Godot do Jogo 3D), que roda o Godot headless em cópia temporária e
  converte o resultado em `.tcena`/`.tmat`/GLB; a lógica GDScript em si continua
  sem rodar no motor.
- **`.res` binário é opaco**: copiado, contado e avisado; sem decodificação.
- **Shaders e plugins** (`addons/`, `.gdshader`) são copiados sem conversão.
- **`ShaderMaterial` e outros `.tres`** não viram `.tmat` (copiados como
  recurso texto; referências são preservadas cruas em `meta.godot`).
- **UI/2D** (`Control`, `Label`, `Button`…): o tipo e as propriedades brutas
  são preservados em `meta.godot`, mas o nó vira `node3d` e não há mapeamento de
  layout/âncoras nem transform 2D.
- **Cenas instanciadas** não são expandidas: o `instance=ExtResource(...)` é
  preservado e o `.tscn` referenciado é convertido como cena separada.
- **Extras do formato texto novo** (instâncias de subcena, `groups`, `owner`,
  `unique_name_in_owner`, `node_paths`, propriedades extras desconhecidas,
  `[ext_resource]`/`[sub_resource]` embutidos e recursos `.trec`/`.tscript`/
  `.timport` que não sejam Material) são preservados pela engine (`motor`),
  mas a ponte opcional só mapeia o subconjunto histórico do DTO ao exportar
  para Godot; eles não são recriados no `.tscn`.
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
  `Transform3D` <-> quaternion/escala, `formato` (JSON exato), `fs_util` e
  `nativo` (leitura de `.tanima`/`.tcena`/`.tmat` em texto novo e gravação
  que preserva o formato texto do `.tanima`).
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
