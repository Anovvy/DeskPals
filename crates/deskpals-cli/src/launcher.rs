//! Win32 terminal detection, detached engine launcher, and Named Pipe IPC client.

use crate::app::LaunchAction;
use deskpals_core::ipc::{EngineCommand, EngineResponse, TerminalRect, PIPE_NAME};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const IPC_RETRY_ATTEMPTS: usize = 20;
const IPC_RETRY_DELAY: Duration = Duration::from_millis(100);
const SINGLE_LEAP_HANDOFF_DELAY: Duration = Duration::from_millis(350);
const SQUAD_LEAP_HANDOFF_DELAY: Duration = Duration::from_millis(850);
const DUO_LEAP_HANDOFF_DELAY: Duration = Duration::from_millis(550);

/// Captured foreground terminal rectangle and optional native window handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalTarget {
    pub rect: TerminalRect,
    pub hwnd_raw: isize,
}

/// Returns a safe fallback terminal rectangle when native foreground detection is unavailable.
pub const fn fallback_terminal_rect() -> TerminalRect {
    TerminalRect {
        left: 480,
        top: 220,
        right: 1440,
        bottom: 760,
    }
}

/// Builds the [`EngineCommand`] corresponding to a CLI [`LaunchAction`].
pub const fn build_command(action: LaunchAction, terminal_rect: TerminalRect) -> EngineCommand {
    match action {
        LaunchAction::RoamSingle(pet_id) => EngineCommand::SpawnSingle {
            pet_id,
            terminal_rect,
        },
        LaunchAction::RoamSquad => EngineCommand::SpawnSquad { terminal_rect },
        LaunchAction::RoamDuo => EngineCommand::SpawnDuo { terminal_rect },
    }
}

/// Captures the foreground terminal window rectangle and native handle on Windows.
#[cfg(windows)]
pub fn query_foreground_terminal() -> Option<TerminalTarget> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};

    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() || hwnd.0.is_null() {
        return None;
    }

    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    let terminal_rect = TerminalRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    if terminal_rect.width() <= 0 || terminal_rect.height() <= 0 {
        return None;
    }

    Some(TerminalTarget {
        rect: terminal_rect,
        hwnd_raw: hwnd.0 as isize,
    })
}

/// Non-Windows stub returning `None` so unit tests compile cleanly everywhere.
#[cfg(not(windows))]
pub fn query_foreground_terminal() -> Option<TerminalTarget> {
    None
}

/// Sends a single [`EngineCommand`] over `\\.\pipe\deskpals` and awaits the JSON line response.
pub fn send_ipc_command(cmd: &EngineCommand) -> Result<EngineResponse, String> {
    send_ipc_command_to(PIPE_NAME, cmd)
}

/// Sends a command to an explicit pipe/path endpoint (used in tests and runtime).
pub fn send_ipc_command_to(pipe_path: &str, cmd: &EngineCommand) -> Result<EngineResponse, String> {
    let stream = OpenOptions::new()
        .read(true)
        .write(true)
        .open(pipe_path)
        .map_err(|err| format!("Failed to open IPC pipe `{pipe_path}`: {err}"))?;
    send_ipc_command_over_stream(stream, cmd)
}

fn send_ipc_command_over_stream<S: std::io::Read + Write>(
    mut stream: S,
    cmd: &EngineCommand,
) -> Result<EngineResponse, String> {
    let payload = cmd
        .to_json_line()
        .map_err(|err| format!("Failed to serialize IPC command: {err}"))?;

    stream
        .write_all(payload.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|err| format!("Failed to write IPC command: {err}"))?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let bytes = reader
        .read_line(&mut line)
        .map_err(|err| format!("Failed to read IPC response: {err}"))?;
    if bytes == 0 {
        return Err("IPC server closed pipe without responding".to_string());
    }

    EngineResponse::from_json_line(&line)
        .map_err(|err| format!("Invalid IPC response from engine: {err}"))
}

/// Resolves the companion `deskpals-engine` binary next to the CLI executable, or on `PATH`.
pub fn resolve_engine_executable() -> PathBuf {
    let binary_name = if cfg!(windows) {
        "deskpals-engine.exe"
    } else {
        "deskpals-engine"
    };

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(dir) = current_exe.parent() {
            let candidate = dir.join(binary_name);
            if candidate.exists() {
                return candidate;
            }
        }
    }

    PathBuf::from(binary_name)
}

