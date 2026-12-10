# visual/modelagem — paridade com o blender

> medição honesta da casca e do motor. tudo que está como "funciona" foi usado
> na interface ou coberto por teste; o que falta está na lista de lacunas, sem
> botão que finge.

## 1. o que a casca entrega (L1)

| área | o que existe | onde |
| --- | --- | --- |
| barra de menus | `arquivo`, `editar`, `adicionar`, `render`, `janela`, `ajuda` | `model_ui` |
| workspaces | `layout`, `modelagem`, `sombreamento` funcionam; `escultura`, `uv`, `animação`, `render` aparecem apagados com "em breve" | `Workspace` |
| viewport | grade, eixos do mundo, fundo transparente composto sobre o papel, nome do objeto | `render_viewport` |
| navegação | gizmo X/Y/Z no canto (clique = vista de frente para o eixo), bolinha central = enquadrar | `nav_ends`, `snap_view` |
| transformação | gizmo de três eixos no objeto selecionado; arrastar o eixo restringe | `gizmo`, `gizmo_axis` |
| modos | `objeto` / `editar`; em editar, `vértice` / `aresta` / `face` | `model_viewport_header` |
| sombreamento | `sólido` (cor do objeto), `wireframe` (só fios), `material` (cor base por face) | `Shade` |
| rail | selecionar, mover, girar, escalar, extrudar, inset, corte em anel, medir; faca aparece apagada | `model_rail` |
| outliner | coleção `cenas` com olho e contagem; objetos com olho, seleção, renomear, duplicar, apagar | `model_outliner` |
| propriedades | objeto (nome, tipo), transform, cor, estatísticas (v/a/f/tris), modificadores, material, cena | `model_panels` |
| linha do tempo | régua de 250 quadros, playhead arrastável, play/pause a 24 fps | `model_timeline` |
| estado vazio | "nova cena" (cubo + câmera + luz), abrir `.tmodel`, seis primitivas | `model_empty_state` |
| câmera e luz | botões no cabeçalho do viewport criam objetos `Camera`/`Light`; marcas de câmera e sol no viewport | `add_camera`, `add_light` |
| arquivos | `.tmodel` (abrir/salvar), OBJ e STL (importar/exportar), quadro PNG 1600×900 | `io`, `save_png` |
| desfazer | pilha de 32 snapshots da cena; `⌘Z`/`⌘⇧Z`, menu `editar` e botões; um arrasto = um passo | `Main::push_undo`, `Model::begin_gesture` |
| trabalho não salvo | `modelo *`, diálogo salvar / descartar / cancelar ao sair para techne, notas, outro estúdio/cofre ou fechar | `Model::pending_leave`, `model_exit_dialog` |
| save atômico | `.tmodel`, OBJ e STL gravam em temporário + rename; falha preserva o arquivo anterior | `io::write_atomic` |

## 2. atalhos

| tecla | ação |
| --- | --- |
| `Tab` | objeto ↔ editar |
| `G` / `R` / `S` | mover / girar / escalar (modal de teclado) |
| `X` / `Y` / `Z` | prende o transform ao eixo (durante G/R/S) |
| `Enter` ou clique | confirma o transform |
| `Esc` ou botão direito | cancela o transform e restaura o snapshot |
| `E` | extrudar a região selecionada (modal) |
| `I` | inset (modal) |
| `Ctrl+R` | ferramenta de corte em anel |
| `Shift+A` | menu de adicionar no ponteiro |
| `1` / `2` / `3` | vértice / aresta / face (modo editar) |
| `A` | selecionar tudo |
| `X` / `Delete` | apagar |
| `M` / `F` | juntar vértices / preencher arestas |
| `T` / `N` | barra de ferramentas / painel lateral |
| `Z` | alterna sólido → wireframe → material |
| `Home` | enquadrar |
| `⌘Z` / `⌘⇧Z` | desfazer / refazer (um arrasto de slider é um passo só) |

teclas são ignoradas quando um campo de texto tem foco
(`ctx.egui_wants_keyboard_input()`).

## 3. operações do motor que a interface usa de verdade

