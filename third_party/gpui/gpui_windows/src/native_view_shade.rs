use std::sync::Once;

use gpui::{NativeViewCutout, NativeViewShade};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::*,
};

const SHADE_CLASS_NAME: PCWSTR = w!("Zed::NativeViewShade");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShadeCut {
    pub(crate) rect: [i32; 4],
    pub(crate) radius: i32,
}

pub(crate) struct Shade {
    hwnd: HWND,
    applied: Option<(NativeViewShade, [i32; 4])>,
}

impl Shade {
    pub(crate) fn new(container: HWND, instance: HINSTANCE) -> Option<Self> {
        register_shade_class(instance);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOPARENTNOTIFY,
                SHADE_CLASS_NAME,
                None,
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                Some(container),
                None,
                Some(instance),
                None,
            )
        };
        match hwnd {
            Ok(hwnd) => Some(Self {
                hwnd,
                applied: None,
            }),
            Err(error) => {
                log::error!("creating a native view's shade window: {error}");
                None
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub(crate) fn show(&mut self, shade: &NativeViewShade, container: [i32; 4]) {
        let [_, _, width, height] = container;
        let changed = self
            .applied
            .as_ref()
            .is_none_or(|(applied, at)| applied != shade || *at != container);
        if changed {
            unsafe {
                SetLayeredWindowAttributes(
                    self.hwnd,
                    COLORREF(0),
                    shade_alpha(shade.opacity),
                    LWA_ALPHA,
                )
                .ok();
                let region = shade_region(width, height, &cuts_in(container, &shade.cutouts));
                if SetWindowRgn(self.hwnd, Some(region), true) == 0 {
                    DeleteObject(region.into()).ok().ok();
                }
            }
            self.applied = Some((shade.clone(), container));
        }
        let below_another = unsafe { GetWindow(self.hwnd, GW_HWNDPREV) }.is_ok();
        let hidden = !unsafe { IsWindowVisible(self.hwnd) }.as_bool();
        if changed || below_another || hidden {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    0,
                    0,
                    width.max(0),
                    height.max(0),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
                .ok();
            }
        }
    }
}

impl Drop for Shade {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                DestroyWindow(self.hwnd).ok();
            }
        }
    }
}

pub(crate) fn shade_alpha(opacity: f32) -> u8 {
    if opacity.is_nan() {
        return 0;
    }
    (opacity.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub(crate) fn cuts_in(container: [i32; 4], cutouts: &[NativeViewCutout]) -> Vec<ShadeCut> {
    let [left, top, width, height] = container;
    cutouts
        .iter()
        .filter_map(|cutout| {
            let x = cutout.bounds.origin.x.0.saturating_sub(left);
            let y = cutout.bounds.origin.y.0.saturating_sub(top);
            let w = cutout.bounds.size.width.0;
            let h = cutout.bounds.size.height.0;
            let inside = w > 0
                && h > 0
                && x < width
                && y < height
                && x.saturating_add(w) > 0
                && y.saturating_add(h) > 0;
            inside.then_some(ShadeCut {
                rect: [x, y, w, h],
                radius: cutout.radius.0.max(0).min(w.min(h) / 2),
            })
        })
        .collect()
}

fn shade_region(width: i32, height: i32, cuts: &[ShadeCut]) -> HRGN {
    unsafe {
        let region = CreateRectRgn(0, 0, width.max(0), height.max(0));
        for cut in cuts {
            let [x, y, w, h] = cut.rect;
            let hole = if cut.radius > 0 {
                CreateRoundRectRgn(
                    x,
                    y,
                    x.saturating_add(w).saturating_add(1),
                    y.saturating_add(h).saturating_add(1),
                    cut.radius * 2,
                    cut.radius * 2,
                )
            } else {
                CreateRectRgn(x, y, x.saturating_add(w), y.saturating_add(h))
            };
            CombineRgn(Some(region), Some(region), Some(hole), RGN_DIFF);
            DeleteObject(hole.into()).ok().ok();
        }
        region
    }
}

fn register_shade_class(instance: HINSTANCE) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(shade_procedure),
            lpszClassName: SHADE_CLASS_NAME,
            hInstance: instance,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
            hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
            ..Default::default()
        };
        unsafe { RegisterClassW(&class) };
    });
}

