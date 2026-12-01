use crate::explorer_col::notify_and_ensure_comment_column;
use crate::folder_meta::{
    folder_display_name, is_dir_in_user_path, normalize_dir_path, read_folder_comment,
    set_dir_in_user_path, to_wide_null, write_folder_comment,
};
use crate::shell_reg::{disable_context_menu, enable_context_menu, is_context_menu_enabled};
use crate::theme::{ThemeResources, apply_window_dwm_style, scale_dpi};
use std::sync::Once;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_WINDOW, CreatePen, CreateSolidBrush, DT_CENTER, DT_LEFT, DT_SINGLELINE,
    DT_TOP, DT_VCENTER, DT_WORDBREAK, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetMonitorInfoW, HDC, HFONT, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, PAINTSTRUCT, PS_SOLID, ReleaseDC, RoundRect, SelectObject, SetBkColor,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::{SS_LEFT, SS_NOTIFY, SS_PATHELLIPSIS};
use windows::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, DRAWITEMSTRUCT, EM_SETSEL, ICC_STANDARD_CLASSES,
    ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, ODS_FOCUS, ODS_SELECTED,
    TOOLTIPS_CLASSW, TTDT_INITIAL, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETDELAYTIME,
    TTM_SETMAXTIPWIDTH, TTM_SETTIPTEXTCOLOR, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_ESCAPE, VK_MENU, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_OWNERDRAW, CS_HREDRAW, CS_VREDRAW,
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EN_CHANGE, EN_KILLFOCUS,
    EN_SETFOCUS, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GWLP_USERDATA, GetClientRect,
    GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, HMENU, ICON_BIG, ICON_SMALL, IDC_ARROW, IMAGE_ICON, LR_DEFAULTSIZE,
    LR_SHARED, LoadCursorW, LoadImageW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, MoveWindow,
    PostQuitMessage, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOW, SWP_NOZORDER,
    SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_KEYDOWN, WM_NCDESTROY,
    WM_PAINT, WM_SETFONT, WM_SETICON, WM_SETTEXT, WM_SYSKEYDOWN, WNDCLASSEXW, WS_CAPTION, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_TOPMOST, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_TABSTOP,
};
use windows::core::{PCWSTR, PWSTR, w};

const WINDOW_CLASS: PCWSTR = w!("FolderCommentsMainWindowClass");
const IDI_APP: usize = 101;

// 控件 ID
const ID_PATH_LABEL: i32 = 1001;
const ID_EDIT_COMMENT: i32 = 1002;
const ID_BTN_SAVE: i32 = 1003;
const ID_BTN_CANCEL: i32 = 1004;
const ID_BTN_CLEAR: i32 = 1005;
const ID_BTN_EXPAND: i32 = 1006;
const ID_CHK_PATH: i32 = 1007;
const ID_CHK_MENU: i32 = 1008;

const EDIT_SUBCLASS_ID: usize = 1;

// 96 DPI 固定尺寸（窗口大小始终不变，无任何拉伸动作）
const EDITOR_W: i32 = 328;
const EDITOR_H: i32 = 168;
const MANAGER_W: i32 = 348;
const MANAGER_H: i32 = 104;

static REGISTER_CLASS_ONCE: Once = Once::new();

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowMode {
    Editor,
    Manager,
}

struct WindowState {
    mode: WindowMode,
    target_dir: String,
    initial_comment: String,
    initial_in_path: bool,
    path_option_visible: bool,
    edit_focused: bool,
    dpi: u32,
    theme: ThemeResources,
    hwnd_path: HWND,
    hwnd_edit: HWND,
    hwnd_btn_save: HWND,
    hwnd_btn_cancel: HWND,
    hwnd_btn_clear: HWND,
    hwnd_btn_expand: HWND,
    hwnd_chk_path: HWND,
    hwnd_chk_menu: HWND,
    edit_frame_rect: RECT,
}

fn ensure_window_class(hinst: HINSTANCE) {
    REGISTER_CLASS_ONCE.call_once(|| unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_WIN95_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH((COLOR_WINDOW.0 + 1) as *mut _),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
    });
}

fn get_edit_text(hwnd_edit: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd_edit);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd_edit, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

fn set_window_text(hwnd: HWND, text: &str) {
    let w = to_wide_null(text);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
    }
}

