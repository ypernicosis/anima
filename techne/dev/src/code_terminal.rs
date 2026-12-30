//! Integrated terminal for the code mode.
//!
//! Runs one shell command at a time in the project directory, reads stdout and
//! stderr on separate threads as the bytes arrive, keeps a history for the
//! input field and can kill the whole process group when the user presses
//! parar. Nothing here needs a pty; the commands are the ones a dev studio
//! runs (`cargo test`, `godot --headless`, `ls`…).

use techne_gui::theme::Palette;
use eframe::egui::{self, RichText};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermEvent {
    Chunk { stderr: bool, text: String },
    Exited(Option<i32>),
}

struct Running {
    rx: Receiver<TermEvent>,
    slot: Arc<Mutex<Option<Child>>>,
    pid: Option<u32>,
    pub command: String,
}

#[cfg(unix)]
fn kill_tree(pid: Option<u32>, child: &mut Child) {
    if let Some(pid) = pid {
        // The shell runs in its own process group (process_group(0)), so the
        // negative pid reaches the shell and everything it spawned.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

#[cfg(not(unix))]
fn kill_tree(_pid: Option<u32>, child: &mut Child) {
    let _ = child.kill();
}

fn shell_command(command: &str) -> Command {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    c
}

pub struct Terminal {
    pub open: bool,
    pub input: String,
    pub output: String,
    pub history: Vec<String>,
    history_at: Option<usize>,
    draft: String,
    running: Option<Running>,
    pub cwd: PathBuf,
    /// Exit status of the last finished command (`Some(None)` = killed/signal).
    pub last_exit: Option<Option<i32>>,
    pub last_command: Option<String>,
    pub stderr_seen: bool,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            open: false,
            input: String::new(),
            output: String::new(),
            history: Vec::new(),
            history_at: None,
            draft: String::new(),
            running: None,
            cwd: PathBuf::new(),
            last_exit: None,
            last_command: None,
            stderr_seen: false,
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Terminal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn running_command(&self) -> Option<&str> {
        self.running.as_ref().map(|r| r.command.as_str())
    }

    pub fn clear(&mut self) {
        self.output.clear();
        self.stderr_seen = false;
        self.last_exit = None;
    }

    fn remember(&mut self, command: &str) {
        if self.history.last().map(String::as_str) != Some(command) {
            self.history.push(command.to_string());
        }
        self.history_at = None;
        self.draft.clear();
    }

    pub fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        match self.history_at {
            None => {
                self.draft = self.input.clone();
                self.history_at = Some(self.history.len() - 1);
            }
            Some(i) if i > 0 => self.history_at = Some(i - 1),
            Some(_) => {}
        }
        if let Some(i) = self.history_at {
            self.input = self.history[i].clone();
        }
    }

    pub fn history_next(&mut self) {
        let Some(i) = self.history_at else {
            return;
        };
        if i + 1 < self.history.len() {
            self.history_at = Some(i + 1);
            self.input = self.history[i + 1].clone();
        } else {
            self.history_at = None;
            self.input = std::mem::take(&mut self.draft);
        }
    }

    /// Runs `command` in `dir`. Returns false for an empty command or a spawn
    /// failure (the failure text goes to the terminal output).
    pub fn run(&mut self, dir: &Path, command: &str) -> bool {
        let command = command.trim().to_string();
        if command.is_empty() {
            return false;
        }
        if self.running.is_some() {
            self.stop();
        }
        self.cwd = dir.to_path_buf();
        self.remember(&command);
        self.last_exit = None;
        self.last_command = Some(command.clone());
        if !self.output.is_empty() && !self.output.ends_with('\n') {
            self.output.push('\n');
        }
        self.output.push_str(&format!("$ {command}\n"));

        let mut cmd = shell_command(&command);
        cmd.current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.output
                    .push_str(&format!("não consegui executar: {e}\n"));
                self.last_exit = Some(None);
                return false;
            }
        };
        let pid = Some(child.id());
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(Some(child)));
        let (tx, rx) = mpsc::channel::<TermEvent>();

        let mut readers = Vec::new();
        if let Some(out) = stdout {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                pump(out, false, tx);
            }));
        }
        if let Some(err) = stderr {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                pump(err, true, tx);
            }));
        }
        let worker_slot = slot.clone();
        std::thread::spawn(move || {
            for r in readers {
                let _ = r.join();
            }
            let child = worker_slot.lock().ok().and_then(|mut s| s.take());
            let code = match child {
                Some(mut c) => c.wait().ok().and_then(|s| s.code()),
                None => None,
            };
            let _ = tx.send(TermEvent::Exited(code));
        });

        self.running = Some(Running {
            rx,
            slot,
            pid,
            command,
        });
        true
    }

    /// Kills the running command's process group. The exit event will arrive
    /// on the next `poll`.
    pub fn stop(&mut self) {
        let Some(run) = &self.running else {
            return;
        };
        let pid = run.pid;
        let taken = run.slot.lock().ok().and_then(|mut s| s.take());
        if let Some(mut child) = taken {
            kill_tree(pid, &mut child);
            let _ = child.wait();
        }
    }

    /// Drains pending output. Returns true while a command is still running.
    pub fn poll(&mut self) -> bool {
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(run) = &self.running {
            loop {
                match run.rx.try_recv() {
                    Ok(ev) => events.push(ev),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        let mut finished = false;
        for ev in events {
            match ev {
                TermEvent::Chunk { stderr, text } => {
                    if stderr && !text.is_empty() {
                        self.stderr_seen = true;
                    }
                    self.output.push_str(&text);
                }
                TermEvent::Exited(code) => {
                    self.output.push_str(&format!(
                        "\n— fim ({}) —\n",
                        code.map(|c| c.to_string())
                            .unwrap_or_else(|| "parado".into())
                    ));
                    self.last_exit = Some(code);
                    finished = true;
                }
            }
        }
        if finished || disconnected {
            self.running = None;
        }
        self.running.is_some()
    }

    /// Draws the terminal panel: title/controls, the live output and the
    /// command input with history on ↑/↓.
    pub fn ui(&mut self, ui: &mut egui::Ui, dir: &Path, p: Palette) {
        let _ = self.poll();
        ui.add_space(4.0);
        techne_gui::kit::hairline(ui, p);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("terminal")
                    .font(techne_gui::kit::medium(10.5))
                    .color(p.text),
            );
            let base = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| dir.display().to_string());
            ui.label(RichText::new(base).size(9.5).color(p.faint));
            if let Some(cmd) = self.running_command() {
                ui.label(
                    RichText::new(format!("· rodando {cmd}"))
                        .size(9.5)
                        .color(p.accent_strong),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.is_running() {
                    if techne_gui::kit::quiet(ui, Some(techne_gui::icons::SQUARE), "parar", p).clicked() {
                        self.stop();
                    }
                }
                if techne_gui::kit::quiet(ui, Some(techne_gui::icons::TRASH_2), "limpar", p).clicked() {
                    self.clear();
                }
                if techne_gui::kit::quiet(ui, None, "fechar", p).clicked() {
                    self.open = false;
                }
            });
        });
        if !self.output.is_empty() {
            egui::ScrollArea::both()
                .id_salt("dev-code-terminal-out")
                .stick_to_bottom(true)
                .max_height(110.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&self.output)
                                .monospace()
                                .size(10.0)
                                .color(p.muted),
                        )
                        .selectable(true),
                    );
                });
        }
        self.prompt(ui, dir, p);
    }

    /// Output + prompt filling the available height. Used inside the IDE
    /// bottom panel, which already draws its own tab header and controls.
    pub fn body(&mut self, ui: &mut egui::Ui, dir: &Path, p: Palette) {
        let _ = self.poll();
        let input_h = 34.0;
        let out_h = (ui.available_height() - input_h).max(20.0);
        if self.output.is_empty() {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), out_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("terminal vazio — digite um comando abaixo")
                            .size(10.0)
                            .color(p.faint),
                    );
                },
            );
        } else {
            egui::ScrollArea::both()
                .id_salt("dev-code-terminal-out")
                .stick_to_bottom(true)
                .max_height(out_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&self.output)
                                .monospace()
                                .size(10.5)
                                .color(p.muted),
                        )
                        .selectable(true),
                    );
                });
        }
        self.prompt(ui, dir, p);
    }

    fn prompt(&mut self, ui: &mut egui::Ui, dir: &Path, p: Palette) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("$")
                    .monospace()
                    .size(11.0)
                    .color(p.accent_strong),
            );
            let w = (ui.available_width() - 4.0).max(60.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .hint_text("comando no diretório do projeto")
                    .desired_width(w)
                    .font(egui::TextStyle::Monospace),
            );
            let focused = r.has_focus();
            let (enter, up, down) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::ArrowDown),
                )
            });
            if focused && up {
                self.history_prev();
            } else if focused && down {
                self.history_next();
            } else if focused && enter && !self.input.trim().is_empty() {
                let cmd = std::mem::take(&mut self.input);
                self.run(dir, &cmd);
            }
        });
    }
}

