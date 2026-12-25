# Modelagem: o que o Blender faz e o que o techne reescreveu

O **visual studio** tem dois modos. A pintura é o caderno de desenho: pincéis,
camadas, páginas de storyboard, referências e a biblioteca de imagens. A
modelagem é a bancada de objetos: um viewport 3D, uma malha editável, uma
pilha de modificadores e uma câmera orbital.

A referência de arquitetura da modelagem é o **Blender**. Não o atalho, não a
pele: o desenho interno de dados, avaliação e ferramentas. Este documento é o
estudo que orientou a reescrita em Rust; o código original do Blender é GPL e
não foi copiado. O techne implementa as mesmas ideias com tipos próprios
(`techne_core::model`) e mantém a diferença explícita no fim.

## 1. O que existe no código do Blender

O repositório do Blender é grande, mas a espinha é pequena. As pastas que
importam para um modelador:

| pasta | papel |
| --- | --- |
| `source/blender/makesdna/` | **DNA**: a descrição binária das structs (`SDNA`). É o que permite ler e gravar arquivos `.blend` e o que dá ao undo do Blender o formato de “arquivo inteiro em memória”. |
| `source/blender/makesrna/` | **RNA**: uma camada reflexiva sobre as structs. `RNAStruct`, `PropertyRNA` e `PointerRNA` expõem nomes, tipos, intervalos, enums e callbacks. A UI, o Python, os operadores e a animação falam RNA, não `struct` cru. |
| `source/blender/blenkernel/` | o núcleo: `Main` (o banco de data-blocks), `ID`, objetos, malhas, materiais, cenas, coleções, animação, **depsgraph** e modificadores. |
| `source/blender/bmesh/` | a malha de edição: `BMVert`, `BMEdge`, `BMFace`, `BMLoop`, ciclos de disco e radial; `bmo_*` são os operadores de topologia. |
| `source/blender/depsgraph/` | o grafo de dependências: nós de operação, tags de atualização, cópias avaliadas (copy-on-write no 2.8+). |
| `source/blender/editors/` | os `SpaceType` e as ferramentas: `space_view3d`, `object_edit`, `mesh_edit`, `transform`, gizmos, `ED_*`. |
| `source/blender/windowmanager/` | `wmOperatorType`, contexto (`bContext`), modais, passes de evento, telas/áreas/regiões e o undo de operador. |
| `source/blender/blenlib/` | álgebra, listas, arquivos, matemática de curvas e geometria. |
| `source/blender/io/` | OBJ, STL, glTF, etc. |

O resto é consequência: o `bpy` é uma fachada RNA; o Grease Pencil e o sculpt
são editores; o Cycles é um renderizador. Para um modelador, os seis primeiros
são o alicerce.

## 2. Data-blocks e `Main`

No Blender quase tudo é um **ID**: `Object`, `Mesh`, `Material`, `Image`,
`Camera`, `Light`, `Collection`, `Scene`, `World`. Cada ID tem nome, contagem
de usuários, flag de “fake user” e um lugar em uma lista de `Main`. Um objeto
não contém a malha: ele **aponta** para uma malha. Dois objetos podem
compartilhar a mesma malha; apagar um objeto não apaga a malha se outro a usa.

No techne:

```rust
pub struct Main {
    pub objects: Vec<Object>,
    pub meshes: Vec<MeshData>,
    pub materials: Vec<Material>,
    pub collections: Vec<Collection>,
    pub next_id: Id,
    pub revision: u64,
    pub geometry_revision: u64,
}
```

`Object` guarda `mesh: Option<Id>`, `materials: Vec<Id>`, `modifiers`,
`transform`, `collection`, `visible` e `selected`. `MeshData` guarda o `BMesh`.
`Material` guarda cor, rugosidade, metalicidade e a imagem de textura. Os ids
são inteiros estáveis; as listas são os arrays do `Main`. A escolha evita
`Rc<RefCell<...>>` espalhado e deixa o undo ser um clone previsível.

`revision` muda com qualquer edição; `geometry_revision` só muda quando a
malha ou a pilha mudam. O viewport usa a segunda para não reconstruir a
geometria quando só a câmera ou um transform se move — a mesma separação que
o depsgraph do Blender faz entre “o dado” e “a avaliação”.

## 3. RNA: a propriedade como caminho

A UI genérica do Blender não tem um `if` por campo. Ela pergunta ao RNA:

```c
PointerRNA ptr = RNA_id_pointer_create(&ob->id);
PropertyRNA *prop = RNA_struct_find_property(&ptr, "location");
RNA_property_float_set(&ptr, prop, 0, x);
```

