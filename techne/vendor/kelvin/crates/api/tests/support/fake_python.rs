use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::exit;

fn log_path() -> PathBuf {
    std::env::current_exe().expect("the executable has a path").with_extension("log")
}

fn log(line: &str) {
    let mut file = OpenOptions::new().create(true).append(true).open(log_path()).expect("the log opens");
    writeln!(file, "{line}").expect("the log is written");
}

fn make_environment(directory: &Path) {
    let executable = std::env::current_exe().expect("the executable has a path");
    let python = if cfg!(windows) { directory.join("Scripts").join("pythonw.exe") } else { directory.join("bin").join("python") };
    fs::create_dir_all(python.parent().expect("the python has a folder")).expect("the folder is created");
    fs::copy(&executable, &python).expect("the executable is copied");
    let home = executable.parent().expect("the executable has a folder").display();
    fs::write(directory.join("pyvenv.cfg"), format!("home = {home}\ninclude-system-site-packages = true\nexecutable = {}\ncommand = fake\n", executable.display())).expect("the config is written");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    log(&args.join(" "));
    if std::env::var_os("KELVIN_OFFLINE").is_some_and(|value| value == "1") {
        fs::write(log_path().with_extension("offline"), "").expect("the marker is written");
    }
    if let Some(socket) = std::env::var_os("KICAD_API_SOCKET") {
        log(&format!("socket {}", socket.to_string_lossy()));
    }
    if let Some(environment) = std::env::var_os("VIRTUAL_ENV") {
        log(&format!("virtual {}", environment.to_string_lossy()));
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["-m", "venv", "--system-site-packages", directory] => make_environment(Path::new(directory)),
        ["-m", "pip", "install", .., "-r", requirements] => {
            if fs::read_to_string(requirements).is_ok_and(|text| text.contains("fail")) {
                eprintln!("ERROR: no matching distribution");
                exit(1);
            }
            let once = Path::new(requirements).with_file_name("slow.once");
            if once.is_file() {
                let _ = fs::remove_file(&once);
                std::thread::sleep(std::time::Duration::from_secs(120));
            }
        }
        [entrypoint] if Path::new(entrypoint).is_file() => {
            let text = fs::read_to_string(entrypoint).unwrap_or_default();
            if text.contains("flood") {
                let block = vec![b'x'; 8192];
                let mut stderr = std::io::stderr().lock();
                let started = std::time::Instant::now();
                let mut written = 0usize;
                while written < 2 * 1024 * 1024 {
                    match stderr.write(&block) {
                        Ok(count) => written += count,
                        Err(_) if started.elapsed() < std::time::Duration::from_secs(15) => std::thread::sleep(std::time::Duration::from_millis(1)),
                        Err(_) => return,
                    }
                }
                let mut stdout = std::io::stdout().lock();
                let started = std::time::Instant::now();
                let mut written = 0usize;
                while written < 2 * 1024 * 1024 {
                    match stdout.write(&block) {
                        Ok(count) => written += count,
                        Err(_) if started.elapsed() < std::time::Duration::from_secs(15) => std::thread::sleep(std::time::Duration::from_millis(1)),
                        Err(_) => return,
                    }
                }
                return;
            }
            if text.contains("sleep") {
                let child = std::process::Command::new(std::env::current_exe().expect("the executable has a path")).arg("__sleep_child__").spawn().expect("the child starts");
                let folder = Path::new(entrypoint).parent().expect("the entrypoint has a folder");
                fs::write(folder.join("parent.pid"), std::process::id().to_string()).expect("the parent pid is written");
                fs::write(folder.join("child.pid"), child.id().to_string()).expect("the child pid is written");
                std::thread::sleep(std::time::Duration::from_secs(3600));
                return;
            }
            eprintln!("py-oops");
            exit(4);
        }
        ["__sleep_child__"] => {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
        _ => {}
    }
}
