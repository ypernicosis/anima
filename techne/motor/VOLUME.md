# Como o volume foi feito (e o que aprendi com o Godot)

A primeira versão da névoa era um véu leitoso: o campo 2D de fluidos extrudado
com um perfil exponencial. O olho lê isso como "ar sujo", não como nuvem. A
referência que o Sarkis mandou é outra coisa: nuvem volumétrica de verdade, com
topo iluminado, base escura e buracos.

O que mudou, guiado pela leitura do `volumetric_fog.glsl` do Godot 4:

## 1. Densidade é uma isossuperfície, não uma mancha

No Godot a névoa vem de um `FogVolume` com material próprio; o caso clássico é
amostrar um ruído 3D e **limitar** o resultado. A densidade que o olho lê como
nuvem é a travessia de uma isossuperfície — daí a borda dura e os buracos.

```rust
let warp = fbm3(q * 0.55 + ...);          // dobra o espaço antes de amostrar
let n    = fbm3(q + warp * 0.9);          // billow
let iso  = field * 0.72 + n * 1.05 - (0.54 + h * 0.72);
let d    = (iso * 3.1).clamp(0.0, 1.0);   // o clamp é o que cria a borda
```

`field` é o campo de *stable fluids* (a grade 160×160); ele decide **onde** o
banco é grosso. O ruído decide **a forma** de cada puff. Sem o `clamp`, volta o
véu.

## 2. A luz é que dá o volume

Uma amostra só de sombra achata tudo. O Godot integra a luz direcional por
froxel, com o shadow map da cena e a fase de espalhamento. Aqui, por amostra:

- **quatro taps** em direção ao sol (`p + sun * k`), somados numa transmitância
  `exp(-occ)` — é isso que escurece o miolo da nuvem;
- **shadow map** do personagem, para ele projetar sombra na fumaça;
- **fase de Henyey-Greenstein** (`g = 0.42`), normalizada para 1 no isotrópico:
  a nuvem acende quando a câmera olha na direção do sol e apaga do lado oposto.

```rust
let phase = hg(dir.dot(sun), 0.42);
let sun   = vis * (-occ * 0.85).exp() * phase;
```

## 3. O topo precisa de borda macia

`h > 1.15` com corte seco vira parede. O perfil vertical agora é um `smoothstep`
de `h` (0 na base, 1 no topo), então a nuvem se dissolve em vez de terminar.

## 4. Números

| o que | valor |
| --- | --- |
| grade do fluido | 160 × 160 |
| altura do banco | 2,3 × a altura do personagem |
| passos do raymarch | 56, com jitter por pixel |
| extinção | `exp(-d·ds·1.45)` |
| fase | HG `g = 0.42` |
| frequência do ruído | 0,52 (mundo) + warping de 0,55 |
| resolução do filme | 1080 × 608 (dois painéis de 540 × 608) |

## Desempenho (o que estava errado)

A primeira versão chamava a função de densidade **cinco vezes por passo** de
marcha (uma para a amostra, quatro para a sombra do sol), e cada chamada custa
dois `fbm` de quatro oitavas — **~14 mil hashes por pixel**. A 480×270 isso dá
1,8 bilhão de hashes por quadro: daí os 4 fps.

O conserto é o mesmo do Godot, em CPU:

| | antes | agora |
| --- | --- | --- |
| densidade | `fbm` por amostra | grade 96×32×96 construída 1× por quadro (~10 ms), amostrada com trilinear |
| sombra do sol | 4 `fbm` por amostra | **assada** na grade (`vis`), junto com a sombra do personagem |
| marcha | 44 passos fixos | adaptativa: passo 0,95 no ar limpo, 3 sub-passos dentro da nuvem |
| reconstrução | — | no máximo 15× por segundo (~3 ms/quadro amortizado) |
| **jogo, saída 1280×720** | **~4 fps** | **~56 fps** (18 ms/quadro, 3-D a 640×360 e upscale) |
| **filme a 1280×720 (2 painéis)** | ~2 s | ~60-100 ms |

Depois disso, mais três cortes: o chão é calculado **uma vez por quadro em meia
resolução** (os dois painéis veem o mesmo mundo), o tonemap virou **tabela** (o
`powf` por canal custava ~30 ms num quadro 720p) e o volume passou a `u8` (4×
menos tráfego de memória: o raymarch bate em banda de memória antes de bater em
matemática).

A trilinear também tirou a banda que aparecia nos degradês.

## O que ainda falta para chegar no Godot

- **grade de froxéis** para a luz (o Godot calcula a luz num volume 3D e depois
  só amostra): hoje cada pixel paga 4 taps por passo.
- **reprojeção temporal** + filtro bilateral, que é o que deixa o Godot liso com
  poucos passos — o meu tem banda visível nos degradês.
- **ruído 3D de verdade** (o Godot usa uma textura 3D de ruído com vários canais)
  em vez do `fbm` procedural, que custa caro por amostra.