fn set_checkbox(hwnd_chk: HWND, checked: bool) {
    let state = if checked { BST_CHECKED.0 } else { BST_UNCHECKED.0 };
    unsafe {
        let _ = SendMessageW(hwnd_chk, BM_SETCHECK, Some(WPARAM(state as usize)), None);
    }
}

fn is_checkbox_checked(hwnd_chk: HWND) -> bool {
    let res = unsafe { SendMessageW(hwnd_chk, BM_GETCHECK, None, None) };
    res.0 as u32 == BST_CHECKED.0
}

fn set_control_visible(hwnd: HWND, visible: bool) {
    if !hwnd.0.is_null() {
        unsafe {
            let _ = ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
        }
    }
}

fn attach_tooltip(
    owner: HWND,
    hinst: HINSTANCE,
    target: HWND,
    text: &str,
    font: HFONT,
    text_color: u32,
    max_width: isize,
) {
    if target.0.is_null() || text.is_empty() {
        return;
    }
    unsafe {
        let Ok(tip) = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            Some(hinst),
            None,
        ) else {
            return;
        };

        let mut text_w = to_wide_null(text);
        let ti = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: owner,
            uId: target.0 as usize,
            lpszText: PWSTR(text_w.as_mut_ptr()),
            ..Default::default()
        };

        let _ = SendMessageW(
            tip,
            TTM_ADDTOOLW,
            None,
            Some(LPARAM(&ti as *const TTTOOLINFOW as isize)),
        );
        let _ = SendMessageW(tip, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        let _ = SendMessageW(tip, TTM_SETTIPTEXTCOLOR, Some(WPARAM(text_color as usize)), None);
        let _ = SendMessageW(tip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(max_width)));
        let _ = SendMessageW(
            tip,
            TTM_SETDELAYTIME,
            Some(WPARAM(TTDT_INITIAL as usize)),
            Some(LPARAM(220)),
        );
    }
}

fn compute_window_outer_size(
    client_w: i32,
    client_h: i32,
    style: WINDOW_STYLE,
    dpi: u32,
) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: client_w,
        bottom: client_h,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rc, style, false, WINDOW_EX_STYLE(0), dpi);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn compute_window_position(outer_w: i32, outer_h: i32, anchor: Option<POINT>) -> (i32, i32) {
    unsafe {
        let ref_pt = anchor.unwrap_or_else(|| {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            pt
        });
        let hmon = MonitorFromPoint(ref_pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }
        };

        let (mut x, mut y) = if let Some(pt) = anchor {
            (pt.x + 12, pt.y + 12)
        } else {
            (
                work.left + (work.right - work.left - outer_w) / 2,
                work.top + (work.bottom - work.top - outer_h) / 2,
            )
        };

        let margin = 12;
        if x + outer_w > work.right - margin {
            x = work.right - outer_w - margin;
        }
        if y + outer_h > work.bottom - margin {
            y = work.bottom - outer_h - margin;
        }
        if x < work.left + margin {
            x = work.left + margin;
        }
        if y < work.top + margin {
            y = work.top + margin;
        }
        (x, y)
    }
}

