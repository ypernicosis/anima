# O audio studio — a engine da sessão

Este documento registra o que foi estudado, o que foi construído e o que
ainda falta. O objetivo era um salto de "editor de um arquivo" para uma
**engine de sessão** capaz de abrir uma pasta de stems como um projeto de
DAW, com o rigor de leitura do Reaper e a organização de playlist do FL
Studio.

![o arranjo do beat2](screenshots/audio-arranjo.png)

![o inspetor do clipe](screenshots/audio-clipe.png)

## O que foi estudado

O estudo veio de três fontes:

1. **Vídeos de Reaper e FL Studio**, baixados com `yt-dlp` (metadados e
   legendas automáticas) para extrair o fluxo de trabalho real dos dois
   programas:
   - `3AToV1uoqqY` — *100 Reaper Tips and Shortcuts*. Media items,
     `.reapeaks`, pastas de projeto, snap com override temporário (Shift),
     crossfade, ripple editing, time selection, markers (`Shift+M`), regions
     (`Shift+R`), faders e item properties (`F2`).
   - `TkTZLblecPM` — *FL Studio 20 Basics: The Playlist*. Playlist como
     arranjo, pattern clips × audio clips, slice tool, snap próprio, Alt para
     soltar o snap, markers de loop/punch, agrupamento de clipes.
   - `s5lnz1Sgc3s` — *New Playlist Settings FL Studio 21*. Fades manuais nos
     audio clips, gain matching, handles que grudam no grid com Alt, novas
     faixas de áudio/instrumento.
   - `CqDXXGPGpzA` — *How to Properly Export Multi-tracks*. Render de stems,
     consistência de nomes, headroom, pasta de export, por que a soma das
     faixas precisa manter o alinhamento.
2. **A prática dos dois programas**: posições em segundos (Reaper) contra
   ticks/patterns (FL), itens não destrutivos, cache de picos, mixer com
   ganho/pan por faixa, markers/regiões, export de mix e stems.
3. **O repositório `https://github.com/morluto/rea`**: é o **REA — Reverse
   Engineer Anything**, um kit de análise de binários/JavaScript/.NET. Não é
   o código do Reaper nem uma engine de áudio; por isso não entrou no
   caminho de áudio. O que ele inspirou foi o método: olhar a evidência
   (cabeçalhos, contagem de frames, comportamento de snap) antes de decidir.


As legendas automáticas foram baixadas sem o vídeo, para extrair o fluxo de
trabalho e não só a sinopse:

```sh
yt-dlp --skip-download --write-auto-subs --sub-langs "en.*" \
  --sub-format vtt -o "%(id)s.%(ext)s" \
  "https://www.youtube.com/watch?v=3AToV1uoqqY"
```

O FL Studio 20 está instalado nesta máquina; ele foi usado como referência de
comportamento, não como dependência.

## O que o Reaper e o FL ensinaram, aplicado

| ideia | onde aparece no techne |
| --- | --- |
| item/clip é uma janela no arquivo, nunca um corte destrutivo | `daw::session::Clip { source, start, offset, length, fade_in, fade_out, gain_db }` |
| cache de picos por arquivo | `daw::peaks` grava `*.tpk` em `.obsidian/techne/waveforms/` |
| snap com override | combo de snap + `Alt` durante o arrasto |
| fades nos handles | cantos superiores do clipe puxam fade in/out |
| slice tool | `S` divide o clipe no cursor; botão no inspetor |
| markers | marcadores da partitura (intro, verso, refrão…), `M` cria um |
| time selection / loop | loop da sessão, `L`, região sombreada |
| render de stems | exporta uma faixa por vez, com mute/solo respeitados |
| nomes de faixa estáveis | o importador usa nomes musicais (`bateria`, `808`, `violinos`…) e o export usa `NN nome.wav` |
| mixer com ganho/pan | `Track.db`, `Track.pan`, `master_db`; o render lê os mesmos valores |
| faders em dB | mixer, inspetor e cabeçalho |
| pico/RMS medidos | `Peaks` guarda pico e RMS; o inspetor mostra dBFS |

## A engine

```
core/src/daw/
  wav.rs       WAV, RF64, RIFX e AIFF/AIFC lidos pelo cabeçalho, sem ffmpeg
  meta.rs      fatos de MP3/FLAC/OGG/M4A/AAC/Opus via ffprobe
  peaks.rs     envelopes multirresolução + cache binário
  session.rs   sessão, faixas, clipes, tempo, marcadores, snap, undo-friendly
  midi.rs      SMF: mapa de tempo, compasso, marcadores e notas
  import.rs    pasta → sessão (escolhe o multitrack, lê a partitura/MIDI)
  render.rs    decode → estéreo no rate do projeto → mix → WAV
```

### Leitura "com perfeição"

- **WAV**: `RIFF`, `RF64` e `RIFX`; `WAVE_FORMAT_PCM`, `IEEE_FLOAT` e
  `WAVE_FORMAT_EXTENSIBLE`; 8/16/24/32/64 bits, inclusive 24 válidos em 32;
  `ds64`, `fact`, `cue `, `LIST/adtl` (marcadores), `LIST/INFO`, `bext`
  (time reference BWF), `smpl` (loop) e chunks ímpares com padding.
