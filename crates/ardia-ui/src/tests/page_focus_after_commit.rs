use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ardia_state::{Action, NewTab, TabId};
use gpui::{AppContext as _, Focusable as _, TestAppContext};

use super::support::Browser;
use crate::host::UiHost as _;
use crate::msg::{FindMsg, Msg, RenameTarget};
use crate::window::browser_window::PAGE_FOCUS_RESTORE_WINDOW;

const FRAME: Duration = Duration::from_micros(16_667);
const EXTENSION_NEW_TAB: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop/newtab.html";

fn frames(browser: &Browser, cx: &mut TestAppContext, count: usize) {
    for _ in 0..count {
        cx.executor().advance_clock(FRAME);
        cx.update_window(browser.handle.into(), |_, window, cx| {
            window.simulate_next_frame(cx);
        })
        .expect("the window is open");
        cx.run_until_parked();
    }
}

fn page_holds_focus(browser: &Browser, cx: &mut TestAppContext, tab: &TabId) -> bool {
    browser
        .handle
        .update(cx, |view, window, cx| {
            view.natives
                .focus_handle(tab, cx)
                .is_some_and(|handle| handle.is_focused(window))
        })
        .expect("the window is open")
}

static NEXT_PAGE_VIEW: AtomicUsize = AtomicUsize::new(0x1000);

fn attach_page(browser: &Browser, cx: &mut TestAppContext, tab: &TabId) {
    let raw = NEXT_PAGE_VIEW.fetch_add(0x10, Ordering::Relaxed);
    browser.host.set_native_views(
        tab.clone(),
        Some(ardia_engine::NativeViewHandle(raw as *mut std::ffi::c_void)),
        None,
    );
    browser.redraw(cx);
    browser.settle_rows(cx);
}

fn shown_page(cx: &mut TestAppContext) -> (Browser, TabId) {
    let browser = Browser::open(cx);
    let tab = browser.new_tab(cx, "https://first.example/");
    attach_page(&browser, cx, &tab);
    std::thread::sleep(PAGE_FOCUS_RESTORE_WINDOW + Duration::from_millis(50));
    frames(&browser, cx, 12);
    assert!(
        page_holds_focus(&browser, cx, &tab),
        "the shown page starts with keyboard focus"
    );
    (browser, tab)
}

fn send(browser: &Browser, cx: &mut TestAppContext, msg: Msg) {
    browser
        .handle
        .update(cx, |view, window, cx| view.handle(msg, window, cx))
        .expect("the window is open");
    cx.run_until_parked();
}

fn asks_after_commit(browser: &Browser, cx: &mut TestAppContext, tab: &TabId) -> Vec<TabId> {
    let before = browser.host.page_focus_asks().len();
    browser
        .host
        .commit_document(browser.window.clone(), tab.clone());
    cx.run_until_parked();
    frames(browser, cx, 4);
    browser.host.page_focus_asks().split_off(before)
}

#[gpui::test]
fn a_committed_document_hands_the_engine_page_focus_again(cx: &mut TestAppContext) {
    let (browser, tab) = shown_page(cx);
    let asks = asks_after_commit(&browser, cx, &tab);
    assert_eq!(
        asks,
        vec![tab.clone()],
        "a cross-origin commit swaps Chromium's page view, so the page is focused again"
    );
    assert!(page_holds_focus(&browser, cx, &tab));
}

#[gpui::test]
fn only_the_focused_page_is_handed_focus_again_after_a_commit(cx: &mut TestAppContext) {
    let (browser, first) = shown_page(cx);
    let second = browser.new_tab(cx, "https://second.example/");
    attach_page(&browser, cx, &second);
    let focused = browser
        .handle
        .update(cx, |view, window, cx| {
            view.natives.focus(&second, window, cx)
        })
        .expect("the window is open");
    assert!(focused, "the switched-to page's view takes GPUI focus");
    frames(&browser, cx, 2);
    assert!(page_holds_focus(&browser, cx, &second));
    let asks = asks_after_commit(&browser, cx, &second);
    assert_eq!(asks, vec![second.clone()]);
    let asks = asks_after_commit(&browser, cx, &first);
    assert!(
        !asks.contains(&first),
        "a tab in the background never takes focus when its document commits: {asks:?}"
    );
    assert!(page_holds_focus(&browser, cx, &second));
    assert!(!page_holds_focus(&browser, cx, &first));
}

#[gpui::test]
fn a_commit_leaves_the_command_bar_focused(cx: &mut TestAppContext) {
    let (browser, tab) = shown_page(cx);
    browser.keys(cx, "cmd-l");
    assert!(browser.view(cx, |view| view.panel().is_open()));
    let asks = asks_after_commit(&browser, cx, &tab);
    assert!(asks.is_empty(), "the command bar keeps the keyboard");
    let bar_focused = browser
        .handle
        .update(cx, |view, window, cx| {
            view.panel.input.focus_handle(cx).is_focused(window)
        })
        .expect("the window is open");
    assert!(bar_focused);
    assert!(!page_holds_focus(&browser, cx, &tab));
}

#[gpui::test]
fn a_commit_leaves_the_find_bar_focused(cx: &mut TestAppContext) {
    let (browser, tab) = shown_page(cx);
    send(&browser, cx, Msg::Find(FindMsg::Open));
    frames(&browser, cx, 2);
    let asks = asks_after_commit(&browser, cx, &tab);
    assert!(asks.is_empty(), "the find bar keeps the keyboard");
    let find_focused = browser
        .handle
        .update(cx, |view, window, cx| {
            view.find_input.focus_handle(cx).is_focused(window)
        })
        .expect("the window is open");
    assert!(find_focused);
}

#[gpui::test]
fn a_commit_leaves_a_tab_rename_focused(cx: &mut TestAppContext) {
    let (browser, tab) = shown_page(cx);
    send(
        &browser,
        cx,
        Msg::Rename(Some(RenameTarget::Tab(tab.clone()))),
    );
    frames(&browser, cx, 2);
    let asks = asks_after_commit(&browser, cx, &tab);
    assert!(asks.is_empty(), "the rename field keeps the keyboard");
    assert!(browser.view(cx, |view| view.ui().rename.is_some()));
    assert!(!page_holds_focus(&browser, cx, &tab));
}

#[gpui::test]
fn a_commit_on_an_extensions_new_tab_page_leaves_the_omnibar_alone(cx: &mut TestAppContext) {
    let browser = Browser::open(cx);
    browser
        .host
        .set_extension_new_tab_page(Some(EXTENSION_NEW_TAB.to_owned()));
    let tab = browser
        .host
        .store()
        .dispatch(Action::NewTab {
            window: browser.window.clone(),
            tab: NewTab {
                url: Some(EXTENSION_NEW_TAB.to_owned()),
                ..NewTab::default()
            },
        })
        .expect("a new tab")
        .tab
        .expect("a tab id");
    browser.host.open_extension_new_tab_page_in(tab.clone());
    cx.run_until_parked();
    attach_page(&browser, cx, &tab);
    frames(&browser, cx, 6);
    let asks = asks_after_commit(&browser, cx, &tab);
    assert!(asks.is_empty());
    let forced = browser
        .handle
        .update(cx, |view, window, cx| view.natives.focus(&tab, window, cx))
        .expect("the window is open");
    assert!(forced, "the extension's page view can hold GPUI focus");
    let asks = asks_after_commit(&browser, cx, &tab);
    assert!(
        asks.is_empty(),
        "an extension's New Tab page never pulls the keyboard back on a commit"
    );
}
