use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub const DEFAULT_SOCKET_PATH: &str = "/tmp/duopointer-gateway.sock";

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum GatewayCommand {
    CreateAgent {
        id: u32,
        name: String,
        #[serde(default = "default_color")]
        color: String,
        #[serde(default = "default_pos")]
        x: f64,
        #[serde(default = "default_pos")]
        y: f64,
    },
    RemoveAgent {
        id: u32,
    },
    Move {
        id: u32,
        x: f64,
        y: f64,
    },
    Button {
        id: u32,
        button: String, // "left" | "right"
        pressed: bool,
    },
    Scroll {
        id: u32,
        #[serde(default)]
        dx: f64,
        #[serde(default)]
        dy: f64,
    },
    Key {
        id: u32,
        keycode: u32,
        pressed: bool,
    },
    Screenshot {
        path: String,
    },
    Record {
        dir: String,
        enabled: bool,
    },
    ListState,
}

fn default_color() -> String {
    "#3b82f6".to_string()
}

fn default_pos() -> f64 {
    200.0
}

#[derive(Debug, Serialize)]
pub struct GatewayReply {
    pub ok: bool,
    pub message: String,
}

pub fn parse_hex_color(hex: &str) -> u32 {
    let trimmed = hex.trim_start_matches('#');
    u32::from_str_radix(trimmed, 16).unwrap_or(0x3b82f6) & 0x00FF_FFFF
}

pub struct AgentGateway {
    pub rx: Receiver<GatewayCommand>,
}

impl AgentGateway {
    pub fn start(socket_path: &str) -> std::io::Result<Self> {
        if Path::new(socket_path).exists() {
            let _ = std::fs::remove_file(socket_path);
        }
        let listener = UnixListener::bind(socket_path)?;
        let (tx, rx) = mpsc::channel();
        let path_owned = socket_path.to_string();

        thread::spawn(move || {
            eprintln!("[gateway] listening on {}", path_owned);
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => {
                        let tx_clone = tx.clone();
                        thread::spawn(move || handle_client(stream, tx_clone));
                    }
                    Err(err) => {
                        eprintln!("[gateway] accept error: {}", err);
                    }
                }
            }
        });

        Ok(Self { rx })
    }
}

fn handle_client(stream: UnixStream, tx: Sender<GatewayCommand>) {
    let mut writer = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<GatewayCommand>(trimmed) {
            Ok(cmd) => {
                if tx.send(cmd).is_ok() {
                    GatewayReply {
                        ok: true,
                        message: "accepted".to_string(),
                    }
                } else {
                    GatewayReply {
                        ok: false,
                        message: "compositor channel closed".to_string(),
                    }
                }
            }
            Err(e) => GatewayReply {
                ok: false,
                message: format!("invalid json: {}", e),
            },
        };
        if let Ok(json) = serde_json::to_string(&reply) {
            let _ = writeln!(writer, "{}", json);
        }
    }
}
