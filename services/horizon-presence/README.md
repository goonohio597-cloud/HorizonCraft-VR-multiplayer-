# HorizonCraft presence service

This is the signaling side of friend-ID invites. It does **not** carry game
traffic: accepted invites hand the existing Horizon friends join code to the
recipient, and the existing end-to-end encrypted direct/relay tunnel carries
the world connection.

## Run

```sh
cargo run --release --manifest-path services/horizon-presence/Cargo.toml
```

Set `PRESENCE_BIND` to change the listen address (default `0.0.0.0:8081`).
Put the service behind HTTPS before exposing it to the public internet. The
service keeps player IDs, presence and pending invites in memory; restarting
it clears them. IDs are random 10-hex-character values, and each install gets
a separate 256-bit bearer token.

## HTTP API

All request and response bodies are JSON.

- `POST /v1/register` → `{player_id, token}`
- `POST /v1/heartbeat` with `{player_id, token, join_code}`; omit or set
  `join_code` to null when not hosting. Presence expires after 45 seconds.
- `POST /v1/invite` with `{player_id, token, target_id}`; only online players
  currently hosting can receive invites.
- `POST /v1/poll` with `{player_id, token}` → `{invites:[{from,join_code}]}`.

Invites expire after 60 seconds and each inbox is capped at 16. The service
never receives a player's Microsoft/Xbox credentials. Do not log request
bodies: invite payloads contain the host's join code.

## Integration status

This service is the backend component. The in-game client still needs to
register/persist its token, heartbeat while online, expose the ID and send
invites, poll for incoming invites, and pass an accepted code into the
existing guest-join flow. Until that client integration is committed and the
service is deployed, friend-ID invites are not yet usable in the game.
