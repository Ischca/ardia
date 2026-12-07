use std::collections::HashMap;
use std::time::Duration;

use ardia_engine::EngineTabId;

const LONGEST_ACK: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub struct ResizeAcks(HashMap<EngineTabId, Duration>);

impl ResizeAcks {
    pub fn note(&mut self, tab: EngineTabId, latency_ms: f64) {
        if !latency_ms.is_finite() || latency_ms < 0.0 {
            return;
        }
        let latency = Duration::from_secs_f64((latency_ms / 1000.0).min(LONGEST_ACK.as_secs_f64()));
        self.0.insert(tab, latency);
    }

    pub fn latest(&self, tab: EngineTabId) -> Option<Duration> {
        self.0.get(&tab).copied()
    }

    pub fn forget(&mut self, tab: EngineTabId) {
        self.0.remove(&tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(raw: u64) -> EngineTabId {
        EngineTabId::from_raw(raw).expect("tab id")
    }

    #[test]
    fn keeps_each_tabs_last_ack_and_forgets_closed_tabs() {
        let mut acks = ResizeAcks::default();
        assert_eq!(acks.latest(tab(1)), None);
        acks.note(tab(1), 930.0);
        acks.note(tab(2), 12.5);
        acks.note(tab(1), 450.0);
        assert_eq!(acks.latest(tab(1)), Some(Duration::from_millis(450)));
        assert_eq!(acks.latest(tab(2)), Some(Duration::from_micros(12_500)));
        acks.forget(tab(1));
        assert_eq!(acks.latest(tab(1)), None);
        assert_eq!(acks.latest(tab(2)), Some(Duration::from_micros(12_500)));
    }

    #[test]
    fn ignores_impossible_latencies_and_caps_huge_ones() {
        let mut acks = ResizeAcks::default();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            acks.note(tab(3), bad);
            assert_eq!(acks.latest(tab(3)), None, "{bad}");
        }
        acks.note(tab(3), 1.0e12);
        assert_eq!(acks.latest(tab(3)), Some(LONGEST_ACK));
    }
}
