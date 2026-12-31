use std::{env, path::PathBuf, process::Command};

// GitHub's Windows runners have the SDK installed outside the default PATH.
fn resource_compiler() -> PathBuf {
    let sdk = env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .map(|dir| dir.join("Windows Kits/10/bin"));
    sdk.and_then(|dir| dir.read_dir().ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .max()
        .unwrap_or_else(|| PathBuf::from("rc.exe"))
}

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let rc = "branding/rollbert/rollbert.rc";
    println!("cargo:rerun-if-changed={rc}");
    println!("cargo:rerun-if-changed=branding/rollbert/rollbert.ico");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let input = out.join("rollbert.rc");
    let source = std::fs::read_to_string(rc)
        .unwrap()
        .replace("ROLLBERT_VERSION_TEXT", version)
        .replace(
            "ROLLBERT_VERSION",
            &format!("{},0", version.replace('.', ",")),
        );
    std::fs::write(&input, source).unwrap();
    let (mut compiler, resource) = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let mut cmd = Command::new(resource_compiler());
        cmd.args(["/nologo", "/fo"]);
        (cmd, out.join("rollbert.res"))
    } else {
        let mut cmd = Command::new("windres");
        cmd.args(["-O", "coff", "-o"]);
        (cmd, out.join("rollbert.o"))
    };
    match compiler.arg(&resource).arg(input).status() {
        Ok(status) if status.success() => println!("cargo:rustc-link-arg={}", resource.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("cargo:warning=Windows resource compiler unavailable. EXE icon omitted.");
        }
        result => panic!("Failed to compile Rollbert resources: {result:?}"),
    }
}