- primitivas: cubo, plano, esfera UV, cilindro, cone, toro, círculo e grade;
- extrudar região, inset com profundidade, corte em anel (rings de quads),
  subdividir faces, juntar vértices, preencher anel de arestas, excluir por
  vértice/aresta/face, inverter e recalcular normais;
- modificadores: subdivisão Catmull-Clark, espelho, matriz, espessura, chanfro;
- materiais por face (slot), cor, rugosidade, metalicidade, imagem de textura;
- avaliação depsgraph: modo editar desenha a base; modo objeto desenha a pilha;
- viewport por software com z-buffer, três luzes, fios, grade, eixos e picking
  por raio;
- `.tmodel` JSON, OBJ e STL ida e volta; PNG do quadro pelo rasterizador.

## 4. lacunas honestas

| lacuna | estado | por quê |
| --- | --- | --- |
| faca (knife) | botão apagado, tooltip "em breve" | o `BMesh` não tem operador de corte por linha; inventar faces aqui seria mentira |
| escultura, UV, weight paint, texture paint | abas apagadas | não existem no motor |
| animação por chaves | a linha do tempo navega quadros; não há avaliação de chaves | `Scene` não guarda keyframes; a régua é real, a animação não |
| render de produção | `render` só salva um quadro do rasterizador | não é Cycles/Eevee; é o mesmo viewport, sem grade/eixos/seleção |
| câmera e luz na imagem | são objetos de cena e marcas no viewport | o rasterizador não usa câmera/luz da cena; a vista é a câmera orbital |
| material no viewport | cores base por face | sem PBR, textura projetada ou preview de shader |
| snap | snap de grade nos transforms (0,1) | sem snap a vértice/aresta/face |
| corte em anel | funciona em anéis de quads fechados | aresta fora de um anel de quads devolve aviso, não corte |
| chanfro | uma passada | sem segmentos múltiplos nem propagação de canto |
| booleanas, remesh, shrinkwrap, curvas | não existem | fora do escopo desta rodada |
| multi-objeto em modo editar | um objeto por vez | o contexto edita `edit_object` único |
| coleções | uma coleção raiz com olho e contagem | sem aninhamento, arrastar objetos ou renomear coleção nesta rodada |

## 5. prova

- `cargo test -p techne --features screenshot studios::model` — 9 testes:
  - `a_cena_nova_tem_cubo_camera_e_luz`
  - `o_workspace_de_sombreamento_usa_o_material_e_abre_o_painel`
  - `extrudar_a_face_do_cubo_cresce_quatro_faces_e_seis_vertices`
  - `a_linha_do_tempo_nao_promete_chaves_que_o_motor_nao_tem`
  - `o_transform_de_teclado_move_e_o_esc_restaura_o_snapshot`
  - `o_arrasto_de_transformar_e_um_passo_so_no_desfazer`
  - `a_operacao_de_malha_volta_no_desfazer_e_refaz`
  - `o_dialogo_de_saida_nao_deixa_sair_sem_decisao`
  - `salvar_no_dialogo_grava_e_limpa_o_sujo`
- `cargo test -p techne_core model::io` — 6 testes, incluindo o save atômico
  e a falha que preserva o arquivo antigo.
- `docs/evidencia/visual-objeto.png` — modo objeto, cubo selecionado, rail,
  outliner, propriedades e linha do tempo.
- `docs/evidencia/visual-editar.png` — modo editar com a face da frente
  selecionada, elemento `face` ativo e estatísticas no rodapé.
- `docs/evidencia/visual-sair.png` — o diálogo de saída com o modelo sujo
  (`modelo *` no canto, `salvar e sair / descartar / cancelar`).
- screenshots gerados com `ATELIET_SCREENSHOT`; `TECHNE_VISUAL_TAB=3d` abre
  direto na modelagem e `TECHNE_MODEL_LEAVE=1` mostra o diálogo de saída.

## 6. o que entra na próxima onda

1. faca e corte por laço no `BMesh`, com teste de topologia;
2. keyframes de transform com avaliação na linha do tempo;
3. câmera de cena e luz de cena no rasterizador (mesmo que em passes simples);
4. snap a vértice/aresta e o modo de múltiplos objetos em editar;
5. chanfro com segmentos e booleanas.
