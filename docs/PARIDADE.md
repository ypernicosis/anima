# paridade — o que existe de verdade

> escala: **l0** = shell e gramática (menus, painéis, atalhos, estado vazio);
> **l1** = fluxo principal funciona de ponta a ponta; **l2** = profundidade
> (casos avançados, import/export, plugins); **—** = ainda não.
>
> este documento é atualizado pelos agentes e verificado pelo qa. prometer
> sem prova é pior do que dizer "ainda não". última revisão: 2026-12-10.

## cinema × EffectCraft

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| dock projeto / viewer / propriedades / timeline | sim | **existe (l1)** | `techne/docs/evidencia/cinema-vazio.png` |
| criar composição (nome, tamanho, fps, duração) | sim | existe (motor) | teste |
| camadas texto/sólido/forma/imagem/vídeo | sim | existe | teste |
| keyframes e curvas de animação | sim | existe (EaseIt + Bézier 3D) | teste |
| efeitos (blur, glow, sombra…) | muitos | subconjunto (6 + luz) | `cinema-paridade.md` |
| timeline com playhead e chaves | sim | **existe (l1)** | `cinema-camadas.png` |
| importar/exportar `.ecproj` | sim | existe | teste |
| render MP4 | sim | existe (ffmpeg, codec/bitrate/resolução) | teste |
| fila de renderização | sim | **existe (l1)** | aba `fila de renderização`, retomada por cache |
| projeto nativo `.tcinema` v2 unificado | sim | **existe (l1)** | round-trip de pacote + testes de aceite |
| undo/redo e save atômico | sim | **existe (l1)** | 30 testes, `cinema-sair.png` |
| motion como clipe na timeline | sim | **existe (l1)** | `cinema-edicao.png` |
| composição + 3D + 2D + vídeo/áudio juntos | sim | **existe (l1)** | fluxo de aceite na fila |
| curvas de tom/LUT por clipe/projeto | sim | **existe (l1)** (sliders + LUT `.cube` + editor gráfico master/R/G/B) | `o_editor_de_curva_de_tom_adiciona_e_arrasta_pontos` |

## cinema × Blender (animação 3D)

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| importar cena/modelo do visual (`.tmodel`/GLB/glTF/OBJ) | sim | **existe (l1)** | `anim3d::tests::*`, `cinema-anim3d.png` |
| timeline com playhead, play/pause, scrub, fps | sim | **existe (l1)** | UI 3d + teste de aceite |
| keyframes de transform de objeto | sim | **existe (l1)** | dope sheet + curvas Bézier |
| keyframes de câmera (pos/alvo/lente) e luz | sim | **existe (l1)** (luz = exposição/tinta) | `cinema-anim3d.png` |
| interpolação linear/suave/constante e Bézier com alças | sim | **existe (l1)** | `anim::tests`, editor de curva 3D |
| importar animação glTF | sim | **existe (l1)** (transform; action por clipe) | `anim3d::tests::importa_animacao_gltf...` |
| esqueleto/armature, skinning, shape keys | sim | **existe (l1)** (import glTF + LBS CPU + morph targets + peso animável) | `importa_skin_armature_shape_keys_e_anima_rig`, `cinema-anim3d.png` |
| NLA/actions, dope sheet e canais | sim | actions por clipe (selecionáveis) + dope sheet com ossos/shapes; blend NLA fica fora | `anim3d::tests::*` |
| render da animação 3D em MP4 pela fila | sim | **existe (l1)** | `o_projeto_unificado_exporta_pela_fila_e_reabre` |

## cinema × Animate/CSP/Toon Boom (animação 2D quadro a quadro)

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| abrir `.storyboard`, `.clip`/PSD, imagens | sim | **existe (l1)** | `anim2d::tests::*`, `cinema-anim2d.png` |
| folha de exposição: holds em quadros, loop, camadas | sim | **existe (l1)** | x-sheet UI + `a_folha_de_exposicao...` |
| papéis de camada (arte-final/cor/fundo) | sim | **existe (l1)** (heurística + manual) | `DrawingRole` + UI |
| papel-cebola / mesa de luz | sim | **existe (l1)** | `renderiza_desenho_com_papel_cebola_e_mesa_de_luz` |
| reprodução no fps, avanço quadro a quadro, atalhos | sim | **existe (l1)** | atalhos `, . [ ] O L espaço` |
| editar traço/desenho | sim | existe no visual studio (“abrir na pintura”) | visual |
| exportar sequência PNG | sim | **existe (l1)** | `exporta_sequencia_de_pngs` |
| exportar vídeo/GIF | sim | **existe (l1)** (sequência PNG, GIF, MP4 direto e pela timeline/fila) | `exporta_gif_e_mp4_da_animacao_e_converte_em_storyboard_editavel` |

