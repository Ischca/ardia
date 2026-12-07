use ardia_engine::{NativeViewHandle, PageHole, Rect};
use ardia_state::{Action, TabId};
use gpui::{NativeViewId, NativeViewShade, TestAppContext, VisualTestContext};

use super::support::Browser;
use crate::content::peek_overlay::{SCRIM_DARK, SCRIM_LIGHT};
use crate::host::UiHost;
use crate::msg::Msg;

fn page_view(tab: &TabId, pointer: usize, browser: &Browser) {
    browser.host.set_native_views(
        tab.clone(),
        Some(NativeViewHandle(pointer as *mut std::ffi::c_void)),
        None,
    );
}

fn slotted(cx: &mut TestAppContext) -> Browser {
    let browser = Browser::open_with(cx, |host| host.enable_page_slots());
    let visual = VisualTestContext::from_window(browser.handle.into(), cx);
    visual.simulate_resize(gpui::size(gpui::px(1150.0), gpui::px(820.0)));
    visual.simulate_scale_factor_change(1.0);
    page_view(&browser.active(), 0x4200_0100, &browser);
    browser.redraw(cx);
    cx.run_until_parked();
    browser
}

fn open_peek(browser: &Browser, cx: &mut TestAppContext) -> (TabId, TabId) {
    let source = browser.active();
    let peek = browser
        .host
        .store()
        .dispatch(Action::OpenPeek {
            window: browser.window.clone(),
            url: "https://peek.example/article".into(),
            source: Some(source.clone()),
        })
        .expect("a peek")
        .tab
        .expect("a peek tab");
    page_view(&peek, 0x4200_0200, browser);
    cx.run_until_parked();
    browser.open_peek_fully(cx);
    browser.redraw(cx);
    cx.run_until_parked();
    (source, peek)
}

fn shades(browser: &Browser, cx: &mut TestAppContext) -> Vec<(NativeViewId, NativeViewShade)> {
    browser.redraw(cx);
    cx.run_until_parked();
    browser
        .handle
        .update(cx, |_, window, _| window.native_view_shades().to_vec())
        .expect("the window is open")
}

fn view_id(browser: &Browser, cx: &mut TestAppContext, tab: &TabId) -> NativeViewId {
    browser
        .handle
        .update(cx, |view, window, cx| {
            let owner = window.window_handle().window_id();
            view.natives.view_of(tab, owner, cx).map(|view| view.id())
        })
        .expect("the window is open")
        .expect("the tab's page is attached")
}

fn page_of(browser: &Browser, tab: &TabId) -> Rect {
    browser
        .host
        .measured_page_slots()
        .into_iter()
        .find(|(slot, _)| slot == tab)
        .map(|(_, frame)| frame)
        .expect("the page is placed")
}

fn covers(hole: &PageHole, page: Rect) -> bool {
    hole.frame.x <= page.x + 1.0
        && hole.frame.y <= page.y + 1.0
        && hole.frame.x + hole.frame.width >= page.x + page.width - 1.0
        && hole.frame.y + hole.frame.height >= page.y + page.height - 1.0
}

fn close_through_the_view(browser: &Browser, cx: &mut TestAppContext) {
    let window = browser.window.clone();
    browser
        .handle
        .update(cx, |view, window_ref, cx| {
            view.handle(Msg::Store(Action::ClosePeek { window }), window_ref, cx)
        })
        .expect("the window is open");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while browser
        .state()
        .shown_peek(browser.window.as_str())
        .is_some()
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the Peek never finished closing"
        );
        std::thread::sleep(std::time::Duration::from_millis(8));
        browser.redraw(cx);
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_peek_shades_the_live_page_behind_it_instead_of_cutting_it_away(cx: &mut TestAppContext) {
    let browser = slotted(cx);
    let (source, peek) = open_peek(&browser, cx);
    let page = page_of(&browser, &source);
    let holes = browser.host.measured_page_holes_for(&source);
    assert!(
        holes.iter().all(|hole| !covers(hole, page)),
        "the scrim cut the whole page away, leaving the app's empty window under it: {holes:?}"
    );
    let shaded = shades(&browser, cx);
    let source_view = view_id(&browser, cx, &source);
    let peek_view = view_id(&browser, cx, &peek);
    let (_, shade) = shaded
        .iter()
        .find(|(view, _)| *view == source_view)
        .expect("the page behind the Peek is shaded");
    assert!(
        [SCRIM_LIGHT, SCRIM_DARK]
            .iter()
            .any(|scrim| (shade.opacity - scrim).abs() < 0.02),
        "the shade is as dark as the scrim: {}",
        shade.opacity
    );
    assert!(
        shaded.iter().all(|(view, _)| *view != peek_view),
        "the Peek's own page is never shaded"
    );
    let card = browser.bounds(cx, "peek-card").expect("the Peek card");
    let inside = |x: f32, y: f32| {
        shade.cutouts.iter().any(|cut| {
            let left = cut.bounds.origin.x.0 as f32;
            let top = cut.bounds.origin.y.0 as f32;
            left <= x
                && top <= y
                && x < left + cut.bounds.size.width.0 as f32
                && y < top + cut.bounds.size.height.0 as f32
        })
    };
    let bar = (
        f32::from(card.origin.x) + 30.0,
        f32::from(card.origin.y) + 12.0,
    );
    assert!(
        inside(bar.0, bar.1),
        "the Peek card shows over the shade: {:?}",
        shade.cutouts
    );
    let beside = (
        f32::from(card.origin.x) - 4.0,
        f32::from(card.origin.y) + f32::from(card.size.height) / 2.0,
    );
    assert!(
        !inside(beside.0, beside.1),
        "the page beside the card stays dimmed"
    );
    assert_eq!(
        holes.len(),
        shade.cutouts.len(),
        "the shade is cut exactly where the page is"
    );
}

