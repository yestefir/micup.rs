# micup.rs

Async Rust SDK for Micup bots, based on the wire protocol used by [micup.go](https://github.com/yestefir/micup.go) and [micup.ts](https://github.com/yestefir/micup.ts). See [Türkçe](README.tr.md).

The `micup` crate provides endpoint discovery, authenticated JSON REST, and supervised Gateway sessions with heartbeat and resume support. It includes typed models for messages, users, applications, commands and interactions. Other JSON REST endpoints are available through `RestClient::request`, and every dispatch can be decoded into your own Serde type.

## Quick start

Add `micup = { path = "../micup.rs" }` to your application's dependencies. Run the bundled example from this directory with `MICUP_BOT_TOKEN` set.

```sh
cargo run --example ping
```

```rust,no_run
use micup::{
    MicupClient, SessionOptions,
    gateway::MESSAGE_CREATE,
    model::{Message, MessageBody},
};

# async fn start(token: &str) -> micup::Result<()> {
let client = MicupClient::connect(token).await?;
let session = client.new_session(SessionOptions::default())?;
let rest = client.rest;

session.run(|event| {
    let rest = rest.clone();
    async move {
        if event.name == MESSAGE_CREATE {
            let message: Message = event.decode()?;
            if !message.author.bot && message.content == "!ping" {
                rest.send_message(&message.channel_id, &MessageBody::text("pong")).await?;
            }
        }
        Ok(())
    }
}).await
# }
```

Run the slash command example with `MICUP_BOT_TOKEN` and `MICUP_GUILD_ID` set.

```sh
cargo run --example slash_ping
```

## Sessions and REST

- Drop the `Session::run` future to disconnect. Both examples stop on Ctrl+C.
- When a handler returns an error, the session reconnects from the last successfully handled sequence. A failed or interrupted handler may see that event again, so account for replay when performing side effects.
- Use `MicupClient::new_shard_manager` to run all shards in one process. To run an individual shard, set `SessionOptions::shard` with a zero-based ID and the total shard count. Sessions created by the same client share IDENTIFY pacing and REST limits.
- `RestClient::request` uses path segments relative to the discovered API base, for example `&["guilds", guild_id, "channels"]`. Pass a Serde response type or `serde_json::Value`.
- REST retries rate limits and retries transient transport or server errors for repeatable methods. API errors expose the HTTP status, API error code, field errors and retry delay.

Version 0.1.0 covers the core bot workflow. LiveKit voice, Gateway compression, a state cache, multipart uploads and the complete set of typed REST resources are outside this first release.

## License

[MIT](LICENSE)
