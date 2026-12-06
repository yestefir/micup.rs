# Project Memory

`micup.rs` is the Rust SDK for the Micup protocol. Keep its models and behavior aligned with the sibling `../micup.ts` and `../micup.go` SDKs. Check those repositories when adding or changing wire fields, REST operations, Gateway events, session behavior, or cache behavior.

## Structure

- `src/model/`: shared REST and Gateway data models, constants, builders, and formatting helpers.
- `src/rest/`: HTTP transport and resource-specific REST operations.
- `src/gateway/`: protocol, sessions, shard routing, request tracking, and voice grants.
- `src/events/`: typed event payloads, event names, routing, and dispatch helpers.
- `src/state/`: Gateway cache and state queries.
- `src/easy/`: application client, startup, commands, resources, and pagination.
- `src/voice/`: optional LiveKit connection, source decoding, and audio playback.

Split growing modules by responsibility; keep Rust source files around 400 lines or less. Keep code comments sparse and use them for behavior that is not clear from the code.

## Parity and verification

- Model fields exposed by either SDK should be available as typed Rust fields where practical. Preserve extensible wire fields with a flattened `extra` map.
- Add REST protocol coverage under `tests/protocol/`, Gateway payload coverage in `tests/events.rs`, cache coverage in `tests/state.rs`, and standalone model coverage in `tests/models.rs`.
- Run `cargo test --all-features --all-targets --locked` and `cargo clippy --all-features --all-targets --locked -- -D warnings` before committing.
- LiveKit and FFmpeg integration tests require their documented local binaries and may be skipped when those are unavailable.
- Keep commit messages focused. Do not add agent signatures or agent-named co-author trailers.
