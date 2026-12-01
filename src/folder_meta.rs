use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_WRITE_ATTRIBUTES, GetFileAttributesW, GetFileTime, INVALID_FILE_ATTRIBUTES, OPEN_EXISTING,
    SetFileTime,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::WindowsProgramming::{
    GetPrivateProfileStringW, WritePrivateProfileStringW,
};
use windows::Win32::UI::Shell::{
    FCS_FORCEWRITE, FCSM_INFOTIP, SHFOLDERCUSTOMSETTINGS, SHGetSetFolderCustomSettings,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{PCWSTR, PWSTR, w};

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn normalize_dir_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').replace('/', "\\");
    if trimmed.len() > 3 {
        trimmed.trim_end_matches('\\').to_string()
    } else {
        trimmed
    }
}

pub fn is_valid_directory(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let w = to_wide_null(path);
    let attrs = unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) };
    attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0
}

pub fn folder_display_name(dir: &str) -> String {
    let norm = normalize_dir_path(dir);
    Path::new(&norm)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or(norm)
}

pub fn parent_dir_path(dir: &str) -> Option<String> {
    let norm = normalize_dir_path(dir);
    let p = PathBuf::from(&norm);
    p.parent()
        .map(|pp| pp.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Clone, Copy)]
struct RawFolderTimes {
    created: FILETIME,
    accessed: FILETIME,
    modified: FILETIME,
}

