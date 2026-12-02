//! Windows only: embeds the app icon (windows/tempest.ico, generated from the
//! Google Play icon by tools/icone_app/gerar.py) into Tempest.exe, so
//! Explorer, the taskbar pin and the Start menu show the store icon.
//!
//! Needs MinGW's `windres` (scripts/build-windows.sh puts it on PATH). Without
//! it the build still works — the exe just has no icon — and says so.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    loja_ios();
    println!("cargo:rerun-if-changed=windows/tempest.ico");
    println!("cargo:rerun-if-changed=windows/tempest.rc");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("windows");
    let saida = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("tempest_icone.o");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let ok = Command::new(&windres)
        .arg("--include-dir")
        .arg(&dir)
        .arg("-i")
        .arg(dir.join("tempest.rc"))
        .args(["-O", "coff", "-o"])
        .arg(&saida)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", saida.display());
    } else {
        println!("cargo:warning=windres not found ({windres}): Tempest.exe built without its icon");
    }
}

/// iOS only: compiles `ios/TempestStore.swift` (StoreKit 2, Swift-only) and
/// `ios/TempestApple.swift` (Sign in with Apple) into a static library and links it with StoreKit and the Swift runtime (in the
/// OS since iOS 12.2; concurrency since 15). Needs Xcode — the iOS build only
/// runs on the Mac anyway (scripts/build-ios.sh).
fn loja_ios() {
    println!("cargo:rerun-if-changed=ios/TempestStore.swift");
    println!("cargo:rerun-if-changed=ios/TempestApple.swift");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("ios") {
        return;
    }
    let pasta = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("ios");
    let fontes = [pasta.join("TempestStore.swift"), pasta.join("TempestApple.swift")];
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let simulador = std::env::var("TARGET").unwrap_or_default().contains("sim");
    let (sdk, alvo) = if simulador {
        ("iphonesimulator", "arm64-apple-ios15.0-simulator")
    } else {
        ("iphoneos", "arm64-apple-ios15.0")
    };
    let saida = |args: &[&str]| -> String {
        let o = Command::new("xcrun").args(args).output().expect("xcrun");
        assert!(o.status.success(), "xcrun {args:?} failed");
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let caminho_sdk = saida(&["--sdk", sdk, "--show-sdk-path"]);
    let lib = out.join("libTempestStore.a");
    let ok = Command::new("xcrun")
        .args(["--sdk", sdk, "swiftc", "-parse-as-library", "-emit-library", "-static", "-O"])
        .args(["-swift-version", "5", "-module-name", "TempestStore", "-target", alvo, "-sdk", &caminho_sdk])
        .arg("-o")
        .arg(&lib)
        .args(&fontes)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(ok, "swiftc failed on crates/client/ios/*.swift");
    // The Swift runtime: the OS copy (SDK stubs) plus the toolchain's
    // compatibility shims the compiler auto-links.
    let swiftc = saida(&["--sdk", sdk, "--find", "swiftc"]);
    let toolchain = PathBuf::from(swiftc).parent().unwrap().parent().unwrap().join("lib/swift").join(sdk);
    // Straight to the linker (a `rustc-link-lib` here never reached the
    // final link of the `client` binary).
    println!("cargo:rustc-link-arg-bins={}", lib.display());
    println!("cargo:rustc-link-arg-bins=-L{caminho_sdk}/usr/lib/swift");
    println!("cargo:rustc-link-arg-bins=-L{}", toolchain.display());
    println!("cargo:rustc-link-arg-bins=-framework");
    println!("cargo:rustc-link-arg-bins=StoreKit");
    println!("cargo:rustc-link-arg-bins=-framework");
    println!("cargo:rustc-link-arg-bins=AuthenticationServices");
    println!("cargo:rustc-link-arg-bins=-Wl,-rpath,/usr/lib/swift");
    // `if #available` in the Swift code needs clang's runtime
    // (`___isPlatformVersionAtLeast`), which rustc's link does not add.
    let recursos = saida(&["--sdk", sdk, "clang", "-print-resource-dir"]);
    let rt = PathBuf::from(recursos)
        .join("lib/darwin")
        .join(if simulador { "libclang_rt.iossim.a" } else { "libclang_rt.ios.a" });
    if rt.exists() {
        println!("cargo:rustc-link-arg-bins={}", rt.display());
    }
}
