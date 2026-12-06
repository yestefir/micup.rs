//! Micup API limits used by the SDK's request validators.

// Channel, audit log, and forum limits
pub const GUILDS_PER_SHARD: u32 = 2_500;
pub const AUDIT_LOG_ENTRIES: u16 = 100;
pub const CHANNEL_NAME: usize = 100;
pub const CHANNEL_TOPIC: usize = 1_024;
pub const FORUM_TOPIC: usize = 4_096;
pub const SLOWMODE_SECONDS: u16 = 21_600;
pub const FORUM_TAGS: usize = 20;
pub const APPLIED_TAGS: usize = 5;
pub const FORUM_TAG_NAME: usize = 50;
pub const CHANNEL_POSITIONS: usize = 500;
pub const THREAD_SEARCH_RESULTS: u16 = 25;
pub const FORUM_POST_DATA_THREADS: usize = 100;

// Commands, components, and embeds
pub const COMMAND_OPTIONS: usize = 25;
pub const COMMAND_CHOICES: usize = 25;
pub const COMMAND_NAME: usize = 32;
pub const COMMAND_DESCRIPTION: usize = 100;
pub const ACTION_ROWS: usize = 5;
pub const BUTTONS_PER_ROW: usize = 5;
pub const CUSTOM_ID_LENGTH: usize = 100;
pub const BUTTON_LABEL_LENGTH: usize = 80;
pub const EMBED_TITLE: usize = 256;
pub const EMBED_DESCRIPTION: usize = 4_096;
pub const EMBED_FIELDS: usize = 25;
pub const EMBED_FIELD_NAME: usize = 256;
pub const EMBED_FIELD_VALUE: usize = 1_024;
pub const EMBED_FOOTER: usize = 2_048;
pub const EMBED_AUTHOR: usize = 256;
pub const EMBED_URL: usize = 2_048;

// Invites, expressions, and messages
pub const INVITE_USES: u8 = 100;
pub const INVITE_AGE: u32 = 604_800;
pub const BULK_EXPRESSIONS: usize = 50;
pub const EMOJI_NAME: usize = 32;
pub const STICKER_NAME: usize = 30;
pub const EMBEDS: usize = 10;
pub const ATTACHMENTS: usize = 10;
pub const BULK_DELETE: usize = 100;
pub const MESSAGES_PER_PAGE: u8 = 100;
pub const STICKERS_PER_MESSAGE: usize = 3;
pub const REACTION_USERS_PER_PAGE: u8 = 100;
pub const PINS_PER_PAGE: u8 = 50;
pub const REFRESH_URLS: usize = 50;
pub const SEARCH_HITS_PER_PAGE: u8 = 25;
pub const SEARCH_PAGE: u16 = 400;

// Modals, profiles, roles, and select menus
pub const MODAL_INPUTS: usize = 5;
pub const MODAL_TITLE: usize = 45;
pub const TEXT_INPUT_LABEL: usize = 45;
pub const TEXT_INPUT_LENGTH: u16 = 4_000;
pub const TEXT_INPUT_PROMPTS: usize = 100;
pub const CUSTOM_STATUS_TEXT: usize = 128;
pub const CUSTOM_STATUS_EMOJI: usize = 32;
pub const ROLE_NAME: usize = 100;
pub const ROLE_COLOR: u32 = 0xFF_FF_FF;
pub const SELECT_OPTIONS: usize = 25;
pub const SELECT_PLACEHOLDER: usize = 150;
pub const SELECT_OPTION_LABEL: usize = 100;
pub const SELECT_OPTION_VALUE: usize = 100;
pub const SELECT_OPTION_DESCRIPTION: usize = 100;
pub const WEBHOOK_NAME: usize = 80;
