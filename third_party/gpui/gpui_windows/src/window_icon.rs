use std::cell::Cell;

use image::{RgbaImage, imageops::FilterType};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        WindowsAndMessaging::{
            CreateIcon, DestroyIcon, HICON, ICON_BIG, ICON_SMALL, SM_CXSMICON, SendMessageW,
            WM_SETICON,
        },
    },
};

const FALLBACK_SMALL_ICON_SIDE: u32 = 16;

#[derive(Default)]
pub(crate) struct WindowIcon {
    big: Cell<Option<HICON>>,
    small: Cell<Option<HICON>>,
}

impl WindowIcon {
    pub(crate) fn show(&self, hwnd: HWND, image: Option<&RgbaImage>) -> bool {
        let (big, small) = match image {
            Some(image) => match icons_for(hwnd, image) {
                Some((big, small)) => (Some(big), Some(small)),
                None => return false,
            },
            None => (None, None),
        };
        send(hwnd, ICON_BIG, big);
        send(hwnd, ICON_SMALL, small);
        destroy(self.big.replace(big));
        destroy(self.small.replace(small));
        true
    }
}

impl Drop for WindowIcon {
    fn drop(&mut self) {
        destroy(self.big.take());
        destroy(self.small.take());
    }
}

fn icons_for(hwnd: HWND, image: &RgbaImage) -> Option<(HICON, HICON)> {
    let big = create_icon(image)?;
    let side = small_icon_side(hwnd);
    let small = if image.width() == side && image.height() == side {
        create_icon(image)
    } else {
        create_icon(&image::imageops::resize(
            image,
            side,
            side,
            FilterType::Triangle,
        ))
    };
    match small {
        Some(small) => Some((big, small)),
        None => {
            destroy(Some(big));
            None
        }
    }
}

fn small_icon_side(hwnd: HWND) -> u32 {
    let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd)) };
    u32::try_from(side)
        .ok()
        .filter(|side| *side > 0)
        .unwrap_or(FALLBACK_SMALL_ICON_SIDE)
}

pub(crate) fn icon_bits(image: &RgbaImage) -> (Vec<u8>, Vec<u8>) {
    let width = image.width() as usize;
    let mask_stride = width.div_ceil(16) * 2;
    let mut mask = vec![0u8; mask_stride * image.height() as usize];
    let mut colors = Vec::with_capacity(width * image.height() as usize * 4);
    for (x, y, pixel) in image.enumerate_pixels() {
        let [red, green, blue, alpha] = pixel.0;
        colors.extend_from_slice(&[blue, green, red, alpha]);
        if alpha == 0 {
            mask[y as usize * mask_stride + x as usize / 8] |= 0x80 >> (x % 8);
        }
    }
    (mask, colors)
}

fn create_icon(image: &RgbaImage) -> Option<HICON> {
    let width = i32::try_from(image.width()).ok().filter(|side| *side > 0)?;
    let height = i32::try_from(image.height())
        .ok()
        .filter(|side| *side > 0)?;
    let (mask, colors) = icon_bits(image);
    unsafe { CreateIcon(None, width, height, 1, 32, mask.as_ptr(), colors.as_ptr()) }
        .inspect_err(|error| log::error!("Creating the window icon failed: {error}"))
        .ok()
}

fn send(hwnd: HWND, kind: u32, icon: Option<HICON>) {
    let handle = icon.map_or(0, |icon| icon.0 as isize);
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(kind as usize)),
            Some(LPARAM(handle)),
        )
    };
}

fn destroy(icon: Option<HICON>) {
    if let Some(icon) = icon {
        unsafe { DestroyIcon(icon) }
            .inspect_err(|error| log::error!("Destroying the window icon failed: {error}"))
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_GETICON,
    };
    use windows::core::w;

    struct TestHwnd(HWND);

    impl TestHwnd {
        fn new() -> Self {
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("gpui_window_icon_test"),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    100,
                    100,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap()
            };
            Self(hwnd)
        }

        fn icon(&self, kind: u32) -> isize {
            unsafe {
                SendMessageW(
                    self.0,
                    WM_GETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(0)),
                )
            }
            .0
        }
    }

    impl Drop for TestHwnd {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    fn artwork(side: u32) -> RgbaImage {
        RgbaImage::from_fn(side, side, |x, y| {
            if x == 0 && y == 0 {
                image::Rgba([0, 0, 0, 0])
            } else {
                image::Rgba([10, 20, 30, 255])
            }
        })
    }

    #[test]
    fn icon_bits_swap_to_bgra_and_mask_only_transparent_pixels() {
        let (mask, colors) = icon_bits(&artwork(20));
        assert_eq!(mask.len(), 4 * 20);
        assert_eq!(mask[0], 0x80);
        assert!(mask[1..].iter().all(|byte| *byte == 0));
        assert_eq!(&colors[..4], &[0, 0, 0, 0]);
        assert_eq!(&colors[4..8], &[30, 20, 10, 255]);
        assert_eq!(colors.len(), 20 * 20 * 4);
    }

    #[test]
    fn a_picked_icon_reaches_the_window_and_clearing_it_restores_the_class_icon() {
        let window = TestHwnd::new();
        let icon = WindowIcon::default();
        assert!(icon.show(window.0, Some(&artwork(128))));
        assert_ne!(window.icon(ICON_BIG), 0);
        assert_ne!(window.icon(ICON_SMALL), 0);

        assert!(icon.show(window.0, Some(&artwork(64))));
        assert_ne!(window.icon(ICON_BIG), 0);
        assert_ne!(window.icon(ICON_SMALL), 0);

        assert!(icon.show(window.0, None));
        assert_eq!(window.icon(ICON_BIG), 0);
        assert_eq!(window.icon(ICON_SMALL), 0);
    }

    #[test]
    fn an_empty_image_is_refused_and_keeps_the_current_icon() {
        let window = TestHwnd::new();
        let icon = WindowIcon::default();
        assert!(icon.show(window.0, Some(&artwork(32))));
        let shown = window.icon(ICON_BIG);
        assert!(!icon.show(window.0, Some(&RgbaImage::new(0, 0))));
        assert_eq!(window.icon(ICON_BIG), shown);
    }
}
