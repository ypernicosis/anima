//! Ponte fina com `native/webcanvas.m` (macOS): uma WKWebView por quadro
//! vivo/aquecido, filha da janela do eframe, no molde de
//! `src/work_video/native.rs`. Nenhum pixel atravessa a FFI: o Rust manda
//! retângulos, visibilidade e comandos; volta um snapshot JSON pequeno
//! (título, URL, estado, eventos pendentes) e, quando há miniatura nova, o
//! caminho de um PNG temporário que o Rust lê e apaga.
//!
//! Fora do macOS o backend é um no-op honesto: `available()` é falso e a
//! interface mostra o fallback (título/URL/miniatura + abrir fora).

use serde::Deserialize;

/// O que o lado nativo reporta de um quadro, uma vez por quadro desenhado
/// (só quando `has_event` ou a cada ~500 ms para título/URL).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    /// Erro de navegação legível, vazio quando está tudo bem.
    pub error: String,
    /// URLs que pediram quadro filho (Cmd+clique, `target=_blank`,
    /// `window.open`): o Rust decide onde o filho nasce.
    pub forks: Vec<String>,
    /// URLs bloqueadas pela política (esquema, download, permissão):
    /// a interface avisa uma vez, sem modal.
    pub blocked: Vec<String>,
    /// PNG temporário de miniatura recém-capturada, se houver.
    pub thumbnail: String,
    /// O processo de conteúdo morreu: a view está branca até recarregar.
    pub crashed: bool,
    /// O usuário pediu para sair do modo foco pelo monitor de `Esc`.
    pub exit_focus: bool,
}

/// Onde e como a view nativa fica neste quadro.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)] // campos lidos só pelo backend macOS
pub struct Placement {
    /// Retângulo do corpo do quadro, em pontos egui (coordenadas da tela).
    pub rect: eframe::egui::Rect,
    /// Área visível do canvas: o clip que recorta a view.
    pub clip: eframe::egui::Rect,
    pub visible: bool,
    /// Interativa só no modo foco; fora dele o ponteiro atravessa.
    pub interactive: bool,
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{Placement, Snapshot};
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::marker::PhantomData;
    use std::rc::Rc;

    extern "C" {
        fn ateliet_webcanvas_create() -> *mut c_void;
        fn ateliet_webcanvas_load(handle: *mut c_void, url: *const c_char);
        fn ateliet_webcanvas_command(handle: *mut c_void, command: i32);
        fn ateliet_webcanvas_place(
            handle: *mut c_void,
            view: *mut c_void,
            sw: f64,
            sh: f64,
            x: f64,
            y: f64,
            w: f64,
            h: f64,
            cx: f64,
            cy: f64,
            cw: f64,
            ch: f64,
            visible: bool,
            interactive: bool,
        );
        fn ateliet_webcanvas_snapshot_request(handle: *mut c_void);
        fn ateliet_webcanvas_has_event(handle: *mut c_void) -> bool;
        fn ateliet_webcanvas_snapshot(handle: *mut c_void) -> *mut c_char;
        fn ateliet_webcanvas_free_string(value: *mut c_char);
        fn ateliet_webcanvas_destroy(handle: *mut c_void);
    }

    // comandos (espelham o enum em native/webcanvas.m)
    pub const CMD_BACK: i32 = 1;
    pub const CMD_FORWARD: i32 = 2;
    pub const CMD_RELOAD: i32 = 3;
    #[allow(dead_code)]
    pub const CMD_STOP: i32 = 4;

    pub struct Backend {
        handle: std::ptr::NonNull<c_void>,
        // AppKit é !Send/!Sync, inclusive o destrutor.
        _main_thread: PhantomData<Rc<()>>,
    }

    impl Backend {
        pub fn available() -> bool {
            // AppKit/WKWebView exige a thread principal com uma NSApplication;
            // os testes de UI rodam em threads de teste, sem janela.
            !cfg!(test)
        }

        pub fn new() -> Result<Self, String> {
            if cfg!(test) {
                return Err("página viva não sobe em teste headless".into());
            }
            // SAFETY: criado só de App::update, na thread principal do
            // AppKit; create devolve um controlador retido, nosso.
            let handle = std::ptr::NonNull::new(unsafe { ateliet_webcanvas_create() })
                .ok_or("não foi possível criar a página viva")?;
            Ok(Self {
                handle,
                _main_thread: PhantomData,
            })
        }

