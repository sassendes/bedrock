use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let clang = env::var("CLANG").unwrap_or_else(|_| String::from("clang"));
    let arch = env::var("CARGO_CFG_TARGET_ARCH").expect("cargo sets CARGO_CFG_TARGET_ARCH");
    let multiarch = PathBuf::from(format!("/usr/include/{arch}-linux-gnu"));
    for name in ["net", "kernelfaults", "tail"] {
        let source = format!("ebpf/{name}.bpf.c");
        println!("cargo::rerun-if-changed={source}");
        let object = out.join(format!("{name}.bpf.o"));
        let status = Command::new(&clang)
            .args(["-target", "bpf", "-O2", "-g", "-Wall", "-Werror", "-c"])
            .args(
                multiarch
                    .is_dir()
                    .then(|| format!("-I{}", multiarch.display())),
            )
            .arg(&source)
            .arg("-o")
            .arg(&object)
            .status()
            .unwrap_or_else(|e| panic!("could not run {clang}: {e}"));
        assert!(status.success(), "{clang} failed on {source}");
    }
    println!("cargo::rerun-if-env-changed=CLANG");
}
