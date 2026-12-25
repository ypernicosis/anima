# plano mestre — anima

> status: em execução. este documento é a fonte da verdade do que está sendo
> construído, por quem, e como sabemos que ficou pronto.

## 0. o objetivo, em uma frase

Uma suíte local-first em rust, com um só lugar para escolher entre **ateliet**
(pensar e escrever) e **techne** (fazer: imagem, som, vídeo, código, jogo,
placa), rápida, sem fricção, com identidade própria e sem função repetida.

## 1. fatos e restrições

- Tudo em **rust**; interface nativa (egui/eframe) como os dois apps atuais.
- Tudo em **minúsculas** nos nomes, menus e textos de marca.
- O vault é a fonte da verdade: notas `.md`, mídia compartilhada, formatos
  próprios dos estúdios (`.tcinema`, `.tmodel`, `.storyboard`, `.ecproj`…).
- Sem nuvem obrigatória, sem login, sem telemetria.
- macOS primeiro (a máquina é um M3, 8 GB, 17 GB de disco livre).
- Licenças: **estudo de interface** de Blender (GPL), KiCad (GPL) e Zed (GPL)
  é clean-room; **Godot (MIT)** e **EffectCraft (MIT/Apache)** podem ser
  citados com atribuição, mas o código da casa continua sendo nosso.
- Clonar Blender/Godot/Zed/KiCad por inteiro é um projeto de anos. A entrega
  desta rodada é a **gramática de interface + fluxo principal (L0+L1)** e uma
  matriz honesta de paridade. Cinema já tem motor próprio e busca L2.

## 2. arquitetura da suíte

```
anima/
  crates/anima        lançador nativo (egui): escolhe o modo, acha os apps,
                      abre o vault, guarda preferências
  crates/anima-core   contrato compartilhado: paleta, marca, descoberta de
                      apps, config, processos, testes
  brand/              identidade da anima (svg gerado por código)
  docs/               este plano, pesquisa, agentes, qa, limpeza

ateliet/              modo pensar: notas, journal, leitor, tracker, mundo
techne/               modo fazer: letter, visual, cinema, audio, dev
```

A anima **não** reimplementa os motores. Ela é a porta e o contrato. Isso é a
decisão de primeiros princípios: o usuário quer escolher o modo e continuar de
onde parou; um terceiro monólito só adicionaria latência e divergência.

## 3. a fronteira ateliet × techne

O objetivo é: **uma função, um dono**.

| função | dono | por quê |
| --- | --- | --- |
| notas, editor, busca, links, journal, leitor, tracker | ateliet | pensar e registrar |
| livros/Scriptorium, enredo, mundo, mapas, capa, pdf | techne letter | produzir a obra |
| pintura, storyboard, modelagem 3D, têxtil | techne visual | produzir imagem |
| composição, keyframes, motion, render | techne cinema | produzir vídeo |
| trilha, mix, gravação, VST | techne audio | produzir som |
| código, jogo, placa, simulação | techne dev | produzir software/hardware |
| biblioteca de imagens compartilhada | techne visual (media) | insumo dos dois |

O ateliet mantém a **leitura** de imagens do vault; o **estúdio** de imagens
(coleções, análise CLIP, Pinterest) é do techne. O código duplicado atual
(≈ 18k linhas de `sc`, ≈ 6k de `board_ui`, ≈ 5k de `images_ui`) é dívida: a
primeira onda remove do ateliet os pontos de entrada e módulos dos estúdios;
a segunda extrai o que sobrar para crate comum.

## 4. ondas de trabalho

### onda 0 — chão (esta sessão)

- [x] preservar o trabalho local dos dois repos (commit wip)
- [x] criar worktrees isolados por agente
- [x] criar o repositório `anima` no github com workspace rust
- [x] lançador anima: detecta ateliet/techne, abre o último vault, modo
      preferido, busca de vaults, atalhos
