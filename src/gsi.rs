//! Receives Dota's local Game State Integration snapshots.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use serde::Deserialize;
use tiny_http::{Method, Request, Response, Server};

pub const PORT: u16 = 47865;
pub const ALTERNATE_PORT: u16 = 41570;
const MAX_BODY: u64 = 64 * 1024;
const EXPIRY: Duration = Duration::from_secs(20);
const CONFIG_NAME: &str = "gamestate_integration_midway_helper.cfg";
const CONFIG: &str = include_str!("../tools/gamestate_integration_midway_helper.cfg");

#[derive(Debug, PartialEq, Eq)]
pub struct LiveGame {
    pub hero: String,
    /// Main slots, backpack, neutral and teleport slots in that order. Duplicates occupy
    /// separate slots. None means the client did not report the inventory.
    pub items: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Packet {
    provider: Provider,
    map: Option<Map>,
    player: Option<Player>,
    hero: Option<Hero>,
    items: Option<HashMap<String, Option<Slot>>>,
}

#[derive(Deserialize)]
struct Provider {
    appid: u32,
}

#[derive(Deserialize)]
struct Map {
    #[serde(alias = "gamestate")]
    game_state: Option<String>,
}

#[derive(Deserialize)]
struct Player {
    activity: Option<String>,
}

#[derive(Deserialize)]
struct Hero {
    name: Option<String>,
}

#[derive(Deserialize)]
struct Slot {
    name: Option<String>,
}

impl Packet {
    fn live_game(self) -> Option<LiveGame> {
        // Spectator packets are grouped by team and don't have a local playing hero.
        if self.player?.activity.as_deref() != Some("playing")
            || matches!(
                self.map.and_then(|map| map.game_state).as_deref(),
                Some("DOTA_GAMERULES_STATE_POST_GAME" | "DOTA_GAMERULES_STATE_DISCONNECT")
            )
        {
            return None;
        }
        let hero = self.hero?.name?;
        if hero
            .strip_prefix("npc_dota_hero_")
            .is_none_or(str::is_empty)
        {
            return None;
        }
        let items = self.items.map(|mut slots| {
            (0..9)
                .map(|i| format!("slot{i}"))
                .chain(["neutral0".to_owned(), "teleport0".to_owned()])
                .filter_map(|key| slots.remove(&key).flatten()?.name)
                .filter(|name| name.starts_with("item_"))
                .collect()
        });
        Some(LiveGame { hero, items })
    }
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub connected: bool,
    pub game: Option<Arc<LiveGame>>,
}

pub struct Listener {
    current: Arc<Mutex<Snapshot>>,
    /// Cleared when the server stops on an error, so the app can open a new one.
    running: Arc<AtomicBool>,
}

impl Listener {
    pub fn start(ctx: &egui::Context, port: u16) -> io::Result<Self> {
        let address = std::net::TcpListener::bind(("127.0.0.1", port))?;
        let server = Server::from_listener(address, None).map_err(io::Error::other)?;
        Self::serve(server, ctx.clone())
    }

    fn serve(server: Server, ctx: egui::Context) -> io::Result<Self> {
        let current = Arc::new(Mutex::new(Snapshot::default()));
        let state = Arc::downgrade(&current);
        let running = Arc::new(AtomicBool::new(true));
        let alive = Arc::clone(&running);
        thread::Builder::new()
            .name("dota-gsi".into())
            .spawn(move || {
                let mut last_packet = Instant::now();
                while state.strong_count() > 0 {
                    let request = match server.recv_timeout(Duration::from_millis(500)) {
                        Ok(request) => request,
                        Err(_) => {
                            alive.store(false, Ordering::Relaxed);
                            if let Some(state) = state.upgrade() {
                                update(&state, false, None, &ctx);
                            }
                            break;
                        }
                    };
                    let snapshot = request.and_then(receive);
                    let Some(state) = state.upgrade() else { break };
                    if let Some(game) = snapshot {
                        last_packet = Instant::now();
                        update(&state, true, game, &ctx);
                    } else if last_packet.elapsed() >= EXPIRY {
                        update(&state, false, None, &ctx);
                    }
                }
            })?;
        Ok(Self { current, running })
    }

    /// False once the server has stopped on an error; it does not restart by itself.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn snapshot(&self) -> Snapshot {
        self.current.lock().unwrap().clone()
    }
}

fn update(state: &Mutex<Snapshot>, connected: bool, game: Option<LiveGame>, ctx: &egui::Context) {
    let mut current = state.lock().unwrap();
    if current.connected != connected || current.game.as_deref() != game.as_ref() {
        *current = Snapshot {
            connected,
            game: game.map(Arc::new),
        };
        drop(current);
        ctx.request_repaint();
    }
}

// The outer Option distinguishes a rejected request from a valid snapshot with no player.
fn receive(mut request: Request) -> Option<Option<LiveGame>> {
    let result = read_packet(&mut request).map(Packet::live_game);
    let status = result.as_ref().map_or_else(|status| *status, |_| 200);
    let _ = request.respond(Response::empty(status));
    result.ok()
}

