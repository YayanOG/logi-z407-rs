use serde::{Deserialize, Serialize};

use crate::protocol::{Z407Command, Z407Response};

/// High-level connection lifecycle states exposed to UI and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "detail", rename_all = "snake_case")]
pub enum ConnectionState {
    Disconnected,
    Scanning,
    Connecting,
    Subscribing,
    HandshakingStep1,
    HandshakingStep2,
    Ready,
    Error(String),
}

impl ConnectionState {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Scanning
                | Self::Connecting
                | Self::Subscribing
                | Self::HandshakingStep1
                | Self::HandshakingStep2
        )
    }
}

/// Action returned by the handshake state machine after an event or RX frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandshakeAction {
    None,
    Send(Z407Command),
    Ready,
    Fail(String),
}

/// Deterministic Z407 handshake state machine.
///
/// Sequence:
/// 1. `on_subscribed()` -> sends `0x8405` (`HandshakingStep1`)
/// 2. RX `0xD40501` -> sends `0x8400` (`HandshakingStep2`)
/// 3. RX `0xD40001` -> transitions immediately to `Ready` (does NOT hard-block on `0xD40003`)
/// 4. RX `0xD40003` -> accepted as benign confirmation in either `HandshakingStep2` or `Ready`
#[derive(Debug, Clone)]
pub struct HandshakeMachine {
    state: ConnectionState,
}

impl Default for HandshakeMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl HandshakeMachine {
    pub fn new() -> Self {
        Self {
            state: ConnectionState::Disconnected,
        }
    }

    pub fn state(&self) -> &ConnectionState {
        &self.state
    }

    pub fn set_state(&mut self, state: ConnectionState) {
        self.state = state;
    }

    pub fn reset(&mut self) {
        self.state = ConnectionState::Disconnected;
    }

    /// Call immediately after CCCD notification subscription completes.
    pub fn on_subscribed(&mut self) -> HandshakeAction {
        self.state = ConnectionState::HandshakingStep1;
        HandshakeAction::Send(Z407Command::HandshakeInit)
    }

    /// Feed a decoded BLE notification into the state machine.
    pub fn on_response(&mut self, response: &Z407Response) -> HandshakeAction {
        match (&self.state, response) {
            (ConnectionState::HandshakingStep1, Z407Response::HandshakeInitAck) => {
                self.state = ConnectionState::HandshakingStep2;
                HandshakeAction::Send(Z407Command::HandshakeAck)
            }
            (ConnectionState::HandshakingStep2, Z407Response::HandshakeComplete) => {
                self.state = ConnectionState::Ready;
                HandshakeAction::Ready
            }
            (ConnectionState::HandshakingStep2, Z407Response::ConnectedNotice) => {
                // Some firmware revisions may emit 0xD40003 directly or after 0xD40001.
                self.state = ConnectionState::Ready;
                HandshakeAction::Ready
            }
            (ConnectionState::HandshakingStep2, Z407Response::HandshakeStatus(_)) => {
                // Active input/state variants (e.g., 0xD40002 on AUX) also complete handshake.
                self.state = ConnectionState::Ready;
                HandshakeAction::Ready
            }
            (ConnectionState::Ready, Z407Response::ConnectedNotice) => HandshakeAction::None,
            (ConnectionState::Ready, Z407Response::HandshakeStatus(_)) => HandshakeAction::None,
            (ConnectionState::Ready, Z407Response::CommandAck(_)) => HandshakeAction::None,
            _ => HandshakeAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_completes_without_waiting_for_d40003() {
        let mut sm = HandshakeMachine::new();
        assert_eq!(sm.state(), &ConnectionState::Disconnected);

        let a1 = sm.on_subscribed();
        assert_eq!(a1, HandshakeAction::Send(Z407Command::HandshakeInit));
        assert_eq!(sm.state(), &ConnectionState::HandshakingStep1);

        let a2 = sm.on_response(&Z407Response::HandshakeInitAck);
        assert_eq!(a2, HandshakeAction::Send(Z407Command::HandshakeAck));
        assert_eq!(sm.state(), &ConnectionState::HandshakingStep2);

        let a3 = sm.on_response(&Z407Response::HandshakeComplete);
        assert_eq!(a3, HandshakeAction::Ready);
        assert!(sm.state().is_ready());

        // Trailing 0xD40003 is benign and keeps state Ready.
        let a4 = sm.on_response(&Z407Response::ConnectedNotice);
        assert_eq!(a4, HandshakeAction::None);
        assert!(sm.state().is_ready());
    }

    #[test]
    fn accepts_d40003_if_it_arrives_instead_of_d40001() {
        let mut sm = HandshakeMachine::new();
        sm.on_subscribed();
        sm.on_response(&Z407Response::HandshakeInitAck);
        let a3 = sm.on_response(&Z407Response::ConnectedNotice);
        assert_eq!(a3, HandshakeAction::Ready);
        assert!(sm.state().is_ready());
    }

    #[test]
    fn accepts_d40002_during_handshake_step2() {
        let mut sm = HandshakeMachine::new();
        sm.on_subscribed();
        sm.on_response(&Z407Response::HandshakeInitAck);
        let a3 = sm.on_response(&Z407Response::HandshakeStatus(0x02));
        assert_eq!(a3, HandshakeAction::Ready);
        assert!(sm.state().is_ready());
        assert_eq!(
            sm.on_response(&Z407Response::HandshakeStatus(0x02)),
            HandshakeAction::None
        );
    }

    #[test]
    fn ignores_unknown_frames_during_handshake() {
        let mut sm = HandshakeMachine::new();
        sm.on_subscribed();
        let action = sm.on_response(&Z407Response::Unknown(vec![0xFF]));
        assert_eq!(action, HandshakeAction::None);
        assert_eq!(sm.state(), &ConnectionState::HandshakingStep1);
    }
}
