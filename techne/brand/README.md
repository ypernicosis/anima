# marca

## conceito

*Techne* é a palavra grega para o ofício: o saber fazer, e não a coisa feita. É a raiz de técnica e de tecnologia. O ateliet é a oficina onde o trabalho é guardado e organizado; o techne é o que acontece quando esse trabalho sai do papel e vira execução.

O símbolo é o painel redondo do ateliet depois de virar peça. O disco fechado em tinta virou uma engrenagem sólida: doze dentes usinados, de flanco reto, com a mesma profundidade em toda a volta. As duas medianizes a 13° continuam ali, mas agora são um rebaixo na face — a peça é uma só, e o aro dentado passa por cima do corte. O miolo, onde as medianizes se cruzam, é o único azul: o eixo em volta do qual a peça gira.

A engrenagem não é um sol nem uma flor: os dentes têm flanco reto, a ponta é plana e o vão é largo o bastante para sobreviver a 32 px. O que era página virou peça; o que era peça virou motor; o azul ficou no eixo.

## geometria

Tudo está em `build.py`. A caixa é a mesma do ateliet (232 a 792 de uma tela de 1024): as duas marcas compartilham a grade.

| medida | valor |
| --- | --- |
| caixa | 560 × 560 |
| diâmetro | 560 |
| dentes | 12 (quatro quadrantes de três) |
| profundidade do dente | 25 (9% do raio) |
| dente na raiz / na ponta | 15° / 12,5° |
| medianiz | 44, a mesma da página do ateliet |
| rebaixo | 40 entre o fim da medianiz e o aro |
| eixo | ø 44 |
| ângulo | 13°, o mesmo do itálico |

Os dentes têm flanco reto, ponta plana e vão largo. Os quatro quadrantes de três dentes repetem a divisão do painel do ateliet. O rebaixo da medianiz termina num vale, então nenhum dente é cortado.

## elementos

| arquivo | uso |
| --- | --- |
| `icon.svg` | ícone do app (128 px para cima), com a pastilha de papel lisa |
| `icon-small.svg` | ícone em tamanho óptico pequeno (16 a 64 px): dez dentes, mais grossos, e medianizes mais grossas |
| `mark.svg` | o símbolo sozinho |
| `mark-mono.svg` | uma cor (`currentColor`); para gravar, carimbar, favicon monocromático |
| `wordmark.svg` | o logotipo, Newsreader Italic em corpo de display (opsz 72), contornado |
| `wordmark-text.svg` | o mesmo logotipo em corpo de texto (opsz 16), abaixo de uns 24 px de altura |
| `lockup.svg` · `lockup-dark.svg` | símbolo + logotipo; no fundo escuro a peça e a palavra ficam em papel |
| `spec.svg` | a folha de construção, para apresentação e conferência |
| `plate-*.svg` | as pranchas do README |
| `build.py` | a geometria; escreve todos os SVG |

## regras

- Tudo em minúsculas nos textos e nas peças: "techne", nunca "TECHNE".
- Três cores e nenhuma outra: papel `#F4F2EC`, nanquim `#18181C`, azul não-fotográfico `#9BD3EA`. A guia `#86C6E3` só em fio de 1 px nas pranchas e na folha de construção.
- O azul é o eixo, e aparece uma vez por peça. Nunca em texto, nunca em área maior que o miolo.
- As medianizes são um rebaixo, não um corte: o aro é contínuo. Em fundo escuro, a peça e a palavra vão em papel, o miolo continua azul e o rebaixo é o próprio fundo.
- A engrenagem não gira, não estica, não ganha sombra, contorno nem degradê. O 13° já está nela.
- Os dentes são sempre doze no símbolo, com flanco reto e ponta plana. Não arredondar a ponta, não afinar o flanco, não transformar a engrenagem num sol.
- No lockup a engrenagem tem 1,08 da altura das maiúsculas e assenta na linha de base; o espaço é 0,36 do diâmetro. Não alinhar pela altura das ascendentes.
- Abaixo de 32 px de diâmetro, usar `icon-small.svg`: dez dentes, mais grossos, e medianizes mais grossas.
- A pastilha do ícone é papel liso, sem gradiente.

## gerar

```sh
pip install fonttools uharfbuzz skia-pathops
python3 brand/build.py
```

A geometria está toda no script. As fontes são baixadas do Google Fonts na primeira vez para `~/.cache/techne-brand` e não vão para o repositório; o logotipo sai em contornos. Newsreader é da Production Type, licença SIL OFL 1.1.