unsafe extern "system" fn shade_procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, DevicePixels, point, size};
    use windows::Win32::{
        Graphics::Dwm::DwmFlush, System::LibraryLoader::GetModuleHandleW,
        UI::Input::KeyboardAndMouse::SetFocus,
    };

    fn cutout(x: i32, y: i32, w: i32, h: i32, radius: i32) -> NativeViewCutout {
        NativeViewCutout {
            bounds: Bounds {
                origin: point(DevicePixels(x), DevicePixels(y)),
                size: size(DevicePixels(w), DevicePixels(h)),
            },
            radius: DevicePixels(radius),
        }
    }

    #[test]
    fn a_shade_is_as_dark_as_asked_and_never_more_than_opaque() {
        assert_eq!(shade_alpha(0.45), 115);
        assert_eq!(shade_alpha(0.0), 0);
        assert_eq!(shade_alpha(1.0), 255);
        assert_eq!(shade_alpha(3.0), 255);
        assert_eq!(shade_alpha(-1.0), 0);
        assert_eq!(shade_alpha(f32::NAN), 0);
    }

    #[test]
    fn cutouts_move_into_the_container_and_ones_outside_it_are_dropped() {
        let container = [100, 50, 400, 300];
        let cuts = cuts_in(
            container,
            &[
                cutout(150, 80, 100, 40, 8),
                cutout(0, 0, 50, 50, 0),
                cutout(480, 330, 60, 60, 4),
                cutout(200, 100, 0, 40, 0),
                cutout(120, 70, 10, 10, 40),
            ],
        );
        assert_eq!(
            cuts,
            vec![
                ShadeCut {
                    rect: [50, 30, 100, 40],
                    radius: 8
                },
                ShadeCut {
                    rect: [380, 280, 60, 60],
                    radius: 4
                },
                ShadeCut {
                    rect: [20, 20, 10, 10],
                    radius: 5
                },
            ]
        );
    }

    struct Scene {
        top: HWND,
        container: HWND,
        page: HWND,
    }

    impl Drop for Scene {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.top).ok() };
        }
    }

    unsafe extern "system" fn white_page(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn instance() -> HINSTANCE {
        unsafe { GetModuleHandleW(None) }.unwrap_or_default().into()
    }

    fn scene() -> Scene {
        let instance = instance();
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let class = WNDCLASSW {
                lpfnWndProc: Some(white_page),
                lpszClassName: w!("Zed::NativeViewShadeTestPage"),
                hInstance: instance,
                hbrBackground: HBRUSH(unsafe { GetStockObject(WHITE_BRUSH) }.0),
                ..Default::default()
            };
            unsafe { RegisterClassW(&class) };
        });
        unsafe {
            let top = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("Zed::NativeViewShadeTestPage"),
                None,
                WS_POPUP | WS_CLIPCHILDREN | WS_VISIBLE,
                40,
                40,
                420,
                320,
                None,
                None,
                Some(instance),
                None,
            )
            .expect("the window");
            let container = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Zed::NativeViewShadeTestPage"),
                None,
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VISIBLE,
                10,
                10,
                400,
                300,
                Some(top),
                None,
                Some(instance),
                None,
            )
            .expect("the container");
            let page = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Zed::NativeViewShadeTestPage"),
                None,
                WS_CHILD | WS_CLIPSIBLINGS | WS_VISIBLE,
                0,
                0,
                400,
                300,
                Some(container),
                None,
                Some(instance),
                None,
            )
            .expect("the page");
            Scene {
                top,
                container,
                page,
            }
        }
    }

    fn settle(scene: &Scene) {
        unsafe {
            RedrawWindow(
                Some(scene.top),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            )
            .ok()
            .ok();
            let mut message = MSG::default();
            for _ in 0..4 {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    TranslateMessage(&message).ok().ok();
                    DispatchMessageW(&message);
                }
                DwmFlush().ok();
            }
        }
    }

    fn screen_red(scene: &Scene, x: i32, y: i32) -> u8 {
        let mut at = POINT { x, y };
        unsafe {
            ClientToScreen(scene.container, &mut at).ok().ok();
            let screen = GetDC(None);
            let pixel = GetPixel(screen, at.x, at.y);
            ReleaseDC(None, screen);
            (pixel.0 & 0xFF) as u8
        }
    }

    fn shade() -> NativeViewShade {
        NativeViewShade {
            opacity: 0.45,
            cutouts: vec![cutout(60, 60, 100, 80, 0)],
        }
    }

    #[test]
    fn a_shade_sits_over_the_page_as_a_layered_child_cut_where_the_window_draws() {
        let scene = scene();
        let mut shade_window = Shade::new(scene.container, instance()).expect("the shade");
        shade_window.show(&shade(), [10, 10, 400, 300]);
        let hwnd = shade_window.hwnd();
        unsafe {
            assert_eq!(GetParent(hwnd).ok(), Some(scene.container));
            assert_eq!(
                GetWindow(scene.container, GW_CHILD).ok(),
                Some(hwnd),
                "the shade is stacked above the page"
            );
            assert_eq!(
                GetWindow(hwnd, GW_HWNDNEXT).ok(),
                Some(scene.page),
                "the page is directly beneath the shade"
            );
            let extended = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            assert_ne!(extended & WS_EX_LAYERED.0, 0, "the shade is see-through");
            let mut key = COLORREF(0);
            let mut alpha = 0u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            GetLayeredWindowAttributes(hwnd, Some(&mut key), Some(&mut alpha), Some(&mut flags))
                .expect("the shade's opacity");
            assert_eq!(alpha, 115);
            assert_ne!(flags.0 & LWA_ALPHA.0, 0);
            let region = CreateRectRgn(0, 0, 0, 0);
            assert_ne!(GetWindowRgn(hwnd, region), GDI_REGION_TYPE(0));
            assert!(
                PtInRegion(region, 10, 10).as_bool(),
                "the shade covers the page"
            );
            assert!(
                !PtInRegion(region, 100, 90).as_bool(),
                "the shade leaves out what the window draws over the page"
            );
            DeleteObject(region.into()).ok().ok();
            assert!(IsWindowVisible(hwnd).as_bool());
        }
        drop(shade_window);
        assert!(
            !unsafe { IsWindow(Some(hwnd)) }.as_bool(),
            "a dropped shade is gone"
        );
    }

    #[test]
    fn a_page_raised_over_its_shade_goes_back_beneath_it() {
        let scene = scene();
        let mut shade_window = Shade::new(scene.container, instance()).expect("the shade");
        shade_window.show(&shade(), [10, 10, 400, 300]);
        unsafe {
            SetWindowPos(
                scene.page,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .ok();
        }
        shade_window.show(&shade(), [10, 10, 400, 300]);
        assert_eq!(
            unsafe { GetWindow(scene.container, GW_CHILD) }.ok(),
            Some(shade_window.hwnd())
        );
    }

    #[test]
    fn a_shade_dims_the_live_page_on_screen_and_leaves_its_cutouts_bright() {
        let scene = scene();
        unsafe { SetFocus(None).ok() };
        settle(&scene);
        let bright = screen_red(&scene, 20, 20);
        let mut shade_window = Shade::new(scene.container, instance()).expect("the shade");
        shade_window.show(&shade(), [10, 10, 400, 300]);
        settle(&scene);
        let dimmed = screen_red(&scene, 20, 20);
        let cut = screen_red(&scene, 100, 90);
        assert!(
            bright >= 250,
            "the page is white before the shade: {bright}"
        );
        assert!(
            (130..=150).contains(&dimmed),
            "45% black over the white page reads about 140: {dimmed}"
        );
        assert!(cut >= 250, "the cutout shows the page untouched: {cut}");
    }
}