        pub fn load(&mut self, url: &str) {
            if let Ok(url) = CString::new(url) {
                // SAFETY: controlador vivo; o nativo copia a string.
                unsafe { ateliet_webcanvas_load(self.handle.as_ptr(), url.as_ptr()) };
            }
        }

        pub fn command(&mut self, command: i32) {
            // SAFETY: controlador vivo, thread principal.
            unsafe { ateliet_webcanvas_command(self.handle.as_ptr(), command) };
        }

        /// Pede uma miniatura assíncrona; ela chega num snapshot seguinte
        /// como caminho de PNG temporário. Nunca chamar no meio do gesto.
        pub fn request_thumbnail(&mut self) {
            unsafe { ateliet_webcanvas_snapshot_request(self.handle.as_ptr()) };
        }

        pub fn has_event(&self) -> bool {
            unsafe { ateliet_webcanvas_has_event(self.handle.as_ptr()) }
        }

        pub fn snapshot(&self) -> Option<Snapshot> {
            // SAFETY: o buffer é nulo ou uma string JSON UTF-8 do malloc,
            // liberada sempre pelo alocador correspondente.
            unsafe {
                let value = ateliet_webcanvas_snapshot(self.handle.as_ptr());
                if value.is_null() {
                    return None;
                }
                let result = serde_json::from_slice(CStr::from_ptr(value).to_bytes()).ok();
                ateliet_webcanvas_free_string(value);
                result
            }
        }

        /// Posiciona a view depois de desenhar painéis e diálogos, como o
        /// vídeo: `screen` é o retângulo de conteúdo da janela em pontos
        /// egui; o nativo converte para as coordenadas da NSView do eframe.
        pub fn place(&mut self, frame: &eframe::Frame, screen: eframe::egui::Rect, at: Placement) {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let Ok(window) = frame.window_handle() else {
                return;
            };
            let RawWindowHandle::AppKit(handle) = window.as_raw() else {
                return;
            };
            let (r, c) = (at.rect, at.clip);
            // SAFETY: o eframe empresta a NSView viva na thread principal
            // durante a chamada; o nativo guarda referência fraca.
            unsafe {
                ateliet_webcanvas_place(
                    self.handle.as_ptr(),
                    handle.ns_view.as_ptr(),
                    screen.width() as f64,
                    screen.height() as f64,
                    (r.min.x - screen.min.x) as f64,
                    (r.min.y - screen.min.y) as f64,
                    r.width() as f64,
                    r.height() as f64,
                    (c.min.x - screen.min.x) as f64,
                    (c.min.y - screen.min.y) as f64,
                    c.width() as f64,
                    c.height() as f64,
                    at.visible,
                    at.interactive,
                )
            };
        }

        pub fn hide(&mut self, frame: &eframe::Frame, screen: eframe::egui::Rect) {
            self.place(
                frame,
                screen,
                Placement {
                    rect: eframe::egui::Rect::from_min_size(screen.min, eframe::egui::Vec2::ZERO),
                    clip: screen,
                    visible: false,
                    interactive: false,
                },
            );
        }
    }

    impl Drop for Backend {
        fn drop(&mut self) {
            // SAFETY: consome exatamente a referência retida do create.
            unsafe { ateliet_webcanvas_destroy(self.handle.as_ptr()) };
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::{Placement, Snapshot};

    pub const CMD_BACK: i32 = 1;
    pub const CMD_FORWARD: i32 = 2;
    pub const CMD_RELOAD: i32 = 3;
    #[allow(dead_code)]
    pub const CMD_STOP: i32 = 4;

    pub struct Backend;

    impl Backend {
        pub fn available() -> bool {
            false
        }
        pub fn new() -> Result<Self, String> {
            Err("página viva só no macOS; neste sistema o quadro abre no navegador".into())
        }
        pub fn load(&mut self, _: &str) {}
        pub fn command(&mut self, _: i32) {}
        pub fn request_thumbnail(&mut self) {}
        pub fn has_event(&self) -> bool {
            false
        }
        pub fn snapshot(&self) -> Option<Snapshot> {
            None
        }
        pub fn place(&mut self, _: &eframe::Frame, _: eframe::egui::Rect, _: Placement) {}
        pub fn hide(&mut self, _: &eframe::Frame, _: eframe::egui::Rect) {}
    }
}

#[allow(unused_imports)]
pub use platform::CMD_STOP;
pub use platform::{Backend, CMD_BACK, CMD_FORWARD, CMD_RELOAD};
