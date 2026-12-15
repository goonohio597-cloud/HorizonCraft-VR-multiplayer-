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
use std::{collections::VecDeque, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}}, thread, time::{Duration, Instant}};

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
    pub(super) fn start() -> Option<Self> {
        let base = std::env::var("HORIZON_PRESENCE_URL").ok()?;
        let base = base.trim().trim_end_matches('/').to_owned();
        if !base.starts_with("https://") { return None; }
        let dir = std::env::current_dir().ok()?;
        let id = horizon_client::ui_theme::preference(&dir, "friendsPlayerId");
        let token = horizon_client::ui_theme::preference(&dir, "friendsPlayerToken");
        let (id, token) = match (id, token) {
            (Some(id), Some(token)) if !id.is_empty() && !token.is_empty() => (id, token),
            _ => {
                let response = ureq::post(&format!("{base}/v1/register"))
                    .timeout(Duration::from_secs(3))
                    .send_string("{}").ok()?.into_string().ok()?;
                let value: serde_json::Value = serde_json::from_str(&response).ok()?;
                let id = value["player_id"].as_str()?.to_owned();
                let token = value["token"].as_str()?.to_owned();
                horizon_client::ui_theme::set_preference(&dir, "friendsPlayerId", Some(&id));
                horizon_client::ui_theme::set_preference(&dir, "friendsPlayerToken", Some(&token));
                (id, token)
            }
        };
        let join_code = Arc::new(Mutex::new(None::<String>));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, incoming) = mpsc::channel();
        let (worker_base, worker_id, worker_token) = (base.clone(), id.clone(), token.clone());
        let worker_code = join_code.clone();
        let worker_stop = stop.clone();
        thread::Builder::new().name("horizon-presence".into()).spawn(move || {
            let mut heartbeat = Instant::now() - Duration::from_secs(60);
            let mut poll = Instant::now() - Duration::from_secs(10);
            while !worker_stop.load(Ordering::Relaxed) {
                if heartbeat.elapsed() >= Duration::from_secs(20) {
                    let code = worker_code.lock().unwrap().clone();
                    let _ = presence_post(&worker_base, &worker_id, &worker_token, "heartbeat", serde_json::json!({"join_code":code}));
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
                thread::sleep(Duration::from_millis(200));
            }
        }).ok()?;
        Some(Self { base, id, token, join_code, stop, incoming, inbox: VecDeque::new() })
    }
    pub(super) fn tick(&mut self, join_code: Option<&str>) {
        *self.join_code.lock().unwrap() = join_code.map(str::to_owned);
        while let Ok(invite) = self.incoming.try_recv() {
            if self.inbox.len() < 16 { self.inbox.push_back(invite); }
        }
    }
    pub(super) fn send_invite(&self, target: &str) -> std::result::Result<(), String> {
        presence_post(&self.base, &self.id, &self.token, "invite", serde_json::json!({"target_id":target})).map(|_| ())
    }
}
impl Drop for Presence {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
}

