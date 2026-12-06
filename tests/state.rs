use micup::{
    Event, GatewayState, events,
    model::{Permissions, channel_type, guild_feature},
};
use serde_json::{Value, json};

fn apply(state: &GatewayState, name: &str, data: Value) {
    state.apply(&Event {
        name: name.into(),
        data,
        sequence: None,
        shard_id: 0,
    });
}

#[test]
fn cache_tracks_thread_permissions_and_guild_lifecycle() {
    let state = GatewayState::default();
    apply(
        &state,
        "READY",
        json!({
            "user":{"id":"20"},
            "guilds":[{"id":"10","unavailable":true}],
            "private_channels":[{"id":"40","type":1}]
        }),
    );
    assert_eq!(state.bot_id().as_deref(), Some("20"));
    assert!(state.guild("10").is_none());
    assert!(state.guild_unavailable("10"));
    assert!(state.channel("40").is_some());

    let connect = Permissions::CONNECT;
    let speak = Permissions::SPEAK;
    let send = Permissions::SEND_MESSAGES;
    apply(
        &state,
        "GUILD_CREATE",
        json!({
            "id":"10","properties":{"name":"Micup","owner_id":"21"},
            "roles":[
                {"id":"10","position":0,"permissions":connect | send},
                {"id":"11","position":1,"permissions":"0"},
                {"id":"12","position":2,"permissions":0}
            ],
            "members":[
                {"user":{"id":"20","username":"bot"},"roles":["11","12"]},
                {"user":{"id":"22","username":"guest"},"roles":[]}
            ],
            "channels":[{"id":"30","type":0,"permission_overwrites":[
                {"id":"10","type":0,"deny":send},{"id":"11","type":0,"deny":connect,"allow":speak},
                {"id":"12","type":0,"allow":connect | send},{"id":"20","type":1,"deny":speak}
            ]}],
            "threads":[{"id":"31","parent_id":"30","type":11}],
            "voice_states":[{"user_id":"20","channel_id":"32"}]
        }),
    );
    let guild = state.guild("10").unwrap();
    assert_eq!(guild.name.as_deref(), Some("Micup"));
    assert!(!guild.unavailable);
    assert_eq!(guild.roles[0].id, "12");
    assert_eq!(state.owner_id("10").as_deref(), Some("21"));
    assert_eq!(state.member_count("10"), 2);
    assert_eq!(state.channel_count(), 3);
    assert_eq!(state.member_roles("10", "20").unwrap(), ["11", "12"]);
    assert_eq!(state.roles("10")[0].id, "12");
    assert_eq!(state.voice_channel("10", "20").as_deref(), Some("32"));
    assert_eq!(state.voice_channel("10", "22"), None);
    assert_eq!(state.bot_voice_channel("10").as_deref(), Some("32"));
    assert_eq!(
        state.bot_permissions("10", Some("31")),
        Some(connect | send)
    );
    assert_eq!(
        state.permissions("10", "21", Some("31")),
        Some(Permissions::ALL)
    );
    assert_eq!(state.permissions("10", "unknown", Some("31")), None);
    assert!(state.can_manage("10", "20", "22"));
    assert!(!state.can_manage("10", "20", "21"));
    assert_eq!(state.voice_members("10", "32"), ["20"]);

    apply(
        &state,
        "CHANNEL_UPDATE",
        json!({"id":"30","topic":"updated"}),
    );
    assert_eq!(state.guild_for_channel("30").as_deref(), Some("10"));
    assert_eq!(
        state.channel("30").unwrap().topic.as_deref(),
        Some("updated")
    );
    apply(
        &state,
        "GUILD_ROLE_DELETE",
        json!({"guild_id":"10","role_id":"12"}),
    );
    assert_eq!(state.member("10", "20").unwrap().roles, ["11"]);
    assert_eq!(
        state.bot_permissions("10", Some("31")),
        Some(Permissions::empty())
    );

    apply(
        &state,
        "VOICE_STATE_UPDATE",
        json!({"guild_id":"10","user_id":"20","channel_id":null}),
    );
    assert!(state.voice_members("10", "32").is_empty());
    apply(
        &state,
        "VOICE_STATE_UPDATE",
        json!({"guild_id":"10","user_id":"20","channel_id":"32"}),
    );
    apply(
        &state,
        "GUILD_BAN_ADD",
        json!({"guild_id":"10","user":{"id":"20"}}),
    );
    assert!(state.member("10", "20").is_none());
    assert!(state.voice_members("10", "32").is_empty());
    apply(
        &state,
        "GUILD_MEMBER_ADD",
        json!({"guild_id":"10","user":{"id":"23","username":"stale"},"roles":[]}),
    );
    apply(
        &state,
        "GUILD_SYNC",
        json!({"id":"10","roles":[{"id":"10","position":0,"permissions":0}],
            "members":[{"user":{"id":"22","username":"guest"},"roles":[]}]}),
    );
    assert_eq!(state.member_count("10"), 1);
    assert!(state.member("10", "23").is_none());
    apply(
        &state,
        "GUILD_DELETE",
        json!({"id":"10","unavailable":true}),
    );
    assert!(state.guild("10").is_none());
    assert!(state.guild_unavailable("10"));
    assert_eq!(state.bot_permissions("10", Some("31")), None);
    apply(&state, "CHANNEL_DELETE", json!({"id":"30"}));
    assert!(state.channel("31").is_none());
    apply(&state, "GUILD_DELETE", json!({"id":"10"}));
    assert!(state.guild_ids().is_empty());
}

