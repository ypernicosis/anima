# anima no Linux

A suíte inteira roda no Linux: lançador (`anima`), os dois modos (`ateliet`,
`techne`) e o `anima-clean`. X11 e Wayland são suportados pelo eframe/winit;
o render é wgpu (Vulkan ou GLES via Mesa).

## instalar

Do tarball gerado pelo bundle (ou baixado de um artefato de CI):

```sh
tar -xzf anima-0.1.0-linux-x86_64.tar.gz
cd anima-0.1.0-linux-x86_64
sh install.sh            # instala em ~/.local (PREFIX=/outro/lugar muda)
~/.local/bin/anima
```

Do código-fonte:

```sh
sh scripts/bundle-linux.sh --install   # compila os três workspaces e instala
make bundle-linux                      # só o tarball em dist/
make install-linux                     # tarball + instalação em ~/.local
```

O instalador coloca `anima`, `ateliet`, `techne` e `anima-clean` em
`$PREFIX/bin`, as entradas de menu em `$PREFIX/share/applications`
(`anima.desktop`, `ateliet.desktop`, `techne.desktop`, com `Exec=` absoluto)
e os ícones em `$PREFIX/share/icons/hicolor`. Se `~/.local/bin` não estiver
no `PATH`, abra pelo menu ou pelo caminho completo. Os três binários ficam
lado a lado de propósito: o lançador encontra os modos primeiro ao lado de si
mesmo, depois em `~/.local/bin`, depois no `PATH`
(`ANIMA_ATELIET`/`ANIMA_TECHNE` forçam um binário específico).

## dependências

Build (Debian/Ubuntu):

```sh
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev \
  libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev \
  libxkbcommon-x11-dev libssl-dev
# mais o Rust estável (rustup) — rust-version mínima: 1.85
```

Runtime: `libasound2` (áudio do rodio), `libxkbcommon0`, `libwayland-client0`,
`libx11-6`, `libegl1`/`libgl1`, `libvulkan1` + driver Vulkan da Mesa
(`mesa-vulkan-drivers`) ou GLES. Para o seletor de arquivos/pastas dos modos
(rfd via portal): `xdg-desktop-portal` + um backend
(`xdg-desktop-portal-gtk`, `-gnome` ou `-kde`). O seletor de vault do
lançador usa `zenity` (GNOME) ou `kdialog` (KDE) quando presentes; sem eles,
digite/cole o caminho ou use `anima --vault <pasta>`. "Revelar no gerenciador
de arquivos" usa o D-Bus `org.freedesktop.FileManager1` e cai para `xdg-open`
na pasta pai.

## caminhos (XDG)

| o quê | onde |
| --- | --- |
| config do lançador | `~/.config/anima/config.json` (`$XDG_CONFIG_HOME`) |
| pasta de atualização assinada | `~/.config/anima/update` (ou `$ANIMA_UPDATE_DIR`) |
| config/cache/dados dos modos | `~/.config`, `~/.cache`, `~/.local/share` (via `dirs`) |
| logs e lock do anima-clean | `~/.local/state/anima/` (`$XDG_STATE_HOME`) |
| pausa do anima-clean --targets | `~/.config/anima/clean-targets.hold` |

Nada é criado em `~/Library` no Linux.

## anima-clean com systemd

```sh
sh tools/cleanup/install-linux.sh          # dry-run de conferência + timers
sh tools/cleanup/install-linux.sh --dry-run
systemctl --user list-timers 'anima-clean*'
sh tools/cleanup/uninstall-linux.sh        # desliga os timers
```

Três timers de usuário equivalentes aos LaunchAgents do macOS: disco a cada
1 h (só age com ≤ 2 GB livres), `--dev` a cada 15 min, `--targets` a cada
5 min. No Linux o scan usa o layout XDG: caches antigos de `~/.cache`, logs
antigos só de `~/.local/state/anima` (o estado de outros apps não é tocado),
incrementais/targets em `Documents`, `Developer`, `Projects`, `projects` e
`dev`. DerivedData e CrashReporter são macOS-only e são pulados. Sem systemd,
o instalador imprime as linhas de crontab equivalentes. Os timers rodam com a
sessão do usuário; sem `loginctl enable-linger` eles não rodam deslogado —
isso é deliberado.

## atualizações

O fluxo assinado é o mesmo do macOS (manifesto + Ed25519 via `ssh-keygen -Y
verify` + sha256 do artefato; sem assinatura válida nada roda). Depois de
puxar e compilar, o passo final no Linux é
`scripts/bundle-linux.sh --install`, que reinstala a suíte em `~/.local`
(`PREFIX` sobrescreve).

## limites honestos de paridade

- **Vídeo embutido e webcanvas vivo são macOS-only** (AVFoundation/WKWebView
  do sistema). No Linux a UI oferece "abrir fora" no player/navegador padrão;
  o mapa do webcanvas (quadros, trilhas, zonas, busca, persistência) funciona,
  mas a página não navega dentro do quadro.
- O binário do tarball é compilado na glibc da máquina de build (Ubuntu
  24.04 = glibc 2.39); distros com glibc mais antiga podem não executá-lo.
  Nesse caso compile do código-fonte. `ldd ~/.local/bin/anima` mostra o que
  falta.
- Áudio depende de ALSA/PipeWire presente; sem dispositivo, os modos abrem e
  o áudio fica mudo em vez de derrubar o app.

## Vision/CLIP no bundle Linux

O bundle Linux padrão compila `techne` com `--no-default-features --features audio`.
`vision`/CLIP não é incluído: `ort-bundled` baixa binários do CDN `cdn.pyke.io`
(403 nesta VM) e `vision-dynamic` exige ONNX Runtime do sistema em runtime.
Portanto, no Linux, visão/CLIP está ausente/desabilitada; não há paridade com macOS.
Para habilitar localmente, instale ONNX Runtime compatível, exporte
`ORT_DYLIB_PATH=/caminho/libonnxruntime.so`, compile
`cargo build --release --locked -p techne --no-default-features --features audio,vision-dynamic`
e valide em runtime. Não distribua esse build como padrão sem esse teste.

## Techne, kelvin e memória para compilar

O motor `kelvin` (dependência incondicional do techne) tem pico de ~5,9 GiB
de RSS no rustc. Numa máquina limitada a ~6 GiB sem swap, `cargo test/build
-p techne` falha por OOM mesmo com `opt-level` 0/1/3, `jobs=1` e `debug=0`
(verificado). Compilar o techne pede >=8 GiB livres, ideal 16 GiB ou swap —
o job `bundle-linux` do CI (ubuntu-24.04) é o caminho suportado para gerar o
tarball completo. Localmente, `cargo check -p techne --no-default-features
--features audio` prova tipos/features sem o codegen completo.
