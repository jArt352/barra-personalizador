fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/barra.ico");
        r.set("FileDescription", "Barra Personalizador");
        r.set("ProductName", "Barra Personalizador");
        r.compile().expect("no se pudo incrustar el icono");
    }
}