#[test]
fn typed_flags_and_search_supplemental_keep_unknown_wire_values() {
    let user: micup::model::User =
        serde_json::from_value(json!({"id":"5","username":"bot","flags":65})).unwrap();
    assert!(
        user.user_flags()
            .unwrap()
            .contains(micup::model::UserFlags::STAFF | micup::model::UserFlags::SPAMMER)
    );
    assert_eq!(user.user_flags().unwrap().bits(), 65);

    let member: micup::model::Member = serde_json::from_value(json!({"profile_flags": 9})).unwrap();
    assert_eq!(member.profile_flags().unwrap().bits(), 9);
    assert!(
        member
            .profile_flags()
            .unwrap()
            .contains(micup::model::MemberProfileFlags::AVATAR_UNSET)
    );

    let hit: micup::rest::MemberSearchHit = serde_json::from_value(json!({
        "id":"1","guild_id":"2","user_id":"3","username":"name","discriminator":"1234","is_bot":false,
        "supplemental":{"join_source_type":6,"source_invite_code":"abc","future":"kept"}
    }))
    .unwrap();
    let supplemental = hit.supplemental.unwrap();
    assert_eq!(hit.discriminator.as_deref(), Some("1234"));
    assert!(hit.extra.is_empty());
    assert_eq!(supplemental.join_source_type, Some(6));
    assert_eq!(supplemental.extra["future"], "kept");

    let search: micup::rest::MessageSearchResult = serde_json::from_value(json!({
        "messages":[],"total":1,"hits_per_page":25,"page":0,
        "members":[{"user_id":"4","flags":1}],"future_result_field":"kept"
    }))
    .unwrap();
    assert_eq!(search.members.unwrap()[0].user_id.as_deref(), Some("4"));
    assert_eq!(search.extra["future_result_field"], "kept");
}

