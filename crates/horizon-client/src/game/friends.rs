//! Play with friends, host side: "Start Sharing" on the Play with Friends
//! screen (`friends_screen`, the pause menu's Friends button) opens the world to LAN if
//! it isn't (with Open to LAN's defaults) and shares that port behind an
//! invite code (horizon-friends). The code holds this computer's addresses
//! and the key, so friends join with no server of ours; a relay the player
//! configured adds a short code and a fallback. The integrated server is the
//! LAN one, unchanged: tunnelled guests are LAN guests that connect from the
//! loopback address.
use super::{Game, lan::LanSettings};
use horizon_client::{
    Result,
    friends_screen::{self, Action, FriendsView},
    hud::HudBatch,
    lang,
    text::Text,
};
use horizon_friends::{Host, HostConfig, HostEvent, PathMode, host::DEFAULT_PORT, reach, stun};
use horizon_protocol::{GAME_VERSION, PROTOCOL_VERSION};
use std::{
    collections::VecDeque,
    sync::{atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Optional online friend-ID service. Configure HORIZON_PRESENCE_URL to
/// the HTTPS base URL of services/horizon-presence.
pub(super) struct Presence {
    base: String,
    id: String,
    token: String,
    join_code: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    incoming: Receiver<(String, String)>,
    inbox: VecDeque<(String, String)>,
    playtime_base: u64,
    session_started: Instant,
}
fn presence_post(base: &str, id: &str, token: &str, path: &str, extra: serde_json::Value) -> std::result::Result<serde_json::Value, String> {
    let mut body = serde_json::json!({"player_id":id,"token":token});
    if let (Some(dst), Some(src)) = (body.as_object_mut(), extra.as_object()) {
        dst.extend(src.clone());
    }
    let response = ureq::post(&format!("{base}/v1/{path}"))
        .timeout(Duration::from_secs(3))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| e.to_string())?;
    let text = response.into_string().map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(error) = value["error"].as_str() { return Err(error.to_owned()); }
    Ok(value)
}
impl Presence {
    fn saved_ids(dir: &std::path::Path) -> Vec<String> {
        horizon_client::ui_theme::preference(dir, "friendsSaved")
            .unwrap_or_default().split(',').map(str::trim).filter(|v| v.len() == 10 && v.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_ascii_uppercase).collect()
    }
    fn save_ids(dir: &std::path::Path, ids: &[String]) {
        horizon_client::ui_theme::set_preference(dir, "friendsSaved", Some(&ids.join(",")));
    }
    pub(super) fn add_friend(&self, code: &str) -> std::result::Result<(), String> {
        let code = code.trim().to_ascii_uppercase();
        if code.len() != 10 || !code.bytes().all(|b| b.is_ascii_hexdigit()) || code == self.id {
            return Err("enter a valid 10-character friend code".into());
        }
        // Do not report a successful add unless the signaling service has
        // accepted the friend relationship; otherwise /friends join could
        // fail later while the local UI claims the friend was saved.
        presence_post(&self.base, &self.id, &self.token, "friend/add", serde_json::json!({"friend_id":code}))?;
        let dir = std::env::current_dir().map_err(|e| e.to_string())?;
        let mut ids = Self::saved_ids(&dir);
        if !ids.contains(&code) { ids.push(code.clone()); }
        Self::save_ids(&dir, &ids);
        Ok(())
    }
    pub(super) fn remove_friend(&self, code: &str) -> std::result::Result<(), String> {
        let code = code.trim().to_ascii_uppercase();
        presence_post(&self.base, &self.id, &self.token, "friend/remove", serde_json::json!({"friend_id":code}))?;
        let dir = std::env::current_dir().map_err(|e| e.to_string())?;
        let mut ids = Self::saved_ids(&dir);
        ids.retain(|id| id != &code);
        Self::save_ids(&dir, &ids);
        Ok(())
    }
    pub(super) fn friend_statuses(&self) -> std::result::Result<Vec<(String, bool, bool)>, String> {
        let value = presence_post(&self.base, &self.id, &self.token, "friends", serde_json::json!({}))?;
        Ok(value["friends"].as_array().into_iter().flatten().filter_map(|f| Some((f["friend_id"].as_str()?.to_owned(), f["online"].as_bool()?, f["hosting"].as_bool()?))).collect())
    }
    pub(super) fn join_friend(&self, code: &str) -> std::result::Result<String, String> {
        let code = code.trim().to_ascii_uppercase();
        // Idempotently sync before joining, so a newly added friend or a
        // service restart never leaves a stale server-side friend relation.
        self.add_friend(&code)?;
        let value = presence_post(&self.base, &self.id, &self.token, "join", serde_json::json!({"friend_id":code}))?;
        value["join_code"].as_str().map(str::to_owned).ok_or_else(|| "friend is not hosting a world".into())
    }
    pub(super) fn start() -> Option<Self> {
        let dir = std::env::current_dir().ok()?;
        // Built-in default: the multiplayer invite service URL is packaged with the app,
        // so Quest users do not need to create or edit horizon.txt. A local preference
        // or environment override still takes precedence for custom deployments.
        let configured = horizon_client::ui_theme::preference(&dir, "friendsPresenceUrl")
            .or_else(|| std::env::var("HORIZON_PRESENCE_URL").ok())
            .or_else(|| Some("https://horizoncraft-presence-i7i8.onrender.com".to_owned()))?;
        let base = configured.trim().trim_end_matches('/').to_owned();
        if !base.starts_with("https://") { return None; }
        let id = horizon_client::ui_theme::preference(&dir, "friendsPlayerId");
        let token = horizon_client::ui_theme::preference(&dir, "friendsPlayerToken");
        let (id, token) = match (id, token) {
            (Some(id), Some(token)) if !id.is_empty() && !token.is_empty() => {
                // Reclaim the same identity after a service restart using the bearer token.
                let body = serde_json::json!({"player_id":id,"token":token}).to_string();
                let _ = ureq::post(&format!("{base}/v1/register")).timeout(Duration::from_secs(90)).set("Content-Type", "application/json").send_string(&body);
                (id, token)
            }
            _ => {
                let response = ureq::post(&format!("{base}/v1/register"))
                    .timeout(Duration::from_secs(90))
                    .send_string("{}").ok()?.into_string().ok()?;
                let value: serde_json::Value = serde_json::from_str(&response).ok()?;
                let id = value["player_id"].as_str()?.to_owned();
                let token = value["token"].as_str()?.to_owned();
                horizon_client::ui_theme::set_preference(&dir, "friendsPlayerId", Some(&id));
                horizon_client::ui_theme::set_preference(&dir, "friendsPlayerToken", Some(&token));
                (id, token)
            }
        };
        // Restore locally saved friends after the service has restarted.
        for friend in Self::saved_ids(&dir) {
            let _ = presence_post(&base, &id, &token, "friend/add", serde_json::json!({"friend_id":friend}));
        }
        let playtime_base = horizon_client::ui_theme::preference(&dir, "questPlaytimeSeconds").and_then(|v| v.parse().ok()).unwrap_or(0u64);
        let session_started = Instant::now();
        let join_code = Arc::new(Mutex::new(None::<String>));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, incoming) = mpsc::channel();
        let (worker_base, worker_id, worker_token) = (base.clone(), id.clone(), token.clone());
        let worker_dir = dir.clone();
        let worker_playtime_base = playtime_base;
        let worker_session_started = session_started;
        let worker_code = join_code.clone();
        let worker_stop = stop.clone();
        thread::Builder::new().name("horizon-presence".into()).spawn(move || {
            let mut heartbeat = Instant::now() - Duration::from_secs(60);
            let mut published_code: Option<Option<String>> = None;
            let mut poll = Instant::now() - Duration::from_secs(10);
            let mut status_poll = Instant::now() - Duration::from_secs(30);
            let mut playtime_save = Instant::now() - Duration::from_secs(30);
            while !worker_stop.load(Ordering::Relaxed) {
                let code = worker_code.lock().unwrap().clone();
                if heartbeat.elapsed() >= Duration::from_secs(20) || published_code.as_ref() != Some(&code) {
                    if presence_post(&worker_base, &worker_id, &worker_token, "heartbeat", serde_json::json!({"join_code":code})).is_err() {
                        // Render can restart or sleep. Reclaim the stable friend ID with its
                        // local bearer token, then restore the device-saved friend list.
                        let body = serde_json::json!({"player_id":worker_id,"token":worker_token}).to_string();
                        let _ = ureq::post(&format!("{worker_base}/v1/register")).timeout(Duration::from_secs(90)).set("Content-Type", "application/json").send_string(&body);
                        for friend in Presence::saved_ids(&worker_dir) {
                            let _ = presence_post(&worker_base, &worker_id, &worker_token, "friend/add", serde_json::json!({"friend_id":friend}));
                        }
                        let _ = presence_post(&worker_base, &worker_id, &worker_token, "heartbeat", serde_json::json!({"join_code":code}));
                    }
                    published_code = Some(code);
                    heartbeat = Instant::now();
                }
                if poll.elapsed() >= Duration::from_secs(3) {
                    if let Ok(value) = presence_post(&worker_base, &worker_id, &worker_token, "poll", serde_json::json!({})) {
                        if let Some(invites) = value["invites"].as_array() {
                            for invite in invites {
                                if let (Some(from), Some(code)) = (invite["from"].as_str(), invite["join_code"].as_str()) {
                                    let _ = tx.send((from.to_owned(), code.to_owned()));
                                }
                            }
                        }
                    }
                    poll = Instant::now();
                }
                if status_poll.elapsed() >= Duration::from_secs(15) {
                    let saved = Presence::saved_ids(&worker_dir);
                    let _ = presence_post(&worker_base, &worker_id, &worker_token, "friends/sync", serde_json::json!({"friend_ids":saved}));
                    if let Ok(value) = presence_post(&worker_base, &worker_id, &worker_token, "friends", serde_json::json!({})) {
                        let summary = value["friends"].as_array().into_iter().flatten().filter_map(|f| {
                            Some(format!("{}:{}:{}", f["friend_id"].as_str()?, if f["online"].as_bool()? { "1" } else { "0" }, if f["hosting"].as_bool()? { "1" } else { "0" }))
                        }).collect::<Vec<_>>().join(",");
                        horizon_client::ui_theme::set_preference(&worker_dir, "friendsStatus", Some(&summary));
                    }
                    status_poll = Instant::now();
                }
                if playtime_save.elapsed() >= Duration::from_secs(30) {
                    let total = worker_playtime_base.saturating_add(worker_session_started.elapsed().as_secs());
                    horizon_client::ui_theme::set_preference(&worker_dir, "questPlaytimeSeconds", Some(&total.to_string()));
                    playtime_save = Instant::now();
                }
                thread::sleep(Duration::from_millis(200));
            }
        }).ok()?;
        Some(Self { base, id, token, join_code, stop, incoming, inbox: VecDeque::new(), playtime_base, session_started })
    }
    pub(super) fn tick(&mut self, join_code: Option<&str>) -> Vec<String> {
        *self.join_code.lock().unwrap() = join_code.map(str::to_owned);
        let mut arrived = Vec::new();
        while let Ok(invite) = self.incoming.try_recv() {
            if self.inbox.len() < 16 {
                arrived.push(invite.0.clone());
                self.inbox.push_back(invite);
            }
        }
        arrived
    }
    pub(super) fn send_invite(&self, target: &str) -> std::result::Result<(), String> {
        presence_post(&self.base, &self.id, &self.token, "invite", serde_json::json!({"target_id":target})).map(|_| ())
    }
}
impl Drop for Presence {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let total = self.playtime_base.saturating_add(self.session_started.elapsed().as_secs());
        if let Ok(dir) = std::env::current_dir() {
            horizon_client::ui_theme::set_preference(&dir, "questPlaytimeSeconds", Some(&total.to_string()));
        }
    }
}

