# dev — paridade desta rodada

> três modos explícitos, com a gramática de cada referência e o motor que já
> existia. tudo abaixo foi usado na interface ou coberto por teste.

## 1. modos

| modo | referência | o que entrega |
| --- | --- | --- |
| **jogo** | Godot | abas `2d/3d/script/assetlib`, play/pause/stop com **runner 2d embutido** (gravidade, setas/A-D, colisão AABB com `chao`/`porta`, reset no stop), árvore de cena (`mundo`, câmera, player, chão, hud, luz, porta), viewport com seleção e fios, inspector (nome, transform, script, visibilidade, duplicar/apagar), painel de saída/depuração/animação e comando `cargo run` |
| **código** | Zed | árvore do projeto, abas + breadcrumbs, números de linha, highlight real para Rust/GDScript/JSON/TOML/Markdown, gutter de modificação, **histórico undo/redo por arquivo** (⌘Z/⌘⇧Z sobrevivem à troca de aba), paleta de comandos, busca, salvar e rodar; o script do nó abre aqui e salvar recarrega a cena |
| **placa** | KiCad | abas `esquema/placa/biblioteca`, **biblioteca com busca, 6 símbolos e 4 pegadas (0603/0805/SOIC-8/DIP-8) que inserem e persistem**, rail, camadas F.Cu/B.Cu/F.Silks/Edge.Cuts com cores e olho, ratsnest, referências, grade, zoom, DRC com erros/avisos e exportação KiCad/Gerber/SVG; mover trilha/pad/pegada é desfazível |

## 2. integração jogo ↔ código

- cada nó com script tem **abrir script** no inspector;
- o modo código abre o arquivo do nó e mostra o caminho no breadcrumb;
- salvar no editor marca o buffer e o jogo relê a cena ao voltar;
- o comando do projeto roda no painel de saída, com stdout/stderr reais.

## 3. testes

`cargo test -p techne --features screenshot studios::dev` → **32 passed**:
árvore de cena (criar/remover/duplicar), inspector, script do nó, buffer
(salvar/recarregar), modos, comando e saída, camadas/DRC, exportação, e os
caminhos desta rodada: gravidade/pouso/colisão/pulo/reset/pausa do runner,
undo da cena (criar/apagar/mover/renomear) e da placa, undo por arquivo no
editor, buffers salvos no save do estúdio, saves atômicos sem temporários,
e a lista/busca/inserção/persistência da biblioteca.

Screenshots: `docs/evidencia/dev-jogo.png`, `dev-codigo.png`, `dev-placa.png`,
`dev-jogo-play.png` (player contra a porta, HUD e painel de saída),
`dev-biblioteca.png` (símbolos, pegadas e busca).

saves: `Dev/jogo.json`, `Dev/esquema.json`, `Dev/placa.json` e os buffers são
escritos em temporário + rename; `.tsch`/`.tpcb` usam os mesmos bytes
atômicos. sair por `techne`, `notas` ou fechar a janela com buffer sujo abre
`salvar / descartar / cancelar`; cancelar fica.

## 4. lacunas honestas

| lacuna | estado |
| --- | --- |
| física/colisão no play | runner 2d próprio, determinístico, com AABB contra `chao`, `porta` e nós de colisão; não é o motor Godot nem tem plataformas móveis/gravidade por área |
| LSP, terminal integrado e multiplayer | não existem; o editor é próprio |
| assetlib/importação de assets | aba presente, sem marketplace |
| biblioteca de símbolos/pegadas do KiCad | seis símbolos e quatro pegadas embutidos, com busca e inserção; não importa `.kicad_sym`/`.pretty` oficiais |
| SPICE | simulação DC própria; sem SPICE completo |
| depuração com breakpoints | painel de saída, sem debugger |

O que não existe aparece desabilitado ou documentado; não há botão que finge
funcionar.