O techne mantém uma versão pequena e tipada disso:

```rust
pub enum PropValue { Float(f32), Vec3([f32; 3]), Bool(bool), Text(String) }

main.get_prop(id, "location/y")  // -> PropValue::Float
main.set_prop(id, "scale/x", PropValue::Float(2.0))
```

Os caminhos existentes são `location`, `rotation`, `scale` (com `/x`, `/y`,
`/z`), `name` e `visible`. O teste `a_rna_le_e_escreve_a_posicao` cobre a
ida e a volta. A UI do inspetor ainda escreve structs direto para ser curta,
mas os operadores e o painel podem usar o caminho; a arquitetura está lá.

## 4. Depsgraph: original × avaliado

O Blender tem duas cópias de uma cena: o **original** (o que o usuário edita)
e o **avaliado** (o que o viewport desenha). O depsgraph:

1. constrói nós por objeto e por componente (transform, geometria, câmera,
   luz, mundo);
2. liga as dependências (pai → filho, modificador → resultado, material →
   shader);
3. marca nós sujos quando algo muda;
4. avalia só o que está sujo, em ordem topológica;
5. devolve `Depsgraph` com objetos avaliados para o render e para a UI.

No techne, a avaliação é uma função pura sobre o `Main`:

```rust
pub fn eval_mesh(&self, id: Id) -> Option<BMesh> {
    let obj = self.object(id)?;
    let mesh = self.mesh(obj.mesh?)?;
    if obj.modifiers.is_empty() { return Some(mesh.bm.clone()); }
    Some(apply_stack(&mesh.bm, &obj.modifiers))
}
```

A malha base fica intacta. O modo **editar** desenha essa base (a “cage”); o
modo **objeto** desenha `eval_mesh`, com a pilha aplicada. A câmera e os
transforms são aplicados na hora do desenho, pela matriz do objeto. A
`geometry_revision` é a tag que evita reavaliar o que não mudou.

O cache é o do viewport: a textura só é re-renderizada quando a chave
(revisão, seleção, câmera, tamanho, modo) muda. Um `BMesh` grande não é
copiado a cada quadro; ele é copiado quando a geometria muda.

## 5. BMesh: a malha de edição

A malha do Blender não é uma lista de triângulos. É uma **b-rep**:

- `BMVert`: posição, flags;
- `BMEdge`: dois vértices, flags;
- `BMFace`: um ciclo de `BMLoop`;
- `BMLoop`: um vértice, uma aresta, a face, o próximo e o anterior;
- o **disk cycle** liga as arestas em volta de um vértice;
- o **radial cycle** liga as faces em volta de uma aresta.

Isso permite responder “quais faces tocam esta aresta?”, “qual é o anel de
quads?” e “esta malha é manifold?” sem varrer tudo. Os operadores de `bmesh`
(`bmo_extrude.c`, `bmo_inset.c`, `bmo_subdivide.c`, `bmo_bevel.c`,
`bmo_loopcut.c`) trabalham nessa estrutura e marcam as flags de seleção.

O techne usa uma b-rep explícita, um pouco menor:

```rust
pub struct BMVert { pub co: V3, pub sel: bool }
pub struct BMEdge { pub a: u32, pub b: u32, pub sel: bool }
pub struct BMFace { pub verts: Vec<u32>, pub sel: bool, pub material: u16, pub smooth: bool }
pub struct BMesh  { pub verts: Vec<BMVert>, pub edges: Vec<BMEdge>, pub faces: Vec<BMFace> }
```

A face guarda o **loop** de vértices na ordem; a tabela de arestas é única e
reconstruída das faces (`rebuild_edges`), preservando a seleção das arestas
que continuam existindo. `face_edges`, `edge_faces` e `vert_faces` derivam a
adjacência quando um operador precisa. É a decisão de engenharia central: um
pouco menos de informação permanente, muito menos chance de ciclos
inconsistentes; os operadores chamam `compact()` no fim para remover vértices
soltos e normalizar os índices.

### Os operadores