pub(super) struct Sharing {
    host: Host,
    /// Sharing opened the world to LAN, so stopping closes it again.
    opened_lan: bool,
    code: Option<String>,
    /// Wrong codes tried so far.
    wrong: u32,
    notice: Option<String>,
    copied: Option<Instant>,
    /// Sessions carried directly and through the relay so far.
    paths: (u32, u32),
}

pub const HELP: &[&str] = &[
    "friends host                   share the open world through the secure relay",
    "friends id                     show your persistent 10-character friend code",
    "friends add FRIEND_CODE        save a friend",
    "friends remove FRIEND_CODE     remove a saved friend",
    "friends list                   show saved friends and online/hosting status",
    "friends join FRIEND_CODE       join a saved friend's hosted world",
    "friends lobby LOBBY_CODE       join a lobby using its temporary code",
    "friends invite FRIEND_CODE     invite an online friend to your world",
    "friends accept                 accept the next incoming friend invite",
    "friends stop                   stop sharing",
    "friends status                 the code, relay state and connected guests",
];

/// `HORIZON_STUN_SERVERS`, else `friendsStun` in horizon.txt, else the defaults.
fn stun_servers() -> Vec<String> {
    if std::env::var_os("HORIZON_STUN_SERVERS").is_some() {
        return stun::servers_from_env();
    }
    let dir = std::env::current_dir().unwrap_or_default();
    match horizon_client::ui_theme::preference(&dir, "friendsStun") {
        Some(list) => stun::parse_servers(&list),
        None => stun::servers_from_env(),
    }
}

