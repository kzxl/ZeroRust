//! Persistent NDJSON stdin/stdout RPC host (`zvision-host.exe`) for `z-vision`.

mod act;
mod codec;
mod dispatch;
mod observe;

use std::io::{self, BufRead, Write};

use serde_json::{json, Value};
use zero_desktop_win::{overlay, window};
use zero_input::EmergencyAndLockHook;

use crate::act::split_error_code;
use crate::dispatch::dispatch_command;
use crate::observe::HostState;

struct CleanupGuard<'a> {
    hooks: &'a EmergencyAndLockHook,
    state: &'a HostState,
}

impl Drop for CleanupGuard<'_> {
    fn drop(&mut self) {
        overlay::unlock_region();
        overlay::clear_all_arrows();
        EmergencyAndLockHook::clear_input_lock();
        if let Ok(mut phys) = self.state.physical.lock() {
            let _ = phys.release_all();
        }
        self.hooks.stop();
    }
}

fn main() {
    window::enable_dpi_awareness();

    let hooks = EmergencyAndLockHook::new();
    let _ = hooks.start();
    let state = HostState::new();
    let _guard = CleanupGuard {
        hooks: &hooks,
        state: &state,
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let mut id_val = Value::Null;
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if let Some(id) = req.get("id") {
                    id_val = id.clone();
                }
                let cmd = req.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

                match dispatch_command(&state, cmd, &params) {
                    Ok(result) => json!({ "id": id_val, "ok": true, "result": result }),
                    Err(msg) => {
                        let (code, clean_msg) = split_error_code(&msg, "host_error");
                        json!({
                            "id": id_val,
                            "ok": false,
                            "error": { "code": code, "message": clean_msg }
                        })
                    }
                }
            }
            Err(e) => {
                json!({
                    "id": id_val,
                    "ok": false,
                    "error": { "code": "host_error", "message": format!("Invalid JSON request: {e}") }
                })
            }
        };

        if let Ok(serialized) = serde_json::to_string(&resp) {
            let _ = writeln!(out, "{serialized}");
            let _ = out.flush();
        }
    }
}