| operador | o que faz | arquivo |
| --- | --- | --- |
| **extrudar** | separa a região selecionada, cria as paredes só na borda, move a tampa pela normal e mantém o material | `bmesh.rs` |
| **inset** | encolhe cada face para o centro, cria o anel de quads e o miolo, com profundidade opcional | `bmesh.rs` |
| **subdividir** | insere o ponto médio em cada aresta que toca a seleção, atualiza os vizinhos e transforma cada face em um quad por canto | `bmesh.rs` |
| **corte em anel** | caminha pelo anel de quads opostos, insere os pontos médios e divide cada quad em dois, selecionando o novo anel de arestas | `bmesh.rs` |
| **faca (bisect)** | corta cada face que cruza um plano pelos pontos de interseção das arestas, cria os vértices/arestas do corte e os deixa selecionados; `bisect_plane(ponto, normal)` devolve quantas faces foram divididas (`0` = o plano não cruza a malha). Na UI, o arrasto de tela vira plano da câmera: perspectiva usa o plano pelo olho com `cross(d1, d2)`; ortográfica usa `cross(d, o2 - o1)` passando por `o1`; linha nula ou degenerada não corta | `bmesh.rs` |
| **juntar** | funde os vértices selecionados no centro, remove faces degeneradas e compacta | `bmesh.rs` |
| **preencher** | ordena um anel fechado de arestas e cria um n-gon com a orientação oposta ao vizinho | `bmesh.rs` |
| **excluir** | remove as faces tocadas pela seleção (face, aresta ou vértice) e compacta | `bmesh.rs` |
| **recalcular normais** | usa o volume assinado para decidir o lado de fora e inverter o que for preciso | `bmesh.rs` |
| **inverter** | inverte as faces selecionadas (ou todas) | `bmesh.rs` |

Os testes fixam o resultado topológico: um cubo extrudado tem 12 vértices, 10
faces e 20 arestas; um inset de uma face tem 10 faces; subdividir um plano dá
4 quads e 9 vértices; o corte em anel de um cubo dá 10 faces e 20 arestas; o
chanfro de um cubo dá 26 faces.

## 6. Modificadores

No Blender, um modificador é um `ModifierTypeInfo` com callbacks de
`init`, `modify_mesh`, `deform`, etc.; a pilha é avaliada na ordem. No techne:

```rust
pub enum Modifier {
    Subsurf { levels: u8 },
    Mirror { axis: u8, merge: f32 },
    Array { count: u32, offset: [f32; 3] },
    Solidify { thickness: f32 },
    Bevel { width: f32 },
    Boolean { op: BooleanOp, with: Id },
}
```

- **subdivisão de superfície**: Catmull-Clark. Pontos de face, pontos de
  aresta (média dos dois vértices e das duas faces), pontos de vértice
  `(F + 2R + (n-3)P)/n`; na borda, a regra 6/8 + 1/8 + 1/8. Qualquer n-gon
  vira quads.
- **espelho**: duplica a geometria no eixo, compartilha os vértices dentro da
  margem de fusão e inverte a ordem das faces espelhadas.
- **matriz**: repete a malha `count` vezes com o offset.
- **espessura**: duplica a casca para dentro, inverte as faces internas e
  fecha as bordas com quads.
- **chanfro**: encolhe cada face, liga cada aresta com um quad e fecha cada
  canto com um polígono; uma passada, que é o que um blockout de hard surface
  pede.
- **booleano**: união, subtração (`Subtract`) ou interseção (`Intersect`)
  contra outro objeto de malha, via CSG por BSP em `boolean.rs`. O alvo é
  avaliado (inclusive com os modificadores dele) e levado ao espaço local do
  objeto pelo transform relativo; alvo ausente, não-malha, autorreferência ou
  ciclo deixam a malha passar intacta. Na UI o chip "booleano" nasce com
  subtração e alvo no primeiro outro objeto de malha, e o painel troca operação
  e alvo por chips/combo sem sair da pilha.

A pilha é uma lista no objeto; o painel permite subir, descer e remover. O
modo editar mostra a malha original; o modo objeto mostra o resultado
avaliado.

## 7. Operadores, contexto e modal

No Blender, um operador é um `wmOperatorType` com `idname`, `poll`, `exec`,
`invoke` e `modal`. O `poll` responde “faz sentido agora?”; o `invoke` pode
entrar em modo modal (arrastar, digitar números, soltar). O contexto
(`bContext`) diz qual objeto está ativo, qual editor, qual modo.

O techne faz o mesmo com menos cerimônia:

- o **contexto** é `Scene { main, mode, elem, edit_object }` mais a seleção
  guardada nas flags (`Object.selected`, `BMesh` flags);
- os **operadores** são métodos do `Model` (`extrude_region`, `inset`,
  `loop_cut`, `delete_selected`, ...), chamados pela UI ou pelos atalhos;
