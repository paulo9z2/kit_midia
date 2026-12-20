/// Um `rerun-if-changed` explícito desliga o watch do pacote inteiro, então
/// o `dist` do frontend precisa ser declarado à mão; sem isso, mudar o React
/// não recompilava o crate e o release embutia o `index.html` velho.
fn watch(p: &str) {
    println!("cargo:rerun-if-changed={p}");
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                watch(&path.to_string_lossy());
            } else {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}

fn main() {
    for p in ["../dist", "capabilities", "icons"] {
        watch(p);
    }
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=Cargo.toml");

    let mut attrs = tauri_build::Attributes::new();
    // Release pede elevação (UAC), como o Rayclip: o instalador NSIS perMachine
    // também é elevado e consegue encerrar o app em execução. Debug fica como
    // invoker para não atrapalhar o desenvolvimento.
    if matches!(
        std::env::var("PROFILE").as_deref(),
        Ok("release" | "fast-release")
    ) {
        attrs = attrs.windows_attributes(tauri_build::WindowsAttributes::new().app_manifest(
            r#"<?xml version="1.0" encoding="utf-8"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" />
    </dependentAssembly>
  </dependency>
</assembly>"#,
        ));
    }

    tauri_build::try_build(attrs).expect("failed to run tauri-build");
}
