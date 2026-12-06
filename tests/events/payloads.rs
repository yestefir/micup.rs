use micup::{
    events,
    model::{Interaction, MessageNonce, Patch, constants},
};
use serde_json::json;

use super::dispatch;

#[test]
fn message_update_exposes_forwarded_content_and_nullable_call_metadata() {
    let event = dispatch(
        "MESSAGE_UPDATE",
        json!({
            "id":"20","channel_id":"30","nonce":"sample","call":null,
            "message_reference":{"type":1,"message_id":"40","attachment_ids":[]},
            "embeds":[{"title":"Updated","image":{"url":"https://media.example/image.png","width":320}}],
            "mention_channels":[{"id":"31","name":"news","type":5,"future_channel_mention":true}],
            "reactions":[{"count":2,"emoji":{"name":"wave"},"future_reaction":true}],
            "message_snapshots":[{"message":{"content":"snapshot","attachments":null}}],
            "users":[{"id":"12","username":"author"}],
            "future_key":true
        }),
    );
    let update = events::MESSAGE_UPDATE.decode(&event).unwrap().unwrap();
    assert!(matches!(update.nonce, Some(MessageNonce::Text(nonce)) if nonce == "sample"));
    assert!(matches!(update.call, Patch::Clear));
    let Patch::Set(reference) = update.message_reference else {
        panic!("expected message reference")
    };
    assert_eq!(reference.message_id.as_deref(), Some("40"));
    assert_eq!(reference.attachment_ids, Some(vec![]));
    let snapshots = update.message_snapshots.unwrap();
    assert_eq!(snapshots[0].message.content, "snapshot");
    assert!(snapshots[0].message.attachments.is_empty());
    assert_eq!(update.users.unwrap()[0].id, "12");
    assert_eq!(update.extra["future_key"], true);
    let embed = &update.embeds.unwrap()[0];
    assert_eq!(embed.title.as_deref(), Some("Updated"));
    assert_eq!(embed.image.as_ref().unwrap().width, Some(320));
    assert_eq!(
        update.mention_channels.as_ref().unwrap()[0].extra["future_channel_mention"],
        true
    );
    assert_eq!(
        update.reactions.as_ref().unwrap()[0].extra["future_reaction"],
        true
    );

    let event = dispatch(
        "MESSAGE_UPDATE",
        json!({
            "id":"20","channel_id":"30","call":{"participants":["12","13"],"ended_timestamp":null}
        }),
    );
    let update = events::MESSAGE_UPDATE.decode(&event).unwrap().unwrap();
    let Patch::Set(call) = update.call else {
        panic!("expected call metadata")
    };
    assert_eq!(call.participants, ["12", "13"]);
    assert!(call.ended_timestamp.is_none());
    assert!(update.message_reference.is_unset());
}

#[test]
fn interaction_model_keeps_all_sdk_context_fields_and_unknown_properties() {
    let interaction: Interaction = serde_json::from_value(json!({
        "id":"1","application_id":"2","type":3,"version":1,"token":"secret",
        "guild_id":"10","channel_id":"20","context":0,"attachment_size_limit":8388608,
        "authorizing_integration_owners":{"0":"10"},
        "data":{"id":"40","name":"hello","guild_id":"10","type":1,"future_data":7,
            "options":[{"name":"value","type":3,"value":"ok","future_option":true}]},
        "guild":{"id":"10","locale":"tr","features":["VERIFIED"],"future":true},
        "future_interaction_field":"kept"
    }))
    .unwrap();
    assert_eq!(interaction.version, Some(1));
    assert_eq!(
        interaction.context,
        Some(constants::interaction_context::GUILD)
    );
    assert_eq!(interaction.attachment_size_limit, Some(8_388_608));
    let data = interaction.data.as_ref().unwrap();
    assert_eq!(data.guild_id.as_deref(), Some("10"));
    assert_eq!(data.extra["future_data"], 7);
    assert_eq!(data.options[0].extra["future_option"], true);
    assert_eq!(
        interaction.authorizing_integration_owners.unwrap()["0"],
        "10"
    );
    let guild = interaction.guild.unwrap();
    assert_eq!(guild.locale.as_deref(), Some("tr"));
    assert_eq!(guild.features, ["VERIFIED"]);
    assert_eq!(guild.extra["future"], true);
    assert_eq!(interaction.extra["future_interaction_field"], "kept");
    let resolved: Interaction = serde_json::from_value(json!({
        "id":"5","application_id":"2","type":2,"token":"secret",
        "data":{"id":"6","name":"inspect","type":1,"resolved":{"attachments":{
            "7":{"id":"7","filename":"report.txt","url":"https://cdn.example/report.txt","size":12,"future_attachment":true}
        }}}
    }))
    .unwrap();
    let attachment = &resolved.data.unwrap().resolved.unwrap().attachments["7"];
    assert_eq!(attachment.filename, "report.txt");
    assert_eq!(
        attachment.url.as_deref(),
        Some("https://cdn.example/report.txt")
    );
    assert_eq!(attachment.extra["future_attachment"], true);

    let partial_guild: Interaction = serde_json::from_value(json!({
        "id":"3","application_id":"2","type":2,"token":"secret",
        "guild":{"id":"10"}
    }))
    .unwrap();
    assert!(partial_guild.guild.unwrap().features.is_empty());

    assert_eq!(constants::interaction_type::MODAL, 5);
    assert_eq!(constants::command_type::MESSAGE, 3);
    assert_eq!(constants::command_option_type::ATTACHMENT, 11);
    assert_eq!(constants::component_type::CHANNEL_SELECT, 8);
}