- o **modal** é o `DragKind`: `Transform`, `Extrude`, `Inset`, com um clone da
  malha ou dos transforms no início. Cada quadro restaura o original e
  reaplica o valor do arrasto; soltar fecha o operador. A **faca** é um gesto
  próprio: o arrasto desenha a linha na tela e, ao soltar, `knife_plane`
  converte a linha no plano de corte, `BMesh::bisect_plane` corta a malha em
  edição e só aí um snapshot de undo é empilhado (linha que não cruza não
  suja a pilha). Em modo objeto com malha ativa, o gesto entra em edição
  automaticamente;
- o **undo** é um snapshot do `Main` (objetos, malhas, materiais, coleções,
  `next_id`) antes da operação. É o “memfile undo” do Blender em escala de
  brinquedo, não um log de comandos: simples, previsível e suficiente para
  uma cena de modelagem.

## 8. Espaços, áreas e regiões

A UI do Blender não é uma janela monolítica. `bScreen` contém `ScrArea`s;
cada área tem `ARegion`s (barra de ferramentas, cabeçalho, janela, barras) e
um `SpaceType`. Os `SpaceType` (`VIEW_3D`, `PROPERTIES`, `OUTLINER`, `NODE`)
sabem desenhar o seu espaço. O `ToolDef` e o `bToolRef` registram a ferramenta
ativa; os `wmGizmoGroup` desenham os eixos e os anéis.

O modo modelagem translada isso para o egui:

```
menus:     arquivo · editar · adicionar · render · janela · ajuda
workspaces: layout | modelagem | escultura | uv | sombreamento | animação | render
cabeçalho: objeto | editar   vértice | aresta | face   malha · snap
rail:      selecionar, mover, girar, escalar, extrudar, inset, corte em anel, faca, medir
centro:    viewport (grade, eixos, faces, fios, pontos, gizmo, anel em preview,
           gizmo de navegação X/Y/Z no canto, câmera/luz, sombreamento);
           no workspace render, a prévia do quadro com checker se transparente
direita:   outliner + objeto | modificador | material | cena | render
rodapé:    linha do tempo (250 quadros, playhead) + modo, objeto, v/a/f, desfazer
```

Todos os workspaces estão ativos. `layout`, `modelagem` e `sombreamento`
mudam o painel e a visão; `escultura` aplica os seis pincéis (inflar,
suavizar, puxar, desenhar, achatar, pinçar) sobre a malha ativa com raio e
força; `uv` abre o editor 2D com projeções por vértice e arrasto; `animação`
usa a linha do tempo (250 quadros a 24 fps) que grava e avalia chaves de
transform por objeto; `render` abre o painel do quadro com presets de
resolução (1280×720, 1920×1080, 2560×1440, 3840×2160 — e largura/altura
livres), AA 1x/2x/4x, fundo escuro/claro/transparente, prévia em worker
limitada a 960 px e `salvar PNG…` na resolução cheia (worker + gravação
atômica). O render é o rasterizador de software deste módulo com
supersampling e redução por box filter, sem grade, eixos, seleção ou
wireframe; não é Cycles/Eevee.

A **faca** fica no rail e no atalho `K`: arrastar uma linha sobre a malha
corta pelo plano da linha e da câmera (`faca: N face(s) cortada(s)`), com um
passo de undo; em modo objeto com malha ativa o gesto entra em modo editar
sozinho.

A câmera orbital usa `yaw`, `pitch` e `distance` em torno de um alvo; o
`Home` enquadra. O botão do meio orbita, `Shift` + botão do meio move, a roda
aproxima. O gizmo tem três eixos; o eixo sob o cursor restringe o transform.
`G`/`R`/`S` abrem um transform modal: o ponteiro move, `X`/`Y`/`Z` prende o
eixo, `Enter` ou clique confirma e `Esc` restaura o snapshot. O renderer é o
rasterizador de software do `model::render` — sem GPU, com z-buffer, normais
suaves por vértice, materiais por face, grade, eixos e luz de estúdio. A
seleção de vértice/aresta é feita em espaço de tela; a de face e a de objeto,
por raio contra os triângulos.

## 9. A UI de pintura

A pintura usa o motor de storyboard que já existia (`core/src/board`), mas
com o desenho de tela do Clip Studio Paint:

- **páginas** na coluna da esquerda (quando o documento tem páginas);
- **rail de ferramentas** vertical ao lado do papel;
- **barra de propriedades** do pincel em cima do papel (tamanho, opacidade,
  estabilização, dureza);
- **cor** e **camadas** à direita, com a paleta e o seletor;
- **referências** dobradas abaixo das camadas;
- **linha do tempo** embaixo, para animáticas e pranchas.