- **AIFF/AIFC**: `COMM` com taxa de 80 bits, `SSND`, `MARK`, PCM BE/LE
  (`sowt`) e float `fl32`/`fl64`.
- **Outros**: ffprobe para os fatos e ffmpeg para o PCM; o techne não tenta
  adivinhar bit depth de MP3.
- A contagem de frames é a do `data` (ou `ds64`/`fact`), não arredondada por
  duração. Nos stems do `beat2`, cada arquivo tem exatamente **5 582 769
  frames** a 48 kHz, 32-bit float, 2 canais: **116,3077 s**.
- A forma de onda vem dos samples reais (não de um pico de 8 kHz do ffmpeg)
  e é guardada em níveis de 32 frames para cima.

### A sessão

O `.taudio` novo carrega:

```json
{
  "format": "techne.audio/2",
  "name": "beat2",
  "sample_rate": 48000,
  "bpm": 130.0,
  "time_sig_num": 4, "time_sig_den": 4,
  "base": "stems",
  "tracks": [
    { "name": "bateria", "color": "#D98B5F", "db": 0.0, "pan": 0.0,
      "mute": false, "solo": false, "height": 62.0,
      "clips": [{ "source": "drums.wav", "start": 0.0, "offset": 0.0,
                   "length": 116.3077, "fade_in": 0.0, "fade_out": 0.0,
                   "gain_db": 0.0 }] }
  ],
  "markers": [{ "time": 0.0, "name": "intro", "kind": "section" }],
  "loop_start": 0.0, "loop_end": 116.3077, "loop_on": false,
  "master_db": 0.0
}
```

O `base` é relativo à pasta do `.taudio` (portanto a sessão pode ser movida
junto com `stems/`). As posições são segundos, não compassos: mexer no BPM
move a grade e o click, não o áudio gravado.

### O render

- Decodifica cada fonte no rate nativo e converte para o rate do projeto com
  interpolação Catmull-Rom; mono vira estéreo, 5.1 tem downmix conservador.
- Mixa por frame com `gain do clipe × fade × ganho da faixa × pan`, respeita
  mute/solo e soma o click quando ligado.
- O resultado é f32; a exportação pode ser 16-bit, 24-bit ou float 32.
- `export_stems` renderiza cada faixa sozinha, sem click, nomeada
  `NN nome.wav`.

### Limites conhecidos

- O player toca o mix renderizado (offline) em vez de um grafo de tempo real
  com plugins. Isso garante alinhamento e repetibilidade, mas uma edição
  durante a reprodução só aparecerá no próximo play.
- Ainda não há inserts/FX por faixa, automação, time-stretch ou ripple
  editing. O MIDI é lido para tempo, métrica e marcadores; não há instrumento
  interno para tocar as notas.
- A gravação continua sendo um take WAV; ela pode ser inserida na sessão,
  mas não há monitoração nem punch-in.

A compatibilidade de plugins (VST3, Audio Unit, faixa de instrumento MIDI, FL Studio e os nativos Fruity) está em [PLUGINS.md](PLUGINS.md).

## Como abrir o `beat2`

1. `cargo run -- /caminho/do/cofre --studio=audio`
2. **abrir pasta** → escolha `/Users/omena/Documents/Projeto Padrão/beat2`.
   O importador escolhe `stems/` (13 arquivos do mesmo tamanho), lê
   `score/full_score_exact.json` (130 BPM, 63 compassos, 6 seções) e cria 13
   faixas na ordem bateria → 808 → baixo → … → efeitos.
3. O `.taudio` pronto está em `beat2/beat2.taudio`; ele abre pelo botão
   **.taudio** e guarda o caminho relativo `stems`.

## Atalhos

| tecla | ação |
| --- | --- |
| `Espaço` | tocar / parar |
| `Esc` | voltar ao início |
| `S` | dividir o clipe selecionado no cursor |
| `Delete` | remover o clipe selecionado |
| `L` | ligar/desligar o loop |
| `M` | criar marcador no cursor |
| `F2` | abrir o inspetor do clipe |
| `Home` | ir ao início |
| `+` / `-` | zoom |
| `Cmd/Ctrl+S` | salvar a sessão |
| `Cmd/Ctrl+O` | abrir pasta como sessão |
| `Cmd/Ctrl+Z` | desfazer |
| `Cmd/Ctrl+Shift+Z` | refazer |
| `Cmd/Ctrl` + roda | zoom no ponteiro |
| `Shift` + roda | rolagem horizontal |
| `Alt` ao arrastar | soltar o snap |

## Verificação

- `cargo test -p techne_core daw::` — 19 testes: WAV float/24-bit, chunks e
  marcadores, AIFF 80-bit, cache de picos, snap, divisão, fade, MIDI, import
  de pasta e render frame-exato.
- Render de referência do `beat2`: 116,308 s, 13 clipes, pico −1,00 dBFS com
  normalização, RMS −17,38 dBFS (debug, ~2,5 s).
- O teste `o_clip_cai_no_frame_certo` põe um impulso na fonte e verifica que
  ele aparece exatamente em 1,000 s no mix.