fn pump<R: Read>(mut source: R, stderr: bool, tx: mpsc::Sender<TermEvent>) {
    let mut buf = [0u8; 4096];
    loop {
        match source.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                if tx.send(TermEvent::Chunk { stderr, text }).is_err() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for(t: &mut Terminal, needle: &str, secs: u64) -> bool {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            t.poll();
            if t.output.contains(needle) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }

    fn wait_done(t: &mut Terminal, secs: u64) -> bool {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            t.poll();
            if !t.is_running() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }

    #[test]
    fn roda_comando_real_no_diretorio_temporario() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Terminal::new();
        assert!(!t.run(d.path(), "   "), "comando vazio não roda");
        assert!(t.history.is_empty());
        assert!(t.run(d.path(), "printf 'ola-techne\\n'"));
        assert!(t.is_running());
        assert!(wait_done(&mut t, 5), "comando deveria terminar");
        assert!(t.output.contains("ola-techne"), "{}", t.output);
        assert!(t.output.contains("— fim (0) —"), "{}", t.output);
        assert_eq!(t.last_exit, Some(Some(0)));
        assert_eq!(t.last_command.as_deref(), Some("printf 'ola-techne\\n'"));
        assert_eq!(t.history, vec!["printf 'ola-techne\\n'".to_string()]);
        assert_eq!(t.cwd, d.path());
        assert!(!t.is_running());
    }

    #[test]
    fn captura_stderr_e_roda_no_cwd_certo() {
        let d = tempfile::tempdir().unwrap();
        let canon = std::fs::canonicalize(d.path()).unwrap();
        let mut t = Terminal::new();
        assert!(t.run(
            d.path(),
            "pwd; printf 'erro-fatal\\n' >&2; printf 'normal\\n'"
        ));
        assert!(wait_done(&mut t, 5), "{}", t.output);
        assert!(t.output.contains("erro-fatal"), "{}", t.output);
        assert!(t.output.contains("normal"), "{}", t.output);
        assert!(t.stderr_seen);
        let dir_text = canon.to_string_lossy();
        assert!(
            t.output.contains(dir_text.as_ref())
                || t.output.contains(d.path().to_string_lossy().as_ref()),
            "pwd deveria aparecer: {}",
            t.output
        );
        assert_eq!(t.last_exit, Some(Some(0)));
    }

    #[test]
    fn a_saida_chega_em_tempo_real() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Terminal::new();
        assert!(t.run(
            d.path(),
            "printf '%s\\n' alfa; sleep 0.7; printf '%s\\n' beta"
        ));
        // A linha "$ comando" também contém as palavras; a saída de verdade é
        // a linha própria depois do comando.
        assert!(wait_for(&mut t, "\nalfa\n", 3), "{}", t.output);
        assert!(t.is_running(), "ainda deveria estar rodando");
        assert!(
            !t.output.contains("\nbeta\n"),
            "o segundo pedaço só chega depois do sleep: {}",
            t.output
        );
        assert!(wait_for(&mut t, "\nbeta\n", 5), "{}", t.output);
        assert!(wait_done(&mut t, 5));
        assert_eq!(t.last_exit, Some(Some(0)));
    }

    #[test]
    fn parar_mata_o_processo_e_seus_filhos() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Terminal::new();
        assert!(t.run(d.path(), "printf 'inicio\\n'; sleep 20"));
        assert!(wait_for(&mut t, "inicio", 3), "{}", t.output);
        assert!(t.is_running());
        let t0 = Instant::now();
        t.stop();
        assert!(
            wait_done(&mut t, 4),
            "parar deveria encerrar rápido: {}",
            t.output
        );
        assert!(t0.elapsed() < Duration::from_secs(4));
        assert!(!t.is_running());
        assert_eq!(t.last_exit, Some(None));
        assert!(t.output.contains("— fim (parado) —"), "{}", t.output);
    }

    #[test]
    fn falha_de_comando_nao_trava() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Terminal::new();
        assert!(t.run(d.path(), "comando-que-nao-existe-xyz"));
        assert!(wait_done(&mut t, 5), "{}", t.output);
        assert_eq!(t.last_exit, Some(Some(127)), "{}", t.output);
    }

    #[test]
    fn historico_sobe_e_desce_e_guarda_o_rascunho() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Terminal::new();
        assert!(t.run(d.path(), "echo um"));
        assert!(wait_done(&mut t, 5));
        assert!(t.run(d.path(), "echo dois"));
        assert!(wait_done(&mut t, 5));
        assert!(t.run(d.path(), "echo dois"));
        assert!(wait_done(&mut t, 5));
        assert_eq!(
            t.history,
            vec!["echo um".to_string(), "echo dois".to_string()]
        );

        t.input = "rascunho".into();
        t.history_prev();
        assert_eq!(t.input, "echo dois");
        t.history_prev();
        assert_eq!(t.input, "echo um");
        t.history_prev();
        assert_eq!(t.input, "echo um", "no começo o histórico para");
        t.history_next();
        assert_eq!(t.input, "echo dois");
        t.history_next();
        assert_eq!(t.input, "rascunho", "volta para o que estava digitando");
        t.history_next();
        assert_eq!(t.input, "rascunho");

        t.clear();
        assert!(t.output.is_empty());
        assert!(!t.stderr_seen);
    }
}
