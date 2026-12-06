use micup::{
    MicupClient, SessionOptions,
    gateway::INTERACTION_CREATE,
    model::{CommandDefinition, Interaction, MessageBody},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = MicupClient::connect(std::env::var("MICUP_BOT_TOKEN")?).await?;
    let guild = std::env::var("MICUP_GUILD_ID")?;
    let application = client.rest.current_application().await?;
    client
        .rest
        .create_command(
            &application.id,
            Some(&guild),
            &CommandDefinition::slash("ping", "Checks whether the bot is online"),
        )
        .await?;

    let session = client.new_session(SessionOptions::default())?;
    let events = session.run(|event| {
        let rest = client.rest.clone();
        async move {
            if event.name == INTERACTION_CREATE {
                let interaction: Interaction = event.decode()?;
                if interaction.kind == 2
                    && interaction
                        .data
                        .as_ref()
                        .and_then(|data| data.name.as_deref())
                        == Some("ping")
                {
                    rest.respond(&interaction, &MessageBody::text("pong"))
                        .await?;
                }
            }
            Ok(())
        }
    });
    tokio::select! {
        result = events => result?,
        result = tokio::signal::ctrl_c() => result?,
    }
    Ok(())
}
