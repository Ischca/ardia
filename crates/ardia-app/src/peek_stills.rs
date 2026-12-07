use std::collections::HashMap;
use std::sync::Arc;

use ardia_state::{TabId, WindowId};
use ardia_ui::host_data::HostTopics;
use gpui::Image;

use crate::coordinator::AppCoordinator;

struct Held<P> {
    tab: TabId,
    ask: u64,
    still: Option<P>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted<P> {
    Nothing,
    Waiting,
    Shown(P),
    Capture(u64),
}

pub struct PeekStills<P> {
    by_window: HashMap<WindowId, Held<P>>,
    asks: u64,
}

impl<P> Default for PeekStills<P> {
    fn default() -> Self {
        Self {
            by_window: HashMap::new(),
            asks: 0,
        }
    }
}

impl<P: Clone> PeekStills<P> {
    pub fn want(&mut self, window: &WindowId, under: Option<&TabId>) -> Wanted<P> {
        let Some(tab) = under else {
            self.by_window.remove(window);
            return Wanted::Nothing;
        };
        if let Some(held) = self.by_window.get(window).filter(|held| &held.tab == tab) {
            return match &held.still {
                Some(still) => Wanted::Shown(still.clone()),
                None => Wanted::Waiting,
            };
        }
        self.asks = self.asks.wrapping_add(1);
        let ask = self.asks;
        self.by_window.insert(
            window.clone(),
            Held {
                tab: tab.clone(),
                ask,
                still: None,
            },
        );
        Wanted::Capture(ask)
    }

    pub fn taken(&mut self, window: &WindowId, ask: u64, still: Option<P>) -> bool {
        let Some(still) = still else {
            return false;
        };
        match self.by_window.get_mut(window) {
            Some(held) if held.ask == ask => {
                held.still = Some(still);
                true
            }
            _ => false,
        }
    }

    pub fn forget_window(&mut self, window: &WindowId) {
        self.by_window.remove(window);
    }
}

impl AppCoordinator {
    pub(crate) fn peek_still(
        &self,
        window: &WindowId,
        under: Option<&TabId>,
    ) -> Option<Arc<Image>> {
        let wanted = self.bridge.lock().peek_stills.want(window, under);
        let ask = match wanted {
            Wanted::Shown(still) => return Some(still),
            Wanted::Nothing | Wanted::Waiting => return None,
            Wanted::Capture(ask) => ask,
        };
        let (engine, engine_tab) = under.and_then(|tab| self.engine().zip(self.engine_tab(tab)))?;
        let me = self.weak();
        let window = window.clone();
        self.spawn(async move {
            let still = crate::pin_handoff::capture_still(engine, engine_tab).await;
            if let Some(me) = me.upgrade()
                && me.bridge.lock().peek_stills.taken(&window, ask, still)
            {
                me.signal.emit(HostTopics::PAGE);
            }
        });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> WindowId {
        WindowId::new("w-1")
    }

    #[test]
    fn the_page_under_a_peek_is_captured_once_and_then_shown() {
        let mut stills = PeekStills::<&str>::default();
        let page = TabId::new("page");
        let Wanted::Capture(ask) = stills.want(&window(), Some(&page)) else {
            panic!("the first ask captures the page");
        };
        assert_eq!(stills.want(&window(), Some(&page)), Wanted::Waiting);
        assert!(stills.taken(&window(), ask, Some("still")));
        assert_eq!(stills.want(&window(), Some(&page)), Wanted::Shown("still"));
    }

    #[test]
    fn a_closed_peek_forgets_its_still_so_the_next_peek_captures_a_fresh_one() {
        let mut stills = PeekStills::<&str>::default();
        let page = TabId::new("page");
        let Wanted::Capture(first) = stills.want(&window(), Some(&page)) else {
            panic!("the first ask captures the page");
        };
        assert!(stills.taken(&window(), first, Some("old")));
        assert_eq!(stills.want(&window(), None), Wanted::Nothing);
        let Wanted::Capture(second) = stills.want(&window(), Some(&page)) else {
            panic!("a new peek captures the page again");
        };
        assert_ne!(first, second);
        assert!(
            !stills.taken(&window(), first, Some("late")),
            "a capture from the closed peek never lands on the new one"
        );
        assert_eq!(stills.want(&window(), Some(&page)), Wanted::Waiting);
    }

    #[test]
    fn switching_the_page_under_the_peek_drops_the_old_still() {
        let mut stills = PeekStills::<&str>::default();
        let first = TabId::new("first");
        let second = TabId::new("second");
        let Wanted::Capture(ask) = stills.want(&window(), Some(&first)) else {
            panic!("the first ask captures the page");
        };
        assert!(matches!(
            stills.want(&window(), Some(&second)),
            Wanted::Capture(_)
        ));
        assert!(
            !stills.taken(&window(), ask, Some("first")),
            "the first page's still never shows over the second page"
        );
    }

    #[test]
    fn a_failed_capture_leaves_the_live_page_instead_of_retrying() {
        let mut stills = PeekStills::<&str>::default();
        let page = TabId::new("page");
        let Wanted::Capture(ask) = stills.want(&window(), Some(&page)) else {
            panic!("the first ask captures the page");
        };
        assert!(!stills.taken(&window(), ask, None));
        assert_eq!(stills.want(&window(), Some(&page)), Wanted::Waiting);
    }

    #[test]
    fn each_window_keeps_its_own_still() {
        let mut stills = PeekStills::<&str>::default();
        let page = TabId::new("page");
        let other = WindowId::new("w-2");
        let Wanted::Capture(ask) = stills.want(&window(), Some(&page)) else {
            panic!("the first ask captures the page");
        };
        assert!(matches!(
            stills.want(&other, Some(&page)),
            Wanted::Capture(_)
        ));
        assert!(stills.taken(&window(), ask, Some("still")));
        stills.forget_window(&other);
        assert_eq!(stills.want(&window(), Some(&page)), Wanted::Shown("still"));
    }
}
