fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/generated/Rensance.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/generated/Rensance.ico")
            .compile()
            .expect("embed the Rensance executable icon");
    }
}
