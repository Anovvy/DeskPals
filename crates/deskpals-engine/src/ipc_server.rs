//! Single-instance Win32 mutex guard and Named Pipe IPC server for `deskpals-engine`.

use deskpals_core::ipc::{EngineCommand, EngineResponse};
use std::sync::mpsc::Sender;

/// Parses one JSON command line, forwards non-ping commands to the engine channel, and returns a response.
fn dispatch_json_line(line: &str, tx: &Sender<EngineCommand>) -> EngineResponse {
    match EngineCommand::from_json_line(line) {
        Ok(EngineCommand::Ping) => EngineResponse::Pong,
        Ok(cmd) => match tx.send(cmd) {
            Ok(()) => EngineResponse::Ok,
            Err(_) => EngineResponse::Error {
                message: "Engine event loop shut down".to_string(),
            },
        },
        Err(err) => EngineResponse::Error {
            message: format!("Malformed IPC command: {err}"),
        },
    }
}

#[cfg(windows)]
mod win32_impl {
    use super::dispatch_json_line;
    use deskpals_core::ipc::{EngineCommand, PIPE_NAME};
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, HANDLE,
        INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Storage::FileSystem::{
        FlushFileBuffers, ReadFile, WriteFile, PIPE_ACCESS_DUPLEX,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::Win32::System::Threading::CreateMutexW;

    /// Holds the `Local\DeskPalsEngineMutex` single-instance lock for the engine lifetime.
    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
            }
        }
    }

    impl SingleInstanceGuard {
        /// Attempts to acquire the named mutex. Returns `Ok(None)` if another instance already holds it.
        pub fn acquire() -> Result<Option<Self>, String> {
            let handle = unsafe { CreateMutexW(None, false, w!("Local\\DeskPalsEngineMutex")) }
                .map_err(|err| format!("CreateMutexW failed: {err}"))?;

            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Ok(None);
            }

            Ok(Some(Self { handle }))
        }
    }

    struct PipeHandle(HANDLE);

    impl Drop for PipeHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DisconnectNamedPipe(self.0);
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    /// Background Named Pipe server receiving `EngineCommand` JSON lines on `\\.\pipe\deskpals`.
    pub struct IpcServer {
        rx: Receiver<EngineCommand>,
        stop_flag: Arc<AtomicBool>,
        _worker: Option<JoinHandle<()>>,
    }

    impl Drop for IpcServer {
        fn drop(&mut self) {
            self.stop_flag.store(true, Ordering::Relaxed);
        }
    }

    impl IpcServer {
        /// Starts the Named Pipe listener thread and returns an [`IpcServer`] command queue.
        pub fn start() -> Result<Self, String> {
            let (tx, rx) = mpsc::channel::<EngineCommand>();
            let stop_flag = Arc::new(AtomicBool::new(false));
            let worker_stop = Arc::clone(&stop_flag);

            let worker = thread::Builder::new()
                .name("deskpals-ipc-server".to_string())
                .spawn(move || run_pipe_loop(&tx, &worker_stop))
                .map_err(|err| format!("Failed to spawn IPC server thread: {err}"))?;

            Ok(Self {
                rx,
                stop_flag,
                _worker: Some(worker),
            })
        }

        /// Drains all queued commands received since the previous tick.
        pub fn poll_commands(&self) -> Vec<EngineCommand> {
            let mut commands = Vec::new();
            while let Ok(cmd) = self.rx.try_recv() {
                commands.push(cmd);
            }
            commands
        }
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn run_pipe_loop(tx: &Sender<EngineCommand>, stop_flag: &AtomicBool) {
        let wide_name = to_wide_null(PIPE_NAME);

        while !stop_flag.load(Ordering::Relaxed) {
            let raw_handle = unsafe {
                CreateNamedPipeW(
                    PCWSTR(wide_name.as_ptr()),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    4096,
                    4096,
                    0,
                    None,
                )
            };

            if raw_handle == INVALID_HANDLE_VALUE || raw_handle.is_invalid() {
                thread::sleep(std::time::Duration::from_millis(100));
                continue;
            }

            let pipe = PipeHandle(raw_handle);
            let connected = match unsafe { ConnectNamedPipe(pipe.0, None) } {
                Ok(()) => true,
                Err(_) => unsafe { GetLastError() == ERROR_PIPE_CONNECTED },
            };

            if !connected || stop_flag.load(Ordering::Relaxed) {
                continue;
            }

            handle_pipe_client(pipe.0, tx);
        }
    }

    fn handle_pipe_client(handle: HANDLE, tx: &Sender<EngineCommand>) {
        let mut line_buf = Vec::<u8>::with_capacity(512);
        let mut chunk = [0u8; 256];

        loop {
            let mut bytes_read = 0u32;
            let ok = unsafe { ReadFile(handle, Some(&mut chunk), Some(&mut bytes_read), None) };
            if ok.is_err() || bytes_read == 0 {
                break;
            }
            let slice = &chunk[..bytes_read as usize];
            if let Some(newline_pos) = slice.iter().position(|&b| b == b'\n') {
                line_buf.extend_from_slice(&slice[..=newline_pos]);
                break;
            }
            line_buf.extend_from_slice(slice);
            if line_buf.len() >= 16_384 {
                break;
            }
        }

        if line_buf.is_empty() {
            return;
        }

        let line = String::from_utf8_lossy(&line_buf);
        let response = dispatch_json_line(&line, tx);
        if let Ok(payload) = response.to_json_line() {
            let bytes = payload.as_bytes();
            let mut written = 0u32;
            let _ = unsafe { WriteFile(handle, Some(bytes), Some(&mut written), None) };
            let _ = unsafe { FlushFileBuffers(handle) };
            let _ = null_mut::<c_void>();
        }
    }
}

#[cfg(not(windows))]
mod stub_impl {
    use deskpals_core::ipc::EngineCommand;

    /// Non-Windows stub single-instance guard.
    pub struct SingleInstanceGuard;

    impl SingleInstanceGuard {
        pub fn acquire() -> Result<Option<Self>, String> {
            Ok(Some(Self))
        }
    }

    /// Non-Windows stub IPC server.
    pub struct IpcServer;

    impl IpcServer {
        pub fn start() -> Result<Self, String> {
            Ok(Self)
        }

        pub fn poll_commands(&self) -> Vec<EngineCommand> {
            Vec::new()
        }
    }
}

#[cfg(windows)]
pub use win32_impl::{IpcServer, SingleInstanceGuard};

#[cfg(not(windows))]
pub use stub_impl::{IpcServer, SingleInstanceGuard};

#[cfg(test)]
mod tests {
    use super::*;
    use deskpals_core::ipc::TerminalRect;
    use deskpals_core::pet::PetId;
    use std::sync::mpsc;

    #[test]
    fn dispatches_ping_and_spawn_commands_over_channel() {
        let (tx, rx) = mpsc::channel();

        let pong = dispatch_json_line(&EngineCommand::Ping.to_json_line().unwrap(), &tx);
        assert_eq!(pong, EngineResponse::Pong);
        assert!(rx.try_recv().is_err());

        let cmd = EngineCommand::SpawnSingle {
            pet_id: PetId::Kitten,
            terminal_rect: TerminalRect {
                left: 0,
                top: 0,
                right: 600,
                bottom: 400,
            },
        };
        let ack = dispatch_json_line(&cmd.to_json_line().unwrap(), &tx);
        assert_eq!(ack, EngineResponse::Ok);
        assert_eq!(rx.try_recv().unwrap(), cmd);

        let err = dispatch_json_line("{not-json}\n", &tx);
        assert!(matches!(err, EngineResponse::Error { .. }));
    }
}
