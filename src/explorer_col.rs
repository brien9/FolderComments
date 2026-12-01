use crate::folder_meta::{normalize_dir_path, parent_dir_path, to_wide_null};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    CM_COLUMNINFO, CM_ENUM_VISIBLE, CM_MASK_STATE, CM_MASK_WIDTH, CM_STATE_VISIBLE,
    FVM_DETAILS, IColumnManager, IFolderView2, IPersistFolder2, IShellBrowser, IShellView,
    IShellWindows, SHCNE_ATTRIBUTES, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNF_FLUSH,
    SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SHChangeNotify, SHGetPathFromIDListW, SID_STopLevelBrowser,
    ShellWindows,
};
use windows::core::{GUID, Interface};

// System.Comment ({F29F85E0-4FF9-1068-AB91-08002B27B3D9}, pid 6)
const PKEY_COMMENT: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9),
    pid: 6,
};

// System.StorageProviderUIStatus (OneDrive 状态列)
const PKEY_STORAGE_PROVIDER_UI_STATUS: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xe77e90df_6271_4f5b_834f_2dd1f245dda4),
    pid: 2,
};

fn same_pkey(a: &PROPERTYKEY, b: &PROPERTYKEY) -> bool {
    a.pid == b.pid && a.fmtid == b.fmtid
}

fn ensure_comment_column_on_view(psv: &IShellView, add_comment_column: bool) {
    unsafe {
        if add_comment_column {
            // 尊重原视图模式：仅在「详细信息」视图下自动插「备注」列
            let is_details = psv
                .cast::<IFolderView2>()
                .ok()
                .and_then(|fv2| fv2.GetCurrentViewMode().ok())
                .map(|m| m == FVM_DETAILS.0 as u32)
                .unwrap_or(false);

            if is_details {
                if let Ok(pcm) = psv.cast::<IColumnManager>() {
                    if let Ok(col_count) = pcm.GetColumnCount(CM_ENUM_VISIBLE) {
                        if col_count > 0 {
                            let mut existing = vec![PROPERTYKEY::default(); col_count as usize];
                            if pcm.GetColumns(CM_ENUM_VISIBLE, &mut existing).is_ok() {
                                let already_visible =
                                    existing.iter().any(|k| same_pkey(k, &PKEY_COMMENT));
                                if !already_visible {
                                    // 记录原有各列宽度
                                    let mut widths = vec![0u32; existing.len()];
                                    for (idx, key) in existing.iter().enumerate() {
                                        let mut ci = CM_COLUMNINFO {
                                            cbSize: std::mem::size_of::<CM_COLUMNINFO>() as u32,
                                            dwMask: CM_MASK_WIDTH.0 as u32,
                                            ..Default::default()
                                        };
                                        if pcm.GetColumnInfo(key, &mut ci).is_ok() {
                                            widths[idx] = ci.uWidth;
                                        }
                                    }

                                    // 插入位置：紧跟“名称”（及可选的 OneDrive “状态”）之后
                                    let mut insert_pos = 1usize;
                                    if existing.len() > 1
                                        && same_pkey(&existing[1], &PKEY_STORAGE_PROVIDER_UI_STATUS)
                                    {
                                        insert_pos = 2;
                                    }
                                    if insert_pos > existing.len() {
                                        insert_pos = existing.len();
                                    }

                                    let mut new_keys = existing.clone();
                                    new_keys.insert(insert_pos, PKEY_COMMENT);

                                    if pcm.SetColumns(&new_keys).is_ok() {
                                        for (idx, key) in existing.iter().enumerate() {
                                            if widths[idx] > 0 {
                                                let ci = CM_COLUMNINFO {
                                                    cbSize: std::mem::size_of::<CM_COLUMNINFO>()
                                                        as u32,
                                                    dwMask: (CM_MASK_WIDTH | CM_MASK_STATE).0 as u32,
                                                    dwState: CM_STATE_VISIBLE.0 as u32,
                                                    uWidth: widths[idx],
                                                    ..Default::default()
                                                };
                                                let _ = pcm.SetColumnInfo(key, &ci);
                                            }
                                        }
                                        let comment_ci = CM_COLUMNINFO {
                                            cbSize: std::mem::size_of::<CM_COLUMNINFO>() as u32,
                                            dwMask: (CM_MASK_WIDTH | CM_MASK_STATE).0 as u32,
                                            dwState: CM_STATE_VISIBLE.0 as u32,
                                            uWidth: 240,
                                            ..Default::default()
                                        };
                                        let _ = pcm.SetColumnInfo(&PKEY_COMMENT, &comment_ci);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let _ = psv.Refresh();
    }
}

/// 通知 Shell 刷新目标文件夹备注，并为正在浏览其父目录的 Explorer 窗口自动添加「备注」列
pub fn notify_and_ensure_comment_column(target_dir: &str, has_comment: bool) {
    let norm_target = normalize_dir_path(target_dir);
    let w_target = to_wide_null(&norm_target);

    unsafe {
        SHChangeNotify(
            SHCNE_ATTRIBUTES | SHCNE_UPDATEITEM,
            SHCNF_PATHW | SHCNF_FLUSH,
            Some(w_target.as_ptr() as *const _),
            None,
        );
    }

    let Some(parent_dir) = parent_dir_path(&norm_target) else {
        return;
    };
    let norm_parent_lower = normalize_dir_path(&parent_dir).to_lowercase();
    let w_parent = to_wide_null(&parent_dir);

    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEDIR,
            SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
            Some(w_parent.as_ptr() as *const _),
            None,
        );

        let Ok(psw): windows::core::Result<IShellWindows> =
            CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)
        else {
            return;
        };

        let Ok(count) = psw.Count() else {
            return;
        };

        for i in 0..count {
            let vi = VARIANT::from(i);
            let Ok(disp) = psw.Item(&vi) else {
                continue;
            };
            let Ok(sp) = disp.cast::<IServiceProvider>() else {
                continue;
            };
            let Ok(sb) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) else {
                continue;
            };
            let Ok(sv) = sb.QueryActiveShellView() else {
                continue;
            };
            let Ok(fv) = sv.cast::<IFolderView2>() else {
                continue;
            };
            let Ok(pf) = fv.GetFolder::<IPersistFolder2>() else {
                continue;
            };
            let Ok(pidl) = pf.GetCurFolder() else {
                continue;
            };

            let mut path_buf = [0u16; 260];
            let ok = SHGetPathFromIDListW(pidl, &mut path_buf).as_bool();
            CoTaskMemFree(Some(pidl as *const _));

            if ok {
                let nul = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
                let win_dir = normalize_dir_path(&String::from_utf16_lossy(&path_buf[..nul]));
                if win_dir.to_lowercase() == norm_parent_lower {
                    ensure_comment_column_on_view(&sv, has_comment);
                }
            }
        }
    }
}
