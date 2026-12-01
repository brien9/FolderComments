use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegDeleteTreeW,
    RegOpenKeyExW,
};
use windows::core::w;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static LOGO_44: &[u8] = include_bytes!("../assets/logo44.png");
static LOGO_50: &[u8] = include_bytes!("../assets/logo50.png");
static LOGO_150: &[u8] = include_bytes!("../assets/logo150.png");
static LOGO_UNPLATED_16: &[u8] = include_bytes!("../assets/logo44.targetsize-16_altform-unplated.png");
static LOGO_UNPLATED_24: &[u8] = include_bytes!("../assets/logo44.targetsize-24_altform-unplated.png");
static LOGO_UNPLATED_32: &[u8] = include_bytes!("../assets/logo44.targetsize-32_altform-unplated.png");
static LOGO_UNPLATED_48: &[u8] = include_bytes!("../assets/logo44.targetsize-48_altform-unplated.png");
static LOGO_UNPLATED_256: &[u8] = include_bytes!("../assets/logo44.targetsize-256_altform-unplated.png");
static RESOURCES_PRI: &[u8] = include_bytes!("../assets/resources.pri");

const APPX_MANIFEST_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package
    xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
    xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
    xmlns:com="http://schemas.microsoft.com/appx/manifest/com/windows10"
    xmlns:desktop4="http://schemas.microsoft.com/appx/manifest/desktop/windows10/4"
    xmlns:desktop5="http://schemas.microsoft.com/appx/manifest/desktop/windows10/5"
    xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
    IgnorableNamespaces="uap com desktop4 desktop5 rescap">

  <Identity
      Name="FolderComments"
      Publisher="CN=LocalDev"
      Version="1.0.0.0"
      ProcessorArchitecture="x64" />

  <Properties>
    <DisplayName>文件夹备注</DisplayName>
    <PublisherDisplayName>LocalDev</PublisherDisplayName>
    <Logo>Assets\logo50.png</Logo>
  </Properties>

  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>

  <Resources>
    <Resource Language="zh-cn" />
  </Resources>

  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>

  <Applications>
    <Application
        Id="App"
        Executable="FolderComments.exe"
        EntryPoint="Windows.FullTrustApplication">

      <uap:VisualElements
          DisplayName="文件夹备注"
          Description="极简原生 Win11 文件夹备注工具"
          BackgroundColor="transparent"
          Square150x150Logo="Assets\logo150.png"
          Square44x44Logo="Assets\logo44.png"
          AppListEntry="none" />

      <Extensions>
        <desktop4:Extension Category="windows.fileExplorerContextMenus">
          <desktop4:FileExplorerContextMenus>
            <desktop5:ItemType Type="Directory">
              <desktop5:Verb Id="FolderCommentsDir" Clsid="8f4d2a1c-6e3b-4a92-9c75-3b1e8d4f6a20" />
            </desktop5:ItemType>
            <desktop5:ItemType Type="Directory\Background">
              <desktop5:Verb Id="FolderCommentsBg" Clsid="8f4d2a1c-6e3b-4a92-9c75-3b1e8d4f6a20" />
            </desktop5:ItemType>
          </desktop4:FileExplorerContextMenus>
        </desktop4:Extension>

        <com:Extension Category="windows.comServer">
          <com:ComServer>
            <com:ExeServer Executable="FolderComments.exe" Arguments="--com-server">
              <com:Class Id="8f4d2a1c-6e3b-4a92-9c75-3b1e8d4f6a20" />
            </com:ExeServer>
          </com:ComServer>
        </com:Extension>
      </Extensions>

    </Application>
  </Applications>
</Package>
"#;

pub fn local_host_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("FolderComments"))
}

/// 毫秒级只读检测 Win11 一级右键菜单是否已注册（不拉起 PowerShell）
pub fn is_context_menu_enabled() -> bool {
    let subkey = w!(r"Software\Classes\PackagedCom\ClassIndex\{8F4D2A1C-6E3B-4A92-9C75-3B1E8D4F6A20}");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey, Some(0), KEY_READ, &mut hkey).is_ok() {
            let _ = RegCloseKey(hkey);
            return true;
        }
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_READ, &mut hkey).is_ok() {
            let _ = RegCloseKey(hkey);
            return true;
        }
    }
    false
}