- [ ] identidade anima + engrenagem do techne (svg gerado) — em obra (a6)
- [x] documentação: primeiros princípios, pesquisa, agentes, decisões, paridade
- [ ] qa e limpeza — em obra (a8, a9)

### onda 1 — estúdios (paralelo)

- cinema: shell EffectCraft (dock project/viewer/properties/timeline) +
      fluxo de composição, cores ateliet
- visual/modelagem: shell Blender (workspace tabs, viewport, outliner,
      properties, modo objeto/editar) + operações principais
- dev/jogo: shell Godot (scene tree, inspector, output, play) no dev studio
- dev/código: shell Zed (árvore, abas, paleta de comandos, editor) integrado
      ao código do jogo
- dev/placa: shell KiCad (esquema/placa, trilhas, DRC) refinado
- home/ux: revisão do hub, densidade, atalhos, onboarding
- dedup: remover do ateliet os estúdios duplicados (branch própria)

### onda 2 — prova

> em 2026-12-09, os agentes a1–a9 estão nos worktrees; esta seção é atualizada
> quando cada branch prova o que fez.

- QA: testes de unidade/integração, clippy, smoke test de UI, CI
- performance: bench de startup, frame time, memória
- limpeza: agente de disco (< 2 GB) com launchd, dry-run e log

## 5. ordem de prioridade

1. **fluxo**: abrir no último trabalho em 1 ação; nada de wizard.
2. **latência**: 1 frame para input; sem re-render desnecessário.
3. **confiabilidade**: salvar nunca perde dados; undo em tudo.
4. **paridade de gramática**: atalhos e painéis familiares.
5. **estética**: restrição de cor, tipografia, ícones desenhados.
6. **cobertura**: features avançadas, uma por vez, com teste.

## 6. critérios de aceitação (evidência)

- `cargo fmt --check`, `cargo clippy -D warnings` e `cargo test` verdes nos
  três repositórios (anima, ateliet, techne).
- `anima --list` imprime os modos e os caminhos encontrados.
- `anima --open techne --vault <caminho>` abre o app certo.
- screenshots dos estúdios em `anima/docs/evidencia/`.
- matriz de paridade preenchida em `docs/PARIDADE.md`.
- `git log` com commits por agente e PRs/branches descritos.
- script de limpeza roda `--dry-run` sem apagar nada e `--now` com log.

## 7. log de decisões

| # | decisão | motivo |
| --- | --- | --- |
| d1 | anima é lançador + contrato, não reescrita | latência e uma fonte de verdade |
| d2 | clean-room para GPL; MIT/Apache com atribuição | jurídico e sustentabilidade |
| d3 | cinema/visual/dev evoluem nos arquivos dos estúdios | não criar fork |
| d4 | worktree por agente, merge só com build verde | concorrência sem quebrar main |
| d5 | paridade L1 nesta rodada, L2 no cinema | realidade de tempo |
| d6 | três cores da casa; engrenagem sem novo matiz | identidade não vira carnival |

## 8. riscos

- **build quebrado por merge**: mitigado por worktree + `cargo check` antes do
  merge + QA final.
- **disco**: target do techne já chegou a 10 GB; usar target compartilhado em
  `~/Library/Caches/anima` e limpar incrementais.
- **escopo**: Blender/Godot/Zed/KiCad são oceanos; a matriz de paridade evita
  prometer o que não foi feito.
- **GPL**: nenhuma linha copiada de Blender/KiCad/Zed; só observação de
  comportamento.

## 9. definição de pronto desta rodada

Uma pessoa abre a anima, vê os dois modos, entra no techne, encontra os cinco
estúdios com a nova gramática visual, cria uma composição no cinema, modela
um cubo no visual, abre o dev nas três áreas (**Engine** com Jogo 3D e Cidade
cinemática, **IDE** e **PCB**), salva e sai. O ateliet
continua abrindo as notas do mesmo vault, sem as funções que agora são do
techne. Tudo compila, os testes passam, e o que não ficou pronto está escrito
com honestidade.