#[test]
fn social_event_payloads_keep_unrecognized_fields() {
    let event = dispatch(
        "CALL_CREATE",
        json!({"channel_id":"20","future_call_field":true}),
    );
    let call = events::CALL_CREATE.decode(&event).unwrap().unwrap();
    assert_eq!(call.extra["future_call_field"], true);

    let event = dispatch(
        "RELATIONSHIP_ADD",
        json!({"id":"30","type":1,"future_relationship_field":7}),
    );
    let relationship = events::RELATIONSHIP_ADD.decode(&event).unwrap().unwrap();
    assert_eq!(relationship.extra["future_relationship_field"], 7);
}

#[test]
fn thread_delete_has_the_dedicated_payload_used_by_the_other_sdks() {
    let event = dispatch(
        "THREAD_DELETE",
        json!({"id":"30","guild_id":"10","parent_id":"20","type":11}),
    );
    let deleted = events::THREAD_DELETE.decode(&event).unwrap().unwrap();
    assert_eq!(deleted.id, "30");
    assert_eq!(deleted.guild_id, "10");
    assert_eq!(deleted.parent_id.as_deref(), Some("20"));
    assert_eq!(deleted.kind, 11);
}

#[test]
fn decodes_nested_guilds_and_presence_with_partial_users() {
    let event = dispatch(
        "GUILD_SYNC",
        json!({
            "guild_id":"8", "properties":{"name":"Sample","owner_id":"7"},
            "channels":[{"id":"10","type":2}], "members":null,
            "presences":[{"user":{"id":"7","username":"sample","bio":"hello","mention_flags":5,"future_user_field":true},"status":"idle"}]
        }),
    );
    let data = events::GUILD_SYNC.decode(&event).unwrap().unwrap();
    assert_eq!(data.guild.id, "8");
    assert_eq!(data.guild.name.as_deref(), Some("Sample"));
    assert_eq!(data.channels[0].kind, Some(2));
    assert!(data.members.is_empty());
    assert_eq!(data.presences[0].user.id, "7");
    assert_eq!(data.presences[0].user.username.as_deref(), Some("sample"));
    assert_eq!(data.presences[0].user.bio.as_deref(), Some("hello"));
    assert_eq!(data.presences[0].user.mention_flags, Some(5));
    assert_eq!(data.presences[0].user.extra["future_user_field"], true);

    let raw = dispatch(
        "VOICE_SERVER_UPDATE",
        json!({
            "guild_id":"8","connection_id":"test","token":"voice-secret","e2ee_key":"voice-key"
        }),
    );
    let voice = events::VOICE_SERVER_UPDATE.decode(&raw).unwrap().unwrap();
    assert_eq!(voice.token.as_deref(), Some("voice-secret"));
    assert!(!format!("{voice:?}").contains("voice-secret"));
    assert!(!format!("{voice:?}").contains("voice-key"));
}