#[test]
fn guild_dispatch_and_cache_expose_typed_metadata() {
    let state = GatewayState::default();
    let event = Event {
        name: "GUILD_CREATE".into(),
        data: json!({
            "id": "10",
            "properties": {
                "features": [guild_feature::BANNER, "A_FUTURE_FEATURE"],
                "verification_level": 2,
                "guild_tag": "MCUP",
                "guild_tag_badge": "badge-id",
                "system_channel_id": "30",
                "system_channel_flags": 1,
                "future_guild_key": "retained"
            },
            "badge_ids": null,
            "approximate_member_count": 123,
            "emojis": [{"id":"40","user":{"id":"9","username":"artist"},"future_emoji_key":7}],
            "stickers": [{"id":"41","name":"hello","tags":["greeter"],"future_sticker_key":true}],
            "channels": [{
                "id": "30", "type": channel_type::PUBLIC_THREAD,
                "content_warning_level": 1, "content_warning_text": "watch",
                "flags": 2, "total_message_sent": 7, "member_ids_preview": ["9"],
                "nicks": {"9":"artist"}, "future_channel_key": "retained"
            }],
            "roles": [{
                "id":"20", "color":123, "colors":{"primary_color":123,"secondary_color":456},
                "position":1,"hoist":true,"hoist_position":3,"managed":false,
                "icon_emoji_id":"40","future_role_key":"retained"
            }]
        }),
        sequence: Some(1),
        shard_id: 0,
    };
    let decoded = events::GUILD_CREATE.decode(&event).unwrap().unwrap();
    assert_eq!(decoded.guild.verification_level, Some(2));
    assert_eq!(decoded.guild.guild_tag.as_deref(), Some("MCUP"));
    assert_eq!(decoded.guild.system_channel_flags, Some(1));
    assert!(
        decoded
            .guild
            .system_channel_flags()
            .unwrap()
            .contains(micup::model::SystemChannelFlags::SUPPRESS_JOIN_NOTIFICATIONS)
    );
    assert_eq!(decoded.guild.approximate_member_count, Some(123));
    assert!(decoded.guild.badge_ids.is_empty());
    assert_eq!(decoded.guild.extra["future_guild_key"], "retained");
    assert_eq!(decoded.guild.emojis[0].user.as_ref().unwrap().id, "9");
    assert_eq!(decoded.guild.emojis[0].extra["future_emoji_key"], 7);
    assert_eq!(decoded.guild.stickers[0].name, "hello");
    assert_eq!(decoded.guild.stickers[0].extra["future_sticker_key"], true);

    state.apply(&event);
    assert_eq!(state.emojis("10")[0].id.as_deref(), Some("40"));
    assert_eq!(state.stickers("10")[0].id, "41");
    assert_eq!(state.channels("10").len(), 1);
    assert_eq!(state.threads("10").len(), 1);
    apply(&state, "GUILD_UPDATE", json!({"id":"10","guild_tag":null}));
    apply(
        &state,
        "CHANNEL_UPDATE",
        json!({"id":"30","content_warning_text":null}),
    );
    apply(
        &state,
        "GUILD_ROLE_UPDATE",
        json!({"guild_id":"10","role":{"id":"20","mentionable":true}}),
    );
    let guild = state.guild("10").unwrap();
    assert!(guild.guild_tag.is_none());
    assert!(guild.has_feature(guild_feature::BANNER));
    assert!(guild.has_feature("A_FUTURE_FEATURE"));
    assert_eq!(guild.guild_tag_badge.as_deref(), Some("badge-id"));

    let channel = state.channel("30").unwrap();
    assert!(channel.is_thread());
    assert_eq!(channel.flags, Some(2));
    assert_eq!(channel.total_message_sent, Some(7));
    assert_eq!(channel.member_ids_preview, ["9"]);
    assert_eq!(channel.nicks.unwrap()["9"], "artist");
    assert!(channel.content_warning_text.is_none());
    assert_eq!(channel.extra["future_channel_key"], "retained");

    let role = state.role("10", "20").unwrap();
    assert_eq!(role.colors.unwrap().secondary_color, Some(456));
    assert_eq!(role.hoist_position, Some(3));
    assert_eq!(role.mentionable, Some(true));
    assert_eq!(role.icon_emoji_id.as_deref(), Some("40"));
    assert_eq!(role.extra["future_role_key"], "retained");
}