/// 清理旧版（如 v1.2）遗留在传统二级右键菜单里的注册表项
pub fn cleanup_legacy_context_menu() {
    unsafe {
        let _ = RegDeleteTreeW(
            HKEY_CURRENT_USER,
            w!(r"Software\Classes\Folder\shell\FolderComments"),
        );
    }
}

fn run_hidden_powershell(script: &str) -> Result<(), String> {
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("无法启动 PowerShell: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

fn same_file_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// 将单 EXE 及其内嵌 Win11 MSIX 壳部署到纯本地 %LOCALAPPDATA%\FolderComments 并注册
pub fn enable_context_menu() -> Result<(), String> {
    let host_dir = local_host_dir().ok_or_else(|| "无法获取 LOCALAPPDATA 目录".to_string())?;
    let assets_dir = host_dir.join("Assets");
    std::fs::create_dir_all(&assets_dir).map_err(|e| format!("创建本地托管目录失败: {e}"))?;

    // 先卸载旧测试包或已装包（避免更新 exe 时冲突）
    let _ = run_hidden_powershell(
        r#"
        Get-AppxPackage -Name 'FolderCommentsWin11Menu' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
        Get-AppxPackage -Name 'FolderComments' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
        "#,
    );

    // 清理旧版二级菜单
    cleanup_legacy_context_menu();

    let current_exe = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败: {e}"))?;
    let dest_exe = host_dir.join("FolderComments.exe");
    if !same_file_path(&current_exe, &dest_exe) {
        std::fs::copy(&current_exe, &dest_exe)
            .map_err(|e| format!("复制可执行文件到系统托管目录失败: {e}"))?;
    }

    std::fs::write(host_dir.join("AppxManifest.xml"), APPX_MANIFEST_XML)
        .map_err(|e| format!("写入 AppxManifest.xml 失败: {e}"))?;
    std::fs::write(host_dir.join("resources.pri"), RESOURCES_PRI)
        .map_err(|e| format!("写入 resources.pri 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo44.png"), LOGO_44)
        .map_err(|e| format!("写入 logo44.png 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo50.png"), LOGO_50)
        .map_err(|e| format!("写入 logo50.png 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo150.png"), LOGO_150)
        .map_err(|e| format!("写入 logo150.png 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo44.targetsize-16_altform-unplated.png"), LOGO_UNPLATED_16)
        .map_err(|e| format!("写入 unplated 16 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo44.targetsize-24_altform-unplated.png"), LOGO_UNPLATED_24)
        .map_err(|e| format!("写入 unplated 24 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo44.targetsize-32_altform-unplated.png"), LOGO_UNPLATED_32)
        .map_err(|e| format!("写入 unplated 32 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo44.targetsize-48_altform-unplated.png"), LOGO_UNPLATED_48)
        .map_err(|e| format!("写入 unplated 48 失败: {e}"))?;
    std::fs::write(assets_dir.join("logo44.targetsize-256_altform-unplated.png"), LOGO_UNPLATED_256)
        .map_err(|e| format!("写入 unplated 256 失败: {e}"))?;

    let manifest_str = host_dir.join("AppxManifest.xml").to_string_lossy().replace('\'', "''");
    run_hidden_powershell(&format!("Add-AppxPackage -Register '{manifest_str}'"))?;

    // 顺手清理旧测试部署目录（如有）
    if let Some(local_app) = std::env::var_os("LOCALAPPDATA") {
        let old_dir = PathBuf::from(local_app).join("FolderCommentsWin11Menu");
        if old_dir.exists() {
            let _ = std::fs::remove_dir_all(&old_dir);
        }
    }

    Ok(())
}

/// 一键卸载 Win11 一级右键菜单并清理本地托管目录
pub fn disable_context_menu() -> Result<(), String> {
    cleanup_legacy_context_menu();
    run_hidden_powershell(
        r#"
        Get-AppxPackage -Name 'FolderCommentsWin11Menu' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
        Get-AppxPackage -Name 'FolderComments' -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
        "#,
    )?;

    if let Some(host_dir) = local_host_dir() {
        if host_dir.exists() {
            let _ = std::fs::remove_dir_all(&host_dir);
        }
    }
    Ok(())
}
