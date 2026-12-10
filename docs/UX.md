# ux — ateliet depois da fronteira

> o ateliet ficou com o caderno; o techne ficou com os estúdios. esta rodada
> fecha a porta entre os dois e enxuga o cromo. medidas em ações (1 clique ou
> 1 tecla); digitação não entra na conta.

## 1. a ponte

| fluxo | antes | depois |
| --- | --- | --- |
| abrir um `.storyboard` | abria no app do sistema (fora do fluxo) | abre no **techne visual**, no mesmo cofre, com toast |
| abrir um `.clip` | app do sistema | **techne visual** (importa o arquivo) |
| ir de uma nota para o letter/visual/cinema/audio/dev | não existia | paleta: `abrir no techne: …` (5 comandos) |
| ir direto ao visual | não existia | `⌘⌥T` / `Ctrl+Alt+T` |
| techne não instalado | — | toast com o caminho esperado e fallback para o app do sistema |

A ponte é `src/techne.rs`: no macOS `open -a Techne --args <alvo>
--studio=<estúdio>`; nos outros sistemas procura `techne` no `PATH` (ou
`%LOCALAPPDATA%`). Nada de IPC: os dois apps olham o mesmo cofre.

## 2. cromo e navegação

- a paleta de comandos ganhou o grupo **techne**, separado de nota, arquivo,
  journal e leitor; os comandos removidos na fronteira não aparecem mais;
- os atalhos aparecem ao lado dos comandos (o `⌘⌥T` do visual é o único atalho
  direto; os outros quatro ficam na paleta para não roubar teclas do editor);

## 3. mapa de atalhos (novos)

| tecla | ação | guarda |
| --- | --- | --- |
| `⌘⌥T` / `Ctrl+Alt+T` | abrir o cofre no techne visual | sem campo de texto focado |
| `⌘P` | paleta; digite `techne` para os cinco estúdios | existente |
| `⌘⇧E` | entrar/sair dos estúdios do techne | existente |

## 4. o que não mudou

- o editor, o Journal, o Leitor, o tracker e o Quadro continuam sendo do
  ateliet;
- a cor de destaque continua vindo do cofre, não da marca; a anima não impõe
  tema ao ateliet;
- `.storyboard` no Journal continua sendo **prévia de leitura**; editar é no
  techne.

## 5. lacunas

- não há indicador de "techne aberto" em tempo real (só instalado/não);
- o retorno do techne para o ateliet não traz foco para a nota de origem;
- o diálogo de escolha de estúdio é a paleta; não há um menu visual dedicado.

## 6. cromo final (2026-12-10)

- a barra lateral tem cabeçalho **arquivos**, filtro por nome (com campo
  dedicado) e estado vazio; o menu de um arquivo oferece **abrir no techne**
  para `.storyboard`/`.clip` e o **app do sistema** como fallback.
- a faixa de abas ganhou o menu **todas as abas** (fechar as outras, fechar à
  direita) e o chevron que o abre.
- a barra de status mostra **cofre**, **modo** (nota/journal/leitor/tracker),
  palavras, caracteres, backlinks e o indicador **techne** (instalado/não),
  atualizado sem varrer o disco a cada frame.
- a paleta mantém o grupo **techne** com os cinco estúdios e o `⌘⌥T` do visual.
- evidência: `docs/evidencia/ateliet-cromo.png` e `ateliet-abas.png`.
