fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/barra.ico");
        r.set("FileDescription", "Barra Personalizador");
        r.set("ProductName", "Barra Personalizador");
        r.set("CompanyName", "Vorz");
        // Botones y diálogos con el estilo actual de Windows.
        r.set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
</assembly>"#,
        );
        r.compile().expect("no se pudo incrustar el icono");
    }
}
