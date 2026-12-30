use std::collections::VecDeque;

use crate::protocol::{Z407Command, Z407Response};

/// Maximum number of queued step commands per axis in the same direction.
pub const MAX_PENDING_STEPS: usize = 6;

/// Default auto-release idle timeout in seconds.
pub const DEFAULT_AUTO_RELEASE_SECS: u64 = 6;

/// Default auto-release idle timeout in milliseconds.
pub const DEFAULT_IDLE_TIMEOUT_MS: u64 = DEFAULT_AUTO_RELEASE_SECS * 1_000;

/// Hardware step axis for coalescing and direction-reversal cancellation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepAxis {
    Volume,
    Bass,
}

/// Direction of a step command on a [`StepAxis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepDir {
    Up,
    Down,
}

fn classify_step(cmd: &Z407Command) -> Option<(StepAxis, StepDir)> {
    match cmd {
        Z407Command::VolumeUp => Some((StepAxis::Volume, StepDir::Up)),
        Z407Command::VolumeDown => Some((StepAxis::Volume, StepDir::Down)),
        Z407Command::BassUp => Some((StepAxis::Bass, StepDir::Up)),
        Z407Command::BassDown => Some((StepAxis::Bass, StepDir::Down)),
        _ => None,
    }
}

fn is_input_command(cmd: &Z407Command) -> bool {
    matches!(
        cmd,
        Z407Command::InputBluetooth | Z407Command::InputAux | Z407Command::InputUsb
    )
}

/// Result returned when enqueueing a command into [`CommandQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnqueueOutcome {
    pub queued_len: usize,
    pub dropped_opposite: usize,
    pub capped_same_dir: bool,
}

/// Serialized command queue with direction-reversal cancellation, per-axis
/// same-direction backlog capping, and input-selection coalescing.
#[derive(Debug, Default, Clone)]
pub struct CommandQueue {
    items: VecDeque<Z407Command>,
}

impl CommandQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enqueue(&mut self, cmd: Z407Command) -> EnqueueOutcome {
        let mut dropped_opposite = 0usize;
        let mut capped_same_dir = false;

        if let Some((axis, dir)) = classify_step(&cmd) {
            let before = self.items.len();
            self.items.retain(|existing| match classify_step(existing) {
                Some((ex_axis, ex_dir)) => !(ex_axis == axis && ex_dir != dir),
                None => true,
            });
            dropped_opposite = before - self.items.len();

            let same_dir_count = self
                .items
                .iter()
                .filter(|existing| classify_step(existing) == Some((axis, dir)))
                .count();

            if same_dir_count >= MAX_PENDING_STEPS {
                capped_same_dir = true;
            } else {
                self.items.push_back(cmd);
            }
        } else if is_input_command(&cmd) {
            self.items.retain(|existing| !is_input_command(existing));
            self.items.push_back(cmd);
        } else {
            self.items.push_back(cmd);
        }

        EnqueueOutcome {
            queued_len: self.items.len(),
            dropped_opposite,
            capped_same_dir,
        }
    }

    pub fn pop_next(&mut self) -> Option<Z407Command> {
        self.items.pop_front()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Check whether a decoded BLE notification ACK matches the command that was sent.
    pub fn should_ack_match(sent: &Z407Command, resp: &Z407Response) -> bool {
        match (sent, resp) {
            (Z407Command::Raw(bytes), Z407Response::CommandAck(acked)) => {
                match Z407Command::from_bytes(bytes) {
                    Some(known) => acked == &known,
                    None => true,
                }
            }
            (cmd, Z407Response::CommandAck(acked)) => acked == cmd,
            _ => false,
        }
    }
}

/// Tracks idle activity for automatic BLE slot release.
///
/// Uses a monotonically increasing generation counter so any new activity
/// or toggle invalidates previously scheduled sleep timers.
#[derive(Debug, Clone)]
pub struct AutoReleaseTracker {
    enabled: bool,
    timeout_ms: u64,
    last_activity_ms: Option<u64>,
    generation: u64,
}

