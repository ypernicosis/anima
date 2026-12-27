use std::path::Path;
use std::process::Command;

fn main() {
    // The self-updater (src/update.rs) compares the commit this binary was
    // built from with the upstream branch of the same checkout, and rebuilds
    // with the same features.
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&dir).to_path_buf();
    let commit = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=ATELIET_GIT_COMMIT={commit}");
    println!("cargo:rustc-env=ATELIET_SOURCE_DIR={}", root.display());
    let features: Vec<String> = ["audio"]
        .iter()
        .filter(|f| std::env::var_os(format!("CARGO_FEATURE_{}", f.to_uppercase().replace('-', "_"))).is_some())
        .map(|f| f.to_string())
        .collect();
    println!("cargo:rustc-env=ATELIET_FEATURES={}", features.join(","));
    for p in [".git/HEAD", ".git/refs/heads", ".git/packed-refs"] {
        if root.join(p).exists() {
            println!("cargo:rerun-if-changed={}", root.join(p).display());
        }
    }
    link_clang_rt();
    build_work_video();
    windows_resources();
}

/// Icon, product name and the DPI/long-path manifest inside `ateliet.exe`.
/// The resource compiler ships with the MSVC Build Tools used to build the
/// app on Windows.
fn windows_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=packaging/ateliet.manifest");
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icons/icon.ico");
        res.set_manifest_file("packaging/ateliet.manifest");
        res.set("FileDescription", "Ateliet");
        res.set("ProductName", "Ateliet");
        res.set("OriginalFilename", "ateliet.exe");
        // Explorer shows the same version as the package.
        let v: Vec<u64> = env!("CARGO_PKG_VERSION").split('.').map(|p| p.parse().unwrap_or(0)).collect();
        let version = (v.first().copied().unwrap_or(0) << 48) | (v.get(1).copied().unwrap_or(0) << 32) | (v.get(2).copied().unwrap_or(0) << 16);
        res.set_version_info(winres::VersionInfo::FILEVERSION, version);
        res.set_version_info(winres::VersionInfo::PRODUCTVERSION, version);
        res.set_version_info(winres::VersionInfo::FILETYPE, 1);
        res.set_version_info(winres::VersionInfo::FILEOS, 0x40004);
        // The app is still valid without the icon; do not turn a missing
        // resource compiler into a failed build on a machine that has the
        // linker only.
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not compile the Windows resources: {e}");
        }
    }
    #[cfg(not(windows))]
    println!("cargo:warning=the Windows icon and manifest are embedded only when building on Windows");
}

fn build_work_video() {
    // The work-session player, the players embedded in notes and the video
    // wallpapers.
    const SOURCES: [&str; 4] = ["native/work_video.m", "native/inline_video.m", "native/wallpaper_video.m", "native/webcanvas.m"];
    for source in SOURCES {
        println!("cargo:rerun-if-changed={source}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") { return; }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let archive = out.join("libateliet_work_video.a");
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64", Ok("x86_64") => "x86_64", _ => panic!("unsupported macOS architecture"),
    };
    let mut objects = Vec::new();
    for source in SOURCES {
        let stem = std::path::Path::new(source).file_stem().unwrap().to_string_lossy().to_string();
        let object = out.join(format!("{stem}.o"));
        let status = Command::new("xcrun").args(["clang", "-arch", arch, "-fobjc-arc", "-Wall", "-Wextra", "-Wno-unused-parameter", "-mmacosx-version-min=13.4", "-c", source, "-o"]).arg(&object).status().expect("Xcode Command Line Tools are required for the macOS video player");
        assert!(status.success(), "could not compile the macOS video player");
        objects.push(object);
    }
    let status = Command::new("xcrun").args(["ar", "crs"]).arg(&archive).args(&objects).status().expect("could not run ar");
    assert!(status.success(), "could not archive the macOS video player");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ateliet_work_video");
    for framework in ["AppKit", "AVKit", "AVFoundation", "WebKit", "CoreMedia", "CoreVideo", "Accelerate", "QuartzCore", "ImageIO", "UniformTypeIdentifiers"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}

// The prebuilt ONNX Runtime objects (CoreML provider) use `@available`, which
// compiles to calls to `__isPlatformVersionAtLeast` from clang's compiler-rt.
// rustc links with `-nodefaultlibs`, so that runtime is never pulled in and
// the link fails with an undefined symbol. Passing the archive as the last
// link argument fills only what is still missing.
fn link_clang_rt() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") || std::env::var_os("CARGO_FEATURE_VISION").is_none() {
        return;
    }
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let Some(dir) = Command::new(cc)
        .arg("-print-resource-dir")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    else {
        println!("cargo:warning=clang resource dir not found; compiler-rt not linked");
        return;
    };
    let lib = Path::new(&dir).join("lib/darwin/libclang_rt.osx.a");
    if lib.exists() {
        println!("cargo:rustc-link-arg={}", lib.display());
    } else {
        println!("cargo:warning={} not found; compiler-rt not linked", lib.display());
    }
}
