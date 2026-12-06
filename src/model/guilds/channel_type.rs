//! Wire codes used by `Channel::kind`.

pub const GUILD_TEXT: u16 = 0;
pub const DM: u16 = 1;
pub const GUILD_VOICE: u16 = 2;
pub const GROUP_DM: u16 = 3;
pub const GUILD_CATEGORY: u16 = 4;
pub const GUILD_ANNOUNCEMENT: u16 = 5;
pub const ANNOUNCEMENT_THREAD: u16 = 10;
pub const PUBLIC_THREAD: u16 = 11;
pub const PRIVATE_THREAD: u16 = 12;
pub const GUILD_FORUM: u16 = 15;
pub const GUILD_MEDIA: u16 = 16;
pub const GUILD_LINK: u16 = 998;
pub const PERSONAL_NOTES: u16 = 999;
