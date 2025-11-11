use rand::prelude::*;
use anyhow::{Context, Result};
use clap::{ArgGroup, Parser, ValueEnum};
use std::cmp::max;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::time::{sleep, Duration};
use tracing::{error, info, warn};
use statrs::distribution::Normal;

const PROTOCOL_VERSION: u16 = 1; // u16, big-endian on the wire

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Facing {
    N,
    E,
    S,
    W,
}

impl Facing {
    fn to_u8(self) -> u8 {
        match self {
            Facing::N => 0,
            Facing::E => 1,
            Facing::S => 2,
            Facing::W => 3,
        }
    }

    fn turn_left(self) -> Self {
        match self {
            Facing::N => Facing::W,
            Facing::W => Facing::S,
            Facing::S => Facing::E,
            Facing::E => Facing::N,
        }
    }

    fn turn_right(self) -> Self {
        match self {
            Facing::N => Facing::E,
            Facing::E => Facing::S,
            Facing::S => Facing::W,
            Facing::W => Facing::N,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Pos {
    x: i32,
    y: i32,
}

#[derive(Parser, Debug)]
#[command(
    name = "rover",
    about = "IoT Rover client that connects to a controller, executes commands, and emits binary telemetry."
)]
struct Cli {
    /// Controller host (IPv4/IPv6 or hostname)
    #[arg(long, env = "CONTROLLER_HOST", default_value = "127.0.0.1")]
    host: String,

    /// Controller port
    #[arg(long, env = "CONTROLLER_PORT", default_value_t = 5050)]
    port: u16,

    /// Rover ID (unique within the fleet)
    #[arg(long, env = "ROVER_ID", default_value = "rover-1")]
    rover_id: String,

    /// Initial X coordinate (sent on connect)
    #[arg(long, env = "ROVER_X")]
    x: i32,

    /// Initial Y coordinate (sent on connect)
    #[arg(long, env = "ROVER_Y")]
    y: i32,

    /// Initial facing direction (N/E/S/W)
    #[arg(long, value_enum, env = "ROVER_FACING")]
    facing: Facing,

    /// Heartbeat interval in seconds (0 disables)
    #[arg(long, env = "HEARTBEAT_SECS", default_value_t = 0u64)]
    heartbeat_secs: u64,
}

#[derive(thiserror::Error, Debug)]
enum RoverError {
    #[error("connection closed by peer")]
    ConnectionClosed,
    #[error("invalid command: {0}")]
    InvalidCommand(String),
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();

    let cli = Cli::parse();
    let controller_addr = format!("{}:{}", cli.host, cli.port);
    info!(
        "rover_id={} connecting to {}",
        cli.rover_id, controller_addr
    );

    let mut state = RoverState {
        pos: Pos { x: cli.x, y: cli.y },
        facing: cli.facing,
    };

    reconnecting_loop(&cli, &controller_addr, &mut state).await
}

fn init_tracing() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

struct RoverState {
    pos: Pos,
    facing: Facing,
}

async fn reconnecting_loop(cli: &Cli, controller_addr: &str, state: &mut RoverState) -> Result<()> {
    let mut attempt: u32 = 0;
    loop {
        match TcpStream::connect(controller_addr).await {
            Ok(stream) => {
                info!("connected to controller");
                if let Err(e) = handle_connection(cli, stream, state).await {
                    warn!("connection handler for rover `{}` ended: {e}", cli.rover_id);
                }
                attempt = 0;
            }
            Err(e) => {
                warn!("connect failed: {e}");
            }
        }
        attempt = attempt.saturating_add(1);
        let backoff_ms = (1000u64).saturating_mul((attempt as u64).min(30));
        info!("reconnecting in {} ms", backoff_ms);
        sleep(Duration::from_millis(backoff_ms)).await;
    }
}

async fn handle_connection(cli: &Cli, stream: TcpStream, state: &mut RoverState) -> Result<()> {
    let (r, w) = stream.into_split();
    let mut reader = BufReader::new(r);
    let w_arc = Arc::new(Mutex::new(w));

    // Send initial HELLO line
    {
        let mut w = w_arc.lock().await;
        let hello = format!(
            "HELLO id={} x={} y={} facing={}\n",
            cli.rover_id, state.pos.x, state.pos.y, facing_to_char(state.facing)
        );
        w.write_all(hello.as_bytes()).await.context("send HELLO")?;
        w.flush().await.ok();
    }

    // Heartbeat task (optional)
    let heartbeat_handle = if cli.heartbeat_secs > 0 {
        let w_clone = Arc::clone(&w_arc);
        let rover_id = cli.rover_id.clone();
        let pos = state.pos;
        let facing = state.facing;
        let hb_secs = cli.heartbeat_secs;
        Some(tokio::spawn(async move {
            loop {
                sleep(Duration::from_secs(hb_secs)).await;
                let mut guard = w_clone.lock().await;
                if let Err(e) = send_telemetry(&mut *guard, pos, facing).await {
                    warn!("heartbeat failed for {}: {}", rover_id, e);
                    break;
                }
                info!("heartbeat telemetry sent for {}", rover_id);
            }
        }))
    } else {
        None
    };

    // Main loop: read commands
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            return Err(RoverError::ConnectionClosed.into());
        }
        let cmd = line.trim();
        if cmd.is_empty() {
            continue;
        }

