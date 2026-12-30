fn main() {
    println!("cargo:rerun-if-changed=audio.c");
    cc::Build::new().file("audio.c").compile("anyterm_audio");
    println!("cargo:rustc-link-lib=ohaudio");
    println!("cargo:rustc-cdylib-link-arg=-Wl,--no-undefined");
    napi_build_ohos::setup();
    tauri_build::build();
}