impl Default for AutoReleaseTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl AutoReleaseTracker {
    pub fn new() -> Self {
        Self {
            enabled: true,
            timeout_ms: DEFAULT_IDLE_TIMEOUT_MS,
            last_activity_ms: None,
            generation: 0,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn timeout_secs(&self) -> u64 {
        self.timeout_ms / 1_000
    }

    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    pub fn set_enabled(&mut self, enabled: bool) -> u64 {
        self.enabled = enabled;
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    pub fn record_activity(&mut self, now_ms: u64) -> u64 {
        self.last_activity_ms = Some(now_ms);
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    pub fn clear_activity(&mut self) -> u64 {
        self.last_activity_ms = None;
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    pub fn should_release(
        &self,
        now_ms: u64,
        expected_gen: u64,
        queue_empty: bool,
        is_connected: bool,
    ) -> bool {
        if !self.enabled || !is_connected || !queue_empty || self.generation != expected_gen {
            return false;
        }
        let Some(last) = self.last_activity_ms else {
            return false;
        };
        now_ms.saturating_sub(last) >= self.timeout_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_ordering_for_distinct_commands() {
        let mut q = CommandQueue::new();
        q.enqueue(Z407Command::VolumeUp);
        q.enqueue(Z407Command::BassDown);
        q.enqueue(Z407Command::PlayPause);
        q.enqueue(Z407Command::InputAux);

        assert_eq!(q.len(), 4);
        assert_eq!(q.pop_next(), Some(Z407Command::VolumeUp));
        assert_eq!(q.pop_next(), Some(Z407Command::BassDown));
        assert_eq!(q.pop_next(), Some(Z407Command::PlayPause));
        assert_eq!(q.pop_next(), Some(Z407Command::InputAux));
        assert!(q.is_empty());
    }

    #[test]
    fn direction_reversal_drops_only_same_axis_opposite_steps() {
        let mut q = CommandQueue::new();
        q.enqueue(Z407Command::VolumeUp);
        q.enqueue(Z407Command::BassUp);
        q.enqueue(Z407Command::VolumeUp);
        q.enqueue(Z407Command::InputUsb);
        q.enqueue(Z407Command::VolumeUp);

        let outcome = q.enqueue(Z407Command::VolumeDown);
        assert_eq!(outcome.dropped_opposite, 3);
        assert!(!outcome.capped_same_dir);
        assert_eq!(outcome.queued_len, 3);

        assert_eq!(q.pop_next(), Some(Z407Command::BassUp));
        assert_eq!(q.pop_next(), Some(Z407Command::InputUsb));
        assert_eq!(q.pop_next(), Some(Z407Command::VolumeDown));
        assert!(q.is_empty());
    }

    #[test]
    fn same_direction_backlog_is_capped() {
        let mut q = CommandQueue::new();
        for i in 0..MAX_PENDING_STEPS {
            let outcome = q.enqueue(Z407Command::VolumeUp);
            assert!(!outcome.capped_same_dir);
            assert_eq!(outcome.queued_len, i + 1);
        }

        let capped = q.enqueue(Z407Command::VolumeUp);
        assert!(capped.capped_same_dir);
        assert_eq!(capped.dropped_opposite, 0);
        assert_eq!(capped.queued_len, MAX_PENDING_STEPS);

        // Bass axis is independent and still accepts commands.
        let bass = q.enqueue(Z407Command::BassDown);
        assert!(!bass.capped_same_dir);
        assert_eq!(bass.queued_len, MAX_PENDING_STEPS + 1);
    }

    #[test]
    fn input_commands_coalesce_to_latest() {
        let mut q = CommandQueue::new();
        q.enqueue(Z407Command::VolumeUp);
        q.enqueue(Z407Command::InputBluetooth);
        q.enqueue(Z407Command::InputAux);
        q.enqueue(Z407Command::InputUsb);

        assert_eq!(q.len(), 2);
        assert_eq!(q.pop_next(), Some(Z407Command::VolumeUp));
        assert_eq!(q.pop_next(), Some(Z407Command::InputUsb));
        assert!(q.is_empty());
    }

    #[test]
    fn ack_matching_covers_known_and_raw_commands() {
        let vol_up_ack = Z407Response::decode(&[0xC0, 0x02]);
        let vol_down_ack = Z407Response::decode(&[0xC0, 0x03]);
        let bt_ack = Z407Response::decode(&[0xC1, 0x01]);
        let status_notice = Z407Response::decode(&[0xCF, 0x04]);

        assert!(CommandQueue::should_ack_match(
            &Z407Command::VolumeUp,
            &vol_up_ack
        ));
        assert!(!CommandQueue::should_ack_match(
            &Z407Command::VolumeUp,
            &vol_down_ack
        ));
        assert!(CommandQueue::should_ack_match(
            &Z407Command::VolumeDown,
            &vol_down_ack
        ));
        assert!(CommandQueue::should_ack_match(
            &Z407Command::InputBluetooth,
            &bt_ack
        ));
        assert!(!CommandQueue::should_ack_match(
            &Z407Command::InputBluetooth,
            &status_notice
        ));

        // Raw known frame matches only its decoded command ACK.
        let raw_vol_up = Z407Command::Raw(vec![0x80, 0x02]);
        assert!(CommandQueue::should_ack_match(&raw_vol_up, &vol_up_ack));
        assert!(!CommandQueue::should_ack_match(&raw_vol_up, &vol_down_ack));

        // Raw unknown frame matches any CommandAck.
        let raw_unknown = Z407Command::Raw(vec![0x99, 0x01]);
        assert!(CommandQueue::should_ack_match(&raw_unknown, &bt_ack));
        assert!(!CommandQueue::should_ack_match(&raw_unknown, &status_notice));
    }

    #[test]
    fn auto_release_tracker_defaults_and_generation_semantics() {
        let mut tracker = AutoReleaseTracker::new();
        assert!(tracker.is_enabled());
        assert_eq!(tracker.timeout_secs(), 6);
        assert_eq!(tracker.timeout_ms(), 6_000);

        // No activity yet.
        assert!(!tracker.should_release(10_000, 0, true, true));

        // Record activity at t=1000.
        let g1 = tracker.record_activity(1_000);
        assert!(!tracker.should_release(6_999, g1, true, true));
        assert!(tracker.should_release(7_000, g1, true, true));
        assert!(tracker.should_release(9_000, g1, true, true));

        // Refuses when queue is non-empty or disconnected.
        assert!(!tracker.should_release(7_000, g1, false, true));
        assert!(!tracker.should_release(7_000, g1, true, false));

        // New activity invalidates prior generation.
        let g2 = tracker.record_activity(2_000);
        assert_ne!(g1, g2);
        assert!(!tracker.should_release(7_000, g1, true, true));
        assert!(!tracker.should_release(7_999, g2, true, true));
        assert!(tracker.should_release(8_000, g2, true, true));

        // Disabling prevents release and bumps generation.
        let g3 = tracker.set_enabled(false);
        assert!(!tracker.is_enabled());
        assert!(!tracker.should_release(20_000, g2, true, true));
        assert!(!tracker.should_release(20_000, g3, true, true));

        // Clearing activity prevents release.
        let _ = tracker.set_enabled(true);
        let g4 = tracker.clear_activity();
        assert!(!tracker.should_release(20_000, g4, true, true));
    }
}
