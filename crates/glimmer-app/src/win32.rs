use gpui::{ImageFrame, RenderImage, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::Duration;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetDeviceCaps, LOGPIXELSX,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongW,
    GetWindowThreadProcessId, HWND_TOPMOST, SW_SHOW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowLongW, SetWindowPos,
    ShowWindow, WS_CAPTION, WS_EX_WINDOWEDGE,
};

fn window_hwnd(window: &Window) -> Option<HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as HWND),
        _ => None,
    }
}

/// Disable Windows DWM non-client drop shadows, borders, and caption frame,
/// and clamp the HWND to the exact intended logical size (removing the stale
/// `WS_CAPTION` border offset added by `gpui_platform_windows`).
pub fn disable_shadow(window: &Window, width_px: f32, height_px: f32) {
    let Some(hwnd) = window_hwnd(window) else {
        return;
    };

    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let new_style = style & !WS_CAPTION;
        let new_ex_style = ex_style & !WS_EX_WINDOWEDGE;
        let scale = window.scale_factor();
        let target_w = (width_px * scale).round().max(1.0) as i32;
        let target_h = (height_px * scale).round().max(1.0) as i32;
        if new_style != style || new_ex_style != ex_style {
            SetWindowLongW(hwnd, GWL_STYLE, new_style as i32);
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex_style as i32);
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            target_w,
            target_h,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );

        let nc_policy: i32 = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as u32,
            (&raw const nc_policy).cast(),
            std::mem::size_of_val(&nc_policy) as u32,
        );
        let border_color: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&raw const border_color).cast(),
            std::mem::size_of_val(&border_color) as u32,
        );
    }
}

/// Reliably bring the launcher window to the foreground and focus it on Windows,
/// even when summoned by a global hotkey while another app owns foreground lock.
pub fn force_focus(window: &Window) {
    let Some(hwnd) = window_hwnd(window) else {
        return;
    };

    unsafe {
        let fg_hwnd = GetForegroundWindow();
        let fg_tid = if !fg_hwnd.is_null() {
            GetWindowThreadProcessId(fg_hwnd, null_mut())
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(fg_tid, cur_tid, 1) != 0;

        ShowWindow(hwnd, SW_SHOW);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);

        if attached {
            AttachThreadInput(fg_tid, cur_tid, 0);
        }
    }
}

/// Primary display DPI scale factor (e.g. `1.0`, `1.25`, `1.5`, `2.0`).
pub fn primary_scale_factor() -> f32 {
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(null_mut(), dc);
        if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 }
    }
}

/// Pre-blurred downsampled screen snapshot captured before opening the launcher.
pub struct BlurredBackdrop {
    width: usize,
    height: usize,
    /// Tightly packed top-down BGRA8 pixels.
    pixels: Vec<u8>,
}

impl BlurredBackdrop {
    /// Return a top-aligned `RenderImage` cropped to `visible_ratio` of the full height.
    /// Corner rounding is handled directly by GPUI's `.rounded(px(16.0)).squircle()` shader.
    pub fn slice(&self, visible_ratio: f32) -> Arc<RenderImage> {
        let vis_h = ((self.height as f32 * visible_ratio.clamp(0.0, 1.0)).round() as usize)
            .clamp(1, self.height);
        let w = self.width;
        let out = self.pixels[..w * vis_h * 4].to_vec();
        let frame = ImageFrame::from_bgra(w as u32, vis_h as u32, out, Duration::ZERO)
            .expect("valid backdrop frame");
        Arc::new(RenderImage::from_frames([frame]))
    }

    pub fn height(&self) -> usize {
        self.height
    }
}

