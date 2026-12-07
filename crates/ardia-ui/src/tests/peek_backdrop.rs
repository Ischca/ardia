use std::io::Cursor;
use std::sync::Arc;

use ardia_engine::{PageHole, Rect};
use ardia_state::{Action, TabId};
use gpui::{Image, ImageFormat, TestAppContext, VisualTestContext};

use super::support::Browser;

fn still() -> Arc<Image> {
    let picture = image::RgbaImage::from_pixel(8, 8, image::Rgba([40, 120, 200, 255]));
    let mut bytes = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("png encodes");
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
}

fn sized(browser: &Browser, cx: &mut TestAppContext) {
    let visual = VisualTestContext::from_window(browser.handle.into(), cx);
    visual.simulate_resize(gpui::size(gpui::px(1150.0), gpui::px(820.0)));
    visual.simulate_scale_factor_change(1.0);
    browser.redraw(cx);
    cx.run_until_parked();
}

fn open_peek(browser: &Browser, cx: &mut TestAppContext) -> TabId {
    let source = browser.active();
    browser.act(
        cx,
        Action::OpenPeek {
            window: browser.window.clone(),
            url: "https://peek.example/article".into(),
            source: Some(source.clone()),
        },
    );
    browser.open_peek_fully(cx);
    browser.redraw(cx);
    cx.run_until_parked();
    source
}

fn holes_in(browser: &Browser, cx: &mut TestAppContext, tab: &TabId) -> Vec<PageHole> {
    browser.redraw(cx);
    cx.run_until_parked();
    browser.host.measured_page_holes_for(tab)
}

fn covers(hole: &PageHole, page: Rect) -> bool {
    hole.frame.x <= page.x + 1.0
        && hole.frame.y <= page.y + 1.0
        && hole.frame.x + hole.frame.width >= page.x + page.width - 1.0
        && hole.frame.y + hole.frame.height >= page.y + page.height - 1.0
}

fn page_of(browser: &Browser, tab: &TabId) -> Rect {
    browser
        .host
        .measured_page_slots()
        .into_iter()
        .find(|(slot, _)| slot == tab)
        .map(|(_, frame)| frame)
        .expect("the page behind the Peek is placed")
}

#[gpui::test]
fn a_peek_over_a_page_that_sits_above_the_app_never_cuts_the_page_away_without_a_still(
    cx: &mut TestAppContext,
) {
    let browser = Browser::open_with(cx, |host| host.enable_page_slots());
    sized(&browser, cx);
    let source = open_peek(&browser, cx);
    let page = page_of(&browser, &source);
    let holes = holes_in(&browser, cx, &source);
    assert!(
        holes.iter().all(|hole| !covers(hole, page)),
        "without a still of the page the scrim cut the whole page away, leaving only the app's black scrim: {holes:?}"
    );
    let card = browser.bounds(cx, "peek-card").expect("the Peek card");
    let card_x = f64::from(f32::from(card.origin.x)) + 20.0;
    let card_y = f64::from(f32::from(card.origin.y)) + 10.0;
    assert!(
        holes.iter().any(|hole| hole.frame.x <= card_x
            && hole.frame.y <= card_y
            && card_x < hole.frame.x + hole.frame.width
            && card_y < hole.frame.y + hole.frame.height),
        "the Peek card's bar still draws over the page: {holes:?}"
    );
    assert!(browser.bounds(cx, "peek-backdrop").is_none());
    assert!(
        browser
            .host
            .peek_backdrop_asks()
            .contains(&(browser.window.clone(), Some(source.clone()))),
        "the Peek asks for a still of the page behind it"
    );
}

#[gpui::test]
fn a_peek_dims_a_still_of_the_page_behind_it_where_the_page_sits_above_the_app(
    cx: &mut TestAppContext,
) {
    let browser = Browser::open_with(cx, |host| host.enable_page_slots());
    sized(&browser, cx);
    let source = browser.active();
    browser.host.set_peek_still(&source, still());
    open_peek(&browser, cx);
    let page = page_of(&browser, &source);
    let backdrop = browser
        .bounds(cx, "peek-backdrop")
        .expect("the still of the page shows under the scrim");
    let scrim = browser.bounds(cx, "peek-scrim").expect("the scrim");
    assert!(
        (f64::from(f32::from(backdrop.origin.x)) - page.x).abs() <= 1.0
            && (f64::from(f32::from(backdrop.origin.y)) - page.y).abs() <= 1.0
            && (f64::from(f32::from(backdrop.size.width)) - page.width).abs() <= 1.0
            && (f64::from(f32::from(backdrop.size.height)) - page.height).abs() <= 1.0,
        "the still sits exactly where the page is: {backdrop:?} vs {page:?}"
    );
    assert!(
        scrim.contains(&backdrop.center()),
        "the scrim dims the still"
    );
    let holes = holes_in(&browser, cx, &source);
    assert!(
        holes.iter().any(|hole| covers(hole, page)),
        "the page is cut away only where its still shows in its place: {holes:?}"
    );
}

#[gpui::test]
fn closing_the_peek_forgets_the_still_and_gives_the_page_back(cx: &mut TestAppContext) {
    let browser = Browser::open_with(cx, |host| host.enable_page_slots());
    sized(&browser, cx);
    let source = browser.active();
    browser.host.set_peek_still(&source, still());
    open_peek(&browser, cx);
    browser.act(
        cx,
        Action::ClosePeek {
            window: browser.window.clone(),
        },
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while browser
        .state()
        .shown_peek(browser.window.as_str())
        .is_some()
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(8));
        browser.redraw(cx);
        cx.run_until_parked();
    }
    assert!(holes_in(&browser, cx, &source).is_empty());
    assert!(browser.bounds(cx, "peek-backdrop").is_none());
    assert_eq!(
        browser.host.peek_backdrop_asks().last(),
        Some(&(browser.window.clone(), None)),
        "a closed Peek drops its still so the next Peek captures the page fresh"
    );
}

#[gpui::test]
fn a_peek_over_a_page_drawn_under_the_app_never_asks_for_a_still(cx: &mut TestAppContext) {
    let browser = Browser::open(cx);
    sized(&browser, cx);
    let source = browser.active();
    browser.host.set_peek_still(&source, still());
    open_peek(&browser, cx);
    assert!(browser.bounds(cx, "peek-scrim").is_some());
    assert!(browser.bounds(cx, "peek-backdrop").is_none());
    assert!(browser.host.peek_backdrop_asks().is_empty());
}
