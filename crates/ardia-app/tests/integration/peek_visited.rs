use std::sync::Arc;

use ardia_app::{AppCoordinator, CoordinatorConfig};
use ardia_engine::{BrowserEngine, EngineTabId, MockBrowserEngine};
use ardia_state::actions::{Action, NewTab};
use ardia_state::ids::IdGen;
use ardia_state::persistence::session::{LoadOptions, SessionData};
use ardia_state::{BrowserState, BrowserStore, TabId, WindowId};

const ARTICLE: &str = "https://example.com/article";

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
        Some(h.engine_tab(&source)),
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
        Some(h.engine_tab(&source))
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
