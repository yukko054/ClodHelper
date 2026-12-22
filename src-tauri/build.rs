fn main() {
    // Touch ID (LocalAuthentication) подключается напрямую через ObjC runtime:
    // фреймворк надо явно слинковать, иначе objc_getClass("LAContext") его не найдёт.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-lib=framework=LocalAuthentication");
    }
    tauri_build::build()
}
