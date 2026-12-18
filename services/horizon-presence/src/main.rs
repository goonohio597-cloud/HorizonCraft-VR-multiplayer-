//! Minimal signaling service for friend presence and world invites.
//! Run behind HTTPS; the game must never send world secrets to an untrusted
//! transport. The join code is delivered only to the addressed online player.
use serde_json::{json, Value};
use horizon_relay::{Config as RelayConfig, Relay};
use futures_util::{SinkExt, StreamExt};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpStream as AsyncTcpStream};
use tokio_tungstenite::{accept_async, tungstenite::Message};
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const ONLINE_FOR: Duration = Duration::from_secs(45);
const MAX_BODY: usize = 8192;
const MAX_QUEUE: usize = 16;

#[derive(Clone)]
struct Invite {
    from: String,
    join_code: String,
    eos_puid: Option<String>,
    created: Instant,
}
struct Player {
    token: String,
    seen: Instant,
    join_code: Option<String>,
    eos_puid: Option<String>,
    inbox: VecDeque<Invite>,
    friends: Vec<String>,
}
#[derive(Default)]
struct State {
    players: HashMap<String, Player>,
}
fn random_hex(bytes: usize) -> Result<String, String> {
    let mut b = vec![0; bytes];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|v| format!("{v:02x}")).collect())
}
fn new_id(state: &State) -> Result<String, String> {
    loop {
        let raw = random_hex(5)?;
        let id = raw.to_ascii_uppercase();
        if !state.players.contains_key(&id) { return Ok(id); }
    }
}
fn response(stream: &mut TcpStream, status: &str, body: Value) {
    let bytes = body.to_string();
    let header = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, Authorization\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len());
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(bytes.as_bytes());
}
fn handle(mut stream: TcpStream, state: Arc<Mutex<State>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut data = Vec::new();
    let mut buf = [0u8; 2048];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        let Ok(n) = stream.read(&mut buf) else { return };
        if n == 0 { return; }
        data.extend_from_slice(&buf[..n]);
        if data.len() > MAX_BODY + 4096 {
            response(&mut stream, "413 Payload Too Large", json!({"error":"request too large"})); return;
        }
        if header_end.is_none() {
            if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let head = String::from_utf8_lossy(&data[..pos]);
                for line in head.lines().skip(1) {
                    if let Some((k,v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            content_length = v.trim().parse().unwrap_or(usize::MAX);
                        }
                    }
                }
                if content_length > MAX_BODY {
                    response(&mut stream, "413 Payload Too Large", json!({"error":"request too large"})); return;
                }
            }
        }
        if let Some(end) = header_end {
            if data.len() >= end + content_length { break; }
        }
    }
    let end = header_end.unwrap();
    let head = String::from_utf8_lossy(&data[..end - 4]);
    let mut first = head.lines().next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("");
    let path = first.next().unwrap_or("");
    if method == "OPTIONS" {
        response(&mut stream, "204 No Content", json!({})); return;
    }
    let body: Value = if content_length == 0 { json!({}) } else {
        match serde_json::from_slice(&data[end..end+content_length]) {
            Ok(v) => v,
            Err(_) => { response(&mut stream, "400 Bad Request", json!({"error":"invalid JSON"})); return; }
        }
    };
    let mut s = state.lock().unwrap();
    s.players.retain(|_, p| p.seen.elapsed() < ONLINE_FOR * 4);
    match (method, path) {
        ("GET", "/health") => response(&mut stream, "200 OK", json!({"ok":true})),
        ("POST", "/v1/register") => {
            let requested_id = body["player_id"].as_str().unwrap_or("").to_ascii_uppercase();
            let requested_token = body["token"].as_str().unwrap_or("");
            if let Some(player) = s.players.get_mut(&requested_id) {
                if requested_id.len() == 10 && player.token == requested_token {
                    player.seen = Instant::now();
                    response(&mut stream, "200 OK", json!({"player_id":requested_id,"token":requested_token}));
                    return;
                }
            }
            let (id, token) = if requested_id.len() == 10
                && requested_id.bytes().all(|b| b.is_ascii_hexdigit())
                && requested_token.len() == 64
                && requested_token.bytes().all(|b| b.is_ascii_hexdigit())
                && s.players.get(&requested_id).is_some_and(|p| p.token == requested_token)
            {
                (requested_id, requested_token.to_owned())
            } else if requested_id.len() == 10
                && requested_id.bytes().all(|b| b.is_ascii_hexdigit())
                && requested_token.len() == 64
                && requested_token.bytes().all(|b| b.is_ascii_hexdigit())
                && !s.players.contains_key(&requested_id)
            {
                (requested_id, requested_token.to_owned())
            } else {
                let id = match new_id(&s) { Ok(v) => v, Err(e) => { response(&mut stream,"500 Internal Server Error",json!({"error":e})); return; } };
                let token = match random_hex(32) { Ok(v) => v, Err(e) => { response(&mut stream,"500 Internal Server Error",json!({"error":e})); return; } };
                (id, token)
            };
            s.players.insert(id.clone(), Player { token: token.clone(), seen: Instant::now(), join_code: None, eos_puid: None, inbox: VecDeque::new(), friends: Vec::new() });
            response(&mut stream, "200 OK", json!({"player_id":id,"token":token}));
        }
        ("POST", "/v1/friend/add") | ("POST", "/v1/friend/remove") | ("POST", "/v1/friends") | ("POST", "/v1/friends/sync") | ("POST", "/v1/join") => {
            let id = body["player_id"].as_str().unwrap_or("").to_ascii_uppercase();
            let token = body["token"].as_str().unwrap_or("");
            if !s.players.get(&id).is_some_and(|p| p.token == token) {
                response(&mut stream, "401 Unauthorized", json!({"error":"invalid player credentials"})); return;
            }
            if let Some(player) = s.players.get_mut(&id) { player.seen = Instant::now(); }
            let target = body["friend_id"].as_str().unwrap_or("").trim().to_ascii_uppercase();
            if path == "/v1/friends/sync" {
                let ids: Vec<String> = body["friend_ids"].as_array().into_iter().flatten()
                    .filter_map(|v| v.as_str())
                    .map(|v| v.trim().to_ascii_uppercase())
                    .filter(|v| v.len() == 10 && v.bytes().all(|b| b.is_ascii_hexdigit()) && v != &id)
                    .collect();
                let mut unique = Vec::new();
                for friend in ids { if !unique.contains(&friend) { unique.push(friend); } }
                s.players.get_mut(&id).unwrap().friends = unique;
                response(&mut stream, "200 OK", json!({"ok":true}));
            } else if path == "/v1/friend/add" || path == "/v1/friend/remove" {
                if target.len() != 10 || !target.bytes().all(|b| b.is_ascii_hexdigit()) || target == id {
                    response(&mut stream, "400 Bad Request", json!({"error":"enter another 10-character friend code"})); return;
                }
                let friends = &mut s.players.get_mut(&id).unwrap().friends;
                if path == "/v1/friend/add" {
                    if !friends.contains(&target) { friends.push(target); }
                } else {
                    friends.retain(|f| f != &target);
                }
                response(&mut stream, "200 OK", json!({"ok":true}));
            } else if path == "/v1/friends" {
                let ids = s.players.get(&id).unwrap().friends.clone();
                let entries: Vec<Value> = ids.iter().map(|friend_id| {
                    let online = s.players.get(friend_id).filter(|p| p.seen.elapsed() < ONLINE_FOR);
                    json!({"friend_id":friend_id,"online":online.is_some(),"hosting":online.is_some_and(|p| p.eos_puid.is_some() || p.join_code.is_some())})
                }).collect();
                response(&mut stream, "200 OK", json!({"friends":entries}));
            } else {
                let is_friend = s.players.get(&id).unwrap().friends.contains(&target);
                if !is_friend {
                    response(&mut stream, "403 Forbidden", json!({"error":"add this player as a friend first"})); return;
                }
                let Some(host) = s.players.get(&target).filter(|p| p.seen.elapsed() < ONLINE_FOR) else {
                    response(&mut stream, "409 Conflict", json!({"error":"friend is offline or not sharing a world"})); return;
                };
                if host.eos_puid.is_none() && host.join_code.is_none() {
                    response(&mut stream, "409 Conflict", json!({"error":"friend is offline or not sharing a world"})); return;
                }
                response(&mut stream, "200 OK", json!({"eos_puid":host.eos_puid,"join_code":host.join_code}));
            }
        }
        ("POST", "/v1/heartbeat") | ("POST", "/v1/poll") | ("POST", "/v1/invite") => {
            let id = body["player_id"].as_str().unwrap_or("").to_owned();
            let token = body["token"].as_str().unwrap_or("");
            let authorized = s.players.get(&id).is_some_and(|p| p.token == token);
            if !authorized {
                response(&mut stream, "401 Unauthorized", json!({"error":"invalid player credentials"})); return;
            }
            if let Some(player) = s.players.get_mut(&id) { player.seen = Instant::now(); }
            if path == "/v1/heartbeat" {
                let code = body["join_code"].as_str().filter(|v| !v.is_empty() && v.len() <= 2048);
                let eos_puid = body["eos_puid"].as_str().filter(|v| !v.is_empty() && v.len() <= 128 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
                if let Some(player) = s.players.get_mut(&id) {
                    player.join_code = code.map(str::to_owned);
                    player.eos_puid = eos_puid.map(str::to_owned);
                }
                response(&mut stream, "200 OK", json!({"ok":true,"online":true}));
            } else if path == "/v1/poll" {
                let now = Instant::now();
                let inbox: Vec<Value> = if let Some(player) = s.players.get_mut(&id) {
                    player.inbox.retain(|i| now.duration_since(i.created) < Duration::from_secs(60));
                    player.inbox.drain(..).map(|i| json!({"from":i.from,"join_code":i.join_code,"eos_puid":i.eos_puid})).collect()
                } else { Vec::new() };
                response(&mut stream, "200 OK", json!({"invites":inbox}));
            } else {
                let target = body["target_id"].as_str().unwrap_or("").to_ascii_uppercase();
                let Some(host) = s.players.get(&id) else { response(&mut stream, "401 Unauthorized", json!({"error":"invalid player credentials"})); return; };
                let join_code = host.join_code.clone();
                let eos_puid = host.eos_puid.clone();
                if join_code.is_none() && eos_puid.is_none() {
                    response(&mut stream, "409 Conflict", json!({"error":"start sharing your world before inviting"})); return;
                }
                if target == id {
                    response(&mut stream, "400 Bad Request", json!({"error":"cannot invite yourself"})); return;
                }
                let Some(recipient) = s.players.get_mut(&target).filter(|p| p.seen.elapsed() < ONLINE_FOR) else {
                    response(&mut stream, "404 Not Found", json!({"error":"player not found or offline"})); return;
                };
                if recipient.inbox.len() >= MAX_QUEUE {
                    response(&mut stream, "429 Too Many Requests", json!({"error":"invite inbox full"})); return;
                }
                recipient.inbox.push_back(Invite { from: id, join_code: join_code.unwrap_or_default(), eos_puid, created: Instant::now() });
                response(&mut stream, "200 OK", json!({"ok":true}));
            }

        }
        _ => response(&mut stream, "404 Not Found", json!({"error":"unknown endpoint"})),
    }
}
/// Carry one WebSocket connection to the local raw TCP relay. Gameplay
/// frames remain end-to-end encrypted by horizon-friends; this bridge only
/// transports opaque bytes.
async fn websocket_relay(stream: AsyncTcpStream) {
    let Ok(websocket) = accept_async(stream).await else { return; };
    let Ok(relay) = AsyncTcpStream::connect("127.0.0.1:7001").await else { return; };
    let (mut ws_write, mut ws_read) = websocket.split();
    let (mut relay_read, mut relay_write) = tokio::io::split(relay);
    let client_to_relay = async {
        while let Some(message) = ws_read.next().await {
            match message {
                Ok(Message::Binary(bytes)) => relay_write.write_all(&bytes).await?,
                Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {},
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => {},
            }
        }
        Ok::<(), std::io::Error>(())
    };
    let relay_to_client = async {
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            let count = relay_read.read(&mut buffer).await?;
            if count == 0 { break; }
            ws_write.send(Message::Binary(buffer[..count].to_vec().into()))
                .await.map_err(std::io::Error::other)?;
        }
        Ok::<(), std::io::Error>(())
    };
    tokio::select! {
        _ = client_to_relay => {},
        _ = relay_to_client => {},
    }
}

