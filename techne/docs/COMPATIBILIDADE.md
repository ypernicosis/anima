# compatibilidade com o ateliet

O techne não inventou formato. Ele abre o mesmo cofre e grava os mesmos arquivos
de trabalho do ateliet. O que muda é a tela.

## as mesmas superfícies

| superfície | onde | quem lê e grava |
| --- | --- | --- |
| cofre | a pasta com `.obsidian/`, o mesmo formato do Obsidian | ateliet, techne |
| notas | `*.md`, frontmatter, wikilinks, chamadas, Dataview | ateliet, techne |
| storyboard | `*.storyboard` (zip: `board.json`, tiles, `thumbs/`, `preview.png`) | ateliet, techne |
| coleções de imagens | `.obsidian/ateliet/images.json` | ateliet, techne |
| índice de imagens (CLIP) | `.obsidian/ateliet/images/index.bin` | ateliet, techne |
| moodboards | `.obsidian/ateliet/moodboard.json` | ateliet, techne |
| configurações das ferramentas | `.obsidian/ateliet/*.json` | ateliet, techne |
| cofres recentes | `~/.config/ateliet/ateliet.json` | ateliet, techne |
| miniaturas | `~/Library/Caches/ateliet/thumbnails` (macOS) | ateliet, techne |

Nenhum desses caminhos mudou de nome no techne. É o que faz os dois abrirem o
mesmo trabalho, um depois do outro, sem exportar nada.

## o núcleo é o mesmo código

`core/` é o `core/` do ateliet. A única mudança é o nome do crate
(`ateliet_core` → `techne_core`), porque ele agora é a engine do techne também.
A serialização, os caminhos e os testes são os do ateliet.

```sh
diff -r ../ateliet/core/src core/src | grep '^[<>]' | grep -v 'ateliet_core\|techne_core'
# sem saída: só o nome do crate difere
```

O app também veio junto — notas, editor, Journal, Scriptorium, Quadro —, então
tudo o que o ateliet faz, o techne faz no mesmo cofre. O que o techne acrescenta
é a tela de execução: o estúdio.

## como conferir na prática

```sh
# o mesmo cofre nos dois
cargo run --release -- ~/cofre --studio
cargo run --release --manifest-path ../ateliet/Cargo.toml -- ~/cofre

# um storyboard feito no techne abre no ateliet, e o contrário também
# as coleções e os moodboards aparecem nos dois
```

## o que muda

- a janela se chama Techne e guarda o próprio estado de janela (`app_id`).
- o estúdio, que não existe no ateliet.
- o resto é o mesmo código e os mesmos arquivos.
