//! Native platform window chrome styling (Windows 10/11 dark title bar).

#[cfg(not(windows))]
pub(crate) fn apply_platform_window_chrome(_window: &slint::Window) {}

/// Packs 8-bit RGB channels into a Win32 `COLORREF` (`0x00BBGGRR`).
#[cfg(any(windows, test))]
pub(crate) const fn rgb_to_colorref(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[cfg(windows)]
pub(crate) fn apply_platform_window_chrome(window: &slint::Window) {
    use core::ffi::c_void;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, TRUE};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

    /// Legacy Windows 10 (pre-20H1) attribute ID for immersive dark mode.
    const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;
    /// Matches `Theme.bg-panel` (`#151513`) in `ui/theme.slint`.
    const CAPTION_COLOR: u32 = rgb_to_colorref(0x15, 0x15, 0x13);
    /// Matches `Theme.text-primary` (`#f6f6f4`) in `ui/theme.slint`.
    const TEXT_COLOR: u32 = rgb_to_colorref(0xf6, 0xf6, 0xf4);

    let window_handle = window.window_handle();
    let Ok(handle) = window_handle.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd: HWND = core::ptr::without_provenance_mut(win32.hwnd.get().cast_unsigned());
    // SAFETY: `IsWindow` accepts any `HWND` handle value and reports whether it
    // refers to an existing native window without dereferencing invalid handles.
    if unsafe { IsWindow(hwnd) } == 0 {
        return;
    }

    let dark_mode: i32 = TRUE;
    // SAFETY: `hwnd` was validated with `IsWindow(hwnd) != 0`; `&raw const dark_mode`
    // points to an initialized `i32` (`BOOL`) matching `size_of::<i32>()` bytes for
    // the duration of this synchronous Win32 call.
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE.cast_unsigned(),
            (&raw const dark_mode).cast::<c_void>(),
            size_of::<i32>() as u32,
        )
    };
    if hr < 0 {
        // SAFETY: Same validated `hwnd` and live `i32` stack storage as above; falls
        // back to the pre-20H1 Windows 10 dark-mode attribute ID when attribute 20 is
        // unsupported. Unsupported HRESULTs are intentionally ignored.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1,
                (&raw const dark_mode).cast::<c_void>(),
                size_of::<i32>() as u32,
            )
        };
    }

    let caption_color: u32 = CAPTION_COLOR;
    // SAFETY: `hwnd` was validated with `IsWindow(hwnd) != 0`; `&raw const caption_color`
    // points to an initialized `u32` (`COLORREF`) matching `size_of::<u32>()` bytes.
    // Unsupported HRESULTs on Windows 10 builds (< 22000) are intentionally ignored.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR.cast_unsigned(),
            (&raw const caption_color).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };

    let text_color: u32 = TEXT_COLOR;
    // SAFETY: `hwnd` was validated with `IsWindow(hwnd) != 0`; `&raw const text_color`
    // points to an initialized `u32` (`COLORREF`) matching `size_of::<u32>()` bytes.
    // Unsupported HRESULTs on Windows 10 builds (< 22000) are intentionally ignored.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR.cast_unsigned(),
            (&raw const text_color).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::rgb_to_colorref;

    const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    fn parse_png_dimensions(bytes: &[u8]) -> (u32, u32) {
        let (sig, rest) = bytes
            .split_first_chunk::<8>()
            .expect("PNG must contain 8-byte signature");
        assert_eq!(sig, &PNG_SIGNATURE, "invalid PNG magic signature");

        let (ihdr_header, rest) = rest
            .split_first_chunk::<8>()
            .expect("PNG must contain IHDR chunk header");
        let chunk_len = u32::from_be_bytes(*ihdr_header.first_chunk::<4>().expect("4-byte len"));
        let chunk_type = ihdr_header.last_chunk::<4>().expect("4-byte type");
        assert_eq!(chunk_type, b"IHDR", "first PNG chunk must be IHDR");
        assert!(chunk_len >= 8, "IHDR chunk too short");

        let (dims, _) = rest
            .split_first_chunk::<8>()
            .expect("IHDR must contain width and height");
        let width = u32::from_be_bytes(*dims.first_chunk::<4>().expect("4-byte width"));
        let height = u32::from_be_bytes(*dims.last_chunk::<4>().expect("4-byte height"));
        (width, height)
    }

    #[test]
    fn rgb_to_colorref_encodes_win32_bgr_order() {
        assert_eq!(rgb_to_colorref(0x15, 0x20, 0x13), 0x0013_2015);
        assert_eq!(rgb_to_colorref(0x15, 0x15, 0x13), 0x0013_1515);
        assert_eq!(rgb_to_colorref(0xf6, 0xf6, 0xf4), 0x00f4_f6f6);
        assert_eq!(rgb_to_colorref(0xff, 0x00, 0x00), 0x0000_00ff);
        assert_eq!(rgb_to_colorref(0x00, 0x00, 0xff), 0x00ff_0000);
    }

    #[test]
    fn app_icon_png_has_valid_header_and_256x256_dimensions() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/icons/app-icon.png");
        let bytes = std::fs::read(&path).expect("app-icon.png must exist and be readable");
        assert_eq!(parse_png_dimensions(&bytes), (256, 256));
    }

    #[test]
    fn app_icon_ico_contains_all_seven_expected_png_sizes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/icons/app-icon.ico");
        let bytes = std::fs::read(&path).expect("app-icon.ico must exist and be readable");

        let (header, mut entries) = bytes
            .split_first_chunk::<6>()
            .expect("ICO must contain 6-byte ICONDIR header");
        let reserved = u16::from_le_bytes([header[0], header[1]]);
        let ico_type = u16::from_le_bytes([header[2], header[3]]);
        let count = u16::from_le_bytes([header[4], header[5]]);
        assert_eq!(reserved, 0, "ICO reserved field must be 0");
        assert_eq!(ico_type, 1, "ICO type must be 1 (icon)");
        assert_eq!(count, 7, "ICO must embed exactly 7 image sizes");

        let mut sizes = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let (entry, rest) = entries
                .split_first_chunk::<16>()
                .expect("ICO directory entry must be 16 bytes");
            entries = rest;

            let width = if entry[0] == 0 {
                256u32
            } else {
                u32::from(entry[0])
            };
            let height = if entry[1] == 0 {
                256u32
            } else {
                u32::from(entry[1])
            };
            assert_eq!(width, height, "ICO frame must be square");

            let data_len = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
            let data_offset =
                u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
            let end = data_offset
                .checked_add(data_len)
                .expect("ICO frame range overflow");
            let frame = bytes
                .get(data_offset..end)
                .expect("ICO frame slice must be in bounds");
            assert_eq!(
                parse_png_dimensions(frame),
                (width, height),
                "embedded PNG dimensions must match ICO directory entry"
            );
            sizes.push(width);
        }

        sizes.sort_unstable();
        assert_eq!(sizes, vec![16, 24, 32, 48, 64, 128, 256]);
    }
}
