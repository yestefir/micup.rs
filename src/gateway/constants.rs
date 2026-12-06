pub const PROTOCOL_VERSION: &str = "1";
pub const ENCODING: &str = "json";

pub const OP_DISPATCH: u8 = 0;
pub const OP_HEARTBEAT: u8 = 1;
pub const OP_IDENTIFY: u8 = 2;
pub const OP_PRESENCE_UPDATE: u8 = 3;
pub const OP_VOICE_STATE_UPDATE: u8 = 4;
pub const OP_RESUME: u8 = 6;
pub const OP_RECONNECT: u8 = 7;
pub const OP_REQUEST_GUILD_MEMBERS: u8 = 8;
pub const OP_INVALID_SESSION: u8 = 9;
pub const OP_HELLO: u8 = 10;
pub const OP_HEARTBEAT_ACK: u8 = 11;
pub const OP_GATEWAY_ERROR: u8 = 12;
pub const OP_VOICE_SIGNAL: u8 = 13;
pub const OP_LAZY_REQUEST: u8 = 14;
pub const OP_REQUEST_GUILD_COUNTS: u8 = 15;
pub const OP_REQUEST_CHANNEL_MEMBER_COUNTS: u8 = 16;
pub const OP_REQUEST_FORUM_UNREADS: u8 = 28;

/// Micup-specific WebSocket close codes.
pub mod close_code {
    pub const UNKNOWN_ERROR: u16 = 4000;
    pub const UNKNOWN_OPCODE: u16 = 4001;
    pub const DECODE_ERROR: u16 = 4002;
    pub const NOT_AUTHENTICATED: u16 = 4003;
    pub const AUTHENTICATION_FAILED: u16 = 4004;
    pub const ALREADY_AUTHENTICATED: u16 = 4005;
    pub const INVALID_SEQUENCE: u16 = 4007;
    pub const RATE_LIMITED: u16 = 4008;
    pub const SESSION_TIMEOUT: u16 = 4009;
    pub const INVALID_SHARD: u16 = 4010;
    pub const SHARDING_REQUIRED: u16 = 4011;
    pub const INVALID_API_VERSION: u16 = 4012;
}

/// Codes sent by the Gateway when a voice join is refused.
pub mod voice_refusal_code {
    pub const CHANNEL_FULL: &str = "VOICE_CHANNEL_FULL";
    pub const P2P_CONSENT_REQUIRED: &str = "VOICE_P2P_CONSENT_REQUIRED";
    pub const P2P_UNAVAILABLE: &str = "VOICE_P2P_UNAVAILABLE";
}

bitflags::bitflags! {
    /// Flags advertised when identifying a Gateway session.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct GatewayFlags: u64 {
        const DEBOUNCE_MESSAGE_REACTIONS = 1 << 1;
        const CHANNEL_THREADS = 1 << 2;
        const GUILD_VISITS = 1 << 3;
        const _ = u64::MAX;
    }
}
