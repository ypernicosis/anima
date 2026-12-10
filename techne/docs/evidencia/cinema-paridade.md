# cinema — paridade desta rodada

## feito (L0 + L1)

- dock fixo com barra superior fina (menus, workspaces `inicial`/`composição`/
  `animação`/`render`, ferramentas, ímã, exportar MP4), projeto com busca e
  colunas tipo/tamanho/duração, viewer com xadrez, régua, área segura, zoom,
  pan e transporte, abas prévia/propriedades, painel de efeitos pesquisável,
  linha do tempo com barras, chaves, marcadores, playhead e zoom, fila de
  renderização e barra de estado.
- fluxo: criar composição (nome, w, h, fps, duração), camadas de texto, sólido,
  forma, imagem e vídeo, transform/opacidade/mescla/entrada/duração, chaves
  com stopwatch, duplicar/apagar, abrir/salvar `.tcinema`, importar/exportar
  `.ecproj` e exportar MP4.
- atalhos: espaço, setas (shift anda 10), home/end, delete, ⌘D, `i`/`o` e `s`,
  com guarda para campos de texto e menus abertos.
- EaseIt, AlignIt, QuickIt, BeatIt e a luz continuam acessíveis pelas abas de
  propriedades e pelo menu `motion`.
- correção necessária no compositor: texto e forma eram escalados duas vezes no
  preview (render em `720/width`); agora o preview mostra o tamanho real. Há
  teste de regressão em `core/src/compositor.rs`.

## fora desta rodada (L2)

- dock arrastável/tearing e workspaces persistidos (egui_tiles).
- caneta bezier real: a ferramenta cria um polígono porque o motor ainda não
  tem caminho bezier.
- dimensões de vídeo por ffprobe: "nova a partir de footage" usa 1920×1080
  para vídeo.
- graph editor completo além do painel EaseIt; A/B de thumbnail; colunas
  configuráveis do projeto.
- áudio da composição na linha do tempo (o campo existe no motor, sem UI).
