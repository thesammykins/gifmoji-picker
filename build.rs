fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=macos/Input.m");
        cc::Build::new()
            .file("macos/Input.m")
            .flag("-fobjc-arc")
            .compile("shrug_input");
        println!("cargo:rustc-link-lib=framework=InputMethodKit");
        println!("cargo:rustc-link-lib=framework=Carbon");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}