/// Spawns `deskpals-engine` detached from the current console window so closing the CLI preserves it.
pub fn spawn_engine_detached(action: LaunchAction) -> Result<(), String> {
    let exe_path = resolve_engine_executable();
    let mut command = Command::new(&exe_path);
    command.arg("--ipc");
    match action {
        LaunchAction::RoamSingle(pet_id) => {
            command.arg("--pet").arg(pet_id.as_str());
        }
        LaunchAction::RoamSquad => {
            command.arg("--squad");
        }
        LaunchAction::RoamDuo => {
            command.arg("--duo");
        }
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    command.spawn().map_err(|err| {
        format!(
            "Failed to launch DeskPals engine `{}`: {err}",
            exe_path.display()
        )
    })?;
    Ok(())
}

/// Returns true when terminal auto-close is explicitly disabled by `DESKPALS_NO_AUTOCLOSE`.
pub fn should_auto_close() -> bool {
    match std::env::var("DESKPALS_NO_AUTOCLOSE") {
        Ok(val) => {
            let normalized = val.trim();
            !(normalized == "1" || normalized.eq_ignore_ascii_case("true"))
        }
        Err(_) => true,
    }
}

/// Requests that the captured foreground terminal window close after Terminal Leap begins.
#[cfg(windows)]
pub fn close_terminal_window(hwnd_raw: isize) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

    if hwnd_raw == 0 || !should_auto_close() {
        return;
    }

    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Non-Windows no-op stub for terminal window closing.
#[cfg(not(windows))]
pub fn close_terminal_window(_hwnd_raw: isize) {}

/// Captures the terminal rect, ensures the engine is running, sends the launch command, and closes CLI.
pub fn launch_and_handoff(action: LaunchAction) -> Result<(), String> {
    let target = query_foreground_terminal().unwrap_or(TerminalTarget {
        rect: fallback_terminal_rect(),
        hwnd_raw: 0,
    });
    let cmd = build_command(action, target.rect);

    let response = match send_ipc_command(&cmd) {
        Ok(resp) => resp,
        Err(_) => {
            spawn_engine_detached(action)?;
            let mut last_err = String::from("Engine IPC pipe did not become ready in time");
            let mut connected = None;
            for _ in 0..IPC_RETRY_ATTEMPTS {
                thread::sleep(IPC_RETRY_DELAY);
                match send_ipc_command(&cmd) {
                    Ok(resp) => {
                        connected = Some(resp);
                        break;
                    }
                    Err(err) => last_err = err,
                }
            }
            connected.ok_or(last_err)?
        }
    };

    if let EngineResponse::Error { message } = response {
        return Err(format!("Engine rejected launch command: {message}"));
    }

    let handoff_delay = match action {
        LaunchAction::RoamSingle(_) => SINGLE_LEAP_HANDOFF_DELAY,
        LaunchAction::RoamSquad => SQUAD_LEAP_HANDOFF_DELAY,
        LaunchAction::RoamDuo => DUO_LEAP_HANDOFF_DELAY,
    };
    thread::sleep(handoff_delay);
    close_terminal_window(target.hwnd_raw);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use deskpals_core::pet::PetId;

    #[test]
    fn builds_expected_ipc_commands() {
        let rect = TerminalRect {
            left: 100,
            top: 80,
            right: 900,
            bottom: 620,
        };

        assert_eq!(
            build_command(LaunchAction::RoamSingle(PetId::Kitten), rect),
            EngineCommand::SpawnSingle {
                pet_id: PetId::Kitten,
                terminal_rect: rect,
            }
        );
        assert_eq!(
            build_command(LaunchAction::RoamSquad, rect),
            EngineCommand::SpawnSquad {
                terminal_rect: rect,
            }
        );
        assert_eq!(
            build_command(LaunchAction::RoamDuo, rect),
            EngineCommand::SpawnDuo {
                terminal_rect: rect,
            }
        );
    }

    #[test]
    fn fallback_rect_has_positive_dimensions() {
        let rect = fallback_terminal_rect();
        assert!(rect.width() > 0);
        assert!(rect.height() > 0);
    }

    struct MockDuplexStream {
        rx: std::io::Cursor<Vec<u8>>,
        tx: Vec<u8>,
    }

    impl std::io::Read for MockDuplexStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.rx.read(buf)
        }
    }

    impl Write for MockDuplexStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.tx.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn ipc_client_roundtrips_with_duplex_stream_mock() {
        let expected_resp = EngineResponse::Ok.to_json_line().expect("serialize ok");
        let stream = MockDuplexStream {
            rx: std::io::Cursor::new(expected_resp.into_bytes()),
            tx: Vec::new(),
        };

        let resp =
            send_ipc_command_over_stream(stream, &EngineCommand::Ping).expect("read ipc response");
        assert_eq!(resp, EngineResponse::Ok);
    }
}
