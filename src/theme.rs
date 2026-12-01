use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject, FF_DONTCARE, HBRUSH, HFONT, OUT_DEFAULT_PRECIS,
};
use windows::core::w;

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub bg: COLORREF,
    pub surface: COLORREF,
    pub border: COLORREF,
    pub border_focus: COLORREF,
    pub text: COLORREF,
    pub text_muted: COLORREF,
    pub text_placeholder: COLORREF,
    pub accent: COLORREF,
    pub accent_pressed: COLORREF,
    pub accent_text: COLORREF,
    pub btn_bg: COLORREF,
    pub btn_pressed: COLORREF,
    pub btn_border: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

impl ThemePalette {
    /// 护眼柔灰浅色主题：低眩光底色与柔和输入框
    pub const fn light() -> Self {
        Self {
            bg: rgb(0xE5, 0xE7, 0xEB),
            surface: rgb(0xF2, 0xF3, 0xF5),
            border: rgb(0xC4, 0xC9, 0xD2),
            border_focus: rgb(0x00, 0x67, 0xC0),
            text: rgb(0x1C, 0x1E, 0x21),
            text_muted: rgb(0x5A, 0x60, 0x6A),
            text_placeholder: rgb(0x94, 0x9B, 0xA6),
            accent: rgb(0x00, 0x67, 0xC0),
            accent_pressed: rgb(0x00, 0x4E, 0x92),
            accent_text: rgb(0xFF, 0xFF, 0xFF),
            btn_bg: rgb(0xEC, 0xEE, 0xF2),
            btn_pressed: rgb(0xD8, 0xDC, 0xE3),
            btn_border: rgb(0xC4, 0xC9, 0xD2),
        }
    }
}

pub struct ThemeResources {
    pub palette: ThemePalette,
    pub bg_brush: HBRUSH,
    pub surface_brush: HBRUSH,
    pub font_normal: HFONT,
    pub font_small: HFONT,
    pub font_semibold: HFONT,
    pub font_tooltip: HFONT,
    pub font_icon: HFONT,
}

impl ThemeResources {
    pub fn new(dpi: u32) -> Self {
        let palette = ThemePalette::light();
        unsafe {
            let bg_brush = CreateSolidBrush(palette.bg);
            let surface_brush = CreateSolidBrush(palette.surface);
            let font_normal = create_ui_font(dpi, 12, 400);
            let font_small = create_ui_font(dpi, 11, 400);
            let font_semibold = create_ui_font(dpi, 12, 600);
            let font_tooltip = create_ui_font(dpi, 11, 500);
            let font_icon = create_icon_font(dpi, 11, 700);
            Self {
                palette,
                bg_brush,
                surface_brush,
                font_normal,
                font_small,
                font_semibold,
                font_tooltip,
                font_icon,
            }
        }
    }
}

impl Drop for ThemeResources {
    fn drop(&mut self) {
        unsafe {
            if !self.bg_brush.0.is_null() {
                let _ = DeleteObject(self.bg_brush.into());
            }
            if !self.surface_brush.0.is_null() {
                let _ = DeleteObject(self.surface_brush.into());
            }
            if !self.font_normal.0.is_null() {
                let _ = DeleteObject(self.font_normal.into());
            }
            if !self.font_small.0.is_null() {
                let _ = DeleteObject(self.font_small.into());
            }
            if !self.font_semibold.0.is_null() {
                let _ = DeleteObject(self.font_semibold.into());
            }
            if !self.font_tooltip.0.is_null() {
                let _ = DeleteObject(self.font_tooltip.into());
            }
            if !self.font_icon.0.is_null() {
                let _ = DeleteObject(self.font_icon.into());
            }
        }
    }
}

pub fn apply_window_dwm_style(hwnd: HWND, palette: ThemePalette) {
    unsafe {
        let dark_val: i32 = 0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const DWM_WINDOW_CORNER_PREFERENCE as *const _,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        // 让 Win11 标题栏颜色与护眼柔灰底色融为一体，不再刺眼发白
        let caption_color: u32 = palette.bg.0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let text_color: u32 = palette.text.0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            &text_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

pub fn scale_dpi(px_at_96: i32, dpi: u32) -> i32 {
    (((px_at_96 as i64 * dpi as i64) + 48) / 96) as i32
}

unsafe fn create_ui_font(dpi: u32, px_at_96: i32, weight: i32) -> HFONT {
    let height = -(((px_at_96 as i64 * dpi as i64) + 48) / 96) as i32;
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Microsoft YaHei UI"),
        )
    }
}

/// Win11 原厂 Fluent 矢量图标字体（纯灰度抗锯齿，零锯齿零彩边）
unsafe fn create_icon_font(dpi: u32, px_at_96: i32, weight: i32) -> HFONT {
    let height = -(((px_at_96 as i64 * dpi as i64) + 48) / 96) as i32;
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Segoe Fluent Icons"),
        )
    }
}