fn env_flag(name: &str, default: bool) -> bool {
    std::env::var(name).map_or(default, |v| v != "0")
}

impl Game<'_> {
    /// Start sharing the open world.
    pub(super) fn friends_start(&mut self) -> Result<()> {
        if self.friends.is_some() {
            return Ok(());
        }
        // Single player on its server thread shares that server, as Open to
        // LAN publishes it; another server can't be shared.
        if self.title.is_some() || (self.remote.is_some() && self.integrated.is_none()) {
            return Err("open a singleplayer world first".into());
        }
        let opened_lan = self.lan_port().is_none();
        if opened_lan {
            // ShareToLanScreen's defaults, as the world options screen offers them.
            self.lan_open(LanSettings {
                port: horizon_client::lan::available_port(),
                guest_commands: false,
                force_game_mode: true,
            })?;
        }
        let port = self.lan_port().ok_or("the world isn't open to LAN")?;
        let host = match Host::start(HostConfig {
            lan: std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            protocol: PROTOCOL_VERSION,
            game: GAME_VERSION.to_owned(),
            relay: horizon_client::net::friends_relay_setting(),
            path: PathMode::RelayOnly,
            port: std::env::var("HORIZON_FRIENDS_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(DEFAULT_PORT),
            reach: reach::Options {
                // HORIZON_FRIENDS_UPNP=0 leaves the router alone.
                map_port: env_flag("HORIZON_FRIENDS_UPNP", true),
                stun: stun_servers(),
                // Both ends on one machine (tests).
                loopback: env_flag("HORIZON_FRIENDS_LOOPBACK", false),
            },
        }) {
            Ok(h) => h,
            Err(e) => {
                if opened_lan {
                    self.lan_close(true);
                }
                return Err(e.into());
            }
        };
        self.friends = Some(Sharing {
            host,
            opened_lan,
            code: None,
            wrong: 0,
            notice: None,
            copied: None,
            paths: (0, 0),
        });
        Ok(())
    }

    /// Stop sharing: the code ends (direct port closed, router mapping
    /// deleted); the world closes to LAN again if sharing opened it.
    pub(super) fn friends_stop(&mut self) {
        let Some(mut sharing) = self.friends.take() else {
            return;
        };
        sharing.host.stop();
        if sharing.opened_lan {
            self.lan_close(true);
        } else {
            self.system_message(Text::literal(lang::get_or(
                "horizon.friends.stopped",
                "Stopped sharing the invite code.",
            )));
        }
    }

    /// The LAN server is closing: the code goes with it.
    pub(super) fn friends_lan_closed(&mut self) {
        if let Some(mut sharing) = self.friends.take() {
            sharing.host.stop();
        }
    }

    /// New codes and sessions, once a tick and while the pause menu is drawn.
    pub(super) fn tick_friends(&mut self) {
        // Publish a join target for every active multiplayer session, not only
        // worlds explicitly opened through Share World. Public server addresses
        // let friends connect to the same remote server; singleplayer continues
        // to use the secure horizon-friends tunnel code.
        let join_code = self.friends.as_ref().and_then(|s| s.code.clone()).or_else(|| {
            if self.integrated.is_none() {
                self.remote.as_ref().map(|remote| format!("server:{}", remote.session.address))
            } else {
                None
            }
        });
        let arrived = self.presence.as_mut().map_or_else(Vec::new, |p| p.tick(join_code.as_deref()));
        for from in arrived {
            self.system_message(Text::literal(format!("Friend invite from {from}. Open Play with Friends to accept.")));
        }
        let Some(sharing) = self.friends.as_mut() else {
            return;
        };
        let mut announce = false;
        let mut stopped = None;
        for event in sharing.host.poll() {
            match event {
                HostEvent::Code(code) => {
                    if sharing.code.is_some() && sharing.wrong >= horizon_friends::host::MAX_WRONG {
                        sharing.notice = Some(lang::get_or(
                            "horizon.friends.short_code_changed",
                            "Someone kept trying a wrong short code, so it changed.",
                        ));
                        sharing.wrong = 0;
                    }
                    announce = sharing.code.is_none();
                    sharing.code = Some(code);
                }
                HostEvent::WrongCode { count } => {
                    sharing.wrong = count;
                    sharing.notice = Some(lang::get_or(
                        "horizon.friends.wrong_code",
                        "Someone tried a wrong code.",
                    ));
                }
                HostEvent::Connected { direct: true, .. } => sharing.paths.0 += 1,
                HostEvent::Connected { direct: false, .. } => sharing.paths.1 += 1,
                HostEvent::Disconnected { .. } => {}
                HostEvent::RelayStopped => {
                    let text = lang::get_or(
                        "horizon.friends.relay_stopped",
                        "Too many wrong short codes, so the relay is off until you share again. Friends can still join with the full code.",
                    );
                    sharing.notice = Some(text.clone());
                    stopped = Some(text);
                }
            }
        }
        if let Some(text) = stopped {
            self.system_message(Text::literal(text));
        }
        if announce {
            self.system_message(Text::literal(lang::get_or(
                "horizon.friends.code_ready",
                "Your invite code is ready: Game Menu, Play with Friends. Copy it and send it to your friends.",
            )));
        }
    }

    pub(super) fn friends_copy(&mut self) {
        let Some(code) = self.friends.as_ref().and_then(|s| {
            s.host.state().short.map(|code| code.to_string())
        }) else {
            return;
        };
        use horizon_client::clipboard::Clipboard;
        self.clipboard.set(&code);
        if let Some(s) = self.friends.as_mut() {
            s.copied = Some(Instant::now());
        }
    }

    /// Play with Friends. The world is paused under it in singleplayer, so
    /// new codes and sessions are read while it is drawn.
    pub(super) fn draw_friends_screen(&mut self, batch: &mut HudBatch) {
        self.tick_friends();
        let view = self.friends_view();
        horizon_client::widgets::begin_screen(|| {
            horizon_client::widgets::ScreenInfo::new("friends", friends_screen::TITLE)
        });
        friends_screen::draw(batch, &self.gui.atlas, self.cursor, &view, true);
    }
    pub(super) fn friends_screen_click(&mut self) {
        let view = self.friends_view();
        let Some(action) =
            friends_screen::click(&self.gui.atlas, self.gui_size(), self.cursor, &view)
        else {
            return;
        };
        self.audio.play_button_click();
        match action {
            Action::Share => {
                if let Err(e) = self.friends_start() {
                    self.system_message(Text::literal(
                        lang::get_or(
                            "horizon.friends.share_failed",
                            "Couldn't share the world: %s",
                        )
                        .replacen("%s", &e.to_string(), 1),
                    ));
                }
            }
            Action::Copy => self.friends_copy(),
            Action::Accept => {
                let invite = self.presence.as_mut().and_then(|p| p.inbox.pop_front());
                if let Some((from, code)) = invite {
                    let address = format!("{}{}", horizon_friends::ADDRESS_PREFIX, code);
                    let name = self.options.player_name();
                    if let Err(e) = self.connect_server(&address, &name) {
                        self.system_message(Text::literal(format!("Couldn't join {from}'s world: {e}")));
                    }
                }
            }
            Action::Stop => self.friends_stop(),
            // The system browser, as the folder buttons open their folders.
            Action::Help => {
                if let Some(url) = &view.help {
                    super::packs::open_uri(url);
                }
            }
            Action::Done => self.screen = super::Screen::Paused,
        }
    }

    /// What Play with Friends shows.
    pub(super) fn friends_view(&self) -> FriendsView {
        let guests = match &self.lan {
            Some(h) => h.hub.guests.iter().map(|g| g.name.clone()).collect(),
            // On the server thread: the other players the server lists.
            None if self.integrated.is_some() => {
                let me = self.options.player_name();
                let mut names = self.remote_online_names().unwrap_or_default();
                names.retain(|n| *n != me);
                names
            }
            None => Vec::new(),
        };
        let Some(s) = &self.friends else {
            let status = self.presence.as_ref().map_or_else(
                || "Friend IDs are not configured.".to_owned(),
                |p| format!("Your friend ID: {}", p.id),
            );
            return FriendsView {
                shown: self.remote.is_none() || self.integrated.is_some(),
                status,
                invite_from: self.presence.as_ref().and_then(|p| p.inbox.front().map(|(from, _)| from.clone())),
                ..FriendsView::default()
            };
        };
        let state = s.host.state();
        let mut status = if let Some(p) = &self.presence { format!("Your friend ID: {}. ", p.id) } else { "Friend IDs unavailable (set HORIZON_PRESENCE_URL). ".to_owned() };
        status.push_str(&if s.code.is_none() {
            lang::get_or(
                "horizon.friends.finding_route",
                "Finding how friends can reach you…",
            )
        } else {
            state.summary.clone()
        });
        if let Some(short) = &state.short {
            status.push_str(&format!(" Short code for the relay: {short}."));
        }
        if let Some(problem) = &state.relay_problem {
            status.push(' ');
            status.push_str(problem);
        }
        let reachable = matches!(
            state.verdict,
            Some(reach::Verdict::Mapped(_) | reach::Verdict::Public)
        ) || state.short.is_some();
        FriendsView {
            shown: true,
            sharing: true,
            // Relay nameplate is the short lobby code guests can type.
            // Keep the full signed invite in Sharing.code for friend-ID invites.
            code: state.short.as_ref().map(ToString::to_string),
            status,
            invite_from: self.presence.as_ref().and_then(|p| p.inbox.front().map(|(from, _)| from.clone())),
            reachable,
            help: (!reachable && s.code.is_some()).then(|| reach::HELP_URL.to_owned()),
            guests,
            notice: s.notice.clone(),
            copied: s
                .copied
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2)),
        }
    }

    /// Local chat commands for friend IDs, intercepted before they reach a server.
    pub(super) fn friends_chat_command(&mut self, command: &str) -> bool {
        let mut words = command.split_whitespace();
        if words.next() != Some("friends") { return false; }
        match words.next() {
            Some("id") => {
                let text = self.presence.as_ref().map_or_else(
                    || "Friend IDs are unavailable. Configure friendsPresenceUrl in horizon.txt and restart.".to_owned(),
                    |p| format!("Your friend ID is {}.", p.id),
                );
                self.system_message(Text::literal(text));
            }
            Some("add") => {
                let Some(code) = words.next() else {
                    self.system_message(Text::literal("Usage: /friends add FRIEND_CODE"));
                    return true;
                };
                let result = self.presence.as_ref()
                    .ok_or_else(|| "Friend IDs are not configured.".to_owned())
                    .and_then(|p| p.add_friend(code));
                self.system_message(Text::literal(match result {
                    Ok(()) => format!("Saved friend {code}."),
                    Err(e) => format!("Couldn't add friend: {e}"),
                }));
            }
            Some("remove") => {
                let Some(code) = words.next() else {
                    self.system_message(Text::literal("Usage: /friends remove FRIEND_CODE"));
                    return true;
                };
                let result = self.presence.as_ref()
                    .ok_or_else(|| "Friend IDs are not configured.".to_owned())
                    .and_then(|p| p.remove_friend(code));
                self.system_message(Text::literal(match result {
                    Ok(()) => format!("Removed friend {code}."),
                    Err(e) => format!("Couldn't remove friend: {e}"),
                }));
            }
            Some("list") => {
                let result = self.presence.as_ref()
                    .ok_or_else(|| "Friend IDs are not configured.".to_owned())
                    .and_then(|p| p.friend_statuses());
                match result {
                    Ok(friends) if friends.is_empty() => self.system_message(Text::literal("Your friends list is empty. Add someone with /friends add FRIEND_CODE.")),
                    Ok(friends) => {
                        for (id, online, hosting) in friends {
                            self.system_message(Text::literal(format!(
                                "{id} — {}{}",
                                if online { "online" } else { "offline" },
                                if hosting { ", hosting a world" } else { "" }
                            )));
                        }
                    }
                    Err(e) => self.system_message(Text::literal(format!("Couldn't load friends: {e}"))),
                }
            }
            Some("join") => {
                let Some(code) = words.next() else {
                    self.system_message(Text::literal("Usage: /friends join FRIEND_CODE"));
                    return true;
                };
                let result = self.presence.as_ref()
                    .ok_or_else(|| "Friend IDs are not configured.".to_owned())
                    .and_then(|p| p.join_friend(code));
                match result {
                    Ok(invite) => {
                        let name = self.options.player_name();
                        let address = format!("{}{}", horizon_friends::ADDRESS_PREFIX, invite);
                        if let Err(e) = self.connect_server(&address, &name) {
                            self.system_message(Text::literal(format!("Couldn't join {code}'s world: {e}")));
                        }
                    }
                    Err(e) => self.system_message(Text::literal(format!("Couldn't join {code}: {e}"))),
                }
            }
            Some("lobby") | Some("join-code") => {
                let Some(code) = words.next() else {
                    self.system_message(Text::literal("Usage: /friends lobby LOBBY_CODE"));
                    return true;
                };
                let address = format!("{}{}", horizon_friends::ADDRESS_PREFIX, code);
                let name = self.options.player_name();
                if let Err(error) = self.connect_server(&address, &name) {
                    self.system_message(Text::literal(format!("Couldn't join lobby {code}: {error}")));
                }
            }
            Some("invite") => {
                let Some(target) = words.next() else {
                    self.system_message(Text::literal("Usage: /friends invite FRIEND_CODE"));
                    return true;
                };
                let result = self.presence.as_ref().ok_or_else(|| "Friend IDs are not configured.".to_owned())
                    .and_then(|p| p.send_invite(target));
                self.system_message(Text::literal(match result {
                    Ok(()) => format!("Invite sent to {target}."),
                    Err(e) => format!("Couldn't send invite: {e}"),
                }));
            }
            Some("accept") => {
                let invite = self.presence.as_mut().and_then(|p| p.inbox.pop_front());
                if let Some((from, code)) = invite {
                    let address = format!("{}{}", horizon_friends::ADDRESS_PREFIX, code);
                    let name = self.options.player_name();
                    if let Err(e) = self.connect_server(&address, &name) {
                        self.system_message(Text::literal(format!("Couldn't join {from}'s world: {e}")));
                    }
                } else {
                    self.system_message(Text::literal("There are no pending friend invites."));
                }
            }
            _ => self.system_message(Text::literal("Use /friends id, add FRIEND_CODE, remove FRIEND_CODE, list, join FRIEND_CODE, lobby LOBBY_CODE, invite FRIEND_CODE, or accept.")),
        }
        true
    }

    /// `horizon-ctl friends ...`.
    pub(super) fn friends_control(&mut self, words: &[&str]) -> Result<Option<serde_json::Value>> {
        use serde_json::json;
        if words[0] != "friends" {
            return Ok(None);
        }
        match words.get(1).copied() {
            Some("host") => {
                self.friends_start()?;
                Ok(Some(json!({ "ok": true, "lan_port": self.lan_port() })))
            }
            Some("stop") => {
                self.friends_stop();
                Ok(Some(json!({ "ok": true })))
            }
            Some("id") => {
                let p = self.presence.as_ref().ok_or("friend IDs unavailable; set HORIZON_PRESENCE_URL and restart the game")?;
                Ok(Some(json!({"player_id":p.id})))
            }
            Some("invite") => {
                let target = words.get(2).ok_or("friends invite PLAYER_ID")?;
                let p = self.presence.as_ref().ok_or("friend IDs unavailable; configure HORIZON_PRESENCE_URL and start sharing")?;
                p.send_invite(target)?;
                Ok(Some(json!({"ok":true,"sent_to":target})))
            }
            Some("accept") => {
                let p = self.presence.as_mut().ok_or("friend IDs unavailable")?;
                let (from, code) = p.inbox.pop_front().ok_or("no pending invites")?;
                Ok(Some(json!({"ok":true,"from":from,"server_address":format!("{}{}", horizon_friends::ADDRESS_PREFIX, code)})))
            }
            Some("status") => {
                self.tick_friends();
                let view = self.friends_view();
                let state = self.friends.as_ref().map(|s| s.host.state());
                Ok(Some(json!({
                    "sharing": view.sharing,
                    "code": view.code,
                    "short": state.as_ref().and_then(|s| s.short.as_ref().map(ToString::to_string)),
                    "summary": view.status,
                    "reachable": view.reachable,
                    "verdict": state.as_ref().and_then(|s| s.verdict.as_ref().map(|v| format!("{v:?}"))),
                    "direct_port": state.as_ref().map(|s| s.port),
                    "sessions": self.friends.as_ref().map_or(0, |s| s.host.sessions()),
                    "direct": self.friends.as_ref().map_or(0, |s| s.paths.0),
                    "relayed": self.friends.as_ref().map_or(0, |s| s.paths.1),
                    "guests": view.guests,
                    "lan_port": self.lan_port(),
                })))
            }
            _ => Err("friends host|stop|status|id|invite PLAYER_ID|accept".into()),
        }
    }
}
