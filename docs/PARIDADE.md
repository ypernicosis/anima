# paridade — o que existe de verdade

> escala: **l0** = shell e gramática (menus, painéis, atalhos, estado vazio);
> **l1** = fluxo principal funciona de ponta a ponta; **l2** = profundidade
> (casos avançados, import/export, plugins); **—** = ainda não.
>
> este documento é atualizado pelos agentes e verificado pelo qa. prometer
> sem prova é pior do que dizer "ainda não".

## cinema × EffectCraft

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| dock projeto / viewer / propriedades / timeline | sim | em obra (a2) | screenshot |
| criar composição (nome, tamanho, fps, duração) | sim | existe (motor) | teste |
| camadas texto/sólido/forma/imagem/vídeo | sim | existe | teste |
| keyframes e curvas de animação | sim | existe (EaseIt) | teste |
| efeitos (blur, glow, sombra…) | muitos | subconjunto | lista |
| timeline com playhead e chaves | sim | existe | screenshot |
| importar/exportar `.ecproj` | sim | existe | teste |
| render MP4 | sim | existe (ffmpeg) | teste |
| fila de renderização | sim | em obra | screenshot |

## visual/modelagem × Blender

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| workspaces (layout, modelagem, uv, shading…) | sim | em obra (a3) | screenshot |
| viewport com grade, eixos, gizmo | sim | em obra | screenshot |
| outliner e propriedades | sim | em obra | screenshot |
| modo objeto / editar | sim | parcial | doc |
| atalhos G/R/S/Tab/Shift+A/X/E | sim | em obra | doc |
| primitivas (cubo, esfera, plano…) | sim | existe (motor) | teste |
| modificadores (espelho, matriz, subdiv…) | sim | existe | teste |
| materiais | sim | parcial | doc |
| exportar OBJ/STL | sim | existe | teste |
| escultura, UV, animação | sim | — | lacuna |

## dev/jogo × Godot

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| abas 2d/3d/script/assetlib | sim | em obra (a4) | screenshot |
| árvore de cena | sim | em obra | screenshot |
| inspector | sim | em obra | screenshot |
| play/stop | sim | parcial | teste |
| painel de saída | sim | em obra | screenshot |
| editor de script integrado | sim | em obra (modo zed) | screenshot |
| física/colisão | sim | motor próprio parcial | doc |

## dev/código × Zed

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| árvore de projeto | sim | em obra (a4) | screenshot |
| abas + breadcrumbs | sim | em obra | screenshot |
| números de linha + highlight | sim | em obra | screenshot |
| paleta de comandos | sim | em obra | screenshot |
| busca no projeto | sim | em obra | screenshot |
| colaboração/multiplayer | sim | — | lacuna |
| terminal integrado | sim | — | lacuna |

## dev/placa × KiCad

| capacidade | referência | anima/techne | prova |
| --- | --- | --- | --- |
| esquema com componentes e fios | sim | existe | teste |
| netlist | sim | existe | teste |
| placa com pads/trilhas/vias | sim | existe | teste |
| ratsnest e DRC | sim | existe | teste |
| camadas com cores | sim | em obra | screenshot |
| exportar KiCad/Gerber/SVG | sim | existe | teste |
| biblioteca de símbolos/pegadas | sim | parcial | doc |
| simulador SPICE | sim | parcial (DC) | doc |

## ateliet × Obsidian

| capacidade | referência | anima/ateliet | prova |
| --- | --- | --- | --- |
| notas, links, busca | sim | existe | teste |
| journal, leitor, tracker | — | existe | teste |
| Scriptorium / storyboard / imagens | — | sai para o techne | dedup |
| plugins da comunidade | sim | — | decisão |

## como atualizar

1. o agente dono muda a linha e anexa a prova em `docs/evidencia/`;
2. o qa confere a prova (teste/screenshot) e só então sobe o nível;
3. sem prova, a linha fica em "em obra" ou "—".
