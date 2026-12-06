mod commands;
mod compression;
mod constants;
mod protocol;
mod requests;
mod resolve;
mod session;
mod shards;
mod socket;
mod voice;

pub(crate) use requests::MemberPacing;
pub use requests::{ChannelMemberCount, GuildCount, GuildMembersRequest, Subscription};

pub use commands::GatewaySender;
pub use constants::*;

pub use protocol::{Event, GatewayError, INTERACTION_CREATE, MESSAGE_CREATE, READY, RESUMED};
pub use session::DispatchMode;
pub use session::{
    BeforeIdentify, DEFAULT_IDENTIFY_INTERVAL, GatewayLifecycle, GuildMemberInventory,
    ReconnectPolicy, Session, SessionOptions,
};
pub use shards::{Shard, ShardManager, ShardManagerOptions};
pub use voice::{VoiceEvent, VoiceGrant, VoiceJoinOptions};

use protocol::{MAX_DISPATCH_BYTES, MAX_DISPATCH_QUEUE, MAX_MESSAGE, Packet};
pub(crate) use session::IdentifyGate;