#[gpui::test]
fn closing_the_peek_lifts_the_shade_and_gives_the_page_back(cx: &mut TestAppContext) {
    let browser = slotted(cx);
    let (source, _) = open_peek(&browser, cx);
    assert!(!shades(&browser, cx).is_empty());
    close_through_the_view(&browser, cx);
    assert!(
        shades(&browser, cx).is_empty(),
        "the shade outlived the Peek"
    );
    assert!(browser.host.measured_page_holes_for(&source).is_empty());
}

#[gpui::test]
fn a_press_on_the_shaded_page_closes_the_peek(cx: &mut TestAppContext) {
    let browser = slotted(cx);
    let (source, _) = open_peek(&browser, cx);
    let page = page_of(&browser, &source);
    let card = browser.bounds(cx, "peek-card").expect("the Peek card");
    let at = gpui::point(
        gpui::px(((page.x as f32) + f32::from(card.origin.x)) / 2.0),
        gpui::px(f32::from(card.origin.y) + f32::from(card.size.height) / 2.0),
    );
    let mut visual = VisualTestContext::from_window(browser.handle.into(), cx);
    visual.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::none());
    visual.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::none());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while browser
        .state()
        .shown_peek(browser.window.as_str())
        .is_some()
    {
        assert!(
            std::time::Instant::now() < deadline,
            "a press on the dimmed page left the Peek open"
        );
        std::thread::sleep(std::time::Duration::from_millis(8));
        browser.redraw(cx);
        cx.run_until_parked();
    }
    assert_eq!(browser.active(), source);
}

#[gpui::test]
fn every_split_pane_behind_the_peek_is_shaded(cx: &mut TestAppContext) {
    let browser = slotted(cx);
    let first = browser.active();
    let second = browser.new_tab(cx, "https://second-pane.test/");
    page_view(&second, 0x4200_0300, &browser);
    browser.act(
        cx,
        Action::SplitTabs {
            tabs: vec![first.clone(), second.clone()],
            orientation: ardia_state::model::Orientation::Horizontal,
        },
    );
    browser.act(cx, Action::ActivateTab { tab: first.clone() });
    browser.redraw(cx);
    cx.run_until_parked();
    open_peek(&browser, cx);
    let shaded = shades(&browser, cx);
    for pane in [&first, &second] {
        let view = view_id(&browser, cx, pane);
        assert!(
            shaded.iter().any(|(shaded, _)| *shaded == view),
            "{pane} is left bright behind the Peek: {shaded:?}"
        );
    }
}

#[gpui::test]
fn pages_drawn_under_the_app_keep_the_scrim_drawn_over_them(cx: &mut TestAppContext) {
    let browser = Browser::open(cx);
    let source = browser.active();
    page_view(&source, 0x4200_0400, &browser);
    open_peek(&browser, cx);
    assert!(browser.bounds(cx, "peek-scrim").is_some());
    assert!(shades(&browser, cx).is_empty());
}

#[gpui::test]
fn a_platform_that_cannot_shade_keeps_the_live_page_instead_of_cutting_it_away(
    cx: &mut TestAppContext,
) {
    let browser = Browser::open_with(cx, |host| host.enable_page_slots());
    cx.set_shades_native_views(browser.handle.into(), false);
    let visual = VisualTestContext::from_window(browser.handle.into(), cx);
    visual.simulate_resize(gpui::size(gpui::px(1150.0), gpui::px(820.0)));
    visual.simulate_scale_factor_change(1.0);
    page_view(&browser.active(), 0x4200_0500, &browser);
    browser.redraw(cx);
    cx.run_until_parked();
    let (source, _) = open_peek(&browser, cx);
    let page = page_of(&browser, &source);
    let holes = browser.host.measured_page_holes_for(&source);
    assert!(
        holes.iter().all(|hole| !covers(hole, page)),
        "without a shade the scrim cut the whole page away to black: {holes:?}"
    );
    let card = browser.bounds(cx, "peek-card").expect("the Peek card");
    let (x, y) = (
        f64::from(f32::from(card.origin.x)) + 30.0,
        f64::from(f32::from(card.origin.y)) + 12.0,
    );
    assert!(
        holes.iter().any(|hole| hole.frame.x <= x
            && hole.frame.y <= y
            && x < hole.frame.x + hole.frame.width
            && y < hole.frame.y + hole.frame.height),
        "the Peek card still draws over the live page: {holes:?}"
    );
    assert!(shades(&browser, cx).is_empty());
}
