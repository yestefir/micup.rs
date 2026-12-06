use micup::{
    MicupClient, SessionOptions,
    gateway::{READY, RESUMED, VoiceJoinOptions},
    voice::{AudioSource, PlaybackOptions, VoiceConnection, VoiceConnectionOptions},
};
use tokio::sync::Notify;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = MicupClient::connect(std::env::var("MICUP_BOT_TOKEN")?).await?;
    let guild = std::env::var("MICUP_GUILD_ID")?;
    let channel = std::env::var("MICUP_VOICE_CHANNEL_ID")?;
    let input = std::env::args_os()
        .nth(1)
        .ok_or("pass an audio file path")?;
    let session = client.new_session(SessionOptions::default())?;
    let ready = Notify::new();
    let gateway = session.run(|event| {
        if matches!(event.name.as_str(), READY | RESUMED) {
            ready.notify_one();
        }
        std::future::ready(Ok(()))
    });
    let play = async {
        ready.notified().await;
        let connection = VoiceConnection::connect(
            &session,
            &guild,
            &channel,
            VoiceConnectionOptions {
                join: VoiceJoinOptions {
                    self_deaf: true,
                    ..VoiceJoinOptions::default()
                },
                ..VoiceConnectionOptions::default()
            },
        )
        .await?;
        let playback = tokio::select! {
            result = connection.play(AudioSource::file(input), PlaybackOptions::default()) => result.map(|_| ()),
            _ = tokio::signal::ctrl_c() => Ok(()),
        };
        playback.and(connection.disconnect().await)
    };
    tokio::select! {
        result = gateway => result?,
        result = play => result?,
    }
    Ok(())
}
