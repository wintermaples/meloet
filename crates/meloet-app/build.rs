/// The program's manifest on Windows: tauri-build's own (Common Controls 6), per-monitor DPI
/// awareness (what tao asks for at start, so that nothing before it runs unaware) and paths
/// longer than 260 characters, which Windows grants only where the PC's `LongPathsEnabled` is on.
const WINDOWS_MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity
        type="win32"
        name="Microsoft.Windows.Common-Controls"
        version="6.0.0.0"
        processorArchitecture="*"
        publicKeyToken="6595b64144ccf1df"
        language="*"
      />
    </dependentAssembly>
  </dependency>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>"#;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let windows = tauri_build::WindowsAttributes::new().app_manifest(WINDOWS_MANIFEST);
        let attributes = tauri_build::Attributes::new().windows_attributes(windows);
        if let Err(error) = tauri_build::try_build(attributes) {
            panic!("tauri-build: {error:#}");
        }
    } else {
        tauri_build::build()
    }
}