fn read_raw_folder_times(dir: &str) -> Option<RawFolderTimes> {
    let w_dir = to_wide_null(&normalize_dir_path(dir));
    unsafe {
        let handle = CreateFileW(
            PCWSTR(w_dir.as_ptr()),
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()?;
        if handle == INVALID_HANDLE_VALUE || handle == HANDLE::default() {
            return None;
        }
        let mut c = FILETIME::default();
        let mut a = FILETIME::default();
        let mut m = FILETIME::default();
        let ok = GetFileTime(handle, Some(&mut c), Some(&mut a), Some(&mut m)).is_ok();
        let _ = CloseHandle(handle);
        if ok {
            Some(RawFolderTimes {
                created: c,
                accessed: a,
                modified: m,
            })
        } else {
            None
        }
    }
}

fn restore_raw_folder_times(dir: &str, times: RawFolderTimes) {
    let w_dir = to_wide_null(&normalize_dir_path(dir));
    unsafe {
        let Ok(handle) = CreateFileW(
            PCWSTR(w_dir.as_ptr()),
            FILE_WRITE_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_ATTRIBUTE_NORMAL,
            None,
        ) else {
            return;
        };
        if handle == INVALID_HANDLE_VALUE || handle == HANDLE::default() {
            return;
        }
        let _ = SetFileTime(
            handle,
            Some(&times.created),
            Some(&times.accessed),
            Some(&times.modified),
        );
        let _ = CloseHandle(handle);
    }
}

pub fn read_folder_comment(dir: &str) -> String {
    let norm = normalize_dir_path(dir);
    let ini = Path::new(&norm).join("desktop.ini");
    if !ini.exists() {
        return String::new();
    }
    let w_ini = to_wide_null(&ini.to_string_lossy());
    let mut buf = vec![0u16; 4096];
    let len = unsafe {
        GetPrivateProfileStringW(
            w!(".ShellClassInfo"),
            w!("InfoTip"),
            w!(""),
            Some(&mut buf),
            PCWSTR(w_ini.as_ptr()),
        )
    };
    if len == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// 写入或清空文件夹备注，并自动高精度无损还原文件夹原有的创建/修改/上次访问时间
pub fn write_folder_comment(dir: &str, comment: &str) -> windows::core::Result<()> {
    let norm = normalize_dir_path(dir);
    let saved_times = read_raw_folder_times(&norm);
    let trimmed = comment.trim();
    let w_dir = to_wide_null(&norm);

    let write_res = if trimmed.is_empty() {
        let mut empty = vec![0u16; 1];
        let mut fcs = SHFOLDERCUSTOMSETTINGS {
            dwSize: std::mem::size_of::<SHFOLDERCUSTOMSETTINGS>() as u32,
            dwMask: FCSM_INFOTIP,
            pszInfoTip: PWSTR(empty.as_mut_ptr()),
            cchInfoTip: 0,
            ..Default::default()
        };
        unsafe {
            let _ = SHGetSetFolderCustomSettings(&mut fcs, PCWSTR(w_dir.as_ptr()), FCS_FORCEWRITE);
        }
        let ini = Path::new(&norm).join("desktop.ini");
        if ini.exists() {
            let w_ini = to_wide_null(&ini.to_string_lossy());
            unsafe {
                let _ = WritePrivateProfileStringW(
                    w!(".ShellClassInfo"),
                    w!("InfoTip"),
                    PCWSTR::null(),
                    PCWSTR(w_ini.as_ptr()),
                );
            }
        }
        Ok(())
    } else {
        let sanitized = trimmed.replace("\r\n", " ").replace('\n', " ");
        let mut w_tip = to_wide_null(&sanitized);
        let mut fcs = SHFOLDERCUSTOMSETTINGS {
            dwSize: std::mem::size_of::<SHFOLDERCUSTOMSETTINGS>() as u32,
            dwMask: FCSM_INFOTIP,
            pszInfoTip: PWSTR(w_tip.as_mut_ptr()),
            cchInfoTip: 0,
            ..Default::default()
        };
        unsafe { SHGetSetFolderCustomSettings(&mut fcs, PCWSTR(w_dir.as_ptr()), FCS_FORCEWRITE) }
    };

    // 写完 desktop.ini 后立刻恢复文件夹原始时间戳，避免打乱按修改时间排序
    if let Some(times) = saved_times {
        restore_raw_folder_times(&norm, times);
    }

    write_res
}

fn read_user_path_raw() -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Environment"),
            Some(0),
            KEY_QUERY_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }

        let mut data_type = REG_VALUE_TYPE::default();
        let mut byte_len: u32 = 0;
        let _ = RegQueryValueExW(
            hkey,
            w!("Path"),
            None,
            Some(&mut data_type),
            None,
            Some(&mut byte_len),
        );

        let result = if byte_len > 0 {
            let mut buf = vec![0u16; (byte_len as usize).div_ceil(2) + 1];
            let mut actual_len = (buf.len() * 2) as u32;
            if RegQueryValueExW(
                hkey,
                w!("Path"),
                None,
                Some(&mut data_type),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut actual_len),
            )
            .is_ok()
            {
                let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                Some(String::from_utf16_lossy(&buf[..nul_pos]))
            } else {
                None
            }
        } else {
            Some(String::new())
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

pub fn is_dir_in_user_path(dir: &str) -> bool {
    let target = normalize_dir_path(dir).to_lowercase();
    let Some(raw) = read_user_path_raw() else {
        return false;
    };
    raw.split(';')
        .map(normalize_dir_path)
        .any(|item| !item.is_empty() && item.to_lowercase() == target)
}

pub fn set_dir_in_user_path(dir: &str, enable: bool) -> bool {
    let norm = normalize_dir_path(dir);
    let target_lower = norm.to_lowercase();
    let raw = read_user_path_raw().unwrap_or_default();

    let mut entries: Vec<String> = raw
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if enable {
        let exists = entries
            .iter()
            .any(|e| normalize_dir_path(e).to_lowercase() == target_lower);
        if !exists {
            entries.push(norm);
        }
    } else {
        entries.retain(|e| normalize_dir_path(e).to_lowercase() != target_lower);
    }

    let new_val = entries.join(";");
    let w_val = to_wide_null(&new_val);

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Environment"),
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let bytes = std::slice::from_raw_parts(w_val.as_ptr() as *const u8, w_val.len() * 2);
        let ok = RegSetValueExW(hkey, w!("Path"), Some(0), REG_EXPAND_SZ, Some(bytes)).is_ok();
        let _ = RegCloseKey(hkey);

        if ok {
            let env_w = to_wide_null("Environment");
            let mut _res = 0usize;
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(env_w.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                1000,
                Some(&mut _res),
            );
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn ft_eq(a: FILETIME, b: FILETIME) -> bool {
        a.dwLowDateTime == b.dwLowDateTime && a.dwHighDateTime == b.dwHighDateTime
    }

    #[test]
    fn write_comment_preserves_folder_timestamps() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let test_dir = std::env::temp_dir().join(format!("fc_ts_test_{nanos}"));
        std::fs::create_dir_all(&test_dir).unwrap();

        // 固定一个 2022 年的历史 FILETIME（约 2022-05-01）
        let fixed_ft = FILETIME {
            dwLowDateTime: 0x3A20_1000,
            dwHighDateTime: 0x01D8_5D00,
        };
        let fixed_times = RawFolderTimes {
            created: fixed_ft,
            accessed: fixed_ft,
            modified: fixed_ft,
        };
        let dir_str = test_dir.to_string_lossy().to_string();
        restore_raw_folder_times(&dir_str, fixed_times);

        let before = read_raw_folder_times(&dir_str).expect("should read initial times");
        assert!(ft_eq(before.created, fixed_ft));
        assert!(ft_eq(before.modified, fixed_ft));

        write_folder_comment(&dir_str, "测试自动保时间备注").expect("write comment should succeed");
        assert_eq!(read_folder_comment(&dir_str), "测试自动保时间备注");

        let after_write = read_raw_folder_times(&dir_str).expect("should read after write");
        assert!(ft_eq(after_write.created, before.created), "created time changed");
        assert!(ft_eq(after_write.modified, before.modified), "modified time changed");

        write_folder_comment(&dir_str, "").expect("clear comment should succeed");
        assert_eq!(read_folder_comment(&dir_str), "");

        let after_clear = read_raw_folder_times(&dir_str).expect("should read after clear");
        assert!(ft_eq(after_clear.created, before.created), "created time changed on clear");
        assert!(ft_eq(after_clear.modified, before.modified), "modified time changed on clear");

        let _ = std::fs::remove_dir_all(&test_dir);
    }
}