O mesmo `.storyboard` abre no editor clássico (uma aba) e no modo pintura. O
`BoardEditor::paint_layout` escolhe o desenho; o resto — pincéis, tiles,
camadas, mescla, undo, autosave, papel de cebola — é o mesmo motor, testado.

## 10. Os dois modos e as ferramentas que atravessam

A barra do visual studio tem dois modos e três ferramentas:

```
pintura   modelagem              materiais   renda   retícula
```

- **materiais**: a biblioteca do cofre (o que veio do Pinterest, das coleções
  e das pastas). Cada cartão tem quatro ações: pôr nas referências, colocar no
  quadro, usar como referência no 3D, abrir na retícula. O menu de contexto
  acrescenta “textura do material 3D”.
- **renda**: o gerador procedural (`core/src/lace.rs`). O mesmo documento
  vira PNG (referência/camada na pintura) ou malha com materiais por fio
  (objeto 3D). A receita inteira continua no `.renda.json`.
- **retícula**: a galeria de filtros de impressão, agora como ferramenta e não
  como destino.

A regra de primeira ordem é: **modo é onde se trabalha; ferramenta é o que se
usa**. Por isso a biblioteca e a renda não são abas de primeiro nível — elas
atravessam os dois modos.

## 11. Arquivos

| arquivo | o que é |
| --- | --- |
| `.tmodel` | a cena de modelagem em JSON: objetos, transforms, pilha, materiais e arrays de vértices/faces |
| `.obj` | a cena avaliada e transformada, um grupo por objeto |
| `.stl` | a cena triangulada, ASCII (binário pelo núcleo) |
| `.glb` | cena avaliada em glTF 2.0 binário: malhas visíveis com modificadores aplicados, normais, UVs quando existem, materiais PBR básicos e transforms dos nós; sem câmeras, luzes, skin ou animação na exportação (a importação do cinema lê skins, morph targets e animações) |
| `.storyboard` | o documento da pintura (páginas, camadas, referências, tiles) |
| `.renda.json` | a receita da renda |

O `.tmodel` não é um `.blend`: não guarda DNA binário nem dados de UI. Ele é
legível, versionável e sobrevive a uma mudança de struct porque os nomes dos
campos são explícitos. O `io::load` reconstrói `Main`, malhas, materiais e
slots; o teste `o_tmodel_ida_e_volta_preserva_a_malha` cobre modificadores e
transform.

## 12. O que ainda não existe

O estudo é honesto sobre o limite. Ainda não há:

- **UV unwrap/seams**: o editor UV projeta a camada (planar, box, esfera) e deixa arrastar vértices, mas não abre costuras nem faz unwrap;
- **weight paint, texture paint e multiresolução**: a escultura é por vértices na malha base, com seis pincéis e decaimento radial; o material guarda imagem de textura, mas o rasterizador ainda não amostra textura por face;
- **drivers** e animação além das chaves de transform por objeto (sem shape keys, deformação ou animação de material). O motor de chaves saiu para `core/src/anim.rs` (compartilhado com o cinema): `Interp` agora tem também `Bezier` com alças `ease`, e `Track<T>` genérica atende câmera/luz no palco 3D do cinema; o arquivo `.tmodel` antigo continua abrindo com defaults;
- bibliotecas linkadas, overrides e geometria nodal;
- **chanfro com vários segmentos** e propagação de cantos (o chanfro é de uma passada);
- remesh, shrinkwrap, curve modifiers e modificadores de deformação;
- **render fisicamente baseado**: o render atual é o rasterizador de software com luz de estúdio, z-buffer, normais suaves e AA por supersampling; não há Cycles/Eevee, sombras projetadas, reflexo/refração, GI, DOF, motion blur nem render de animação;
- **GLB** não exporta câmeras, luzes, skinning, animação nem texturas na modelagem; a importação do **cinema** lê animações, skins e morph targets do glTF (texturas continuam ignoradas).

A arquitetura, porém, já é a certa para crescer: `Main` + `BMesh` +
`Modifier` + depsgraph + operadores + contexto. Um modificador novo é um
variant e uma função; um operador novo é um método e um atalho; um painel novo
é uma função de UI. Nada disso exige tocar no renderer.

## 13. Verificar

```sh
cargo test -p techne_core model::
cargo run -p techne -- --studio=visual
```

Os testes de topologia e de avaliação não abrem janela; o teste de Forma e os
de ffmpeg se pulam quando o programa externo não está instalado.
