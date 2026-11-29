fn main() {
    // OpenSSL incluso (SQLCipher) è compilato senza file .pdb: il linker MSVC avvisa (LNK4099)
    // per ognuno dei suoi file oggetto, centinaia di righe a ogni build. Riguarda solo i simboli
    // di debug dentro OpenSSL, quindi quel solo avviso si ignora.
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows-msvc") {
        println!("cargo:rustc-link-arg=/ignore:4099");
    }
    // Le icone finiscono dentro l'eseguibile (barra del titolo, barra delle applicazioni):
    // senza questa riga cargo non ricompila quando cambiano solo loro.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
