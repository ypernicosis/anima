# marca

## conceito

*Anima* é o sopro, o que dá vida; é também a alma. A anima é a porta da suíte: o lugar onde se escolhe entre pensar no ateliet e fazer no techne, e se entra no mesmo vault. O símbolo é o contêiner: uma engrenagem aberta, o anel que segura o trabalho dos dois motores.

No ateliet o painel redondo ainda estava em azul não-fotográfico, a parte do desenho que não tinha sido passada a limpo. No techne esse painel virou uma engrenagem sólida, o motor. Na anima ele é a mesma engrenagem, mas vazada: o aro dentado segura uma abertura grande — a página — e as duas medianizes a 13° entram no vão como quatro chavetas. O miolo azul é o eixo, e aparece uma vez por peça.

A engrenagem é aberta, mas não é quebrada: o aro é contínuo, os doze dentes são inteiros, e o que passa por dentro é a página. O contêiner não substitui os motores; ele os segura.

## geometria

Tudo está em `build.py`. A caixa é a mesma do ateliet e do techne (232 a 792 de uma tela de 1024): as três marcas compartilham a grade.

| medida | valor |
| --- | --- |
| caixa | 560 × 560 |
| diâmetro | 560 |
| dentes | 12 (quatro quadrantes de três) |
| profundidade do dente | 25 (9% do raio) |
| dente na raiz / na ponta | 15° / 12,5° |
| medianiz | 44, a mesma da página do ateliet |
| abertura | ø 320 |
| aro | 95 |
| chaveta | 40 de profundidade, 44 de largura |
| rebaixo | 55 entre o fim da chaveta e o aro |
| eixo | ø 44 |
| ângulo | 13°, o mesmo do itálico |

Os dentes têm flanco reto, ponta plana e vão largo: a engrenagem não é um sol nem uma flor. Os quatro quadrantes de três dentes repetem a divisão do painel do ateliet.

## elementos

| arquivo | uso |
| --- | --- |
| `icon.svg` | ícone do app (128 px para cima), com a pastilha de papel lisa |
| `icon-small.svg` | ícone em tamanho óptico pequeno (16 a 64 px): dez dentes, aro e chaveta mais grossos |
| `mark.svg` | o símbolo sozinho |
| `mark-mono.svg` | uma cor (`currentColor`); para gravar, carimbar, favicon monocromático |
| `wordmark.svg` | o logotipo, Newsreader Italic em corpo de display (opsz 72), contornado |
| `wordmark-text.svg` | o mesmo logotipo em corpo de texto (opsz 16), abaixo de uns 24 px de altura |
| `lockup.svg` · `lockup-dark.svg` | símbolo + logotipo; no fundo escuro o anel e a palavra ficam em papel |
| `spec.svg` | a folha de construção, para apresentação e conferência |
| `plate-*.svg` | as pranchas do README |
| `preview/` | os PNGs de conferência (mark, lockup, ícones e folha) |
| `build.py` | a geometria; escreve todos os SVG e os previews |

## a família

| marca | peça | o azul |
| --- | --- | --- |
| ateliet | a página, com o quadro redondo | o quadro não passado a limpo |
| techne | a engrenagem sólida, o motor | o eixo |
| anima | a engrenagem aberta, o contêiner | o eixo no vão |

As três usam a mesma caixa de 560, a mesma Newsreader Italic e as mesmas três cores. O techne é a engrenagem sólida; a anima é a mesma engrenagem com o miolo vazado. Não trocar os dentes de uma pela outra nem fechar o vão da anima.

## regras

- Tudo em minúsculas nos textos e nas peças: "anima", nunca "ANIMA".
- Três cores e nenhuma outra: papel `#F4F2EC`, nanquim `#18181C`, azul não-fotográfico `#9BD3EA`. A guia `#86C6E3` só em fio de 1 px nas pranchas e na folha de construção.
- O azul é o eixo, e aparece uma vez por peça. Nunca em texto, nunca em área maior que o miolo.
- O aro é contínuo. As medianizes entram no vão como quatro chavetas e param antes do aro; nunca cortar o aro de fora a fora.
- A marca não gira, não estica, não ganha sombra, contorno nem degradê. O 13° já está nela.
- No lockup o anel tem 1,08 da altura das maiúsculas e assenta na linha de base; o espaço é 0,36 do diâmetro. Não alinhar pela altura das ascendentes.
- Abaixo de 32 px de diâmetro, usar `icon-small.svg`: dez dentes, aro e chaveta mais grossos.
- A pastilha do ícone é papel liso, sem gradiente.

## gerar

```sh
pip install fonttools uharfbuzz skia-pathops cairosvg pillow
python3 brand/build.py
```

A geometria está toda no script. As fontes são lidas de `~/.cache/techne-brand` (ou de `ANIMA_FONT_CACHE`) e não vão para o repositório; o logotipo sai em contornos. Newsreader é da Production Type, licença SIL OFL 1.1. Os PNGs de `preview/` são gerados pelo mesmo script quando cairosvg e pillow estão instalados.
