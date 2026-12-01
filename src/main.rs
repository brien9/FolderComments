#![windows_subsystem = "windows"]

mod com_server;
mod explorer_col;
mod folder_meta;
mod shell_reg;
mod theme;
mod ui;

use crate::folder_meta::{is_valid_directory, normalize_dir_path, to_wide_null};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{PCWSTR, w};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(first) = args.first() {
        let lower = first.to_lowercase();
        if lower == "--com-server" || lower == "-embedding" || lower == "/embedding" {
            com_server::run_com_server();
            return;
        }
        if lower == "--install" {
            if let Err(err) = shell_reg::enable_context_menu() {
                let msg = to_wide_null(&format!("注册 Win11 一级右键菜单失败：\n{err}"));
                unsafe {
                    MessageBoxW(None, PCWSTR(msg.as_ptr()), w!("文件夹备注"), MB_OK | MB_ICONERROR);
                }
                std::process::exit(1);
            }
            return;
        }
        if lower == "--uninstall" {
            if let Err(err) = shell_reg::disable_context_menu() {
                let msg = to_wide_null(&format!("卸载 Win11 一级右键菜单失败：\n{err}"));
                unsafe {
                    MessageBoxW(None, PCWSTR(msg.as_ptr()), w!("文件夹备注"), MB_OK | MB_ICONERROR);
                }
                std::process::exit(1);
            }
            return;
        }

        // 支持将文件夹直接拖到程序图标上或命令行传目录路径
        let candidate = normalize_dir_path(first);
        if is_valid_directory(&candidate) {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            ui::show_editor_window(&candidate, None);
            unsafe {
                CoUninitialize();
            }
            return;
        }
    }

    // 无参双击：打开极简管理窗口（支持拖拽文件夹、选文件夹、开关 Win11 一级右键菜单）
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    ui::show_manager_window();
    unsafe {
        CoUninitialize();
    }
}
