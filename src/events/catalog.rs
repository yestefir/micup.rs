use super::{EventType, chat::*, guild::*, social::*, system::*};
use crate::{
    model::{Channel, Interaction, ThreadMember, User, VoiceState},
    rest::Invite,
};

macro_rules! catalog {
    ($($name:ident: $payload:ty),+ $(,)?) => {
        $(pub const $name: EventType<$payload> = EventType::new(stringify!($name));)+

        pub const KNOWN_EVENTS: &[&str] = &[$(stringify!($name)),+];

        pub fn is_known_event(name: &str) -> bool {
            matches!(name, $(stringify!($name))|+)
        }

    };
}

catalog! {
    APPLICATION_COMMANDS_UPDATE: ApplicationCommandsUpdate,
    CALL_CREATE: Call,
    CALL_DELETE: CallDelete,
    CALL_UPDATE: Call,
    CHANNEL_CREATE: Channel,
    CHANNEL_DELETE: Channel,
    CHANNEL_MEMBER_COUNTS_UPDATE: ChannelMemberCountsUpdate,
    CHANNEL_PINS_UPDATE: ChannelPinsUpdate,
    CHANNEL_RECIPIENT_ADD: ChannelRecipient,
    CHANNEL_RECIPIENT_REMOVE: ChannelRecipient,
    CHANNEL_UPDATE: Channel,
    CHANNEL_UPDATE_BULK: ChannelUpdateBulk,
    ENTRANCE_SOUND_PLAY: EntranceSoundPlay,
    GATEWAY_ROLLOUT_UPDATE: GatewayRollout,
    GUILD_AUDIT_LOG_ENTRY_CREATE: GuildAuditLogEntry,
    GUILD_BAN_ADD: GuildUser,
    GUILD_BAN_REMOVE: GuildUser,
    GUILD_COUNTS_UPDATE: GuildCountsUpdate,
    GUILD_CREATE: GuildEvent,
    GUILD_DELETE: GuildDelete,
    GUILD_EMOJIS_UPDATE: GuildEmojisUpdate,
    GUILD_MEMBER_ADD: GuildMember,
    GUILD_MEMBER_LIST_UPDATE: MemberListUpdate,
    GUILD_MEMBER_REMOVE: GuildUser,
    GUILD_MEMBER_UPDATE: GuildMember,
    GUILD_MEMBERS_CHUNK: MembersChunk,
    GUILD_ROLE_CREATE: RoleEvent,
    GUILD_ROLE_DELETE: RoleDelete,
    GUILD_ROLE_UPDATE: RoleEvent,
    GUILD_ROLE_UPDATE_BULK: RoleUpdateBulk,
    GUILD_SOUNDBOARD_SOUND_PLAY: SoundboardSoundPlay,
    GUILD_SOUNDBOARD_SOUNDS_UPDATE: SoundboardSoundsUpdate,
    GUILD_STICKERS_UPDATE: GuildStickersUpdate,
    GUILD_SYNC: GuildEvent,
    GUILD_UPDATE: GuildEvent,
    INTERACTION_CREATE: Interaction,
    INVITE_CREATE: Invite,
    INVITE_DELETE: InviteDelete,
    MESSAGE_CREATE: MessageCreate,
    MESSAGE_DELETE: MessageDelete,
    MESSAGE_DELETE_BULK: MessageDeleteBulk,
    MESSAGE_REACTION_ADD: ReactionEvent,
    MESSAGE_REACTION_ADD_MANY: ReactionAddMany,
    MESSAGE_REACTION_REMOVE: ReactionEvent,
    MESSAGE_REACTION_REMOVE_ALL: ReactionTarget,
    MESSAGE_REACTION_REMOVE_EMOJI: ReactionRemoveEmoji,
    MESSAGE_UPDATE: MessageUpdate,
    PASSIVE_UPDATES: PassiveUpdates,
    PRESENCE_UPDATE: PresenceUpdate,
    PRESENCE_UPDATE_BULK: PresenceUpdateBulk,
    RATE_LIMITED: RateLimited,
    READY: Ready,
    RELATIONSHIP_ADD: Relationship,
    RELATIONSHIP_REMOVE: RelationshipRemove,
    RELATIONSHIP_UPDATE: Relationship,
    RESUMED: Resumed,
    SESSIONS_REPLACE: Vec<ClientSession>,
    THREAD_CREATE: ThreadCreate,
    THREAD_DELETE: ThreadDelete,
    THREAD_LIST_SYNC: ThreadListSync,
    THREAD_MEMBER_LIST_UPDATE: ThreadMemberListUpdate,
    THREAD_MEMBER_UPDATE: ThreadMember,
    THREAD_MEMBERS_UPDATE: ThreadMembersUpdate,
    THREAD_UPDATE: Channel,
    TYPING_START: TypingStart,
    USER_UPDATE: User,
    VOICE_SERVER_UPDATE: VoiceServerUpdate,
    VOICE_STATE_UPDATE: VoiceState,
    WEBHOOKS_UPDATE: WebhooksUpdate,
}
