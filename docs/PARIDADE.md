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
| keyframes e curvas de animação | sim | existe (EaseIt) | teste |
| efeitos (blur, glow, sombra…) | muitos | subconjunto (6 + luz) | `cinema-paridade.md` |
| timeline com playhead e chaves | sim | **existe (l1)** | `cinema-camadas.png` |
| importar/exportar `.ecproj` | sim | existe | teste |
| render MP4 | sim | existe (ffmpeg) | teste |
| fila de renderização | sim | **existe (l1)** | aba `fila de renderização` |
| undo/redo e save atômico | sim | **existe (l1)** | 17 testes, `cinema-sair.png` |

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
| escultura, UV, animação | sim | — | lacuna |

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

## ateliet × Obsidian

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
