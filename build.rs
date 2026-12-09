use std::env;
use std::fs;
use std::path::PathBuf;

fn windows_manifest_xml(target_arch: &str) -> String {
    let proc_arch = match target_arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "amd64",
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
    <assemblyIdentity
        version="3.0.3.0"
        processorArchitecture="{proc_arch}"
        name="ADMaster"
        type="win32"
    />
    <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
        <security>
            <requestedPrivileges>
                <requestedExecutionLevel level="asInvoker" uiAccess="false" />
            </requestedPrivileges>
        </security>
    </trustInfo>
    <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
        <application>
            <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}" />
        </application>
    </compatibility>
    <application xmlns="urn:schemas-microsoft-com:asm.v3">
        <windowsSettings>
            <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
            <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
            <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
        </windowsSettings>
    </application>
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
</assembly>
"#
    )
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.svg");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("icon.ico");
    let ico_bytes = fs::read(&ico_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {}", ico_path.display(), e));

    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_string());
    let manifest_xml = windows_manifest_xml(&target_arch);
    let res_bytes = build_win32_res(&ico_bytes, &manifest_xml);
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("admaster_icon.res");
    fs::write(&res_path, res_bytes)
        .unwrap_or_else(|e| panic!("failed to write {}: {}", res_path.display(), e));

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        println!("cargo:rustc-link-arg-bin=admaster=/MANIFEST:NO");
        println!("cargo:rustc-link-arg-bin=admaster-cli=/MANIFEST:NO");
    }
    println!("cargo:rustc-link-arg-bin=admaster={}", res_path.display());
    println!("cargo:rustc-link-arg-bin=admaster-cli={}", res_path.display());
}

/// Converts a standard `.ico` file and the Windows application manifest (ComCtl32 v6,
/// PerMonitorV2 DPI, SegmentHeap) into a 32-bit Windows PE `.res` resource stream.
fn build_win32_res(ico: &[u8], manifest_xml: &str) -> Vec<u8> {
    assert!(ico.len() >= 6, "icon.ico too small");
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let ico_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(
        reserved == 0 && ico_type == 1 && count > 0,
        "invalid ICONDIR header in icon.ico"
    );
    assert!(
        ico.len() >= 6 + count * 16,
        "truncated ICONDIRENTRY table in icon.ico"
    );

    let mut res = Vec::with_capacity(ico.len() + 512);

    // Record 0: Mandatory 32-byte empty resource header marking a 32-bit .res stream.
    write_res_record(&mut res, 0, 0, 0, 0, &[]);

    let mut grp_dir = Vec::with_capacity(6 + count * 14);
    grp_dir.extend_from_slice(&0u16.to_le_bytes());
    grp_dir.extend_from_slice(&1u16.to_le_bytes());
    grp_dir.extend_from_slice(&(count as u16).to_le_bytes());

    for i in 0..count {
        let entry_off = 6 + i * 16;
        let entry = &ico[entry_off..entry_off + 16];
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        assert!(
            offset + size <= ico.len(),
            "icon frame {} out of bounds in icon.ico",
            i
        );

        let icon_id = (i + 1) as u16;
        write_res_record(&mut res, 3, icon_id, 0x1010, 0x0409, &ico[offset..offset + size]);

        grp_dir.extend_from_slice(&entry[0..12]);
        grp_dir.extend_from_slice(&icon_id.to_le_bytes());
    }

    write_res_record(&mut res, 14, 1, 0x1030, 0x0409, &grp_dir);
    // RT_MANIFEST (type 24), ID 1: declares ComCtl32 v6 (TaskDialogIndirect) + PerMonitorV2 DPI
    write_res_record(
        &mut res,
        24,
        1,
        0x1030,
        0x0409,
        manifest_xml.as_bytes(),
    );

    res
}

fn write_res_record(
    out: &mut Vec<u8>,
    type_id: u16,
    name_id: u16,
    mem_flags: u16,
    lang_id: u16,
    data: &[u8],
) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&mem_flags.to_le_bytes());
    out.extend_from_slice(&lang_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}
