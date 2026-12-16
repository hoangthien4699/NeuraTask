use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().unwrap() != "iOS" {
                sources(&path, out)
            }
        } else if path.extension().is_some_and(|s| s == "swift") {
            out.push(path)
        }
    }
}
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/NeuraTask.ico");
        println!("cargo:rerun-if-changed=assets/NeuraTask.rc");
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
        let resource = out.join(if msvc { "icon.res" } else { "icon.o" });
        let status = if msvc {
            Command::new("rc.exe").arg("/fo").arg(&resource).arg("assets/NeuraTask.rc").status()
        } else {
            Command::new("windres").args(["-i", "assets/NeuraTask.rc", "-O", "coff", "-o"])
                .arg(&resource).status()
        };
        assert!(status.expect("Windows resource compiler required").success());
        println!("cargo:rustc-link-arg={}", resource.display());
        return;
    }
    println!("cargo:rerun-if-changed=vendor/SwiftTerm");
    println!("cargo:rerun-if-changed=native/TerminalHost.swift");
    println!("cargo:rerun-if-changed=native/TaskNotifications.swift");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "macos" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let arch = if env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" {
        "arm64"
    } else {
        "x86_64"
    };
    let triple = format!("{arch}-apple-macosx14.0");
    let mut files = vec![];
    sources(Path::new("vendor/SwiftTerm"), &mut files);
    files.sort();
    let mut swift = Command::new("swiftc");
    swift
        .args([
            "-target",
            &triple,
            "-swift-version",
            "5",
            "-whole-module-optimization",
            "-parse-as-library",
            "-static",
            "-emit-library",
            "-module-name",
            "SwiftTerm",
            "-emit-module",
            "-emit-module-path",
        ])
        .arg(out.join("SwiftTerm.swiftmodule"))
        .arg("-o")
        .arg(out.join("libSwiftTerm.a"))
        .args(&files);
    if env::var("PROFILE").unwrap() == "release" {
        swift.arg("-O");
    }
    assert!(swift.status().unwrap().success(), "SwiftTerm build failed");
    assert!(Command::new("swiftc")
        .args(if env::var("PROFILE").unwrap() == "release" {
            vec![]
        } else {
            vec!["-DDEBUG"]
        })
        .args([
            "-target",
            &triple,
            "-parse-as-library",
            "-whole-module-optimization",
            "-static",
            "-emit-library",
            "-I"
        ])
        .arg(&out)
        .arg("native/TerminalHost.swift")
        .arg("native/TaskNotifications.swift")
        .arg("-o")
        .arg(out.join("libTerminalHost.a"))
        .status()
        .unwrap()
        .success());
    let swiftc = Command::new("xcrun")
        .args(["--find", "swiftc"])
        .output()
        .unwrap();
    let path = String::from_utf8(swiftc.stdout).unwrap();
    let runtime = Path::new(path.trim())
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("lib/swift/macosx");
    println!("cargo:rustc-link-search=native={}", runtime.display());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=TerminalHost");
    println!("cargo:rustc-link-lib=static=SwiftTerm");
    println!("cargo:rustc-link-lib=framework=UserNotifications");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
}
