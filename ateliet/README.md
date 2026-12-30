<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/lockup-dark.svg">
    <img src="brand/lockup.svg" alt="ateliet" height="64">
  </picture>
</h1>

[![Build](https://github.com/ypernicosis/ateliet/actions/workflows/build.yml/badge.svg)](https://github.com/ypernicosis/ateliet/actions/workflows/build.yml)

Um clone minimalista do Anima, escrito em **Rust**, que abre **o mesmo vault** que o Anima, com as mesmas notas e configurações.

O Ateliet é o modo **pensar** da suíte anima: notas, journal, leitor, tracker e a leitura de mídia do vault. Os estúdios de produção — livros, imagem, cinema, áudio e dev — ficam no **techne**.

- **Nativo**: a interface principal é desenhada com egui, sem GTK e sem Chromium embutido. O player auxiliar de vídeo usa AVKit no macOS e cria uma WKWebView do sistema somente para vídeos do YouTube. A fonte Inter e os ícones Lucide vêm embutidos, para que a aparência seja a mesma em qualquer sistema. O visual é claro e minimalista, com tema escuro opcional; a cor de destaque vem do vault, escurecida automaticamente quando é clara demais para texto.
- **Fundo e temas**: cenas animadas desenhadas pelo app (Condado, Lago de carpas, Dunas, Colina, Aurora, Vale) e as camadas do Zeron, imagens, GIFs e vídeos (AVFoundation no macOS, ffmpeg nos outros) com efeitos de impressão (dither, ASCII, retícula, scanlines), enquadramento com zoom, parallax, transição suave entre fundos e efeitos. O papel por cima é uma lavagem uniforme da cor do tema, sem desfoque nem refração, em layout contínuo, ilhas ou coluna. [Sistema e limites](docs/WALLPAPER.md).
- **Compatível**: lê e grava `.anima/` (preferências, atalhos, favoritos, notas diárias, templates, temas e snippets) nos mesmos arquivos do Anima, e traz embutidos o Dataview, o Templater e o Calendar.
- **Migração de cofres antigos**: ao abrir um cofre que ainda está com a pasta de configuração legada (o nome anterior da pasta) e não tem `.anima/`, ela é renomeada de forma atômica para `.anima/`, preservando todo o conteúdo. Se `.anima/` já existir, a pasta legada é mantida intacta e o app usa `.anima/`; se a renomeação falhar, o app avisa e continua lendo a pasta antiga, sem apagar nada.

Nas notas, **Ctrl/Cmd+F** abre a busca por palavra ou trecho, sem distinguir maiúsculas de minúsculas. **Enter** avança, **Shift+Enter** volta e **Esc** fecha; o contador e os destaques acompanham a edição. **Ctrl/Cmd+Shift+F** continua buscando em todo o cofre.

## Rodando

Requisitos: **Rust stable** e o compilador C do sistema (Xcode Command Line Tools no macOS, GCC/Clang no Linux, Visual Studio Build Tools com "Desenvolvimento para desktop com C++" no Windows). Nada é baixado na primeira compilação: as fontes e os ícones vêm embutidos. Para um build sem áudio, use `--no-default-features`.

No Linux, o áudio usa ALSA: instale os cabeçalhos (`libasound2-dev` no Debian/Ubuntu, `alsa-lib-devel` no Fedora, `alsa-lib` no Arch) ou compile sem `audio`. O restante da interface é egui/wgpu e não precisa de GTK nem de Chromium.

```sh
cargo run --release --locked -- ~/caminho/do/vault

sh scripts/bundle-macos.sh --install      # macOS: gera e instala /Applications/Ateliet.app
sh scripts/bundle-linux.sh --install      # Linux: instala em ~/.local e cria o atalho no menu
powershell -ExecutionPolicy Bypass -File scripts\bundle-windows.ps1 -Install   # Windows
```

Sem argumento, o Ateliet reabre o último vault ou mostra o seletor, que já lista os vaults conhecidos pelo Anima.

**Vídeo**: nas notas e no fundo, o macOS usa AVKit/AVFoundation e os outros sistemas usam o **ffmpeg** (`sudo apt install ffmpeg`, `winget install Gyan.FFmpeg`, `brew install ffmpeg`). Sem ele, o app abre os vídeos no player do sistema e as demais funções continuam normais. O player integrado do painel de trabalho é do macOS; no Linux e no Windows o painel abre o vídeo fora.

## O que funciona

- **Vídeo enquanto trabalho** (macOS): o botão de filme ou `Cmd+Option+V` abre o vídeo no painel de apoio, junto das ferramentas da nota, das notas de Imagens ou do leitor ao lado. Arquivo local, link do YouTube e recentes ficam no próprio painel. O cabeçalho reúne reprodução e opções; o divisor ajusta a altura do vídeo. Recolher pausa e deixa uma faixa para retomar; destacar é opcional e vira uma janela PiP arredondada, sem barra de título, com o vídeo inteiro e os controles (voltar, abrir fora, fechar) aparecendo ao passar o mouse — sem recarregar o player. Dicas e o menu do vídeo ficam fora da imagem para preservar a reprodução. O vídeo acompanha Notas, Journal e Leitor. Os oito recentes guardam a posição, sem copiar arquivos para o cofre ou reproduzir ao iniciar. Formatos locais dependem dos codecs do macOS; outros sistemas oferecem abertura externa. [Arquitetura e validação](docs/VIDEO.md).

- **Notas**: editor com Live Preview por bloco (o bloco em edição tem a mesma aparência da leitura, com as marcas do Markdown aparecendo só onde está o cursor, e o cursor cai onde se clicou), modo código-fonte e modo de leitura. Alinhamento por nota (esquerda, justificado, centro, direita). Salvamento automático, abas reabertas por vault, propriedades do frontmatter. Tela dividida em quantos painéis se quiser, lado a lado ou um em cima do outro: o menu de dividir na barra de abas divide o painel em uso à direita ou abaixo, com outra nota ou com a mesma nota (as duas cópias mostram o mesmo texto, cada uma com sua rolagem e seu modo). "Abrir ao lado" no explorador e no menu de uma aba também divide. Cada painel tem no topo uma faixa que se arrasta até a borda de outro painel (à esquerda, à direita, acima, abaixo) ou até o meio dele, para trocar os dois de lugar; uma aba arrastada da barra para dentro de um painel faz o mesmo. As divisórias se arrastam (duplo clique iguala os dois painéis vizinhos), o menu alterna entre lado a lado e um em cima do outro, e o arranjo fica guardado na sessão.
- **Diagramas, fórmulas e mídia**: blocos `mermaid` de fluxograma, sequência, pizza, Gantt, classes e estados; fórmulas em bloco (`$$…$$`) diagramadas (frações, raízes, matrizes, limites, delimitadores altos), as do meio do texto em Unicode; áudio, vídeo e PDF incorporados tocam e aparecem dentro da nota. No macOS o vídeo de `![[clipe.mp4]]` é desenhado pelo AVKit no lugar do embed, sem instalar nada (aparece com controles de reprodução, som, tela cheia e picture-in-picture); nos outros sistemas o ffmpeg continua sendo o decodificador.
- **Vídeo nas notas**: o mesmo caminho das imagens. Arraste um arquivo do Finder para a nota, arraste-o do explorador de arquivos ou use **Inserir imagem ou vídeo…** na paleta: o arquivo entra na pasta de anexos e o embed `![[clipe.mp4]]` aparece onde estava o cursor. O player nativo preserva a posição ao rolar, pausa quando o vídeo sai da vista e abre no app padrão pelo botão do cabeçalho; a caixa usa a proporção real (um vertical fica retrato, sem faixas laterais) e os controles são uma barra própria e discreta abaixo do vídeo — o overlay do AVKit, que ficava na tela muito tempo, não é mais usado. O painel de apoio tem a aba **Vídeos**: a lista dos vídeos do cofre, do mais recente ao mais antigo, e um clique põe o embed na nota. O menu de cada vídeo tem **Renomear…** (mantém a extensão e atualiza os embeds nas notas) e **Cortar…**: o corte exporta um MP4 novo, sem recodificar, com a duração escolhida — o original fica onde está. Enquanto a nota está em edição (código-fonte ou editor aberto sobre o Live Preview), o vídeo do embed continua à vista num cartão no fluxo da nota, abaixo do texto, com a mesma proporção e sem cobrir o que se escreve — ao sair da edição, ele volta ao lugar do embed.
- **Vídeos verticais**: o cartão adota a proporção real do arquivo. Um vídeo 720×1280 aparece retrato, centrado, sem as faixas pretas laterais de uma caixa horizontal. Formato pela extensão: `mp4`, `mov`, `m4v`, `mkv`, `webm`, `ogv`, `avi`.
- **Markdown do Anima**: wikilinks e embeds (notas, seções e imagens), tags, callouts dobráveis, realce, campos inline, tarefas com status personalizados que se marcam clicando, tabelas e código.
- **Ferramentas embutidas**: blocos `dataview`, `dataviewjs` e consultas inline, desenhados a partir do núcleo; Templater com as janelas de prompt e de escolha; calendário de notas diárias.
- **Navegação**: explorador de arquivos (criar, renomear, apagar; Shift+clique e Ctrl/Cmd+clique selecionam vários para mover, abrir ou excluir juntos), busca, favoritos, backlinks e links de saída, sumário, tags, paleta de comandos (Ctrl/Cmd+P), troca rápida de nota (Ctrl/Cmd+O) e os atalhos do `hotkeys.json`.
- **Leitor**: EPUB, PDF e quadrinhos (CBZ, CBR, CB7) lidos dentro do app, numa aba imersiva, com estante, sumário, busca e aparência ajustável. Grifos em quatro cores ficam na nota do livro no vault; trechos e recortes de região vão para `Trechos/` e para o Journal, e o livro pode ficar aberto ao lado do caderno para arrastar trechos até a página, ou ao lado das notas, onde um trecho mandado do livro entra na nota em uso, no cursor ([docs/LEITOR.md](docs/LEITOR.md)). Os grifos feitos num Kindle com KOReader chegam às mesmas notas de livro pelo [kindle-mac](https://github.com/ypernicosis/kindle-mac) ([seção 7.1](docs/LEITOR.md#71-grifos-vindos-do-kindle)).
- **Quadro**: Kanban e Excalidraw no mesmo canvas infinito: colunas com cartões arrastáveis, cartões soltos, notas e imagens do cofre como cartões, formas, setas, linhas, traço à mão e texto com o visual rabiscado do Excalidraw. Abre e grava os quadros do plugin Kanban e os desenhos do plugin Excalidraw (`.excalidraw.md` e `.excalidraw`) no formato deles. Veja [Quadro](#quadro).
- **WebCanvas**: modo de tela cheia aberto pelo botão na ribbon ao lado do Ateliê (não é mais uma aba de nota): um espaço de pesquisa visual com páginas web vivas (macOS, WKWebView do sistema) em layouts **mapa / grade / comparar**, omnibox multi-URL, foco, zoom, zonas, notas por página/canvas e exportação Markdown. Canvases nomeados ficam em `.anima/ateliet/webcanvas/`; no Linux o mapa funciona igual e o quadro abre no navegador do sistema. [docs/WEBCANVAS.md](docs/WEBCANVAS.md).
- **Filme**: modo de pré-produção aberto pela ribbon ao lado do Ateliê e do WebCanvas. Reúne os doze documentos de produção num índice lateral por fase — roteiro, decupagem, referências/lookbook, orçamento, lista de planos, storyboard, cronograma, equipamentos, locações & acordos, call sheet, autorizações de imagem e memorandos de equipe — mais visão geral, fontes, guias, validação e exportação Markdown/CSV. O storyboard é desenhado no Techne e importado para o Filme, onde recebe a escrita de cena, tamanho de plano e descrição e pode virar planos. Cada projeto vive em `Filme/<slug>/filme.json` e as exportações em `Filme/<slug>/exports/`. [docs/FILME.md](docs/FILME.md) · [docs/FILME_DOCUMENTOS.md](docs/FILME_DOCUMENTOS.md).
- **Journal** (Ctrl/Cmd+Shift+J): cadernos de páginas fixas, abertos em página dupla, com papel quadriculado, pautado, pontilhado ou liso e colunas Cornell. O texto assenta na pauta e continua na página seguinte; imagens se recortam em formas, ganham borda de adesivo e filtros de impressão; trechos de outras notas e da caixa de entrada entram com a fonte. Cada página é uma nota legível no Anima. Veja [Journal](#journal).
- **Ateliê** (Ctrl/Cmd+Shift+T): o tracker de projetos, hábitos e tarefas. O **Panorama** põe cada projeto num quadro de cinco estágios (Ideia, Explorando, Em obra, Polindo, Lançando), com cartões arrastáveis, lentes (Retomar, Quase lá, Pausados, Concluídos), filtro por frente (Música, Jogos, Eletrônica, Escrita, Software…) e modelos prontos para álbum, jogo, placa, livro, software e pesquisa. Cada projeto é uma nota `tracker: projeto` com etapas que dão o progresso e sessões que dão o ritmo; o painel registra +15/+30/+60 min, inicia um cronômetro de foco, marca o próximo passo e abre a nota. **Hoje** mistura hábitos, tarefas e até três projetos que merecem o dia; **Ritmo** mostra o pulso do ateliê por frente, o tempo em 30 dias e os números dos hábitos; **Tarefas** fica numa nota própria, `Rotina/Tarefas.md`, sem varrer o resto do cofre; a **revisão do mês** vira uma nota. Veja [docs/TRACKER.md](docs/TRACKER.md).

Temas da comunidade: Configurações › Aparência › Explorar abre o mesmo catálogo de temas que o Anima lê, com as prévias de cada tema, busca e filtro de claros e escuros; instalar grava `theme.css` e `manifest.json` em `.anima/themes/<nome>/`, como o Anima, e liga o tema. O Ateliet usa as variáveis do tema escolhido em Configurações › Aparência e dos snippets ativos, nos modos claro e escuro: as cores (`--background-primary`, `--text-normal`, `--interactive-accent`…), as fontes do texto, do código e da interface (do sistema ou embutidas no tema com `@font-face`), tamanho, peso e cor dos títulos, altura de linha, largura da linha legível, espaço entre parágrafos e as cores de negrito, itálico, links, citações e marcadores. Regras de CSS que não passam por variáveis não são aplicadas.

O botão de atualizar (a seta no pé da barra lateral): verifica o checkout de onde o app foi compilado, puxa, recompila com as mesmas features e oferece reiniciar.

Não há plugins da comunidade: eles dependem de um navegador. Os arquivos deles em `.anima/plugins/` não são tocados, e o Anima continua a usá-los no mesmo vault.

## Instalando

O Ateliet é compilado a partir deste repositório, e o botão de atualizar usa o mesmo clone depois. Por isso, guarde o clone num lugar fixo (o exemplo usa `~/Developer/ateliet`) e não o apague nem mova depois de instalar. Os três scripts instalam o executável numa pasta gravável pelo usuário — `/Applications` no macOS, `~/.local/bin` no Linux, `%LOCALAPPDATA%\Programs\Ateliet` no Windows — que é o que o autoatualizador precisa para trocar o binário.

### macOS

Requisito: macOS 13.4 ou mais novo (Apple Silicon ou Intel).

```sh
# 1. Ferramentas da Apple (git, compilador). Pule se já estiverem instaladas.
xcode-select --install

# 2. Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"

# 3. O código
mkdir -p ~/Developer && cd ~/Developer
git clone https://github.com/ypernicosis/ateliet.git
cd ateliet

# 4. Compilar e instalar (a primeira vez leva alguns minutos)
sh scripts/bundle-macos.sh --install
open /Applications/Ateliet.app
```

**Vindo da versão com webview.** O Ateliet instalado antes desta versão (feito com Tauri) se atualiza para esta pelo próprio botão de atualizar: ele puxa o clone, roda `build.sh` (que agora não faz nada) e compila com `--features tauri/custom-protocol`, que um pacote vazio em `compat/tauri` mantém válido. O executável dentro de `/Applications/Ateliet.app` é trocado pelo novo e, ao reiniciar, abre a interface nativa. Notas, vaults e configurações continuam onde estavam.

### Linux

```sh
# 1. Ferramentas (escolha a sua distribuição)
sudo apt install build-essential pkg-config libasound2-dev libssl-dev \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev   # Debian/Ubuntu
# sudo dnf install gcc gcc-c++ pkgconf-pkg-config alsa-lib-devel openssl-devel \
#   libxkbcommon-devel wayland-devel libX11-devel libXcursor-devel libXi-devel \
#   libXrandr-devel                                                                   # Fedora
# sudo pacman -S --needed base-devel pkgconf alsa-lib openssl libxkbcommon wayland \
#   libx11 libxcursor libxi libxrandr                                                 # Arch

# 2. Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"

# 3. O código
mkdir -p ~/Developer && cd ~/Developer
git clone https://github.com/ypernicosis/ateliet.git
cd ateliet

# 4. Compilar e instalar em ~/.local (PREFIX=/outro/caminho para mudar;
#    o caminho precisa ser gravável pelo usuário para o autoatualizador)
sh scripts/bundle-linux.sh --install
~/.local/bin/ateliet
```

O script também gera `dist/ateliet-<versão>-linux-<arch>.tar.gz` com o binário, o ícone e o arquivo `.desktop`. O atalho **Ateliet** aparece no menu de aplicativos; se `~/.local/bin` não estiver no `PATH`, o `.desktop` já usa o caminho absoluto. Para usar só o tarball, descompacte onde quiser e rode `bin/ateliet`. O áudio pode ser dispensado compilando com `cargo build --release --no-default-features`. Os diálogos de arquivo usam o `xdg-desktop-portal`; em ambientes mínimos, instale `xdg-desktop-portal` e o backend da sua interface (`xdg-desktop-portal-gtk` ou `-kde`). Quadrinhos CBR/CB7 usam `bsdtar`, `unrar` ou `7z` (no Debian/Ubuntu, `libarchive-tools`, `unrar` ou `p7zip-full`).

O tarball do CI é compilado no Ubuntu mais recente e precisa de uma glibc igual ou mais nova, além de `libasound2`, `libxkbcommon` e driver Vulkan/GL em tempo de execução. Para uma distribuição antiga, compile no próprio sistema (ou numa imagem dela); o código não usa nada específico de versão. Para abrir `.md` com o Ateliet pelo gerenciador de arquivos, depois de instalar: `xdg-mime default ateliet.desktop text/markdown`. No Windows, use **Abrir com** e escolha `%LOCALAPPDATA%\Programs\Ateliet\ateliet.exe`.

### Windows

Requisitos: Windows 10/11 x64, [Rust](https://rustup.rs) e **Visual Studio Build Tools** com a carga "Desenvolvimento para desktop com C++" (o linker e o compilador de recursos vêm daí). Não é preciso GTK, WebView2 nem nada além do sistema.

```powershell
# 1. Ferramentas (uma vez). Git, Rust e as Build Tools com a carga C++.
winget install Git.Git
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
# Feche e reabra o terminal depois de instalar. Se as Build Tools já existirem,
# abra o Visual Studio Installer e marque "Desenvolvimento para desktop com C++".

# 2. O código
mkdir "$HOME\Developer"; cd "$HOME\Developer"
git clone https://github.com/ypernicosis/ateliet.git
cd ateliet

# 3. Compilar e instalar em %LOCALAPPDATA%\Programs\Ateliet
powershell -ExecutionPolicy Bypass -File scripts\bundle-windows.ps1 -Install
```

O script cria o atalho **Ateliet** no menu Iniciar e também deixa `dist\ateliet-<versão>-windows-x86_64.zip` com o executável. Se preferir não instalar, rode o `.exe` direto da pasta descompactada. Em builds de release o Windows não abre console atrás da janela; para ver mensagens de erro, use `cargo run` (build de debug).

O build usa o runtime C++ do MSVC. Windows 10/11 normalmente já o tem; se o app não abrir por falta de `vcruntime140.dll`/`msvcp140.dll`, instale o **Microsoft Visual C++ Redistributable** (`winget install Microsoft.VCRedist.2015+.x64`). Quadrinhos CBR/CB7 usam `tar`/`bsdtar`, `unrar` ou `7z`: o `tar` do Windows 10+ já lê a maioria; para RAR antigo, instale o 7-Zip.

## Atualizando

No pé da barra lateral esquerda fica o botão de atualizar (também na paleta de comandos). O Ateliet roda `git fetch` no clone ao abrir e a cada 30 minutos; quando há commits novos no branch acompanhado, o botão ganha um ponto. Ao atualizar, ele:

1. roda `git pull --ff-only` no clone;
2. compila (`cargo build --release`, com `--locked`, com as mesmas features com que foi compilado; as dependências e o que não mudou ficam do build anterior em `target/`, então a compilação refaz só o código alterado; a primeira, ou a que vem depois de atualizar o Rust, compila tudo);
3. troca o executável do app instalado (dentro do `.app`, em `~/.local/bin` ou em `%LOCALAPPDATA%\Programs\Ateliet`) e oferece reiniciar. No Windows, se o `.exe` em execução estiver travado, a troca é feita por um script auxiliar assim que o processo fecha; o mesmo botão inicia a versão nova;
4. apaga as sessões de compilação incremental que ficaram para trás (veja abaixo).

O Cargo abre uma sessão incremental nova a cada compilação e nunca apaga as antigas. Como o perfil `release` do Ateliet usa `incremental = true` para as atualizações serem rápidas, cada atualização acrescentava algumas centenas de MB em `target/` para sempre. Depois de instalar, o Ateliet remove todas as sessões que não são as do build que acabou de terminar e as configurações de features que não são mais usadas; a próxima atualização continua incremental. O aviso de atualização pronta mostra quanto foi liberado.

Para liberar o build inteiro (ou o que sobrou de builds de desenvolvimento), rode `sh scripts/clean.sh`; ele mantém a sessão mais nova de cada configuração. `sh scripts/clean.sh --all` apaga `target/` por completo — a próxima atualização recompila tudo e demora bem mais.

O progresso aparece na janela. Se um passo falhar, a mensagem mostra o erro e dá para tentar de novo; o app instalado só é trocado quando tudo compilou. No Windows, o botão funciona na versão instalada (`bundle-windows.ps1 -Install`); um `.exe` rodando de dentro de `target/` não pode ser recompilado por cima, então feche-o e rode `cargo build --release`.

**Atualização automática** (ligada por padrão, com a chave na mesma janela). Quando a verificação acha commits novos, o Ateliet faz os passos 1 a 3 sozinho, em segundo plano, e no fim oferece reiniciar. Quem não reiniciar abre a versão nova da próxima vez. Se algum passo falhar (por exemplo, o clone tem mudanças locais que impedem o `git pull --ff-only`), aparece um aviso com o erro e o mesmo commit não é tentado de novo até o app reabrir. O app guarda o caminho do clone em que foi compilado (ou o de `ATELIET_SOURCE`): se você mover o clone, compile e instale de novo a partir do novo lugar.

## Benchmark

`scripts/bench.sh ~/caminho/do/vault` (macOS) abre o mesmo vault no Ateliet e no Anima e mede tamanho do app, tempo até a janela aparecer, memória e CPU parado.

## Fronteira com o techne

O Ateliet não desenha mais os estúdios de produção. Eles vivem no **techne**, no mesmo vault:

| o que | onde fazer |
| --- | --- |
| livros, enredo, mundo, mapas, capa, diagramação e PDF | techne → letter |
| pintura, storyboard, modelagem 3D e têxtil | techne → visual |
| composição, keyframes, motion e render | techne → cinema |
| trilha, mix, gravação e VST | techne → audio |
| código, jogo, placa e simulação | techne → dev |

No Ateliet ficam as notas, o Journal, o Leitor, o Ateliê (tracker), o Quadro e a leitura de mídia do vault: imagens, áudio, vídeo e PDF dentro das notas, mais o seletor de imagens do Journal. Arquivos `.storyboard` e `.clip` abrem direto no **techne visual**; a paleta (`Ctrl/Cmd+P`) tem `abrir no techne: letter/visual/cinema/audio/dev` e `Ctrl/Cmd+Alt+T` vai direto ao visual. Sem o techne instalado, o app do sistema é o fallback. A biblioteca compartilhada, a busca CLIP e o Pinterest também são do techne.

## Quadro

Um canvas infinito onde convivem colunas de Kanban, cartões soltos e desenhos no estilo do Excalidraw. Abre numa aba, como uma nota: "Novo quadro" na paleta de comandos, no botão do explorador ou no menu de uma pasta (que também tem "Novo desenho (Excalidraw)").

- **Colunas e cartões.** Um cartão é texto ou um link para uma nota (`[[nota]]`); clicar num cartão que é só uma nota abre a nota numa aba nova, e `Ctrl/Cmd`+clique abre o link de qualquer cartão. Os cartões aceitam caixa de marcar (aparece ao passar o mouse, ou sempre, com `show-checkboxes` do plugin), data (`@{2024-05-01}`, escolhida num calendário pelo menu do cartão; vencida fica vermelha), hora (`@@{14:30}`) e tags (com as cores de `tag-colors` do plugin, ou uma cor tirada do nome). Duplo clique edita: `Enter` grava, `Shift+Enter` quebra a linha, `Esc` cancela. Arrastar leva o cartão para outra coluna (uma linha mostra onde ele cai) ou para fora delas, onde vira um cartão solto; um cartão solto arrastado para uma coluna volta a ser dela. Imagens do cofre (`![[foto.png]]`) aparecem no cartão.
- **Colunas** se recolhem, se renomeiam (duplo clique no título), mudam de lugar (arrastando pelo cabeçalho ou "Mover para a esquerda/direita") e podem ter limite de cartões (o "(5)" do plugin): cheia, a coluna recusa cartões novos. "Cartões aqui ficam concluídos" é o `**Complete**` do plugin; "Arquivar os concluídos" leva-os para o arquivo do quadro. A ordem das colunas no arquivo segue a posição no canvas, da esquerda para a direita.
- **Desenho.** Seleção (`V`/`1`), mão (`H`), retângulo (`R`/`2`), losango (`D`/`3`), elipse (`O`/`4`), seta (`A`/`5`), linha (`L`/`6`), traço à mão (`P`/`7`), texto (`T`/`8`), borracha (`E`/`0`), cartão (`C`) e coluna (`K`); `Q` mantém a ferramenta depois de desenhar. O traço é o do Excalidraw (duas passadas levemente curvas, hachura, hachura cruzada ou sólido, traçado contínuo, tracejado ou pontilhado, três graus de rabisco), sempre igual para o mesmo elemento. O painel "Estilo", no canto do canvas, muda cor do traço e do fundo, preenchimento, espessura, cantos arredondados, pontas das setas, tamanho, fonte e alinhamento do texto e opacidade, da seleção e do que vier a ser desenhado. Duplo clique numa forma escreve dentro dela; duplo clique no vazio cria um texto (num quadro Kanban, um cartão).
- **Setas** se prendem a formas, textos, imagens e cartões (soltos ou de coluna) pelas duas pontas e acompanham o que ligam quando ele se move ou muda de tamanho; arrastar uma ponta solta ou prende de novo. Um cartão de coluna ligado por seta ganha um `^id` no fim da primeira linha, o mesmo recurso de bloco que o plugin já preserva, para a seta achá-lo de novo.
- **Edição.** Seleção por retângulo, `Shift`+clique, mover, redimensionar pelas alças (`Shift` mantém a proporção), girar pela alça de cima, editar os pontos de uma linha ou seta, agrupar (`Ctrl/Cmd+G`, `Ctrl/Cmd+Shift+G`), frente e fundo (`Ctrl/Cmd+Shift+]` e `[`), duplicar (`Ctrl/Cmd+D`), setas do teclado empurram, `Delete` apaga. Desfazer e refazer (`Ctrl/Cmd+Z`, `Ctrl/Cmd+Shift+Z`) cobrem tudo, inclusive mover cartões entre colunas.
- **Copiar e colar** usam o JSON da área de transferência do Excalidraw (`excalidraw/clipboard`), então desenhos vão e vêm entre quadros, desenhos e o excalidraw.com; cartões e colunas vão junto. Colar texto cria um cartão (ou um texto, num desenho); colar uma imagem a salva ao lado do quadro.
- **Notas e imagens do cofre** entram pelo botão de inserir (`I`), com busca, ou arrastadas do explorador de arquivos: num quadro Kanban viram cartões; num desenho, imagens viram elementos de imagem e notas, textos com link.
- **Vista.** A roda aproxima e afasta no ponteiro, `Espaço`+arrastar ou o botão do meio move a vista, `Shift+1` enquadra tudo. No tema escuro o desenho recebe o mesmo filtro do Excalidraw (inverte e gira o matiz), e as cores gravadas continuam as originais.
- **Exportar PNG** (botão na barra ou menu do quadro): a seleção ou o quadro inteiro, em resolução dupla, num PNG ao lado do arquivo, desenhado pelo mesmo rasterizador dos PDFs dos livros.
- **Em notas**, `![[Quadro]]` e `![[desenho.excalidraw.md]]` mostram uma prévia do quadro; clicar abre.
- O arquivo é salvo sozinho dois segundos depois da última mudança, de forma atômica (arquivo temporário e renomeação). Se o arquivo muda no disco (o Anima o salvou) e não há nada por salvar aqui, ele é relido.

### Formatos

- **Quadros Kanban** são notas `.md` com `kanban-plugin: board` no frontmatter, no formato do plugin anima-kanban: um título `##` por coluna (com o limite como "Título (5)"), itens `- [ ]`/`- [x]` com as linhas seguintes recuadas, `**Complete**` (e as traduções do plugin, como `**Concluído**`), o arquivo depois de `***` e o bloco `%% kanban:settings %%` no fim. O Quadro grava exatamente como o plugin grava: um quadro salvo pelo plugin e regravado pelo Quadro sem mudanças sai idêntico, byte a byte. O frontmatter e as configurações do plugin (inclusive as que o Quadro não usa) ficam como estavam; `list-collapse` acompanha as colunas recolhidas. Quadros novos são criados nesse formato, então o Anima os abre como quadros do plugin.
- O que só o Quadro tem (desenhos, cartões soltos, posição e largura das colunas) vai num comentário `%% ateliet:quadro %%` com um JSON, **antes** do `%% kanban:settings %%`: o plugin acha as configurações lendo o arquivo de trás para a frente e não aceita nada depois delas, e ignora o comentário. Sem nada além do Kanban (colunas na posição padrão, sem desenhos nem cartões soltos), o bloco nem é escrito. Quando o próprio plugin salva o quadro, ele reescreve o arquivo só com colunas, arquivo e configurações, e o bloco se perde; por isso o Quadro guarda uma cópia dele em `.anima/ateliet/quadro/` a cada gravação e a devolve ao arquivo quando o encontra sem o bloco (ao abrir, ou ao reler um arquivo que o plugin salvou). As colunas são casadas pelo título.
- **Desenhos do Excalidraw** (`.excalidraw.md` ou notas com `excalidraw-plugin` no frontmatter) são lidos e gravados como o plugin anima-excalidraw-plugin: a seção `## Drawing` em `json` ou `compressed-json` (LZString, descomprimido e comprimido em Rust, com o mesmo resultado da biblioteca `lz-string`), `## Text Elements` (o texto do markdown vence o do JSON, como no plugin, e é regravado junto com ele), `## Element Links` e `## Embedded Files`. O que vem antes de `# Excalidraw Data` (frontmatter e o verso da nota) fica intacto. Arquivos `.excalidraw` (JSON puro do excalidraw.com, imagens em data URL) também abrem. Em ambos, cada elemento é guardado como o JSON lido: campos desconhecidos (`customData`, `index`, o que versões novas acrescentarem) sobrevivem, apagar marca `isDeleted` como o Excalidraw faz, e um elemento alterado ganha `version`, `versionNonce` e `updated` novos. Elementos novos recebem ids de 8 caracteres, o tamanho que o plugin usa nas referências `^id`.

### O que fica de fora do Excalidraw

- **Bibliotecas** (os conjuntos de elementos salvos) não existem no Quadro.
- **Frames** aparecem com o contorno e o nome, mas não recortam o que está dentro e não se criam pelo Quadro (os existentes se movem e se apagam como qualquer elemento).
- **Setas em cotovelo** (`elbowed`) são desenhadas pelos pontos gravados; o Quadro não recalcula o trajeto em ângulo reto ao mover o que elas ligam. Ao prender ou mover setas, a ponta mira o centro do alvo (`focus` 0), em vez de manter o ponto de mira do Excalidraw.
- **Embutidos** (`embeddable`, `iframe`: vídeos, páginas, notas markdown embutidas) aparecem como um retângulo com o link, sem o conteúdo.
- **Equações LaTeX e diagramas Mermaid** do plugin (desenhados por ele como imagens ao abrir) aparecem como o espaço da imagem vazio; o texto deles em `## Embedded Files` é preservado.
- **Fontes**: os textos usam a Inter (e a fonte monoespaçada do app para a família "código") no lugar da Virgil/Excalifont, então as larguras podem diferir um pouco das do Excalidraw.
- **Recorte de imagens** (`crop`) e o mapa de cores das imagens SVG não são aplicados; rótulos de setas aparecem onde foram gravados, mas não se criam.
- Ferramentas do Excalidraw sem par aqui: laser, ferramenta de frame, imagens geradas, conversão de texto em diagrama, travar e destravar elementos (elementos travados são respeitados).

## Ferramentas embutidas: Dataview, Templater e Calendar

Estes três antes eram plugins da comunidade e agora fazem parte do Ateliet, com o motor em Rust. Os plugins com os mesmos ids (`dataview`, `templater-anima`, `calendar`) podem continuar em `.anima/plugins/`: o Anima, se ainda abrir o mesmo vault, usa os dele normalmente. As configurações são lidas do `data.json` de cada plugin na primeira vez e depois ficam em `.anima/ateliet/<ferramenta>.json`.

- **Dataview**: blocos `dataview` (`LIST`, `TABLE`, `TASK` e `CALENDAR`, com `FROM`, `WHERE`, `SORT`, `GROUP BY`, `FLATTEN` e `LIMIT`) e as funções da linguagem, consultas inline (`` `= this.campo` ``), campos inline (`chave:: valor`, `[chave:: valor]`, `(chave:: valor)`) estilizados na leitura e no Live Preview, e tarefas que se marcam pela própria lista. Os blocos `dataviewjs` e as consultas `` `$= …` `` rodam num motor JavaScript (QuickJS) embutido no Rust, com a API `dv` (`pages`, `current`, `table`, `list`, `taskList`, `paragraph`, `el`, `query`, `io.load`, `view`…), as datas do Luxon e o `moment`. A interface só desenha o resultado, com as mesmas classes do plugin, então os temas continuam valendo.
- **Templater**: `<% %>`, `<%* %>` e o controle de espaços com `-`/`_`, rodando no mesmo motor. Inclui `tp.date`, `tp.file` (`title`, `content`, `cursor`, `rename`, `move`, `include`, `create_new`, `exists`, `find_tfile`, `selection`…), `tp.frontmatter`, `tp.system.prompt` e `suggester` (com janelas do próprio Ateliet) e `tp.config`. Comandos: inserir template (Alt+E), criar nota a partir de template (Alt+N), substituir templates na nota (Alt+R) e um comando por template configurado com atalho. Os atalhos do `hotkeys.json` continuam valendo, porque os ids dos comandos são os mesmos. Também há templates por pasta para notas novas. Fica de fora o que depende do Anima ou da rede: `app`, `tp.anima`, `tp.web` e scripts de usuário.
- **Calendar**: um mês de notas diárias na barra lateral direita, com um ponto a cada N palavras e um círculo para tarefas abertas. Clicar num dia abre a nota ou a cria com a pasta, o formato e o modelo das configurações de notas diárias.

## Ateliê (projetos, hábitos e tarefas)

O botão do alvo na faixa lateral (ou `Ctrl/Cmd+Shift+T`) abre o Ateliê. O plano, os modelos e o formato estão em [docs/TRACKER.md](docs/TRACKER.md).

- **Panorama.** A tela inicial é o portfólio. O cabeçalho diz quantos projetos estão em obra, quantas frentes existem e quantos pedem atenção; a busca filtra por nome, frente ou etapa. As lentes são **Panorama** (ativos), **Retomar** (sem sessão há duas semanas), **Quase lá** (70% ou mais), **Pausados**, **Concluídos**, **Tudo** e **Arquivados**. O quadro tem cinco colunas (Ideia, Explorando, Em obra, Polindo, Lançando) e cartões que mostram frente, prazo, progresso, a próxima tarefa da etapa, última sessão, tempo total e etapas feitas. **Clicar entra na obra**; arrastar o cartão o move de estágio. O menu de contexto permite entrar, mover, editar, abrir a nota, iniciar o foco, registrar 30 min, pausar, concluir e arquivar. `B` e `L` alternam quadro e lista; `N` cria um projeto.
- **Projetos.** Cada projeto é uma nota em `Rotina/Projetos/` (ou em qualquer pasta) com `tracker: projeto`. As etapas ficam em `## Etapas` como `- [ ]`, com data opcional `📅` e link opcional para a nota da etapa; o progresso é feitas ÷ total, e a primeira etapa aberta é o próximo passo. O **Brief** é texto livre; o **Caderno** guarda o texto curto de cada etapa; as **Tarefas** da obra usam `[etapa:: …]`, `[due:: …]` e prioridade; **Materiais**, **Decisões**, **Questões** e **Check-ins** completam a nota. As sessões ficam em `## Sessões` como `| Data | Min | Etapa | Nota |`; delas saem o pulso de 12 semanas, o tempo por frente, a última sessão e o aviso de projeto parado. Quando não há etapas, o campo `progresso` (0–100) vale como progresso manual. A nota preserva o corpo, comentários e chaves desconhecidas.
- **Criar.** O botão **Novo projeto** abre um formulário com nome, frente, estágio, prioridade, prazo, descrição, ícone e cor. Seis modelos preenchem as etapas: Álbum, Jogo, Placa (PCB), Livro, Software e Pesquisa. Abaixo de cada coluna, **Projeto nesta etapa** cria um projeto já naquele estágio. Ao editar, dá para abrir a nota ou arquivar.
- **A obra.** Clicar num projeto entra nele: o quadro sai de cena e a obra ocupa a tela, com `Ateliê / projeto` no topo e `Esc` para voltar. A **mesa** mostra o anel, o tempo, a última sessão, o bloco **Agora** (etapa atual e primeira tarefa aberta, com **Focar nesta etapa**), as etapas em cartões, e atalhos para Materiais, Tarefas, Decisões, Questões e Sessões. O **Brief** abre em texto livre; o **check-in** registra como a obra está indo.
- **A etapa.** Clicar numa etapa abre um capítulo com o mesmo editor Live Preview das notas: texto livre, tarefas daquela etapa, materiais, decisões recentes e o tempo gasto. Cada tarefa abre um campo de **detalhes** (texto livre salvo como linhas recuadas abaixo do item), aceita **renomear** ali mesmo e pode ser **reordenada** pelas setas ou pelo menu de contexto dentro da etapa. **Aprofundar em nota própria** move o texto para `Rotina/Projetos/<projeto>/<etapa>.md` e deixa o link na lista de etapas.
- **Painel rápido.** Em janelas largas o painel direito do Panorama continua como visita rápida (anel, próximo passo, foco, pulso, etapas e sessões), mas o lugar de trabalhar agora é a obra. A revisão do mês sai do botão de livro no cabeçalho para `Rotina/Revisões/AAAA-MM-atelie.md`.
- **Hoje.** O dia por extenso, o anel de progresso e a tira da semana continuam; abaixo deles, a faixa **Projetos** mostra até três projetos que merecem o dia, com a primeira tarefa aberta da etapa, progresso, foco e +30 min. Clicar no nome entra na obra. Depois vêm os hábitos por grupo e as tarefas.
- **Ritmo.** Projetos ativos, tempo em 30 dias, frentes e projetos pedindo atenção; o pulso do ateliê empilhado por frente nas últimas 12 semanas; o tempo por frente; os projetos em movimento. Em seguida, os números dos hábitos: consistência, sequência, recorde, registros no mês, mapa do ano, 12 semanas e o detalhe por hábito.
- **Hábitos.** A lista completa por grupo, com editar, arquivar, abrir a nota, exportar CSV e a explicação do formato. O formulário tem nome, grupo, ícone Lucide, cor, cadência (diária, dias da semana, 3× por semana, 8× por mês, a cada N dias), meta, unidade, passo, início e intenção. As cadências, a sequência, a consistência, a força e a revisão semanal estão em [docs/TRACKER.md](docs/TRACKER.md).
- **Tarefas.** As tarefas do Ateliê vivem numa nota própria, `Rotina/Tarefas.md`; o tracker não varre as outras notas, então um `- [ ]` numa lista de leitura ou num projeto não vira tarefa. As listas inteligentes são Hoje (inclui atrasadas), Atrasadas, Próximas, Sem data, Em aberto e Concluídas; a visão Matriz cruza importância e urgência. A captura rápida cria a nota quando ela não existe e grava `[due:: AAAA-MM-DD]` (sem emoji). Marcar grava a linha da nota, e abrir leva à nota.
- **O que fica de fora.** Notificações, contas, sincronização, integração com o Health, gamificação, hábitos negativos e dependências entre projetos. O arquivo é a fonte da verdade; a revisão e o CSV são a saída.

## Journal

Cadernos de páginas fixas, numeradas e em ordem, que se viram uma a uma. O plano completo está em [docs/JOURNAL.md](docs/JOURNAL.md); a seção 14 dele diz o que já está feito.

- **Apagar um caderno.** No menu do caderno na estante (botão direito) ou no menu de páginas: a nota-índice e as páginas vão para a lixeira; imagens e outros arquivos da pasta ficam.
- **Estante.** O botão do caderno na faixa lateral (ou `Ctrl/Cmd+Shift+J`) abre a estante. "Novo caderno" pede nome, tamanho (A6, A5, B5, A4, bolso), papel, colunas (Cornell com a margem por fora, por dentro, à esquerda ou à direita, ou duas colunas), cor da capa e se é um diário. O caderno vira a pasta `Cadernos/<nome>/`, com a nota-índice e a folha de rosto.
- **O caderno aberto.** A página dupla no centro, com a lombada no meio e a espessura das páginas que faltam nas bordas. Setas, `PageUp`/`PageDown` ou um deslize lateral no trackpad viram a página; `Ctrl/Cmd+G` vai a uma página pelo número. O caderno reabre na página em que se parou (`marcador` na nota-índice). A barra no pé some enquanto não se mexe o ponteiro; "+" acrescenta uma página no fim, insere uma depois da atual, abre a página de hoje (nos diários) ou apaga a atual. A vista de todas as páginas mostra o caderno em pares; arrastar uma página muda a ordem, e os arquivos são renomeados com os links que apontam para eles.
- **Escrever.** Clicar no papel começa um texto exatamente ali, na linha sob o ponteiro, mesmo ao lado de outro texto; clicar nas letras põe o cursor naquele ponto, e clicar logo depois do fim de uma linha continua aquela linha; dois cliques selecionam a palavra, três a linha; arrastar as letras de um texto que não está em edição o move. As linhas de um texto são compostas na pauta, cada uma no espaço que a sua linha tem: ao lado de uma imagem colada, ficam mais curtas e continuam abaixo dela; um texto que cresce empurra para baixo o que começou embaixo dele, e o que foi empurrado volta quando há espaço de novo; um texto escrito ao lado de outro não é empurrado, e o outro quebra antes dele. Quando passa da última linha, o texto continua na página seguinte (criada se preciso), com o cursor junto. Aproximar e afastar não muda nenhuma palavra de linha. Na coluna de margem o texto sai em letra manuscrita (Caveat). `**negrito**`, `*itálico*`, `==grifo==` (um traço de lápis vermelho), `[[links]]` e `#tags` aparecem formatados; as marcas aparecem esmaecidas só na linha onde está o cursor. Setas, `Home`/`End`, `Alt`/`Ctrl` por palavra, `Shift` para selecionar, copiar e colar, `Ctrl/Cmd+B`/`I`, `Enter` continuando listas e os acentos do método de entrada funcionam como num editor. Enquanto se digita, a barra e o balão somem; quando o ponteiro se mexe, a barra volta com a fonte, o tamanho, o alinhamento e a cor do texto. Nenhum texto tem moldura. O estudo está na seção 18 de [docs/JOURNAL.md](docs/JOURNAL.md).
- **Colar.** O painel de Imagens (`I`) mostra a biblioteca; arrastar uma imagem a põe na página. O painel de Notas (`N`) põe uma nota ao vivo na página (o texto acompanha a nota) ou, com `Alt`, copia o texto para a pauta. Imagens arrastadas do painel vão para a página aberta por "Mandar ao Journal".
- **Recortar.** Duplo clique numa imagem (ou `C`) recorta o retângulo; o balão dá as formas de molde (círculo, arco, estrela, coração, selo serrilhado, polaroide), a borda de adesivo (colada no papel, sem sombra), os filtros (preto e branco, sépia, alto contraste, desfoque, granulado, fotocópia, retícula, impressão caseira), espelhar, legenda presa à imagem e "Guardar como adesivo", que grava o recorte com transparência em `Adesivos/`; a gaveta de adesivos devolve-os às páginas.
- **Justificado.** O alinhamento do balão (e o padrão do caderno, na barra) vai de esquerda a centro, direita e justificado. O justificado abre só os espaços entre palavras, nunca entre letras, mantém o recuo da primeira linha e deixa a última linha do parágrafo à esquerda; numa linha em que os espaços passariam de três espaços normais (coluna estreita, palavra comprida), a linha fica alinhada à esquerda em vez de abrir buracos.
- **Nada escrito por cima.** Nenhum texto passa por cima de outro nem de uma imagem colada: digitado no Journal ou no modo notas, colado ou arrastado, o texto é composto de novo em volta do que está na página. Um texto sem lugar na página vai para o alto da seguinte e empurra o que está lá.
- **Margem e tamanho.** Um texto começado no meio da linha volta à margem da coluna na linha seguinte (só a primeira linha recuada) ou segue alinhado onde começou: o balão alterna, e a barra escolhe o padrão do caderno. O tamanho da letra (pequena, normal, média, grande) fica no balão e na barra; ao escrever, `Ctrl/Cmd+=` e `Ctrl/Cmd+-`.
- **Fontes.** O balão do texto escolhe entre doze fontes (a do tema, Inter, EB Garamond, Cormorant, Lora, Crimson Text, Libre Baskerville, Playfair Display, Cinzel, máquina de escrever, Caveat e Kalam, à mão) e o tamanho da letra, também durante a digitação; com a ferramenta de escrever, a barra escolhe a fonte padrão do caderno (`fonte` na nota-índice).
- **Páginas.** "+" cria uma página depois da atual (`Ctrl/Cmd+Enter`), o lado vazio da página dupla é uma página esperando um clique, e avançar depois da última página cria outra.
- **Escrita imersiva** (`Ctrl/Cmd+Shift+Enter`, `Esc` sai): só a página na tela; digitar já escreve nas próximas linhas livres; a vista se aproxima e acompanha a linha escrita, como numa máquina de escrever; o resto da página esmaece; quando o texto passa da última linha, a página vira e a escrita continua na seguinte. O estudo está na seção 15 de [docs/JOURNAL.md](docs/JOURNAL.md).
- **Capa.** O botão do caderno na barra (ou voltar da primeira página) abre a capa: cor, textura (linho, tecido, papel kraft, couro, marmorizada, cortiça, pontilhada), imagem de fundo (escolhida no disco, ou uma imagem posta na capa e "Usar como fundo") e tudo o que se põe numa página por cima, adesivos, imagens, texto e fita. A estante mostra as capas assim.
- **Storyboards.** Cada `.storyboard` do cofre entra na página como uma coisa só: arrastado do painel, entra como animação inteira; "Animação…" e "Imagem…" abrem uma janela com o storyboard tocando, onde se escolhe de que quadro a que quadro (ou quanto tempo) ou o quadro da imagem. A animação é gravada como PNG animado (toca no Anima e na nota) e toca na página; o balão do item corta de novo, pausa e desenha de novo quando o storyboard mudou.
- **Desenhar.** Caneta (`P`, o traço afina com a velocidade), linha (`L`) e fita adesiva (`F`). Tudo se move, gira pela alça de cima, muda de tamanho pelas alças, encaixa nas margens, colunas, linhas da pauta e nos outros itens (`Alt` solta), muda de camada (`Ctrl/Cmd+]` e `[`), se duplica (`Ctrl/Cmd+D`), trava e se apaga. Um item arrastado para a outra página passa para ela; um largado sobre a lombada atravessa as duas. `Ctrl/Cmd+Z` desfaz.
- **Trechos.** Um trecho é uma nota curta em `Trechos/`, com a fonte no frontmatter e o texto num callout `[!trecho]`. Chegam por "Journal: Mandar a seleção ao Journal" (paleta de comandos, com um texto selecionado numa nota) e pela caixa de entrada: qualquer `.json` no formato do trecho, `.txt`, `.md` ou foto deixada em `.anima/ateliet/inbox/` é importada (com o vault sincronizado, é por aí que chegam fotos tiradas no celular). O painel Trechos (`E`) lista os trechos, marca os já usados e os põe na página; a página ganha um link para a nota do trecho em `fontes`.

Uma página é uma nota com `journal: página`, o número em `pagina` e o texto de cada item depois de uma marca `%% j:<id> %%`, um comentário que o Anima e o Ateliet escondem, na ordem em que se lê a página (no modo notas, a página aparece como texto corrido, sem marcas); posição, tamanho, giro, camada, recorte e aparência ficam num comentário `%% ateliet:journal %%` no fim, que o Anima esconde. Lida e gravada sem mudanças, uma página sai idêntica. O que se escreve na nota fora dessas marcas (no modo notas ou no Anima) aparece na página como texto, nas primeiras linhas livres; páginas com as marcas antigas (`## ^j-<id>`) são convertidas ao abrir. Se o Anima muda a página enquanto ela está aberta, o Ateliet relê; se os dois mudaram, junta o que cada um mudou e, quando foi a mesma seção, fica com a do disco e avisa. Uma cópia do bloco fica em `.anima/ateliet/journal/`.

## Usando o mesmo vault no Anima e no Ateliet

| O quê | Onde fica | Compartilhado? |
| --- | --- | --- |
| Notas, anexos, pastas | o próprio vault | sim |
| Plugins (`main.js`, `data.json`) | `.anima/plugins/` | sim |
| Lista de plugins ativos | `.anima/community-plugins.json` | sim |
| Core plugins ligados | `.anima/core-plugins.json` | sim |
| Preferências | `.anima/app.json`, `appearance.json` | sim (merge: chaves desconhecidas são preservadas) |
| Atalhos | `.anima/hotkeys.json` | sim |
| Temas e snippets | `.anima/themes/`, `.anima/snippets/` | sim |
| Favoritos, notas diárias, templates, tipos de propriedade | `bookmarks.json`, `daily-notes.json`, `templates.json`, `types.json` | sim |
| Configurações do Dataview, Templater e Calendar | `.anima/ateliet/dataview.json`, `templater.json`, `calendar.json` | **não**: na primeira vez são lidas do `data.json` do plugin |
| Layout de abas | `.anima/ateliet/workspace.json` | **não**: o Ateliet só *lê* o `workspace.json` do Anima na primeira abertura |
| Storyboards | arquivos `.storyboard` no vault | ficam no vault; o Ateliet lê a prévia no Journal, a edição é no **techne** |
| Quadros (Kanban) e desenhos (Excalidraw) | notas `.md`, `.excalidraw.md`, `.excalidraw` | sim, com os plugins Kanban e Excalidraw; a cópia do bloco do Quadro fica em `.anima/ateliet/quadro/` |
| Cadernos do Journal, trechos, adesivos | notas em `Cadernos/<caderno>/` e `Trechos/`, imagens em `Adesivos/` | sim (notas comuns); a cópia do bloco das páginas e as formas dos adesivos ficam em `.anima/ateliet/journal/`, a caixa de entrada em `.anima/ateliet/inbox/` |
| Ateliê: projetos, hábitos e tarefas | notas em `Rotina/Projetos/` com `tracker: projeto` e `## Etapas`/`## Sessões`; hábitos com `tracker: hábito` e `Registros`; a nota de tarefas `Rotina/Tarefas.md`; revisões em `Rotina/Revisões/` | sim (o Ateliê lê só a nota de tarefas dele e as notas com o frontmatter do tracker; a revisão também é uma nota) |

Mudanças feitas por um app aparecem ao vivo no outro: o watcher em Rust detecta e o vault concilia criação, edição, remoção e renomeação. Quando o Anima altera o `data.json` de um plugin, o Ateliet chama `onExternalSettingsChange()` nesse plugin.

## Arquitetura

Veja [ARCHITECTURE.md](ARCHITECTURE.md).

## Marca

O símbolo, o logotipo e os ícones saem de `brand/build.py`; o conceito e as regras de uso estão em [brand/README.md](brand/README.md).