## cinema × DaVinci Resolve/Filmcraft (edição e cinema)

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| timeline multi-faixa vídeo/áudio | sim | **existe (l1)** | `cinema-edicao.png` |
| cortar, aparar, mover, ripple, fatiar | sim | **existe (l1)** | `nle::tests::edicao_*`, toolbar + arrasto |
| transições, velocidade, títulos | sim | **existe (l1)** (entrada/saída, 4 tipos) | `renderiza_clipes_e_transicoes...` |
| áudio: trilhas, volume, fades, mixagem | sim | **existe (l1)** (decoder do DAW) | `audio_mistura_volume_fades...` |
| cor básica, curvas de tom, LUT `.cube` | sim | **existe (l1)** (UI com curvas master/R/G/B arrastáveis + sliders + LUT) | `color::tests::*`, `o_editor_de_curva_de_tom...` |
| proxies e preview | sim | **existe (l1)** | proxy da fila/prévia |
| cache de render e retomada | sim | **existe (l1)** (renderers 2D/3D + quadros da timeline + cache de quadros por job) | `cache_de_timeline_reusa_quadros_e_limpa`, `cache_de_quadros_retoma_sem_redesenhar` |
| export MP4 com codec, bitrate e resolução | sim | **existe (l1)** (h264/h265/vp9/mpeg4) | `o_projeto_unificado_exporta_pela_fila_e_reabre` |
| áudio embutido de vídeo na mixagem | sim | **existe (l1)** (som do clipe de vídeo entra na mixagem) | `audio_de_video_na_faixa_de_video_entra_na_mixagem_e_mpeg4_exporta` |
| legendas, multicâmera | sim | fora do escopo pedido | `cinema-paridade.md` |

## visual/modelagem × Blender

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| workspaces (layout, modelagem, uv, shading…) | sim | **layout/modelagem/sombreamento; resto em breve** | `visual-paridade.md` |
| viewport com grade, eixos, gizmo | sim | **existe (l1)** | `visual-objeto.png` |
| outliner e propriedades | sim | **existe (l1)** | `visual-objeto.png` |
| modo objeto / editar | sim | **existe (vértice/aresta/face)** | `visual-editar.png` |
| atalhos G/R/S/Tab/Shift+A/X/E | sim | **existe (l1)** | `visual-paridade.md` |
| primitivas (cubo, esfera, plano…) | sim | existe (motor) | teste |
| modificadores (espelho, matriz, subdiv…) | sim | existe | teste |
| materiais | sim | parcial | doc |
| exportar OBJ/STL | sim | existe | teste do motor |
| undo/redo e save atômico | sim | **existe (l1)** | 9 testes, `visual-sair.png` |
| escultura, UV, animação | sim | escultura/UV/chaves de transform no `.tmodel`; skinning/shape keys — | `visual-paridade.md` |

## dev/jogo × Godot

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| abas 2d/3d/script/assetlib | sim | **existe (l1)** | `techne/docs/evidencia/dev-jogo.png` |
| árvore de cena | sim | **existe (l1)** | `dev-jogo.png` |
| inspector | sim | **existe (l1)** | `dev-jogo.png` |
| play/stop | sim | parcial (roda o comando do projeto) | `dev-paridade.md` |
| painel de saída | sim | **existe (l1)** | `dev-jogo.png` |
| editor de script integrado | sim | **existe (l1)** | `dev-codigo.png` |
| física/colisão | sim | **gravidade, AABB, play/pause/stop** | `dev-jogo-play.png` |
| biblioteca de símbolos/pegadas | sim | **6 símbolos + 4 pegadas embutidos** | `dev-biblioteca.png` |
| undo/redo | sim | **buffer, cena e placa** | 32 testes |

## dev/código × Zed

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| árvore de projeto | sim | **existe (l1)** | `dev-codigo.png` |
| abas + breadcrumbs | sim | **existe (l1)** | `dev-codigo.png` |
| números de linha + highlight | sim | **existe (l1)** | `dev-codigo.png` |
| paleta de comandos | sim | **existe (l1)** | `dev-codigo.png` |
| busca no projeto | sim | **existe** | `dev-paridade.md` |
| colaboração/multiplayer | sim | — | lacuna |
| terminal integrado | sim | — | lacuna |

## dev/placa × KiCad

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| esquema com componentes e fios | sim | existe | teste |
| netlist | sim | existe | teste |
| placa com pads/trilhas/vias | sim | existe | teste |
| ratsnest e DRC | sim | existe | teste |
| camadas com cores | sim | **existe (l1)** | `dev-placa.png` |
| exportar KiCad/Gerber/SVG | sim | existe | teste |
| biblioteca de símbolos/pegadas | sim | parcial | `dev-paridade.md` |
| simulador SPICE | sim | parcial (DC) | doc |

## ateliet × Anima

| capacidade | referência | anima/ateliet | prova |
| --- | --- | --- | --- |
| notas, links, busca | sim | existe | teste |
| journal, leitor, tracker | — | existe | teste |
| Scriptorium / storyboard / imagens | — | **fora do ateliet; techne é o dono** | `ateliet/docs/DEDUP.md` |
| cromo (filtro, abas, status, techne) | — | **existe** | `ateliet/docs/evidencia/ateliet-cromo.png` |
| plugins da comunidade | sim | — | decisão |

## como atualizar

1. o agente dono muda a linha e anexa a prova em `docs/evidencia/`;
2. o qa confere a prova (teste/screenshot) e só então sobe o nível;
3. sem prova, a linha fica em "em obra" ou "—".
