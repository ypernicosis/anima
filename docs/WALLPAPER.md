# Fundo, vidro e o material Liquid Glass

Este documento registra o estudo que antecedeu a implementação e como o
Ateliet desenha o material. O objetivo não era um `backdrop-filter`: o vidro
do Ateliet é uma lente com bisel, refração, dispersão, rim especular, sombra e
uma faixa de luminância própria.

## O que é Liquid Glass, de fato

O Liquid Glass da Apple (WWDC 2025 / HIG) não é uma transparência com blur. É
um material renderizado em tempo real que:

- **refrata** o que está atrás, sobretudo no bisel;
- **reflete** a luz do ambiente num rim fino, que muda com a direção da luz;
- **tinge** o fundo e comprime a faixa de luminância para manter o texto
  legível;
- **funde** formas próximas (o `NSGlassEffectContainerView`) e tem uma sombra
  que carrega a cor da luz que atravessou o corpo;
- em muitas superfícies é **fosco**, mas o bisel continua nítido porque o raio
  de blur é menor no rim do que no corpo.

O `NSGlassEffectView` da Apple só existe no macOS 26; o wrapper nativo
[`liquid-glass`](https://docs.rs/liquid-glass) usa `NSGlassEffectView` e cai
para `NSVisualEffectView` em sistemas anteriores. Ele é uma **view** por cima
do renderer, com controles nativos: ótimo para uma toolbar nativa, mas cobriria
o texto e os widgets que o egui desenha. Por isso o Ateliet **estuda a
semântica** desse material (regular/clear, raio, tint, acessibilidade) e o
implementa no próprio renderer, com o compositor wgpu do `liquid-rust` dentro
de um `egui_wgpu::CallbackTrait` — sem OpenGL e sem shader GLSL próprio.

## Os repositórios usados

Esta implementação parte dos repositórios estudados, não de uma imitação solta:

- **`zeronsh/zeron` (MIT)**: as 14 cenas parallax e suas 45 camadas WebP estão
  em `assets/zeron/parallax/`, com o código de referência em `third_party/zeron`.
  O seletor de fundo lista as cenas (`Crepúsculo violeta`, `Aurora do Zeron`,
  `Farol`, `Cânion`, `Surf`…) e `src/wallpaper/parallax.rs` compõe as camadas
  com profundidade e parallax. Os efeitos de impressão seguem o
  `ds/effects.luau` (dither, ASCII, retícula, scanlines).
- **`MasterKPG/rust-glass` (Apache-2.0/MIT)**: os shaders `glass.wgsl` e
  `common.wgsl` e os presets de `material.rs` estão em
  `third_party/rust-glass`. Ele **não é um crate linkável** (é um framework de
  UI completo, e o subconjunto vendorizado não tem `Cargo.toml` nem API
  pública); o material que ele descreve é o que o `liquid-rust` renderiza. O
  `src/wallpaper/glass.rs` antigo sobrevive apenas atrás da feature
  `glow-glass`, para builds 0.31/glow.
- **`al1h3n/liquid-rust` (MIT/Apache-2.0)**: o crate é uma dependência real
  (`liquid-rust 0.2.6` + `wgpu 30`), com a fonte em
  `third_party/liquid-rust`. `src/wallpaper/liquid.rs` entrega o papel de
  parede e **todos os painéis do frame** a
  `liquid_rust::Renderer::render_many_tinted`: uma `Scene`, um `Container`,
  uma pirâmide de blur e um composto, com tint por painel. O callback nativo
  (`src/wallpaper/wgpu_glass.rs`) roda esse composto no `prepare` do primeiro
  painel, sobe uma única textura no device do egui e o `paint` a amostra pela
  posição do framebuffer. O composto só é refeito quando o papel de parede ou
  o conjunto de painéis muda.
- **Claude Desktop `theme-examples` (Apache-2.0)**: além de inspirar a
  composição do Condado, a cena oficial `halftone-dawn` foi vendorizada
  (`third_party/theme-examples`, SVG em `assets/theme-examples`) e é rasterizada
  pelo `resvg`: são as opções **Alvorada em retícula** e **Crepúsculo em
  retícula**. O SVG oficial é estático (as animações CSS do plugin não são
  reproduzidas).

## O que foi lido nos fontes

### rust-glass — a base do material

`MasterKPG/rust-glass`, `crates/rust-glass/src/gpu/glass.wgsl` e
`material.rs` (Apache-2.0 OR MIT; usamos a licença MIT). É um shader WGSL de
uma passada que desenha sombra, lente, face, borda e glow juntos.

O que importa:

- **SDF de squircle**: um retângulo com cantos de superelipse (expoente 2,83),
  os cantos contínuos da Apple. O shader devolve distância e normal.
- **Perfil de bisel**: `bevel(t) = 1 - sqrt(1 - (1-t)^2)`, um quarto de
  círculo: 1 no contorno, caindo rapidamente para 0 no fim da parte curva.
- **Lente em pixels**: `shift = outer * bevel(depth/outer_depth) - refract *
  bevel(depth/inner_depth)`. O deslocamento é em pixels do backdrop, ao longo
  da normal; perto do rim o vidro amostra o fundo de mais dentro (comprime e
  espelha no contorno). O Ateliet converte esse deslocamento para UV dividindo
  pelo tamanho exibido do papel de parede.
- **Dispersão**: o deslocamento de R e B é `shift * (1 ± dispersion)`, e o
  sinal inverte no lado afastado da luz (`even = mix(1, -0.55, smoothstep(0,
  0.5, far))`). O shader original supersampleia o rim quando
  `foot = |1 - lens(depth+0.5) + lens(depth-0.5)|` é alto.
- **Face**: `vibrance` (saturação), compressão de faixa e tint que segue a
  luminância (`tinted = tint*(0,86 + 0,26*lum) + 0,05*lum`).
- **Borda**: uma linha escura logo dentro do contorno, uma banda onde a
  superfície vira, e um rim gaussiano (`line` + `soft`) cuja intensidade é
  modulada por `near`/`far` em relação à luz. O `rim_base` mantém um fio de
  luz em toda a volta.
- **Sombra**: uma sombra suave deslocada para baixo, com uma parcela colorida
  pela luz que atravessou o corpo (`shadow_tint`).
- **Presets**: `REGULAR` (controles: refração 17, profundidade 13, blur 4,2,
  faixa clara 0,62–1,0), `CLEAR` (refração 24, profundidade 18, dispersão 0,20,
  faixa 0,10–1,0) e `THICK` (painéis: refração 34, profundidade 26, blur 11,
  faixa 0,68–1,0, saturação 1,6). O Ateliet usa uma mistura entre CLEAR e
  REGULAR para um painel grande sobre uma cena.

### liquidrune — Snell, Fresnel e o frost

`theatlasteam/liquidrune`, `src/glass.wgsl`. Em vez do deslocamento direto,
ele pré-calcula (no Rust) uma tabela de 512 raios para um retângulo
arredondado: para cada profundidade, um deslocamento `x` e uma normal `(y,z)`.
O fragmento faz `p + offset`, amostra o backdrop deslocado e aplica:

- **Fresnel de dielétrico** de Schlick: `f0 = ((IOR-1)/(IOR+1))^2`,
  `fresnel = f0 + (1-f0)*(1-N.z)^5`;
- um **hairline**, um **bloom** e uma **linha interna** gaussianos para o
  especular;
- um **frost de 13 amostras** (um kernel gaussiano determinístico), em luz
  linear;
- a **cor do coating** e o tint depois da amostragem, não antes.

O Ateliet não usa a tabela de raios (o bisel de quarto de círculo do
rust-glass é mais barato e já dá o perfil que se vê), mas adota a ideia de que
o rim é mais nítido que o corpo e de que o clarão acompanha o cursor.

### argui-effects — dispersão e contraste

`ExtraBinoss/argui`, `liquid_glass.wgsl` (Apache-2.0; apenas estudo). Ele faz
um deslocamento de lente com `-(1 - sqrt(1 - x^2)) * amount`, uma **dispersão
de sete canais** (`glass_spectrum`) e um realce direcional
`abs(dot(gradient, (0,707, 0,707)))` limitado ao rim interno, além de
contraste e brilho. O Ateliet usa três canais (R/G/B) para manter o custo
baixo; o efeito de borda é o mesmo princípio.

### cranpose-liquid

A documentação descreve "Gaussian backdrop frost followed by wcKSRD
refraction"; não foi usado porque o projeto é um framework de UI completo, não
um material isolado. Fica registrado como alternativa de refração mais
elaborada.

### O que não foi usado

- `rust-glass` não é um crate: o que existe é um framework de UI inteiro e
  alguns shaders WGSL, sem API pública para embutir. `cranpose-liquid` também
  é um framework de UI, não um material isolado. O `liquid-rust` é o único
  desses projetos desenhado como biblioteca embutível, e é o que o app usa.
- `liquid-glass` é uma view nativa por cima do renderer; cobriria o conteúdo.
- Um blur de framebuffer (screen-space) não é necessário: o fundo é conhecido
  (o papel de parede), então ele é pré-desfocado em CPU e a lente amostra a
  textura nítida.

## Como o Ateliet desenha

### O fundo

`src/wallpaper.rs` desenha o papel de parede na camada de fundo do egui, antes
de qualquer painel. As fontes:

- **Cenas** (`src/wallpaper/scene.rs`): `colina`, `aurora` e `vale`, desenhadas
  em 384 px de largura e ampliadas com NEAREST. A `colina` segue o relógio do
  Mac (ou um ciclo de três minutos), com sol/lua, nuvens, fumaça, ovelhas,
  vaga-lumes e a casa acesa à noite. A `aurora` tem fitas animadas e montanhas;
  a `vale` tem lua, lago, névoa e vaga-lumes. 12 fps.
- **Imagem/GIF**: `image` crate; GIF animado com delays; arquivos do cofre são
  guardados como `vault:caminho` para o cofre poder mudar de lugar.
- **Vídeo (macOS)**: `native/wallpaper_video.m` usa `AVAssetReader` numa fila
  de utilidades, escala com vImage (máximo 640 px), publica o quadro mais
  recente (12 fps) e repete no fim. O Rust copia, troca BGRA→RGBA e sobe a
  textura. Sem áudio, sem bloquear a thread da janela.

### O vidro

`src/wallpaper/wgpu_glass.rs` registra um `egui_wgpu::CallbackTrait` por
painel. O papel de parede é publicado como RGBA (640 px de largura); durante o
UI, `glass_at`/`glass_card` registram o retângulo e o tint de cada painel. No
`prepare` do primeiro painel do frame, `liquid-rust` compõe todos eles numa
cena só; o `paint` desenha o composto no viewport do painel. O conteúdo do
painel é desenhado depois, nítido.

Cada painel recebe:

- a textura **nítida** do papel de parede e a **pré-desfocada** (320 px,
  box blur em duas passadas);
- a UV do retângulo no papel de parede e o tamanho exibido, para converter o
  deslocamento em pixels para UV;
- o SDF do squircle (o cartão central tem raio 18, convertido para 1,35× e
  expoente 2,83);
- o material (`PANEL` para o cartão/painéis, `BAR` para barras e ribbon);
- o tint (a cor do tema), o véu e a luz (que segue o ponteiro).

O fragmento, em resumo:

1. calcula distância e normal do squircle;
2. `depth = max(-d, 0)`;
3. deslocamento `lensShift(depth)` com o perfil de quarto de círculo;
4. dispersão `even` conforme o lado da luz, amostra R/G/B em deslocamentos
   diferentes;
5. supersample do rim quando `foot > 1.3`;
6. mistura a textura desfocada (corpo) com a nítida (rim), com mais nítida
   perto do contorno;
7. saturação, `dim`, compressão de faixa (`u_range`), tint que segue a
   luminância;
8. sombra/brilho direcional no corpo (`inner_shadow`/`inner_glow`);
9. linha escura, banda de virada e rim gaussiano com `near`/`far`;
10. luz das redondezas no rim (`light_spill`), um clarão que segue o cursor e
    grão de 0,6%.

A sombra do cartão é desenhada pelo egui antes do callback
(`Shadow::as_shape`), e o cartão central é recuado 7 px da borda do painel para
flutuar sobre a cena nítida; o raio de 18 px é um squircle.

### Fallback

O caminho padrão é o callback wgpu. Em testes e no backend sem adaptador
wgpu, `glass_rect` usa o frost de CPU (malha de textura desfocada + tint +
sheen). A feature `glow-glass` mantém o shader GLSL antigo apenas para builds
0.31/glow; ela não é ligada por padrão.

## Cenas e temas

O fundo pode ser:

- **Cenas animadas** (`src/wallpaper/scene.rs`), desenhadas em baixa resolução e
  ampliadas com NEAREST: **Condado** (a toca na colina com a porta redonda, a
  árvore do balanço e o céu em retícula, com ciclo de dia e noite), **Lago de
  carpas** (carpas, vitórias-régias e ondulações), **Dunas** (impressão em
  dither com sol terracota), **Colina**, **Aurora** e **Vale**.
- **Imagem, GIF ou vídeo** do cofre ou do disco.

Os presets de Aparência juntam tema, cena, vidro e layout: Papel, Condado,
Condado à noite, Lago de carpas, Dunas, Vidro claro, Vidro escuro e Aurora.

### Efeitos de impressão

Sobre qualquer fundo, cinco tratamentos aplicados ao quadro antes de ele virar
textura (e por isso visíveis também através do vidro):

| Efeito | O que faz |
| --- | --- |
| Dither | Matriz de Bayer 8×8 em células de 2,5 px da imagem, dois tons da cor da célula. |
| ASCII | Glifos de uma fonte 5×7 em células de 6×8, com densidade esparsa, média ou densa. |
| Retícula | Quadrados arredondados em uma tela de 7 px, área pela luminância. |
| Scanlines | Linhas de CRT de 4 px, 55% acesas. |

Cada um aceita **intensidade** (sutil, média, forte), **esmaecer até a base** e,
no ASCII, **densidade**. O ajuste é aplicado na CPU em `effects::apply`, por
isso funciona igual em cenas, imagens, GIFs e vídeos, e entra no desfoque do
vidro.

### Layout da janela

- **Contínuo**: os painéis ocupam a janela inteira, como antes.
- **Ilhas de vidro**: cada painel é uma lâmina separada, com margem e canto.
- **Coluna difusa**: o centro vira um véu de vidro com as bordas esquerda e
  direita dissolvidas na cena (`glass_veil`/`u_feather`), deixando a arte nítida
  nas margens — a composição dos temas do Claude Desktop.

### Enquadramento

Para imagens e vídeos, **Ajustar…** abre um quadro na proporção da janela:
arraste para mover, use a roda ou o controle para aproximar (1× a 4×),
**Centralizar** volta ao meio. O recorte é o mesmo que o shader usa.

## Onde ficam as configurações

`.obsidian/ateliet/wallpaper.json`:

```json
{
  "kind": "scene",
  "scene": "colina",
  "path": "",
  "glass": true,
  "veil": 0.2,
  "blur": 16,
  "detail": 0.1,
  "dim": 0.03,
  "bend": 0.6,
  "follow_time": true,
  "parallax": true,
  "animate": true,
  "effect": "none",
  "intensity": "medium",
  "density": "medium",
  "fade": true,
  "pan_x": 0.5,
  "pan_y": 0.5,
  "zoom": 1.0,
  "layout": "continuous",
  "preset": ""
}
```

- `veil`: quanto da cor do tema cobre a cena (0 é cristalino);
- `blur`: raio do frost em pixels de tela;
- `detail`: quanto da cena nítida fica no corpo;
- `bend`: escala a refração/profundidade do material;
- `follow_time`: a cena segue o relógio;
- `parallax`: o fundo responde ao ponteiro;
- `animate`: desligado, cena/GIF/vídeo repousam num quadro;
- `effect`, `intensity`, `density`, `fade`: o tratamento de impressão;
- `pan_x`, `pan_y`, `zoom`: o enquadramento de uma imagem ou vídeo;
- `layout`: `continuous`, `islands` ou `column`.

As configurações são por cofre, como o tema. O app grava só as chaves que
conhece (`VaultConfig::merge`), preservando o resto.

## Como usar

1. Abra **Configurações → Aparência**.
2. Em **Estilo do Ateliet**, escolha um preset: **Papel**, **Condado**,
   **Condado à noite**, **Lago de carpas**, **Dunas**, **Vidro claro**,
   **Vidro escuro** ou **Aurora**. O preset muda tema, cena, vidro e layout.
3. Em **Fundo da janela**, escolha uma cena, imagem, GIF ou vídeo.
4. Em **Tratamento da imagem**, escolha o efeito e sua intensidade.
5. Em **Janela**, escolha **Contínuo**, **Ilhas de vidro** ou **Coluna difusa**.
6. Ajuste **Véu**, **Desfoque**, **Detalhe**, **Curvatura**, **Animar** e
   **Mover com o ponteiro**. Para imagens e vídeos, **Ajustar…** enquadra.
7. Na paleta de comandos: `Aparência: Alternar o vidro líquido`,
   `Aparência: Alternar o efeito de impressão do fundo` e
   `Aparência: Próxima cena de fundo`.

## Limites e custo

- O vídeo de fundo usa AVFoundation no macOS e, nos outros sistemas, o
  `ffmpeg` do sistema (como o resto do app), a 20 fps e no máximo 960 px de
  largura.
- A cena é 12 fps e o shader é uma passada por painel; o custo é baixo mesmo
  em vidro grande.
- O vidro roda no callback wgpu; sem adaptador, o frost de CPU mantém o app
  funcionando.
- A coluna difusa esconde a arte atrás do véu central, mas deixa as margens
  nítidas; abrir as barras laterais volta a cobrir parte da cena (agora com
  vidro).
- Os modos de tela cheia (Journal, Imagens, Scriptorium, Leitor) ainda têm
  superfícies de papel próprias em grande parte; o modo Imagens já usa vidro
  nos painéis. O Storyboard e as vistas do Scriptorium usam a largura toda
  (a coluna estreita é só para notas). O restante pode ser levado ao mesmo
  material sem mudar o documento.
- O `liquid-rust` renderiza numa textura própria e o composto é copiado uma
  vez para o device do egui por frame em que o fundo muda; não há mais ida e
  volta por painel. Se o adaptador wgpu não existir, o frost de CPU continua
  valendo.

## Referências

- Apple, *Meet Liquid Glass* (WWDC25) e Human Interface Guidelines — o
  material, o bisel, o tint adaptativo e a acessibilidade.
- `liquid-glass` (Rust, AppKit): `NSGlassEffectView`,
  `NSGlassEffectContainerView`, fallback `NSVisualEffectView`.
- `MasterKPG/rust-glass`: `glass.wgsl`, `common.wgsl`, `material.rs`.
- `theatlasteam/liquidrune`: `src/glass.wgsl` (tabela de raios, Fresnel,
  frost de 13 amostras).
- `ExtraBinoss/argui`: `liquid_glass.wgsl` (dispersão de sete canais,
  contraste, rim direcional).
- `cranpose-liquid`: frost gaussiano + refração wcKSRD.
- `zeronsh/zeron`: `ds/effects.luau` (dither, ASCII, retícula, scanlines), `ds/wallpaper.luau`
  (enquadramento ancorado na janela, crossfade).
- Anthropic, `theme-examples` e os temas do Claude Desktop (a composição com a
  coluna de leitura em véu difuso e as cenas impressas).
