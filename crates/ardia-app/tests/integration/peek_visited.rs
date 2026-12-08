use std::sync::Arc;
use std::time::Instant;

use ardia_app::control_scope::ControlScope;
use ardia_app::peek_links::{KEY_SHIFT, note_mouse_up};
use ardia_app::{AppCoordinator, CoordinatorConfig};
use ardia_engine::{BrowserEngine, EngineTabId, LinkSource, MockBrowserEngine, PageMessage};
use ardia_state::actions::{Action, NewTab};
use ardia_state::ids::IdGen;
use ardia_state::persistence::session::{LoadOptions, SessionData};
use ardia_state::{BrowserState, BrowserStore, TabId, WindowId};
use serde_json::json;

const ARTICLE: &str = "https://example.com/article";
const EMBED_ORIGIN: &str = "https://embed.example";

struct Harness {
    engine: Arc<MockBrowserEngine>,
    app: Arc<AppCoordinator>,
}

impl Harness {
    fn new() -> Self {
        let store = Arc::new(BrowserStore::in_memory(
            BrowserState::from_session(
                SessionData::fresh(LoadOptions::default()),
                1_795_000_000_000,
            ),
            IdGen::with_launch("peek-visited"),
        ));
        let engine = Arc::new(MockBrowserEngine::started());
        let shared: Arc<dyn BrowserEngine> = engine.clone();
        let app = AppCoordinator::new(store, shared, CoordinatorConfig::default());
        app.set_waker(|| {});
        app.start();
        let harness = Harness { engine, app };
        harness.pump();
        harness
    }

    fn pump(&self) {
        for _ in 0..12 {
            self.app.poll_parked();
            if self.app.pump().rounds == 0 && self.app.poll_parked() == 0 {
                break;
            }
        }
    }

    fn window(&self) -> WindowId {
        self.app.focused_window().expect("a window")
    }

    fn active(&self) -> TabId {
        self.app
            .store()
            .snapshot()
            .active_tab(self.window().as_str())
            .map(|tab| tab.id.clone())
            .expect("an active tab")
    }

    fn engine_tab(&self, tab: &TabId) -> EngineTabId {
        self.app
            .engine_tab(tab)
            .unwrap_or_else(|| panic!("{tab} has a page in the engine"))
    }

    fn act(&self, action: Action) -> TabId {
        let tab = self
            .app
            .dispatch_action(action)
            .unwrap()
            .tab
            .expect("the action opened a tab");
        self.pump();
        tab
    }

    fn linked_from(&self, tab: &TabId, frame: Option<&str>) -> LinkSource {
        LinkSource {
            tab: self.engine_tab(tab),
            frame: frame.map(str::to_owned),
        }
    }

    fn shift_click_in(&self, tab: &TabId, frame: Option<&str>) -> TabId {
        note_mouse_up(KEY_SHIFT, Instant::now());
        let message = PageMessage {
            kind: "peek".into(),
            json: json!({ "url": ARTICLE, "key": "shift", "origin": EMBED_ORIGIN, "x": 40.0, "y": 60.0, "moved": 0 })
                .to_string(),
            frame_id: frame.unwrap_or_default().to_owned(),
            main_frame: frame.is_none(),
            origin: Some(EMBED_ORIGIN.into()),
        };
        assert!(
            self.app.peek_page_message(self.engine_tab(tab), &message),
            "the click was taken as a peek"
        );
        self.pump();
        self.app
            .store()
            .snapshot()
            .window(self.window().as_str())
            .and_then(|window| window.chrome.peek.as_ref())
            .map(|peek| peek.tab_id.clone())
            .expect("the click opened a peek")
    }
}

#[test]
fn a_peek_is_opened_from_the_page_whose_link_was_clicked() {
    let h = Harness::new();
    let source = h.active();
    let peek = h.act(Action::OpenPeek {
        window: h.window(),
        url: ARTICLE.into(),
        source: Some(source.clone()),
    });
    assert_eq!(
        h.engine.opened_from(h.engine_tab(&peek)),
        Some(h.linked_from(&source, None)),
        "the engine got the peek as a plain tab, so the clicked link can't be filed as visited"
    );
}

#[test]
fn a_peek_from_a_click_position_is_opened_from_its_page_too() {
    let h = Harness::new();
    let source = h.active();
    let peek = h.act(Action::OpenPeekAt {
        window: h.window(),
        url: ARTICLE.into(),
        source: Some(source.clone()),
        click_px: [40.0, 60.0],
    });
    assert_eq!(
        h.engine.opened_from(h.engine_tab(&peek)),
        Some(h.linked_from(&source, None))
    );
}

#[test]
fn a_peek_from_a_click_in_the_main_frame_is_opened_from_the_page_itself() {
    let _scope = ControlScope::isolated();
    let h = Harness::new();
    let source = h.active();
    let peek = h.shift_click_in(&source, None);
    assert_eq!(
        h.engine.opened_from(h.engine_tab(&peek)),
        Some(h.linked_from(&source, None))
    );
}

#[test]
fn a_peek_from_a_click_in_an_iframe_is_opened_from_that_frame() {
    let _scope = ControlScope::isolated();
    let h = Harness::new();
    let source = h.active();
    let peek = h.shift_click_in(&source, Some("7:3"));
    assert_eq!(
        h.engine.opened_from(h.engine_tab(&peek)),
        Some(h.linked_from(&source, Some("7:3"))),
        "a link in an iframe is filed under the iframe's origin, not the page's"
    );
}

#[test]
fn the_frame_of_one_click_is_not_carried_to_a_peek_opened_another_way() {
    let _scope = ControlScope::isolated();
    let h = Harness::new();
    let source = h.active();
    h.shift_click_in(&source, Some("7:3"));
    let later = h.act(Action::OpenPeek {
        window: h.window(),
        url: ARTICLE.into(),
        source: Some(source.clone()),
    });
    assert_eq!(
        h.engine.opened_from(h.engine_tab(&later)),
        Some(h.linked_from(&source, None))
    );
}

#[test]
fn a_tab_that_nobody_clicked_open_is_not_a_link_from_the_active_page() {
    let h = Harness::new();
    let first = h.active();
    let opened = h.act(Action::NewTab {
        window: h.window(),
        tab: NewTab {
            url: Some(ARTICLE.into()),
            opener: Some(first),
            ..NewTab::default()
        },
    });
    assert_eq!(
        h.engine.opened_from(h.engine_tab(&opened)),
        None,
        "only a peek is a clicked link: the app opens other tabs itself"
    );
}