        let normal = Normal::new(2000f64, 1000f64)?;
        let random_delay_ms = max(1000u64, normal.sample(&mut thread_rng()) as u64);
        match cmd {
            "MOVE_FORWARD" | "FORWARD" | "F" => {
                tokio::time::sleep(Duration::from_millis(random_delay_ms)).await;
                apply_move_forward(&mut state.pos, state.facing);
                let mut w = w_arc.lock().await;
                send_telemetry(&mut *w, state.pos, state.facing).await?;
            }
            "TURN_LEFT" | "LEFT" | "L" => {
                tokio::time::sleep(Duration::from_millis(random_delay_ms)).await;
                state.facing = state.facing.turn_left();
                let mut w = w_arc.lock().await;
                send_telemetry(&mut *w, state.pos, state.facing).await?;
            }
            "TURN_RIGHT" | "RIGHT" | "R" => {
                tokio::time::sleep(Duration::from_millis(random_delay_ms)).await;
                state.facing = state.facing.turn_right();
                let mut w = w_arc.lock().await;
                send_telemetry(&mut *w, state.pos, state.facing).await?;
            }
            other => {
                warn!("unknown command: {other}");
                return Err(RoverError::InvalidCommand(other.to_string()).into());
            }
        }
    }
}

fn apply_move_forward(pos: &mut Pos, facing: Facing) {
    match facing {
        Facing::N => pos.y += 1,
        Facing::E => pos.x += 1,
        Facing::S => pos.y -= 1,
        Facing::W => pos.x -= 1,
    }
}

fn facing_to_char(f: Facing) -> char {
    match f {
        Facing::N => 'N',
        Facing::E => 'E',
        Facing::S => 'S',
        Facing::W => 'W',
    }
}

async fn send_telemetry<W: AsyncWriteExt + Unpin>(
    w: &mut W,
    pos: Pos,
    facing: Facing,
) -> Result<()> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let packet = encode_telemetry(PROTOCOL_VERSION, pos.x, pos.y, ts, facing.to_u8());
    w.write_all(&packet).await.context("write telemetry")?;
    w.flush().await.ok();
    Ok(())
}

/// Binary encoding (network byte order / big-endian):
/// u16 version | i32 x | i32 y | u64 timestamp | u8 facing
fn encode_telemetry(version: u16, x: i32, y: i32, ts_secs: u64, facing: u8) -> Vec<u8> {
    let mut buf = Vec::with_capacity(19);
    buf.extend_from_slice(&version.to_be_bytes());
    buf.extend_from_slice(&x.to_be_bytes());
    buf.extend_from_slice(&y.to_be_bytes());
    buf.extend_from_slice(&ts_secs.to_be_bytes());
    buf.push(facing);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning() {
        assert!(matches!(Facing::N.turn_left(), Facing::W));
        assert!(matches!(Facing::W.turn_left(), Facing::S));
        assert!(matches!(Facing::S.turn_left(), Facing::E));
        assert!(matches!(Facing::E.turn_left(), Facing::N));

        assert!(matches!(Facing::N.turn_right(), Facing::E));
        assert!(matches!(Facing::E.turn_right(), Facing::S));
        assert!(matches!(Facing::S.turn_right(), Facing::W));
        assert!(matches!(Facing::W.turn_right(), Facing::N));
    }

    #[test]
    fn forward_moves() {
        let mut p = Pos { x: 0, y: 0 };
        apply_move_forward(&mut p, Facing::N);
        assert_eq!((p.x, p.y), (0, 1));
        apply_move_forward(&mut p, Facing::E);
        assert_eq!((p.x, p.y), (1, 1));
        apply_move_forward(&mut p, Facing::S);
        assert_eq!((p.x, p.y), (1, 0));
        apply_move_forward(&mut p, Facing::W);
        assert_eq!((p.x, p.y), (0, 0));
    }

    #[test]
    fn telemetry_encoding_length_and_content() {
        let bytes = encode_telemetry(1, 3, 7, 0x1122334455667788, 1);
        assert_eq!(bytes.len(), 19);
        assert_eq!(&bytes[0..2], &1u16.to_be_bytes());
        assert_eq!(&bytes[2..6], &3i32.to_be_bytes());
        assert_eq!(&bytes[6..10], &7i32.to_be_bytes());
        assert_eq!(&bytes[10..18], &0x1122334455667788u64.to_be_bytes());
        assert_eq!(bytes[18], 1u8);
    }
}