fn layout_controls(hwnd: HWND, st: &mut WindowState) {
    let dpi = st.dpi;
    let s = |px: i32| scale_dpi(px, dpi);
    let pad = s(12);

    unsafe {
        match st.mode {
            WindowMode::Editor => {
                let main_w = s(EDITOR_W) - pad * 2;

                set_control_visible(st.hwnd_chk_menu, false);

                set_control_visible(st.hwnd_path, true);
                set_control_visible(st.hwnd_edit, true);
                set_control_visible(st.hwnd_btn_save, true);
                set_control_visible(st.hwnd_btn_cancel, true);
                set_control_visible(st.hwnd_btn_clear, true);
                set_control_visible(st.hwnd_btn_expand, true);
                set_control_visible(st.hwnd_chk_path, st.path_option_visible);

                let _ = MoveWindow(st.hwnd_path, pad, s(10), main_w, s(16), true);

                let frame_top = s(31);
                let frame_h = s(68);
                st.edit_frame_rect = RECT {
                    left: pad,
                    top: frame_top,
                    right: pad + main_w,
                    bottom: frame_top + frame_h,
                };
                let inset_x = s(7);
                let inset_y = s(6);
                let _ = MoveWindow(
                    st.hwnd_edit,
                    pad + inset_x,
                    frame_top + inset_y,
                    main_w - inset_x * 2,
                    frame_h - inset_y * 2,
                    true,
                );

                let y_btn = frame_top + frame_h + s(9);
                let btn_h = s(27);
                let gap = s(6);
                let w_save = s(94);
                let w_cancel = s(62);
                let w_clear = s(62);

                let _ = MoveWindow(st.hwnd_btn_save, pad, y_btn, w_save, btn_h, true);
                let _ = MoveWindow(
                    st.hwnd_btn_cancel,
                    pad + w_save + gap,
                    y_btn,
                    w_cancel,
                    btn_h,
                    true,
                );
                let _ = MoveWindow(
                    st.hwnd_btn_clear,
                    pad + w_save + gap + w_cancel + gap,
                    y_btn,
                    w_clear,
                    btn_h,
                    true,
                );

                // 按钮行下方固定位置：左下角清晰矢量折叠标，点击后在其右侧原地显隐 PATH 选项
                let y_toggle = y_btn + btn_h + s(6);
                let _ = MoveWindow(st.hwnd_btn_expand, pad, y_toggle, s(22), s(20), true);
                let _ = MoveWindow(
                    st.hwnd_chk_path,
                    pad + s(26),
                    y_toggle,
                    main_w - s(26),
                    s(20),
                    true,
                );
            }
            WindowMode::Manager => {
                let inner_w = s(MANAGER_W) - s(28);

                set_control_visible(st.hwnd_edit, false);
                set_control_visible(st.hwnd_btn_save, false);
                set_control_visible(st.hwnd_btn_cancel, false);
                set_control_visible(st.hwnd_btn_clear, false);
                set_control_visible(st.hwnd_btn_expand, false);
                set_control_visible(st.hwnd_chk_path, false);

                set_control_visible(st.hwnd_path, true);
                set_control_visible(st.hwnd_chk_menu, true);

                let _ = MoveWindow(st.hwnd_path, s(14), s(14), inner_w, s(42), true);
                let _ = MoveWindow(st.hwnd_chk_menu, s(14), s(64), inner_w, s(22), true);
            }
        }
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

fn handle_save_and_close(hwnd: HWND, st: &WindowState) {
    if st.mode != WindowMode::Editor || st.target_dir.is_empty() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    }

    let new_comment = get_edit_text(st.hwnd_edit);
    let new_trimmed = new_comment.trim().to_string();
    let old_trimmed = st.initial_comment.trim().to_string();
    let comment_changed = new_trimmed != old_trimmed;

    if comment_changed || !new_trimmed.is_empty() {
        if let Err(e) = write_folder_comment(&st.target_dir, &new_trimmed) {
            let msg = to_wide_null(&format!("写入文件夹备注失败：\n{e}"));
            unsafe {
                MessageBoxW(
                    Some(hwnd),
                    PCWSTR(msg.as_ptr()),
                    w!("文件夹备注"),
                    MB_OK | MB_ICONERROR,
                );
            }
            return;
        }
    }

    let want_path = is_checkbox_checked(st.hwnd_chk_path);
    if want_path != st.initial_in_path {
        let _ = set_dir_in_user_path(&st.target_dir, want_path);
    }

    let target_dir = st.target_dir.clone();
    let has_comment = !new_trimmed.is_empty();

    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    notify_and_ensure_comment_column(&target_dir, has_comment);
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn handle_toggle_context_menu(hwnd: HWND, st: &WindowState) {
    let want_enable = is_checkbox_checked(st.hwnd_chk_menu);
    let result = if want_enable {
        enable_context_menu()
    } else {
        disable_context_menu()
    };

    if let Err(err) = result {
        set_checkbox(st.hwnd_chk_menu, !want_enable);
        let msg = to_wide_null(&format!("操作 Win11 右键菜单失败：\n{err}"));
        unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(msg.as_ptr()),
                w!("文件夹备注"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn draw_modern_button(dis: &DRAWITEMSTRUCT, st: &WindowState) {
    let id = dis.CtlID as i32;
    let is_primary = id == ID_BTN_SAVE;
    let is_toggle = id == ID_BTN_EXPAND;
    let pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;
    let focused = (dis.itemState.0 & ODS_FOCUS.0) != 0;
    let p = st.theme.palette;

    unsafe {
        let hdc = dis.hDC;
        let rc = dis.rcItem;
        let _ = FillRect(hdc, &rc, st.theme.bg_brush);

        if is_toggle {
            // 使用 Win11 原厂 Segoe Fluent Icons 抗锯齿矢量折线图标：收起 > (E76C)，展开 ∨ (E70D)
            let mut glyph: [u16; 1] = [if st.path_option_visible { 0xE70D } else { 0xE76C }];
            let old_font = SelectObject(hdc, st.theme.font_icon.into());
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, if pressed { p.text } else { p.text_muted });
            let mut trc = rc;
            let _ = DrawTextW(hdc, &mut glyph, &mut trc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let _ = SelectObject(hdc, old_font);
            return;
        }

        let (bg_color, border_color, text_color) = if is_primary {
            let bg = if pressed { p.accent_pressed } else { p.accent };
            (bg, bg, p.accent_text)
        } else {
            let bg = if pressed { p.btn_pressed } else { p.btn_bg };
            let br = if focused { p.border_focus } else { p.btn_border };
            (bg, br, p.text)
        };

        let radius = scale_dpi(5, st.dpi);
        let brush = CreateSolidBrush(bg_color);
        let pen = CreatePen(PS_SOLID, 1, border_color);
        let old_brush = SelectObject(hdc, brush.into());
        let old_pen = SelectObject(hdc, pen.into());
        let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
        let _ = SelectObject(hdc, old_brush);
        let _ = SelectObject(hdc, old_pen);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());

        let mut text_buf = [0u16; 64];
        let len = GetWindowTextW(dis.hwndItem, &mut text_buf) as usize;
        if len > 0 {
            let font = if is_primary {
                st.theme.font_semibold
            } else {
                st.theme.font_normal
            };
            let old_font = SelectObject(hdc, font.into());
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, text_color);
            let mut trc = rc;
            let _ = DrawTextW(
                hdc,
                &mut text_buf[..len],
                &mut trc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            let _ = SelectObject(hdc, old_font);
        }
    }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid_subclass: usize,
    ref_data: usize,
) -> LRESULT {
    let parent = HWND(ref_data as *mut _);
    match msg {
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let shift_down = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
            let ctrl_down = unsafe { (GetKeyState(0x11) as u16 & 0x8000) != 0 };

            if vk == VK_RETURN.0 && !shift_down {
                unsafe {
                    let _ = SendMessageW(
                        parent,
                        WM_COMMAND,
                        Some(WPARAM(((BN_CLICKED as usize) << 16) | (ID_BTN_SAVE as usize))),
                        None,
                    );
                }
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                unsafe {
                    let _ = SendMessageW(parent, WM_CLOSE, None, None);
                }
                return LRESULT(0);
            }
            if ctrl_down && (vk == b'A' as u16) {
                unsafe {
                    let _ = SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
                return LRESULT(0);
            }
        }
        WM_SYSKEYDOWN => {
            let vk = wparam.0 as u16;
            let alt_down = unsafe { (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 };
            if alt_down && (vk == b'C' as u16) {
                unsafe {
                    let _ = SendMessageW(
                        parent,
                        WM_COMMAND,
                        Some(WPARAM(((BN_CLICKED as usize) << 16) | (ID_BTN_CLEAR as usize))),
                        None,
                    );
                }
                return LRESULT(0);
            }
        }
        WM_CHAR => {
            let ch = wparam.0 as u32;
            let shift_down = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
            if (ch == 0x0D || ch == 0x0A) && !shift_down {
                return LRESULT(0);
            }
            if ch == 0x1B || ch == 0x01 {
                return LRESULT(0);
            }
        }
        WM_PAINT => {
            let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            // 多行 Edit 不支持 EM_SETCUEBANNER，为空时自绘淡淡占位提示语
            if unsafe { GetWindowTextLengthW(hwnd) } == 0 {
                let state_ptr = unsafe { GetWindowLongPtrW(parent, GWLP_USERDATA) as *const WindowState };
                if !state_ptr.is_null() {
                    let st = unsafe { &*state_ptr };
                    unsafe {
                        let hdc = GetDC(Some(hwnd));
                        if !hdc.0.is_null() {
                            let mut rc = RECT::default();
                            let _ = GetClientRect(hwnd, &mut rc);
                            rc.left += scale_dpi(2, st.dpi);
                            rc.top += scale_dpi(1, st.dpi);
                            let old_font = SelectObject(hdc, st.theme.font_normal.into());
                            SetBkMode(hdc, TRANSPARENT);
                            SetTextColor(hdc, st.theme.palette.text_placeholder);
                            let mut tip: Vec<u16> =
                                "在此输入备注，保存后自动显示备注列".encode_utf16().collect();
                            let _ = DrawTextW(
                                hdc,
                                &mut tip,
                                &mut rc,
                                DT_LEFT | DT_TOP | DT_WORDBREAK,
                            );
                            let _ = SelectObject(hdc, old_font);
                            let _ = ReleaseDC(Some(hwnd), hdc);
                        }
                    }
                }
            }
            return res;
        }
        WM_SETTEXT => {
            let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, true);
            }
            return res;
        }
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_subclass_proc), EDIT_SUBCLASS_ID);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState };

    match msg {
        WM_PAINT => {
            if !state_ptr.is_null() {
                let st = unsafe { &*state_ptr };
                unsafe {
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let _ = FillRect(hdc, &rc, st.theme.bg_brush);

                    if st.mode == WindowMode::Editor {
                        let p = st.theme.palette;
                        let border_col = if st.edit_focused { p.border_focus } else { p.border };
                        let pen_w = if st.edit_focused { 2 } else { 1 };
                        let pen = CreatePen(PS_SOLID, pen_w, border_col);
                        let old_pen = SelectObject(hdc, pen.into());
                        let old_brush = SelectObject(hdc, st.theme.surface_brush.into());
                        let r = scale_dpi(5, st.dpi);
                        let mut fr = st.edit_frame_rect;
                        if pen_w > 1 {
                            fr.left += 1;
                            fr.top += 1;
                            fr.right -= 1;
                            fr.bottom -= 1;
                        }
                        let _ = RoundRect(hdc, fr.left, fr.top, fr.right, fr.bottom, r, r);
                        let _ = SelectObject(hdc, old_brush);
                        let _ = SelectObject(hdc, old_pen);
                        let _ = DeleteObject(pen.into());
                    }

                    let _ = EndPaint(hwnd, &ps);
                }
                return LRESULT(0);
            }
        }
        WM_CTLCOLOREDIT => {
            if !state_ptr.is_null() {
                let st = unsafe { &*state_ptr };
                let hdc = HDC(wparam.0 as *mut _);
                unsafe {
                    SetTextColor(hdc, st.theme.palette.text);
                    SetBkColor(hdc, st.theme.palette.surface);
                }
                return LRESULT(st.theme.surface_brush.0 as isize);
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            if !state_ptr.is_null() {
                let st = unsafe { &*state_ptr };
                let hdc = HDC(wparam.0 as *mut _);
                let ctrl = HWND(lparam.0 as *mut _);
                let use_muted = ctrl == st.hwnd_path && st.mode == WindowMode::Editor;
                unsafe {
                    SetTextColor(
                        hdc,
                        if use_muted {
                            st.theme.palette.text_muted
                        } else {
                            st.theme.palette.text
                        },
                    );
                    SetBkColor(hdc, st.theme.palette.bg);
                }
                return LRESULT(st.theme.bg_brush.0 as isize);
            }
        }
        WM_DRAWITEM => {
            if !state_ptr.is_null() {
                let st = unsafe { &*state_ptr };
                let dis = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
                draw_modern_button(dis, st);
                return LRESULT(1);
            }
        }
        WM_COMMAND => {
            if !state_ptr.is_null() {
                let st = unsafe { &mut *state_ptr };
                let id = (wparam.0 & 0xFFFF) as i32;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;

                if id == ID_EDIT_COMMENT {
                    if code == EN_SETFOCUS {
                        st.edit_focused = true;
                        let mut inv = st.edit_frame_rect;
                        inv.left -= 2;
                        inv.top -= 2;
                        inv.right += 2;
                        inv.bottom += 2;
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), Some(&inv), true);
                        }
                        return LRESULT(0);
                    } else if code == EN_KILLFOCUS {
                        st.edit_focused = false;
                        let mut inv = st.edit_frame_rect;
                        inv.left -= 2;
                        inv.top -= 2;
                        inv.right += 2;
                        inv.bottom += 2;
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), Some(&inv), true);
                        }
                        return LRESULT(0);
                    } else if code == EN_CHANGE {
                        unsafe {
                            let _ = InvalidateRect(Some(st.hwnd_edit), None, true);
                        }
                        return LRESULT(0);
                    }
                }

                if code == BN_CLICKED {
                    match id {
                        ID_BTN_SAVE => {
                            handle_save_and_close(hwnd, st);
                            return LRESULT(0);
                        }
                        ID_BTN_CANCEL => {
                            unsafe {
                                let _ = DestroyWindow(hwnd);
                            }
                            return LRESULT(0);
                        }
                        ID_BTN_CLEAR => {
                            set_window_text(st.hwnd_edit, "");
                            unsafe {
                                let _ = SetFocus(Some(st.hwnd_edit));
                            }
                            return LRESULT(0);
                        }
                        ID_BTN_EXPAND => {
                            // 原地显隐 PATH 选项，窗口尺寸完全不变
                            st.path_option_visible = !st.path_option_visible;
                            set_window_text(
                                st.hwnd_btn_expand,
                                if st.path_option_visible { "◂" } else { "▸" },
                            );
                            set_control_visible(st.hwnd_chk_path, st.path_option_visible);
                            unsafe {
                                let _ = InvalidateRect(Some(st.hwnd_btn_expand), None, true);
                            }
                            return LRESULT(0);
                        }
                        ID_CHK_MENU => {
                            handle_toggle_context_menu(hwnd, st);
                            return LRESULT(0);
                        }
                        _ => {}
                    }
                }
            }
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            if !state_ptr.is_null() {
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(state_ptr));
                }
            }
        }
        _ => {}
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn create_and_run_window(initial_dir: Option<&str>, anchor: Option<POINT>) {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        ensure_window_class(hinst);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let title_w = to_wide_null("文件夹备注");

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WINDOW_CLASS,
            PCWSTR(title_w.as_ptr()),
            style,
            0,
            0,
            340,
            170,
            None,
            None,
            Some(hinst),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };

        let dpi = {
            let d = GetDpiForWindow(hwnd);
            if d == 0 { 96 } else { d }
        };
        let theme = ThemeResources::new(dpi);
        apply_window_dwm_style(hwnd, theme.palette);

        let icon_id = PCWSTR(IDI_APP as *const u16);
        if let Ok(hico) = LoadImageW(
            Some(hinst),
            icon_id,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        ) {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(hico.0 as isize)),
            );
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(hico.0 as isize)),
            );
        }

        let mk_ctrl = |class: PCWSTR, text: &str, ctrl_style: WINDOW_STYLE, id: i32| -> HWND {
            let tw = to_wide_null(text);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                PCWSTR(tw.as_ptr()),
                WS_CHILD | ctrl_style,
                0,
                0,
                10,
                10,
                Some(hwnd),
                Some(HMENU(id as isize as *mut _)),
                Some(hinst),
                None,
            )
            .unwrap_or_default()
        };

        let mode = if initial_dir.is_some() {
            WindowMode::Editor
        } else {
            WindowMode::Manager
        };

        let path_style = if mode == WindowMode::Editor {
            WINDOW_STYLE(SS_LEFT.0 | SS_PATHELLIPSIS.0 | SS_NOTIFY.0)
        } else {
            WINDOW_STYLE(SS_LEFT.0)
        };
        let hwnd_path = mk_ctrl(w!("STATIC"), "", path_style, ID_PATH_LABEL);

        let hwnd_edit = mk_ctrl(
            w!("EDIT"),
            "",
            WS_TABSTOP | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32),
            ID_EDIT_COMMENT,
        );
        let hwnd_btn_save = mk_ctrl(
            w!("BUTTON"),
            "保存 (Enter)",
            WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            ID_BTN_SAVE,
        );
        let hwnd_btn_cancel = mk_ctrl(
            w!("BUTTON"),
            "取消",
            WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            ID_BTN_CANCEL,
        );
        let hwnd_btn_clear = mk_ctrl(
            w!("BUTTON"),
            "清空",
            WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            ID_BTN_CLEAR,
        );
        let hwnd_btn_expand = mk_ctrl(
            w!("BUTTON"),
            "▸",
            WINDOW_STYLE(BS_OWNERDRAW as u32),
            ID_BTN_EXPAND,
        );
        let hwnd_chk_path = mk_ctrl(
            w!("BUTTON"),
            "添加到用户 PATH",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            ID_CHK_PATH,
        );
        let hwnd_chk_menu = mk_ctrl(
            w!("BUTTON"),
            "启用 Win11 一级右键菜单",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            ID_CHK_MENU,
        );

        for ctrl in [hwnd_edit, hwnd_chk_path, hwnd_chk_menu] {
            let _ = SendMessageW(
                ctrl,
                WM_SETFONT,
                Some(WPARAM(theme.font_normal.0 as usize)),
                Some(LPARAM(1)),
            );
        }
        let path_font = if mode == WindowMode::Editor {
            theme.font_small
        } else {
            theme.font_normal
        };
        let _ = SendMessageW(
            hwnd_path,
            WM_SETFONT,
            Some(WPARAM(path_font.0 as usize)),
            Some(LPARAM(1)),
        );

        let _ = SetWindowSubclass(
            hwnd_edit,
            Some(edit_subclass_proc),
            EDIT_SUBCLASS_ID,
            hwnd.0 as usize,
        );

        let mut state = Box::new(WindowState {
            mode,
            target_dir: String::new(),
            initial_comment: String::new(),
            initial_in_path: false,
            path_option_visible: false,
            edit_focused: true,
            dpi,
            theme,
            hwnd_path,
            hwnd_edit,
            hwnd_btn_save,
            hwnd_btn_cancel,
            hwnd_btn_clear,
            hwnd_btn_expand,
            hwnd_chk_path,
            hwnd_chk_menu,
            edit_frame_rect: RECT::default(),
        });

        let (init_client_w, init_client_h) = if mode == WindowMode::Editor {
            (scale_dpi(EDITOR_W, dpi), scale_dpi(EDITOR_H, dpi))
        } else {
            (scale_dpi(MANAGER_W, dpi), scale_dpi(MANAGER_H, dpi))
        };
        let (outer_w, outer_h) = compute_window_outer_size(init_client_w, init_client_h, style, dpi);
        let (pos_x, pos_y) = compute_window_position(outer_w, outer_h, anchor);
        let _ = SetWindowPos(hwnd, None, pos_x, pos_y, outer_w, outer_h, SWP_NOZORDER);

        if let Some(dir) = initial_dir {
            let norm = normalize_dir_path(dir);
            state.target_dir = norm.clone();
            let title = format!("文件夹备注 - {}", folder_display_name(&norm));
            set_window_text(hwnd, &title);
            set_window_text(hwnd_path, &norm);

            let tip_font = state.theme.font_tooltip;
            let tip_color = state.theme.palette.text.0;
            attach_tooltip(
                hwnd,
                hinst,
                hwnd_path,
                &norm,
                tip_font,
                tip_color,
                scale_dpi(340, dpi) as isize,
            );
            attach_tooltip(
                hwnd,
                hinst,
                hwnd_chk_path,
                "将该目录添加至当前用户的 PATH 环境变量，\r\n可在命令行或“运行”中直接调用其中的可执行程序。",
                tip_font,
                tip_color,
                scale_dpi(270, dpi) as isize,
            );

            let comment = read_folder_comment(&norm);
            state.initial_comment = comment.clone();
            set_window_text(hwnd_edit, &comment);

            let in_path = is_dir_in_user_path(&norm);
            state.initial_in_path = in_path;
            set_checkbox(hwnd_chk_path, in_path);
        } else {
            set_window_text(hwnd, "文件夹备注");
            set_window_text(
                hwnd_path,
                "右键任意文件夹点击「文件夹备注」即可编辑。\r\n备注不会影响文件夹原始时间信息。",
            );
            set_checkbox(hwnd_chk_menu, is_context_menu_enabled());
        }

        layout_controls(hwnd, &mut state);

        let raw_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr as isize);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        if mode == WindowMode::Editor {
            let _ = SetFocus(Some(hwnd_edit));
            let _ = SendMessageW(hwnd_edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn show_editor_window(dir: &str, anchor: Option<POINT>) {
    create_and_run_window(Some(dir), anchor);
}

pub fn show_manager_window() {
    create_and_run_window(None, None);
}
