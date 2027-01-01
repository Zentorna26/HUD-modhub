fn main() {
    // Лише для наскрізних тестів на штучному архіві: шлях до тестових ключів.
    println!("cargo::rustc-check-cfg=cfg(debug_or_test_keys)");
    println!("cargo::rerun-if-env-changed=HUDPLUS_TEST_KEYS");
    if std::env::var_os("HUDPLUS_TEST_KEYS").is_some() {
        println!("cargo::rustc-cfg=debug_or_test_keys");
    }
    tauri_build::build()
}
