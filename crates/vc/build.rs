//! Bản onnxruntime dựng sẵn trên macOS gọi `___isPlatformVersionAtLeast` (CoreML EP) nằm trong compiler-rt
//! của clang; rustc không tự link nó. Chỉ cần cho dev trên Mac, Windows không bị ảnh hưởng.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let Ok(out) = std::process::Command::new("clang")
        .arg("--print-resource-dir")
        .output()
    else {
        return;
    };
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let lib = format!("{dir}/lib/darwin");
    if std::path::Path::new(&format!("{lib}/libclang_rt.osx.a")).exists() {
        println!("cargo:rustc-link-search=native={lib}");
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    }
}
