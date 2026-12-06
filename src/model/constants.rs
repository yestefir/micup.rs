//! Wire constants shared with Micup's TypeScript and Go SDKs.

pub mod guild {
    pub const VERIFICATION_NONE: u8 = 0;
    pub const VERIFICATION_LOW: u8 = 1;
    pub const VERIFICATION_MEDIUM: u8 = 2;
    pub const VERIFICATION_HIGH: u8 = 3;

    pub const MFA_NONE: u8 = 0;
    pub const MFA_ELEVATED: u8 = 1;

    pub const EXPLICIT_FILTER_DISABLED: u8 = 0;
    pub const EXPLICIT_FILTER_MEMBERS_WITHOUT_ROLES: u8 = 1;
    pub const EXPLICIT_FILTER_ALL_MEMBERS: u8 = 2;

    pub const NOTIFY_ALL_MESSAGES: u8 = 0;
    pub const NOTIFY_ONLY_MENTIONS: u8 = 1;
}

pub mod invite {
    pub const GUILD: u8 = 0;
    pub const GROUP_DM: u8 = 1;
}

pub mod search_has {
    pub const IMAGE: &str = "image";
    pub const SOUND: &str = "sound";
    pub const VIDEO: &str = "video";
    pub const FILE: &str = "file";
    pub const STICKER: &str = "sticker";
    pub const EMBED: &str = "embed";
    pub const LINK: &str = "link";
    pub const SNAPSHOT: &str = "snapshot";
}

pub mod embed {
    pub const RICH: &str = "rich";
}

pub mod mention_preference {
    pub const NO_PREFERENCE: u8 = 0;
    pub const PREFER_MENTION: u8 = 1;
    pub const PREFER_NO_MENTION: u8 = 2;
}

pub mod join_source {
    pub const CREATOR: u8 = 0;
    pub const INSTANT_INVITE: u8 = 1;
    pub const VANITY_URL: u8 = 2;
    pub const BOT_INVITE: u8 = 3;
    pub const ADMIN_FORCE_ADD: u8 = 4;
    pub const DISCOVERY: u8 = 6;
}

pub mod webhook {
    pub const INCOMING: u8 = 1;
    pub const CHANNEL_FOLLOWER: u8 = 2;
}

pub mod interaction_context {
    pub const GUILD: u8 = 0;
    pub const BOT_DM: u8 = 1;
    pub const PRIVATE_CHANNEL: u8 = 2;
}

pub mod interaction_type {
    pub const PING: u8 = 1;
    pub const COMMAND: u8 = 2;
    pub const COMPONENT: u8 = 3;
    pub const AUTOCOMPLETE: u8 = 4;
    pub const MODAL: u8 = 5;
}

pub mod command_type {
    pub const CHAT_INPUT: u8 = 1;
    pub const USER: u8 = 2;
    pub const MESSAGE: u8 = 3;
}

pub mod command_option_type {
    pub const SUBCOMMAND: u8 = 1;
    pub const SUBCOMMAND_GROUP: u8 = 2;
    pub const STRING: u8 = 3;
    pub const INTEGER: u8 = 4;
    pub const BOOLEAN: u8 = 5;
    pub const USER: u8 = 6;
    pub const CHANNEL: u8 = 7;
    pub const ROLE: u8 = 8;
    pub const MENTIONABLE: u8 = 9;
    pub const NUMBER: u8 = 10;
    pub const ATTACHMENT: u8 = 11;
}

pub mod component_type {
    pub const ACTION_ROW: u8 = 1;
    pub const BUTTON: u8 = 2;
    pub const STRING_SELECT: u8 = 3;
    pub const TEXT_INPUT: u8 = 4;
    pub const USER_SELECT: u8 = 5;
    pub const ROLE_SELECT: u8 = 6;
    pub const MENTIONABLE_SELECT: u8 = 7;
    pub const CHANNEL_SELECT: u8 = 8;
}

pub mod relationship {
    pub const FRIEND: u8 = 1;
    pub const BLOCKED: u8 = 2;
    pub const INCOMING_REQUEST: u8 = 3;
    pub const OUTGOING_REQUEST: u8 = 4;
}

pub mod overwrite {
    pub const ROLE: u8 = 0;
    pub const MEMBER: u8 = 1;
}
