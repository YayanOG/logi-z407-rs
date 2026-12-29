use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::protocol::format_hex;

pub const DEFAULT_LOG_CAPACITY: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameDirection {
    Tx,
    Rx,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticFrame {
    pub timestamp_ms: u64,
    pub direction: FrameDirection,
    pub hex: String,
    pub description: String,
}

impl DiagnosticFrame {
    pub fn tx(timestamp_ms: u64, bytes: &[u8], description: impl Into<String>) -> Self {
        Self {
            timestamp_ms,
            direction: FrameDirection::Tx,
            hex: format_hex(bytes),
            description: description.into(),
        }
    }

    pub fn rx(timestamp_ms: u64, bytes: &[u8], description: impl Into<String>) -> Self {
        Self {
            timestamp_ms,
            direction: FrameDirection::Rx,
            hex: format_hex(bytes),
            description: description.into(),
        }
    }

    pub fn system(timestamp_ms: u64, description: impl Into<String>) -> Self {
        Self {
            timestamp_ms,
            direction: FrameDirection::System,
            hex: String::new(),
            description: description.into(),
        }
    }
}

/// Bounded ring buffer storing the most recent diagnostic TX/RX/system frames.
#[derive(Debug, Clone)]
pub struct DiagnosticLog {
    capacity: usize,
    entries: VecDeque<DiagnosticFrame>,
}

impl Default for DiagnosticLog {
    fn default() -> Self {
        Self::new(DEFAULT_LOG_CAPACITY)
    }
}

impl DiagnosticLog {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            entries: VecDeque::with_capacity(cap),
        }
    }

    pub fn push(&mut self, frame: DiagnosticFrame) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(frame);
    }

    pub fn entries(&self) -> Vec<DiagnosticFrame> {
        self.entries.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_evicts_oldest_entries() {
        let mut log = DiagnosticLog::new(2);
        log.push(DiagnosticFrame::system(1, "one"));
        log.push(DiagnosticFrame::system(2, "two"));
        log.push(DiagnosticFrame::system(3, "three"));

        assert_eq!(log.len(), 2);
        let items = log.entries();
        assert_eq!(items[0].description, "two");
        assert_eq!(items[1].description, "three");

        log.clear();
        assert!(log.is_empty());
    }
}