/// Capture the physical screen region `(x, y, w, h)` via GDI `BitBlt` and return a
/// downsampled, 3-pass box-blurred backdrop buffer.
pub fn capture_blurred_backdrop(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    blur_radius: usize,
) -> Option<BlurredBackdrop> {
    if w <= 0 || h <= 0 {
        return None;
    }

    let mut raw = vec![0u8; (w as usize) * (h as usize) * 4];
    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        if bmp.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let old = SelectObject(mem_dc, bmp);
        let ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY) != 0;

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // negative height = top-down row order
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            },
            bmiColors: [std::mem::zeroed(); 1],
        };

        let dib_ok = ok
            && GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                raw.as_mut_ptr().cast(),
                &mut bmi,
                DIB_RGB_COLORS,
            ) != 0;

        SelectObject(mem_dc, old);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);

        if !dib_ok {
            return None;
        }
    }

    // Downsample 2x2 for faster, smoother Gaussian-like blur.
    let dw = (w as usize / 2).max(1);
    let dh = (h as usize / 2).max(1);
    let sw = w as usize;
    let mut small = vec![0u8; dw * dh * 4];
    for dy in 0..dh {
        let sy0 = dy * 2;
        let sy1 = (sy0 + 1).min(h as usize - 1);
        for dx in 0..dw {
            let sx0 = dx * 2;
            let sx1 = (sx0 + 1).min(sw - 1);
            let i00 = (sy0 * sw + sx0) * 4;
            let i10 = (sy0 * sw + sx1) * 4;
            let i01 = (sy1 * sw + sx0) * 4;
            let i11 = (sy1 * sw + sx1) * 4;
            let out = (dy * dw + dx) * 4;
            for c in 0..3 {
                let sum = raw[i00 + c] as u32
                    + raw[i10 + c] as u32
                    + raw[i01 + c] as u32
                    + raw[i11 + c] as u32;
                small[out + c] = (sum / 4) as u8;
            }
            small[out + 3] = 255;
        }
    }

    let r = blur_radius.max(1);
    let mut tmp = vec![0u8; small.len()];
    for _ in 0..3 {
        box_blur_h(&small, &mut tmp, dw, dh, r);
        box_blur_v(&tmp, &mut small, dw, dh, r);
    }

    Some(BlurredBackdrop {
        width: dw,
        height: dh,
        pixels: small,
    })
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for y in 0..h {
        let row = y * w;
        let mut sum = [0u32; 3];
        for i in 0..=r {
            let idx = (row + i.min(w - 1)) * 4;
            sum[0] += src[idx] as u32;
            sum[1] += src[idx + 1] as u32;
            sum[2] += src[idx + 2] as u32;
        }
        for i in 0..r {
            let idx = row * 4;
            sum[0] += src[idx] as u32;
            sum[1] += src[idx + 1] as u32;
            sum[2] += src[idx + 2] as u32;
            let _ = i;
        }
        for x in 0..w {
            let out = (row + x) * 4;
            dst[out] = (sum[0] / win) as u8;
            dst[out + 1] = (sum[1] / win) as u8;
            dst[out + 2] = (sum[2] / win) as u8;
            dst[out + 3] = 255;

            let rem_x = x.saturating_sub(r);
            let add_x = (x + r + 1).min(w - 1);
            let rem = (row + rem_x) * 4;
            let add = (row + add_x) * 4;
            sum[0] = sum[0] + src[add] as u32 - src[rem] as u32;
            sum[1] = sum[1] + src[add + 1] as u32 - src[rem + 1] as u32;
            sum[2] = sum[2] + src[add + 2] as u32 - src[rem + 2] as u32;
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for x in 0..w {
        let mut sum = [0u32; 3];
        for i in 0..=r {
            let idx = (i.min(h - 1) * w + x) * 4;
            sum[0] += src[idx] as u32;
            sum[1] += src[idx + 1] as u32;
            sum[2] += src[idx + 2] as u32;
        }
        for _ in 0..r {
            let idx = x * 4;
            sum[0] += src[idx] as u32;
            sum[1] += src[idx + 1] as u32;
            sum[2] += src[idx + 2] as u32;
        }
        for y in 0..h {
            let out = (y * w + x) * 4;
            dst[out] = (sum[0] / win) as u8;
            dst[out + 1] = (sum[1] / win) as u8;
            dst[out + 2] = (sum[2] / win) as u8;
            dst[out + 3] = 255;

            let rem_y = y.saturating_sub(r);
            let add_y = (y + r + 1).min(h - 1);
            let rem = (rem_y * w + x) * 4;
            let add = (add_y * w + x) * 4;
            sum[0] = sum[0] + src[add] as u32 - src[rem] as u32;
            sum[1] = sum[1] + src[add + 1] as u32 - src[rem + 1] as u32;
            sum[2] = sum[2] + src[add + 2] as u32 - src[rem + 2] as u32;
        }
    }
}
