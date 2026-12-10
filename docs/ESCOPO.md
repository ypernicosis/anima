# escopo — a decisão que falta

> este documento existe porque "mesmas funcionalidades" de EffectCraft, Blender,
> Godot, Zed e KiCad não cabe em uma rodada. A escolha é do usuário; o que está
> abaixo é o mapa honesto.

## o que já está de pé (L1)

| estúdio | entrega real | lacunas que impedem chamar de "igual" |
| --- | --- | --- |
| cinema | dock, projeto, viewer, propriedades, timeline, efeitos, chaves, `.ecproj`, MP4 | dock arrastável, bezier real, áudio na timeline, fila persistente, graph editor completo |
| visual | workspaces, viewport, outliner, propriedades, objeto/editar, G/R/S, extrudar/inset/loop cut, modificadores, `.tmodel`/OBJ/STL | faca, UV, escultura, animação por chaves, render de produção, booleanas, multi-objeto em editar |
| dev/jogo | árvore, inspector, viewport, saída, play por comando | física/colisão no play (em obra), depurador, assetlib, runner nativo |
| dev/código | árvore, abas, breadcrumbs, linha, highlight, paleta, script do nó | LSP, terminal, multiplayer, tree-sitter, dobramento/autocomplete |
| dev/placa | esquema/placa/biblioteca, camadas, ratsnest, DRC, exports | biblioteca oficial KiCad, SPICE, regras configuráveis, autorouter |
| ateliet | notas, journal, leitor, tracker, ponte para o techne | refino de cromo completo, temas da comunidade, plugins |

## opção A — L1+ estável (recomendada)

Fechar as lacunas críticas de fluxo (undo, save atômico, aviso ao sair, física
básica, biblioteca de placa) e manter a matriz de paridade como contrato.
Evoluir L2 por demanda real, com teste e screenshot por item.

- **prós:** entrega usável, sem promessa falsa; o que existe funciona.
- **contras:** não é "o mesmo Blender/Godot/KiCad"; é a gramática e o fluxo.
- **prazo:** dias para o lote crítico; cada L2 é uma frente própria.

## opção B — paridade completa

Tratar cada referência como um projeto de meses: engenharia reversa de
comportamento, especificação por módulo, implementação em Rust, testes de
regressão e comparação visual. Para Blender/KiCad/Zed (GPL), só comportamento;
para EffectCraft/Godot (MIT/Apache), código pode ser citado.

- **prós:** é o único caminho para "mesmas funcionalidades" de verdade.
- **contras:** multi-mês, multi-pessoa; o que já existe vira base, não entrega.
- **primeiro marco sugerido:** cinema L2 (efeitos/curvas/fila), depois visual
  L2 (UV/escultura/animação), depois dev L2 (física/LSP/biblioteca KiCad).

## opção C — híbrido

Cinema e visual vão a L2 (são os de maior valor percebido); dev fica L1+ com
física, biblioteca e editor; ateliet fecha o cromo. É o meio-termo, mas ainda
não é paridade completa.

## a pergunta

**Decisão do usuário em 2026-12-10: opção A — L1+ estável.**

Qual opção seguimos?

1. **A** — L1+ estável e L2 por demanda (recomendada).
2. **B** — paridade completa, com marcos por aplicativo.
3. **C** — híbrido: cinema/visual L2, dev L1+, ateliet fechado.

Com a opção A escolhida, o lote crítico (undo, saves atômicos, aviso ao
sair, física/play, biblioteca KiCad e cromo do ateliet) está sendo implementado
e testado.
