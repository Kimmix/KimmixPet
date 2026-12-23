fn main() {
    println!("cargo:rerun-if-changed=assets/pet.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/pet.ico")
        // Task Manager and its startup list show these names.
        .set("FileDescription", "Kimmix Desktop Pet")
        .set("ProductName", "Kimmix Desktop Pet")
        .compile()
        .unwrap();
}
