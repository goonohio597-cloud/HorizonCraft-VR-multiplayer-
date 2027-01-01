# Play with friends

Horizon’s in-game friend connection uses a **secure WebSocket (WSS) relay only**. Friends do not connect directly to one another, and the game does not publish either player’s public IP address to the other. This is the active Quest/desktop integration; the lower-level library still contains direct-network code for tests and other callers, but the game’s friend flow selects `PathMode::RelayOnly` on both host and guest.

## Start and join

1. Open a single-player world.
2. Open the pause menu’s **Friends** screen and choose **Start Sharing**.
3. Wait for the relay to register and display the short lobby code, then send that code to your friend.
4. Your friend enters `/friends lobby LOBBY_CODE` in chat (or pastes the code into Direct Connection). The game opens the normal Minecraft connection through the secure relay, so joined players appear in the same world and can see/interact with one another.
5. Use the Copy Code button to copy the short lobby code. Stop Sharing invalidates it.

The friend ID is a persistent 10-character code. The game stores the friend list locally and syncs it with the presence service.

In chat, use:

| Command | What it does |
| --- | --- |
| `/friends id` | Show your own friend code. |
| `/friends add FRIEND_CODE` | Add a friend to your saved list. |
| `/friends remove FRIEND_CODE` | Remove a saved friend. |
| `/friends list` | Show saved friends and their online/hosting status. |
| `/friends join FRIEND_CODE` | Join that friend’s currently shared world using their persistent friend ID. |
| `/friends lobby LOBBY_CODE` | Join a world using its temporary lobby code. |
| `/friends invite FRIEND_CODE` | Send an invite to an online friend while you are sharing. |
| `/friends accept` | Accept the next incoming invite. |

The pause-menu Friends screen controls hosting, copies the short lobby code, stops sharing, and accepts incoming invites. Friend-list management and one-step joining are also available through the chat commands.

## Connection path

The integrated Minecraft server still speaks its normal protocol on a local-only TCP socket. The guest’s game connects to a loopback-only tunnel, and the host’s tunnel connects to the integrated server’s loopback/LAN listener. Neither of those local TCP connections is exposed to the internet.

Between the two devices, gameplay travels through the WSS relay:

```
Guest game -> guest loopback tunnel
           -> encrypted WSS connection
           -> Horizon relay
           -> encrypted WSS connection
           -> host tunnel -> host local integrated server
```

Both peers make outbound WSS connections to the relay. The friend path does not open an inbound public game port, exchange direct-IP candidates, or fall back to direct TCP. The relay forwards encrypted stream data; it does not interpret Minecraft packets.

## Security and privacy

- WSS protects each connection between a player and the relay while in transit.
- The invite secret is used for a password-authenticated key exchange (SPAKE2 over Ed25519). The session then uses per-direction ChaCha20-Poly1305 keys derived with HKDF-SHA256.
- A wrong invite secret or modified frame fails authentication.
- Friends do **not** learn one another’s public IP addresses through this flow.
- The relay operator can see the connecting IP addresses, connection timing, and encrypted traffic sizes, but cannot read the invite secret or gameplay payload.
- The presence service stores friend IDs, online state, and the active invite needed to deliver a join request. It does not receive Microsoft/Xbox credentials.

This is relay-only gameplay transport, not EOS P2P. EOS was not selected because the repository already had a complete WSS relay tunnel and this route avoids requiring a new native EOS SDK implementation on Quest.

## Relay service deployment

The default relay and presence URL is:

`https://horizoncraft-presence-i7i8.onrender.com`

The Render service must run the WSS-enabled `services/horizon-presence` from the `eos-multiplayer-implementation` branch. The older deployment from the `vr` branch does not include the gameplay WebSocket relay. The updated service answers `/health` directly and serves the relay at `/relay`.

The Render service is a free web service and may sleep when idle. The game’s presence registration wakes it; the first connection after inactivity can take longer while Render starts the instance.

## Troubleshooting

- **No invite code appears:** wait for the WSS relay to register. Check that the Render service is deployed from the WSS-enabled branch and that `/health` returns `{"ok":true}`.
- **Friend is offline:** both players need the game open and the presence service reachable. Presence expires if a device stops heartbeating.
- **Friend is online but not hosting:** they must open a single-player world and choose **Start Sharing**.
- **Version mismatch:** both players must use the same Horizon/Minecraft protocol version.
- **Connection closes:** check the Render service’s latest deploy and logs. Do not enable direct networking as a workaround; the game intentionally fails closed on the friend path.

