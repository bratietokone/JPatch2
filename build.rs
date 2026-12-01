// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest = r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="APP_VERSION" processorArchitecture="*" name="JPatch2.Application" type="win32"/>
  <description>JPatch2</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">system</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

    let app_version = format!("{}.0", env!("CARGO_PKG_VERSION"));
    let manifest = manifest.replace("APP_VERSION", &app_version);
    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/jpatch.ico");
    res.set_manifest(&manifest);
    res.set("FileDescription", "JPatch2");
    res.set("ProductName", "JPatch2");
    res.set("CompanyName", "bratietokone");
    res.set("LegalCopyright", "Copyright (C) 2026 bratietokone");
    res.set("FileVersion", &app_version);
    res.set("ProductVersion", &app_version);
    res.set("OriginalFilename", "JPatch2.exe");
    res.compile().expect("failed to compile Windows resources");
}