async fn dispatch(mut stream: AsyncTcpStream, state: Arc<Mutex<State>>) {
    let mut peek = [0u8; 2048];
    // Peek without consuming the HTTP upgrade: the relay and HTTP handlers
    // must receive the original request bytes unchanged. The CRLF here must
    // be actual HTTP line-ending bytes, not the four printable escape chars.
    let request_line = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let n = stream.peek(&mut peek).await?;
            if n == 0 { return Ok::<String, std::io::Error>(String::new()); }
            if let Some(end) = peek[..n].windows(2).position(|w| w == b"\r\n") {
                return Ok(String::from_utf8_lossy(&peek[..end]).into_owned());
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }).await.ok().and_then(Result::ok).unwrap_or_default();

    if request_line.starts_with("GET /relay ") {
        websocket_relay(stream).await;
        return;
    }

    // Render's port detector and /health check get an immediate response
    // directly from the Tokio socket, before a detached std thread is needed.
    if request_line.starts_with("GET /health ")
        || request_line.starts_with("HEAD /health ")
        || request_line.starts_with("GET / ")
        || request_line.starts_with("HEAD / ")
    {
        let body = if request_line.starts_with("HEAD ") { "" } else { "{\"ok\":true}" };
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{body}"
        );
        let _ = stream.write_all(response.as_bytes()).await;
        return;
    }

    if let Ok(mut standard) = stream.into_std() {
        let _ = standard.set_nonblocking(false);
        let _ = std::thread::Builder::new().name("presence-http".into())
            .spawn(move || handle(standard, state));
    }
}

