use micup::{
    model::{Message, User, UserProfile, image_data},
    rest::CrosspostSource,
};
use serde_json::json;

#[test]
fn crosspost_source_exposes_the_sdk_guild_summary_fields() {
    let source: CrosspostSource = serde_json::from_value(json!({
        "guild": {
            "id": "10",
            "name": "Sample",
            "icon": null,
            "banner": null,
            "description": "A public community",
            "features": ["DISCOVERABLE"],
            "badge_ids": ["featured"],
            "approximate_member_count": 120,
            "approximate_presence_count": 40,
            "discoverable": true,
            "future_field": 1
        }
    }))
    .unwrap();

    assert_eq!(source.guild.id, "10");
    assert_eq!(
        source.guild.description.as_deref(),
        Some("A public community")
    );
    assert_eq!(source.guild.badge_ids, ["featured"]);
    assert_eq!(source.guild.approximate_member_count, Some(120));
    assert_eq!(source.guild.extra["future_field"], 1);
}

#[test]
fn image_data_encodes_nonempty_bytes_as_a_data_url() {
    assert_eq!(
        image_data("image/png", &[1, 2]).unwrap(),
        "data:image/png;base64,AQI="
    );
    assert!(image_data("image/png", &[]).is_err());
    assert!(image_data("", &[1]).is_err());
}

#[test]
fn received_messages_expose_typed_embed_fields() {
    let message: Message = serde_json::from_value(json!({
        "id":"1","channel_id":"2","author":{"id":"3","username":"sample"},
        "embeds":[{"title":"Notice","future_embed":true,
            "image":{"url":"https://media.example/image.png","future_media":7},
            "author":{"name":"Reporter","proxy_icon_url":"https://media.example/icon.png","future_author":8},
            "fields":[{"name":"State","value":"Ready"}],"children":[{"type":"rich"}]}]
    }))
    .unwrap();
    assert_eq!(message.embeds[0].title.as_deref(), Some("Notice"));
    assert_eq!(message.embeds[0].extra["future_embed"], true);
    assert_eq!(
        message.embeds[0].image.as_ref().unwrap().extra["future_media"],
        7
    );
    assert_eq!(
        message.embeds[0].author.as_ref().unwrap().extra["future_author"],
        8
    );
    assert_eq!(message.embeds[0].fields[0].name, "State");
    assert_eq!(
        message
            .typed_embeds()
            .next()
            .unwrap()
            .unwrap()
            .children
            .len(),
        1
    );
}

#[test]
fn account_models_preserve_unrecognized_wire_fields() {
    let user: User = serde_json::from_value(json!({
        "id":"1","username":"sample","future_user_field":{"enabled":true}
    }))
    .unwrap();
    assert_eq!(user.extra["future_user_field"]["enabled"], true);

    let profile: UserProfile = serde_json::from_value(json!({
        "user":{"id":"1","username":"sample"},
        "user_profile":{"bio":"hello","future_profile_field":2},
        "profile_badges":[{"key":"early","kind":"badge","label":"Early","future_badge_field":3}],
        "future_profile_response":4
    }))
    .unwrap();
    assert_eq!(profile.extra["future_profile_response"], 4);
    assert_eq!(profile.profile.unwrap().extra["future_profile_field"], 2);
    assert_eq!(profile.badges[0].extra["future_badge_field"], 3);
}
