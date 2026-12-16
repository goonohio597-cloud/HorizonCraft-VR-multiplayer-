# HorizonCraft friend-ID presence service

This small service provides random player IDs, online presence and invite delivery. It does not carry game traffic: an accepted invite hands the recipient the host's existing Horizon join code, and the current end-to-end encrypted Horizon friends tunnel carries the world connection.

## Deploy

A Render blueprint is included at the repository root (`render.yaml`).

1. Open Render's Blueprint deployment flow and select this fork and the `vr` branch.
2. Deploy the `horizoncraft-presence` web service from the blueprint.
3. Copy its HTTPS service URL (for example, `https://your-service.onrender.com`).
4. On each Quest installation, add this line to `horizon.txt` beside `options.txt`:

```text
friendsPresenceUrl:https://your-service.onrender.com
```

Restart HorizonCraft. The game registers a player ID and saves its ID/token in `horizon.txt`. Open Play with Friends to see the ID. The host starts sharing, then uses the other player's ID to send an invite. The recipient gets an in-game notification and can press **Accept Invite** in Play with Friends.

The client also accepts `HORIZON_PRESENCE_URL` as an environment-variable override. HTTPS is required; the game deliberately refuses plain HTTP because invite codes grant access to a world. In-game chat commands are `/friends id`, `/friends invite PLAYER_ID`, and `/friends accept`. An incoming invite also appears as a game notification and an **Accept Invite** button in Play with Friends.

## Local run

```sh
cargo run --release --manifest-path services/horizon-presence/Cargo.toml
```

Set `PRESENCE_BIND` or `PORT` to change the listen address (default `0.0.0.0:8081`). For local testing only, put a TLS reverse proxy in front of it before using it from the game.

## API

All request and response bodies are JSON.

- `POST /v1/register` → `{player_id, token}`
- `POST /v1/heartbeat` with `{player_id, token, join_code}`; use null for `join_code` when not hosting. Presence expires after 45 seconds.
- `POST /v1/invite` with `{player_id, token, target_id}`; the sender must be hosting and the recipient must be online.
- `POST /v1/poll` with `{player_id, token}` → `{invites:[{from,join_code}]}`
- `POST /v1/friend/add` with `{player_id, token, friend_id}` saves a 10-character friend code.
- `POST /v1/friend/remove` with `{player_id, token, friend_id}` removes a saved friend.
- `POST /v1/friends` with `{player_id, token}` → `{friends:[{friend_id,online,hosting}]}`.
- `POST /v1/join` with `{player_id, token, friend_id}` → `{join_code}` only when the target is a saved friend who is online and sharing.
- `GET /health` → health check.

Invites expire after 60 seconds and each inbox is capped at 16. Player IDs are random 10-hex-character values; tokens are 256-bit bearer secrets. The Quest client stores its friend list locally in `horizon.txt`, restores it to the service on startup, and can reclaim the same player ID after a service restart using its bearer token. Active presence and pending invites are in memory and reset on service restart; friends show offline until they reconnect. The service never receives Microsoft/Xbox credentials. **The signaling service does handle the host invite code in memory so it can deliver it to the recipient.** HTTPS protects it in transit, but the service operator is trusted; do not use a presence server you do not trust.

## Current limitations

The short-code friend flow is integrated into the Quest title screen's Friends entry: Add Friend saves a 10-character code, Join resolves the saved friend's active world invite code through the service, and the profile shows saved friend codes and their online/hosting state. The branch still needs a successful APK build and Quest-device testing. The service must be deployed and its HTTPS URL configured on both players' installations before friend IDs can work. Render's free service may sleep when idle, so the first request after inactivity can be delayed.
