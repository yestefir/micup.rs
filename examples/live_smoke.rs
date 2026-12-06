use micup::{MicupClient, MicupUserSession, Session, SessionOptions, rest::GuildListQuery};
use std::{env, error::Error, time::Duration};
use tokio::time::timeout;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let token = env::var("MICUP_TEST_BOT_TOKEN")?;
    let origin = env::var("MICUP_TEST_ORIGIN")?;
    if origin.trim().is_empty() {
        return Err("set MICUP_TEST_ORIGIN explicitly".into());
    }
    let client = MicupClient::connect_to(&origin, &token).await?;

    let user = client.rest.current_user().await?;
    assert!(user.bot, "the credential must belong to a bot");
    assert!(!user.id.is_empty());
    println!("REST identity check passed");

    let application = client.rest.current_application().await?;
    assert!(!application.id.is_empty());
    println!("REST application check passed");

    let shards = client.recommended_shards().await?;
    assert!(shards > 0, "the API must recommend at least one shard");
    let guilds = client
        .rest
        .current_user_guilds(GuildListQuery {
            before: None,
            after: None,
            limit: Some(1),
        })
        .await?;
    println!("Guild listing and shard recommendation check passed");

    let guild_id = env::var("MICUP_TEST_GUILD_ID")
        .ok()
        .or_else(|| guilds.first().map(|guild| guild.id.clone()));
    if let Some(guild_id) = guild_id {
        let (detail, channels, roles, member) = tokio::try_join!(
            client.rest.get_guild(&guild_id),
            client.rest.guild_channels(&guild_id),
            client.rest.guild_roles(&guild_id),
            client.rest.current_member(&guild_id),
        )?;
        assert_eq!(detail.id, guild_id);
        if let Some(channel) = channels.first() {
            let detail = client.rest.get_channel(&channel.id).await?;
            assert_eq!(detail.id, channel.id);
        }
        let _ = (roles, member);
        println!("Guild, role, member and channel read scenario passed");
    } else {
        println!("Guild detail scenario skipped because no guild ID was provided or listed");
    }

    let session = client.new_session(SessionOptions::default())?;
    gateway_ready(&session).await?;
    println!("Gateway handshake check passed");

    if let Ok(user_token) = env::var("MICUP_TEST_USER_TOKEN") {
        if user_token == token {
            return Err("bot and user smoke checks require separate credentials".into());
        }
        let user = MicupUserSession::connect_to(&origin, user_token).await?;
        assert!(!user.user().bot, "the credential must belong to a user");
        assert!(!user.user().id.is_empty());
        println!("User identity check passed");
    }
    Ok(())
}

async fn gateway_ready(session: &Session) -> Result<(), Box<dyn Error>> {
    tokio::select! {
        result = session.run(|_| async { Ok(()) }) => {
            result?;
            Err("Gateway ended before READY or RESUMED".into())
        }
        result = timeout(Duration::from_secs(20), session.wait_ready()) => {
            result?;
            Ok(())
        }
    }
}