fn read_packet(request: &mut Request) -> Result<Packet, u16> {
    if request.url() != "/gsi" {
        return Err(404);
    }
    if request.method() != &Method::Post {
        return Err(405);
    }
    // Dota sends directly over loopback, outside the browser.
    if request
        .headers()
        .iter()
        .any(|header| header.field.equiv("Origin"))
    {
        return Err(403);
    }
    if request
        .body_length()
        .is_some_and(|len| len as u64 > MAX_BODY)
    {
        return Err(413);
    }
    let mut body = Vec::new();
    request
        .as_reader()
        .take(MAX_BODY + 1)
        .read_to_end(&mut body)
        .map_err(|_| 400_u16)?;
    if body.len() as u64 > MAX_BODY {
        return Err(413);
    }
    let packet: Packet = serde_json::from_slice(&body).map_err(|_| 400_u16)?;
    if packet.provider.appid != 570 {
        return Err(403);
    }
    Ok(packet)
}

fn config_path() -> Option<PathBuf> {
    Some(
        crate::steam::dota_dir()?
            .join("game/dota/cfg/gamestate_integration")
            .join(CONFIG_NAME),
    )
}

pub fn configured_port() -> Option<u16> {
    config_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|existing| managed_port(&existing))
}

fn configuration(port: u16) -> String {
    CONFIG.replace(
        &format!("127.0.0.1:{PORT}/gsi"),
        &format!("127.0.0.1:{port}/gsi"),
    )
}

fn managed_port(contents: &str) -> Option<u16> {
    [PORT, ALTERNATE_PORT]
        .into_iter()
        .find(|&port| contents.lines().eq(configuration(port).lines()))
}

pub fn install_config(port: u16) -> io::Result<()> {
    let path = config_path().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Dota 2"))?;
    fs::create_dir_all(path.parent().expect("the config has a parent directory"))?;
    let contents = configuration(port);
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut file) => {
            if let Err(err) = file.write_all(contents.as_bytes()) {
                drop(file);
                let _ = fs::remove_file(path);
                return Err(err);
            }
            Ok(())
        }
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            match managed_port(&fs::read_to_string(&path)?) {
                Some(existing) if existing == port => Ok(()),
                Some(_) => replace_config(&path, &contents),
                None => Err(err),
            }
        }
        Err(err) => Err(err),
    }
}

fn replace_config(path: &std::path::Path, contents: &str) -> io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = file.write_all(contents.as_bytes());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{SocketAddr, TcpStream};

    #[test]
    fn recognizes_only_the_two_managed_configs() {
        assert_eq!(managed_port(CONFIG), Some(PORT));
        assert_eq!(
            managed_port(&configuration(ALTERNATE_PORT)),
            Some(ALTERNATE_PORT)
        );
        assert_eq!(managed_port(&configuration(12345)), None);
    }

    fn post(address: SocketAddr, path: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(stream, "POST {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    fn wait_for(listener: &Listener, predicate: impl Fn(Option<&LiveGame>) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !predicate(listener.snapshot().game.as_deref()) {
            assert!(
                Instant::now() < deadline,
                "last game: {:?}",
                listener.snapshot().game
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn handles_live_updates_and_clears_the_inventory_when_the_match_ends() {
        let server = Server::http(("127.0.0.1", 0)).unwrap();
        let address = server.server_addr().to_ip().unwrap();
        let listener = Listener::serve(server, egui::Context::default()).unwrap();
        assert!(
            post(
                address,
                "/gsi",
                r#"{
            "provider":{"appid":570},
            "map":{"game_state":"DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"},
            "player":{"activity":"playing"},
            "hero":{"name":"npc_dota_hero_hoodwink"},
            "items":{
                "slot8":{"name":"item_branches"},
                "slot0":{"name":"item_blades_of_attack"},
                "slot1":{"name":"item_blades_of_attack"},
                "slot2":{"name":"empty"},
                "slot3":null,
                "neutral0":{"name":"item_broom_handle"},
                "teleport0":{"name":"item_tpscroll"},
                "stash0":{"name":"item_blink"}
            },
            "previously":{"hero":{"name":"npc_dota_hero_axe"}}
        }"#
            )
            .starts_with("HTTP/1.1 200")
        );
        wait_for(&listener, |game| {
            game.is_some_and(|game| {
                game.hero == "npc_dota_hero_hoodwink"
                    && game.items.as_deref().unwrap()
                        == [
                            "item_blades_of_attack",
                            "item_blades_of_attack",
                            "item_branches",
                            "item_broom_handle",
                            "item_tpscroll",
                        ]
            })
        });

        assert!(
            post(
                address,
                "/gsi",
                r#"{
            "provider":{"appid":570},
            "player":{"activity":"playing"},
            "hero":{"name":"npc_dota_hero_techies"},
            "items":{}
        }"#
            )
            .starts_with("HTTP/1.1 200")
        );
        wait_for(&listener, |game| {
            game.is_some_and(|game| {
                game.hero == "npc_dota_hero_techies" && game.items.as_deref() == Some(&[])
            })
        });
        assert!(
            post(
                address,
                "/gsi",
                r#"{
            "provider":{"appid":570},
            "map":{"gamestate":"DOTA_GAMERULES_STATE_POST_GAME"},
            "player":{"activity":"playing"},
            "hero":{"name":"npc_dota_hero_techies"}
        }"#
            )
            .starts_with("HTTP/1.1 200")
        );
        wait_for(&listener, |game| game.is_none());
        assert!(listener.snapshot().connected);
    }

    #[test]
    fn ignores_spectated_heroes() {
        let packet: Packet = serde_json::from_str(
            r#"{
            "provider":{"appid":570},
            "player":{"team2":{"player0":{"activity":"playing"}}},
            "hero":{"team2":{"player0":{"name":"npc_dota_hero_hoodwink"}}},
            "items":{"team2":{"player0":{"slot0":{"name":"item_blink"}}}}
        }"#,
        )
        .unwrap();
        assert!(packet.live_game().is_none());
    }
}
