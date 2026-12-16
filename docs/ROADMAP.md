# depois desta onda

> o que está fora do escopo desta rodada e o que vem primeiro. sem data
> inventada; a ordem é o compromisso.

## agora (concluído nesta rodada)

- anima: lançador, contrato, temas, cli, bundle, testes.
- marca: anima (engrenagem aberta) + techne (engrenagem sólida).
- cinema: shell EffectCraft + fluxo de composição.
- visual: shell Blender + objeto/editar + primitivas.
- dev: modos jogo (Godot), código (Zed), placa (KiCad).
- ateliet: fronteira com o techne (sem função repetida).
- qa: testes, clippy, fmt, smoke, matriz de paridade.
- limpeza: `anima-clean` com launchd.

## próxima onda (l2)

1. **dock arrastável** de verdade nos estúdios (abas, splits, workspace salvo),
   como o EffectCraft/Blender; hoje o layout é fixo.
2. **undo/redo unificado** entre os estúdios e a anima.
3. **cinema**: fila de renderização persistente, proxies, curvas bezier
   editáveis com alças, presets de efeito.
4. **visual**: UV, escultura básica, animação de objeto, biblioteca de
   materiais, importação GLTF com materiais.
5. **dev/código**: tree-sitter de verdade (Rust/GDScript), LSP opcional,
   terminal integrado, busca global.
6. **dev/jogo**: física e colisão no motor próprio, exportação de cena,
   depuração com breakpoints.
7. **dev/placa**: biblioteca de símbolos/pegadas, simulador SPICE, regras de
   DRC configuráveis.
8. **anima**: atualizações assinadas, migração de config, "continuar" com
   último arquivo (não só último vault).
9. **colaboração**: nenhuma. local-first é a decisão; se houver, será por
   arquivo (git), não por servidor da casa.

## dívidas conhecidas

- techne carrega cópias de módulos do ateliet; a fronteira reduz, mas a
  extração de um crate comum (`ateliet-ui`) fica para depois.
- O ateliet tem 75k linhas; remover estúdios é cirurgia, não um `rm`.
- Blender/KiCad/Zed são GPL: paridade só por comportamento.
- O motor de vídeo do cinema é bom em 2D; 3D de verdade é uma frente própria.

## regra

Nenhuma linha desta lista entra em `PARIDADE.md` como feita antes de ter teste
ou screenshot. A tentação de dizer "quase pronto" é o maior risco do projeto.

## l2 executado (2026-12-16)

Os itens 1–8 desta onda foram delegados um por agente e integrados no `main`;
o item 9 segue sem agente por decisão (local-first). O mapa de branches,
commits, provas e lacunas está em `docs/L2_DELEGACOES.md`.
