use crate::folder_meta::{is_valid_directory, normalize_dir_path, to_wide_null};
use crate::ui;
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;
use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER, POINT};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoInitializeEx, CoRegisterClassObject,
    CoRevokeClassObject, CoTaskMemFree, CoUninitialize, IBindCtx, IClassFactory,
    IClassFactory_Impl, IServiceProvider, REGCLS_MULTIPLEUSE,
};
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl};
use windows::Win32::UI::Shell::{
    ECF_DEFAULT, ECS_ENABLED, ECS_HIDDEN, IEnumExplorerCommand,
    IExplorerCommand, IExplorerCommand_Impl, IFolderView,
    IPersistFolder2, IShellBrowser, IShellItemArray, SHGetPathFromIDListW, SHStrDupW,
    SID_STopLevelBrowser, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetCursorPos, GetMessageW, KillTimer, MSG, PostQuitMessage, SetTimer,
    TranslateMessage, WM_TIMER,
};
use windows::core::{BOOL, GUID, IUnknown, Interface, PCWSTR, PWSTR, Result, implement};

// 与 shell_reg.rs 中 AppxManifest.xml 完全一致的专属 CLSID
pub const CLSID_FOLDER_COMMENTS: GUID = GUID::from_u128(0x8f4d2a1c_6e3b_4a92_9c75_3b1e8d4f6a20);

const IDLE_TIMEOUT_MS: u64 = 25_000;

static START_INSTANT: OnceLock<Instant> = OnceLock::new();
static ACTIVE_WINDOWS: AtomicUsize = AtomicUsize::new(0);
static LAST_ACTIVITY_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    let base = START_INSTANT.get_or_init(Instant::now);
    base.elapsed().as_millis() as u64
}

fn touch_activity() {
    LAST_ACTIVITY_MS.store(now_ms(), Ordering::Relaxed);
}

fn dup_pwstr(s: &str) -> Result<PWSTR> {
    let w = to_wide_null(s);
    unsafe { SHStrDupW(PCWSTR(w.as_ptr())) }
}

