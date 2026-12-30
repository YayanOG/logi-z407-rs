pub mod diagnostics;
pub mod protocol;
pub mod queue;
pub mod state;

pub use diagnostics::{DiagnosticFrame, DiagnosticLog, FrameDirection};
pub use protocol::{
    format_hex, parse_hex, ProtocolError, Z407Command, Z407Response, COMMAND_CHAR_UUID,
    RESPONSE_CHAR_UUID, SERVICE_UUID,
};
pub use queue::{
    AutoReleaseTracker, CommandQueue, EnqueueOutcome, DEFAULT_AUTO_RELEASE_SECS,
    DEFAULT_IDLE_TIMEOUT_MS, MAX_PENDING_STEPS,
};
pub use state::{ConnectionState, HandshakeAction, HandshakeMachine};
