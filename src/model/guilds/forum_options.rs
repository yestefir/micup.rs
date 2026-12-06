/// Supported thread auto-archive durations in minutes.
pub mod auto_archive_duration {
    pub const HOUR: u16 = 60;
    pub const DAY: u16 = 1440;
    pub const THREE_DAYS: u16 = 4320;
    pub const WEEK: u16 = 10080;
}

/// The default ordering of posts in a forum channel.
pub mod forum_sort_order {
    pub const LATEST_ACTIVITY: u8 = 0;
    pub const CREATION_TIME: u8 = 1;
}

/// The layout of posts in a forum channel.
pub mod forum_layout {
    pub const DEFAULT: u8 = 0;
    pub const LIST: u8 = 1;
    pub const GRID: u8 = 2;
}

/// Whether a forum search must match any or all of the supplied tags.
pub mod forum_tag_match {
    pub const SOME: &str = "match_some";
    pub const ALL: &str = "match_all";
}
