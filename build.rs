fn main() {
    println!("cargo:rerun-if-changed=assets/pet.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/pet.ico")
        .compile()
        .unwrap();
}