#[tokio::main]
async fn main() {
    let relay_listener = TcpListener::bind("127.0.0.1:7001")
        .unwrap_or_else(|e| { eprintln!("bind local relay: {e}"); std::process::exit(1) });
    let mut relay_config = RelayConfig::from_env().unwrap_or_else(|e| {
        eprintln!("relay config: {e}"); std::process::exit(1)
    });
    // All WebSocket clients arrive at the raw relay from this same loopback
    // bridge, so per-address quotas would incorrectly treat every player as one.
    relay_config.per_address = false;
    let relay = Relay::new(relay_config);
    let _relay_thread = std::thread::Builder::new().name("horizon-raw-relay".into())
        .spawn(move || relay.serve(relay_listener)).expect("start local relay");

    let addr = std::env::var("PRESENCE_BIND").ok()
        .or_else(|| std::env::var("PORT").ok().map(|p| format!("0.0.0.0:{p}")))
        .unwrap_or_else(|| "0.0.0.0:8081".into());
    let listener = tokio::net::TcpListener::bind(&addr).await
        .unwrap_or_else(|e| { eprintln!("bind {addr}: {e}"); std::process::exit(1) });
    println!("horizon-presence and WSS gameplay relay listening on {addr}");
    let state = Arc::new(Mutex::new(State::default()));
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let state = state.clone();
                tokio::spawn(async move { dispatch(stream, state).await; });
            }
            Err(error) => {
                eprintln!("presence accept: {error}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}
