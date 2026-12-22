fn main() {
    println!("cargo:rerun-if-changed=../../../assets/app.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../../assets/app.ico")
        .set("ProductName", "FreeInk")
        .set("FileDescription", "FreeInk")
        .compile()
        .expect("add the icon to the program");
}
