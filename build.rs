fn main() {
    println!("cargo:rerun-if-changed=assets/regirako.ico");
    println!("cargo:rerun-if-changed=renderer");
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_UAC_ADMIN");

    let pkg_ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
    let execution_level = if std::env::var_os("CARGO_FEATURE_UAC_ADMIN").is_some() {
        "requireAdministrator"
    } else {
        "asInvoker"
    };

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/regirako.ico");
    res.set("ProductName", "Regirako: Essential Pack");
    res.set("FileDescription", "Regirako: Essential Pack");
    res.set("CompanyName", "Regirako");
    res.set("LegalCopyright", "MIT License - Regirako");
    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity version="{pkg_ver}.0" processorArchitecture="*" name="com.regirako.essentialpack" type="win32"/>
  <description>Regirako: Essential Pack</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="{execution_level}" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="urn:schemas-microsoft-com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>"#
    );
    res.set_manifest(&manifest);

    res.compile_for("regirako-essential-pack")
        .expect("Failed to compile Windows resources");
}
