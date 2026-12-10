# pensamentos de primeiros princípios

> documento de trabalho da anima. não é decoração: cada decisão difícil deste
> projeto passa por aqui antes de virar código.

## 1. o que é

Pensar por primeiros princípios é recusar a analogia como método. Em vez de
perguntar "como os outros fazem?", perguntamos "o que é isto, na sua menor
parte verdadeira, e o que se segue disso?".

Aristóteles chamou de *arché* o ponto de partida que não depende de outra coisa
para ser verdadeiro. Musk popularizou a versão de engenharia:

1. **liste as suposições** — tudo o que você acha que "tem que ser assim";
2. **quebre até o osso** — até o que é fisicamente/matematicamente verdadeiro;
3. **reconstrua de baixo para cima** — e aceite o resultado, mesmo que ele
   contrarie o consenso.

O oposto é *reasoning by analogy*: copiar o formato do que existe e ajustar as
bordas. Analogia é rápida e útil para o gosto; é péssima para arquitetura e
para performance.

## 2. as perguntas que usamos

Antes de codar qualquer coisa:

- **qual é o fato irredutível?** (ex.: um frame de UI é uma grade de pixels;
  um projeto é um grafo de dados; um arquivo é bytes.)
- **o que é observável pelo usuário?** (latência, resultado, reversibilidade.)
- **qual é o custo mínimo teórico?** (bytes lidos, operações por frame,
  milissegundos de input até pixel.)
- **o que estamos assumindo sem provar?** (ex.: "precisa de Electron", "precisa
  de um servidor", "precisa de um banco de dados".)
- **e se o contrário fosse verdade?** (inversão: e se não houver projeto
  aberto? e se a rede cair? e se o arquivo tiver 10 GB?)

## 3. aplicação ao problema anima

### 3.1 "um adobe em rust"

Analogia: copiar a suíte Adobe, com N apps e N instaladores.
Primeiros princípios: o usuário quer **um lugar para escolher o modo de
trabalho e continuar de onde parou**. O fato irredutível é: existem dois
motores (ateliet e techne) e um vault de arquivos. O resto é cromo.

Consequência: a anima é uma **camada de entrada e contrato**, não um terceiro
app monolítico. Ela descobre os motores, abre o vault certo, lembra o modo e
entrega o controle. O que não for necessário para isso não entra.

### 3.2 "a mesma interface do Blender"

Analogia: replicar cada botão.
Primeiros princípios: modelagem é **um conjunto de vértices/faces + operações
sobre eles + uma câmera que os vê**. A interface do Blender é uma gramática
para essas operações: modo objeto/editar, atalhos de transformação, outliner,
propriedades, viewport.

Consequência: a paridade que importa é a **gramática de interação** (o que o
usuário faz e vê), não a pixel-perfect de 400 telas. Implementamos L0 (shell) +
L1 (fluxo principal: criar, editar topologia, material, salvar/exportar) e
documentamos o resto. Copiar código GPL está fora de questão; comportamento e
layout são reimplementados.

### 3.3 "rápido e sem fricção"

Primeiros princípios: latência é distância/velocidade; fricção é número de
ações entre a intenção e o resultado. Não é uma sensação vaga.

Metas medidas:

| métrica | meta | como medimos |
| --- | --- | --- |
| abrir a anima até a tela utilizável | < 300 ms | log de startup |
| resposta a clique/tecla | 1 frame (≤ 16,7 ms a 60 Hz) | profiling |
| abrir um projeto de 100 MB | < 1 s | teste de carga |
| ações para abrir o último trabalho | 1 (Enter) | roteiro de teste |
| memória em repouso | < 250 MB | `ps`/Activity Monitor |
| rebuild incremental do motor | < 30 s | `cargo build` |

Toda decisão de UI é julgada contra essa tabela: se adiciona um clique sem
remover dois, não entra.

### 3.4 "não pode ser IA slop"

Primeiros princípios: slop é a ausência de decisão. Gradiente roxo, três
cards, ícone genérico e texto morno são o caminho de menor resistência.

Consequência: a identidade sai de **referências reais** (a biblioteca de
imagens do usuário, a história do ateliet, a geometria do painel redondo e da
engrenagem) e de **restrições duras** (três cores, tudo minúsculo, nenhum
gradiente decorativo). Restrição é o que faz o desenho parecer desenhado.

## 4. o método de erro

Quando algo falha:

1. **qual foi a suposição errada?** (não "qual botão eu aperto agora".)
2. **o erro é de modelo, de medição ou de execução?**
3. **qual o menor experimento que separa as hipóteses?**
4. **o que muda no plano para o erro não voltar?**

Regra prática: dois erros seguidos no mesmo lugar = pare de tentar, escreva o
modelo do problema em um `.md`, e só então volte ao teclado.

## 5. fontes consultadas

- Aristóteles, *Física* e *Metafísica* (a noção de *arché*).
- James Clear, "First Principles: Elon Musk on the Power of Thinking for
  Yourself" — https://jamesclear.com/first-principles
- Mayo Oshin, "Elon Musk's 3-Step First Principles Thinking" — Medium/Mission.
- CNBC, "Why Elon Musk wants his employees to use a strategy called first
  principles" — https://www.cnbc.com/make-it/2018/04/18/why-elon-musk-wants-his-employees-to-use-a-strategy-called-first-principles.html
- Model Thinkers, "First Principle Thinking" — https://modelthinkers.com/mental-model/first-principle-thinking

## 6. regra final

Se a decisão não puder ser explicada em uma frase que comece por um fato
verdadeiro, ela ainda não está pronta. Escreva a frase. Depois code.
