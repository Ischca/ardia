use ardia_state::model::Orientation;
use ardia_state::settings::SettingsPatch;
use ardia_state::{Action, TabId};
use gpui::{Bounds, Pixels, TestAppContext};

use super::support::Browser;
use crate::content::split_view::SEPARATOR_THICKNESS;

fn selector(prefix: &str, tab: &TabId) -> &'static str {
    Box::leak(format!("{prefix}:{tab}").into_boxed_str())
}

fn frameless(cx: &mut TestAppContext) -> Browser {
    let browser = Browser::open(cx);
    browser.act(
        cx,
        Action::UpdateSettings {
            patch: SettingsPatch::new().set("pageFrame", 0),
            from_sync: false,
        },
    );
    browser.redraw(cx);
    browser
}

fn split(browser: &Browser, cx: &mut TestAppContext, orientation: Orientation) -> (TabId, TabId) {
    let first = browser.active();
    let second = browser.new_tab(cx, "https://second.example");
    browser.act(
        cx,
        Action::SplitTabs {
            tabs: vec![first.clone(), second.clone()],
            orientation,
        },
    );
    browser.act(cx, Action::ActivateTab { tab: first.clone() });
    browser.redraw(cx);
    (first, second)
}

fn window_size(browser: &Browser, cx: &mut TestAppContext) -> (f32, f32) {
    browser
        .handle
        .update(cx, |_, window, _| {
            let size = window.viewport_size();
            (f32::from(size.width), f32::from(size.height))
        })
        .expect("the window is open")
}

fn edges(bounds: Bounds<Pixels>) -> [f32; 4] {
    [
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.origin.x + bounds.size.width),
        f32::from(bounds.origin.y + bounds.size.height),
    ]
}

fn assert_flush_right_and_bottom(
    browser: &Browser,
    cx: &mut TestAppContext,
    selector: &'static str,
) {
    let (width, height) = window_size(browser, cx);
    let [_, _, right, bottom] = edges(browser.bounds(cx, selector).expect(selector));
    assert_eq!(
        (right, bottom),
        (width, height),
        "{selector} stays flush with the window edge"
    );
}

fn the_separator_sits_in_the_gap(cx: &mut TestAppContext, orientation: Orientation) {
    let browser = frameless(cx);
    let (first, second) = split(&browser, cx, orientation);
    let line = browser
        .bounds(cx, "split-separator-0")
        .expect("a frameless split draws a hairline between its panes");
    let [lx, ly, lr, lb] = edges(line);
    let [_, _, ar, ab] = edges(
        browser
            .bounds(cx, selector("pane", &first))
            .expect("first pane"),
    );
    let [bx, by, _, _] = edges(
        browser
            .bounds(cx, selector("pane", &second))
            .expect("second pane"),
    );
    let [sx, sy, sr, sb] = edges(browser.bounds(cx, "split-view").expect("the split"));
    match orientation {
        Orientation::Horizontal => {
            assert_eq!(lr - lx, SEPARATOR_THICKNESS);
            assert_eq!((ly, lb), (sy, sb), "the hairline runs the full height");
            assert!(lx >= ar && lr <= bx, "the hairline sits between the panes");
        }
        Orientation::Vertical => {
            assert_eq!(lb - ly, SEPARATOR_THICKNESS);
            assert_eq!((lx, lr), (sx, sr), "the hairline runs the full width");
            assert!(ly >= ab && lb <= by, "the hairline sits between the panes");
        }
    }
    assert_flush_right_and_bottom(&browser, cx, "split-view");
    assert!(
        browser.bounds(cx, "split-handle-0").is_some(),
        "the divider stays draggable"
    );
}

#[gpui::test]
fn a_frameless_side_by_side_split_shows_a_hairline_between_its_panes(cx: &mut TestAppContext) {
    the_separator_sits_in_the_gap(cx, Orientation::Horizontal);
}

#[gpui::test]
fn a_frameless_stacked_split_shows_a_hairline_between_its_panes(cx: &mut TestAppContext) {
    the_separator_sits_in_the_gap(cx, Orientation::Vertical);
}

#[gpui::test]
fn a_framed_split_keeps_its_gap_without_a_hairline(cx: &mut TestAppContext) {
    let browser = Browser::open(cx);
    browser.act(
        cx,
        Action::UpdateSettings {
            patch: SettingsPatch::new().set("pageFrame", 9),
            from_sync: false,
        },
    );
    split(&browser, cx, Orientation::Horizontal);
    assert!(browser.bounds(cx, "split-view").is_some());
    assert!(browser.bounds(cx, "split-separator-0").is_none());
}

#[gpui::test]
fn a_frameless_single_page_stays_flush_without_a_separator(cx: &mut TestAppContext) {
    let browser = frameless(cx);
    assert!(browser.bounds(cx, "split-view").is_none());
    assert!(browser.bounds(cx, "split-separator-0").is_none());
    assert_flush_right_and_bottom(&browser, cx, "content-card");
}
