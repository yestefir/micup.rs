use micup::{model::image_data, rest::CrosspostSource};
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
