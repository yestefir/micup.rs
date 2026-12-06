bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct MessageFlags: u64 {
        const CROSSPOSTED = 1 << 0;
        const IS_CROSSPOST = 1 << 1;
        const SUPPRESS_EMBEDS = 1 << 2;
        const SOURCE_MESSAGE_DELETED = 1 << 3;
        const HAS_THREAD = 1 << 5;
        const EPHEMERAL = 1 << 6;
        const FAILED_TO_MENTION_SOME_ROLES_IN_THREAD = 1 << 8;
        const SUPPRESS_NOTIFICATIONS = 1 << 12;
        const VOICE_MESSAGE = 1 << 13;
        const IS_COMPONENTS_V2 = 1 << 15;
        const _ = u64::MAX;
    }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct AttachmentFlags: u64 {
        const SPOILER = 1 << 3;
        const EXPLICIT_MEDIA = 1 << 4;
        const ANIMATED = 1 << 5;
        const _ = u64::MAX;
    }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct ChannelFlags: u64 {
        const PINNED = 1 << 1;
        const REQUIRE_TAG = 1 << 4;
        const HIDE_MEDIA_DOWNLOAD_OPTIONS = 1 << 15;
        const _ = u64::MAX;
    }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct ThreadMemberFlags: u64 {
        const HAS_INTERACTED = 1 << 0;
        const ALL_MESSAGES = 1 << 1;
        const ONLY_MENTIONS = 1 << 2;
        const NO_MESSAGES = 1 << 3;
        const _ = u64::MAX;
    }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct UserFlags: u64 {
        const STAFF = 1 << 0;
        const PARTNER = 1 << 2;
        const BUG_HUNTER = 1 << 3;
        const FRIENDLY_BOT = 1 << 4;
        const FRIENDLY_BOT_MANUAL_APPROVAL = 1 << 5;
        const SPAMMER = 1 << 6;
        const PROFILE_HIDDEN = 1 << 7;
        const _ = u64::MAX;
    }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct MemberProfileFlags: u64 {
        const AVATAR_UNSET = 1 << 0;
        const BANNER_UNSET = 1 << 1;
        const _ = u64::MAX;
    }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct SystemChannelFlags: u64 {
        const SUPPRESS_JOIN_NOTIFICATIONS = 1 << 0;
        const _ = u64::MAX;
    }
}
