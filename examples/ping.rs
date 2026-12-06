use micup::{
    MicupClient, SessionOptions,
    gateway::MESSAGE_CREATE,
    model::{Message, MessageBody, MessageReference},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = MicupClient::connect(std::env::var("MICUP_BOT_TOKEN")?).await?;
    let session = client.new_session(SessionOptions::default())?;
    let events = session.run(|event| {
        let rest = client.rest.clone();
        async move {
            if event.name == MESSAGE_CREATE {
                let message: Message = event.decode()?;
                if !message.author.bot && message.content == "!ping" {
                    let body = MessageBody {
                        message_reference: Some(MessageReference {
                            message_id: message.id,
                            channel_id: message.channel_id.clone(),
                        }),
                        ..MessageBody::text("pong")
                    };
                    rest.send_message(&message.channel_id, &body).await?;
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