fn resolve_directory_path(
    items: Option<&IShellItemArray>,
    site: Option<&IUnknown>,
) -> Option<String> {
    unsafe {
        if let Some(arr) = items {
            if let Ok(count) = arr.GetCount() {
                if count > 1 {
                    return None;
                }
                if count == 1 {
                    if let Ok(item) = arr.GetItemAt(0) {
                        if let Ok(pw) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                            let s = pw.to_string().ok();
                            CoTaskMemFree(Some(pw.0 as *const _));
                            if let Some(path) = s {
                                let norm = normalize_dir_path(&path);
                                if is_valid_directory(&norm) {
                                    return Some(norm);
                                }
                            }
                        }
                    }
                    return None;
                }
            }
        }

        // 右键文件夹内部空白处时，回退从 Site 获取当前目录
        if let Some(unk) = site {
            if let Ok(sp) = unk.cast::<IServiceProvider>() {
                if let Ok(sb) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) {
                    if let Ok(sv) = sb.QueryActiveShellView() {
                        if let Ok(fv) = sv.cast::<IFolderView>() {
                            if let Ok(pf) = fv.GetFolder::<IPersistFolder2>() {
                                if let Ok(pidl) = pf.GetCurFolder() {
                                    let mut buf = [0u16; 260];
                                    let ok = SHGetPathFromIDListW(pidl, &mut buf).as_bool();
                                    CoTaskMemFree(Some(pidl as *const _));
                                    if ok {
                                        let nul =
                                            buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                                        let norm = normalize_dir_path(&String::from_utf16_lossy(
                                            &buf[..nul],
                                        ));
                                        if is_valid_directory(&norm) {
                                            return Some(norm);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

#[implement(IExplorerCommand, IObjectWithSite)]
struct FolderCommentsCommand {
    site: RefCell<Option<IUnknown>>,
}

impl FolderCommentsCommand {
    fn new() -> Self {
        touch_activity();
        Self {
            site: RefCell::new(None),
        }
    }
}

impl IObjectWithSite_Impl for FolderCommentsCommand_Impl {
    fn SetSite(&self, punksite: windows_core::Ref<'_, IUnknown>) -> Result<()> {
        touch_activity();
        *self.site.borrow_mut() = punksite.cloned();
        Ok(())
    }

    fn GetSite(&self, riid: *const GUID, ppvsite: *mut *mut core::ffi::c_void) -> Result<()> {
        if ppvsite.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *ppvsite = core::ptr::null_mut();
        }
        let guard = self.site.borrow();
        let Some(ref unk) = *guard else {
            return Err(E_FAIL.into());
        };
        unsafe { unk.query(riid, ppvsite).ok() }
    }
}

impl IExplorerCommand_Impl for FolderCommentsCommand_Impl {
    fn GetTitle(&self, _psiitemarray: windows_core::Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        touch_activity();
        dup_pwstr("文件夹备注")
    }

    fn GetIcon(&self, _psiitemarray: windows_core::Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        touch_activity();
        let exe_path = std::env::current_exe()
            .ok()
            .map(|p| format!("{},-101", p.to_string_lossy()))
            .unwrap_or_else(|| "imageres.dll,-5302".to_string());
        dup_pwstr(&exe_path)
    }

    fn GetToolTip(&self, _psiitemarray: windows_core::Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        touch_activity();
        dup_pwstr("编辑文件夹备注，保存后自动显示备注列")
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        touch_activity();
        Ok(CLSID_FOLDER_COMMENTS)
    }

    fn GetState(
        &self,
        psiitemarray: windows_core::Ref<'_, IShellItemArray>,
        _foktobeslow: BOOL,
    ) -> Result<u32> {
        touch_activity();
        let site_guard = self.site.borrow();
        if psiitemarray.is_none() && site_guard.is_none() {
            return Ok(ECS_ENABLED.0 as u32);
        }
        if resolve_directory_path(psiitemarray.as_ref(), site_guard.as_ref()).is_some() {
            Ok(ECS_ENABLED.0 as u32)
        } else {
            Ok(ECS_HIDDEN.0 as u32)
        }
    }

    fn Invoke(
        &self,
        psiitemarray: windows_core::Ref<'_, IShellItemArray>,
        _pbc: windows_core::Ref<'_, IBindCtx>,
    ) -> Result<()> {
        touch_activity();
        let site_guard = self.site.borrow();
        let Some(dir) = resolve_directory_path(psiitemarray.as_ref(), site_guard.as_ref()) else {
            return Ok(());
        };
        drop(site_guard);

        let mut cursor = POINT::default();
        let anchor = unsafe {
            if GetCursorPos(&mut cursor).is_ok() {
                Some(cursor)
            } else {
                None
            }
        };

        // 在当前已热启的进程内直接拉起 UI 线程，实现毫秒级零延迟弹窗
        ACTIVE_WINDOWS.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            ui::show_editor_window(&dir, anchor);
            unsafe {
                CoUninitialize();
            }
            touch_activity();
            ACTIVE_WINDOWS.fetch_sub(1, Ordering::SeqCst);
        });

        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct FolderCommentsFactory;

impl IClassFactory_Impl for FolderCommentsFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: windows_core::Ref<'_, IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if ppvobject.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *ppvobject = core::ptr::null_mut();
        }
        if punkouter.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let cmd: IExplorerCommand = FolderCommentsCommand::new().into();
        unsafe { cmd.query(riid, ppvobject).ok() }
    }

    fn LockServer(&self, _flock: BOOL) -> Result<()> {
        touch_activity();
        Ok(())
    }
}

pub fn run_com_server() {
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        touch_activity();

        let factory: IClassFactory = FolderCommentsFactory.into();
        let factory_unk: IUnknown = factory.into();
        let Ok(cookie) = CoRegisterClassObject(
            &CLSID_FOLDER_COMMENTS,
            &factory_unk,
            CLSCTX_LOCAL_SERVER,
            REGCLS_MULTIPLEUSE,
        ) else {
            CoUninitialize();
            return;
        };

        // 每 5 秒巡检一次空闲超时，无弹窗且无交互超过 25 秒自动退出
        let timer_id = SetTimer(None, 0, 5000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && msg.hwnd.0.is_null() {
                let active = ACTIVE_WINDOWS.load(Ordering::SeqCst);
                let elapsed = now_ms().saturating_sub(LAST_ACTIVITY_MS.load(Ordering::Relaxed));
                if active == 0 && elapsed >= IDLE_TIMEOUT_MS {
                    PostQuitMessage(0);
                    break;
                }
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if timer_id != 0 {
            let _ = KillTimer(None, timer_id);
        }
        let _ = CoRevokeClassObject(cookie);
        CoUninitialize();
    }
}
