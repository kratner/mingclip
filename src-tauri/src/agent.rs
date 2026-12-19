// The agent socket: how MingClip's CLI and MCP server (agent/, the four-ounces-agent kit) talk to the running app.
//
// Newline-delimited JSON over a Unix socket at
//   ~/Library/Application Support/live.fourounces.mingclip/agent.sock   (owner-only, 0600)
// Request:  {"cmd":"clips.recent","args":{"limit":10}}
// Response: {"ok":true,"result":…}   or   {"ok":false,"error":"…"}
// One request per line; a connection may send several. The commands themselves are in lib.rs (`agent_call`).
// Local only: a Unix socket in the user's own Library is reachable by that user's processes and nobody else.

use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize)]
struct Request {
    cmd: String,
    #[serde(default)]
    args: Value,
}

pub fn handle_line<F: Fn(&str, &Value) -> Result<Value, String>>(line: &str, call: &F) -> String {
    let reply = match serde_json::from_str::<Request>(line) {
        Ok(r) => match call(&r.cmd, &r.args) {
            Ok(result) => json!({"ok": true, "result": result}),
            Err(e) => json!({"ok": false, "error": e}),
        },
        Err(e) => json!({"ok": false, "error": format!("bad request: {e}")}),
    };
    reply.to_string()
}

#[cfg(unix)]
pub fn serve<F>(path: PathBuf, call: F)
where
    F: Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static,
{
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::sync::Arc;

    // A socket file left by a copy that crashed: nothing answers it, so take its place.
    if path.exists() && std::os::unix::net::UnixStream::connect(&path).is_err() {
        let _ = std::fs::remove_file(&path);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("MingClip: agent socket {}: {e}", path.display());
            return;
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    let call = Arc::new(call);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let call = call.clone();
            std::thread::spawn(move || {
                let mut out = match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => return,
                };
                for line in BufReader::new(stream).lines() {
                    let Ok(line) = line else { break };
                    if line.trim().is_empty() {
                        continue;
                    }
                    let reply = handle_line(&line, &*call);
                    if out.write_all(reply.as_bytes()).and_then(|_| out.write_all(b"\n")).is_err() {
                        break;
                    }
                }
            });
        }
    });
}

#[cfg(not(unix))]
pub fn serve<F>(_path: PathBuf, _call: F)
where
    F: Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static,
{
    // Windows: a loopback TCP port, as the hub does, in a later milestone.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_and_errors_round_trip() {
        let call = |cmd: &str, args: &Value| -> Result<Value, String> {
            match cmd {
                "echo" => Ok(args.clone()),
                _ => Err(format!("unknown command {cmd}")),
            }
        };
        let ok: Value = serde_json::from_str(&handle_line(r#"{"cmd":"echo","args":{"a":1}}"#, &call)).unwrap();
        assert_eq!(ok, json!({"ok": true, "result": {"a": 1}}));
        let no_args: Value = serde_json::from_str(&handle_line(r#"{"cmd":"echo"}"#, &call)).unwrap();
        assert_eq!(no_args["result"], Value::Null);
        let bad: Value = serde_json::from_str(&handle_line(r#"{"cmd":"nope"}"#, &call)).unwrap();
        assert_eq!(bad["ok"], false);
        let junk: Value = serde_json::from_str(&handle_line("not json", &call)).unwrap();
        assert!(junk["error"].as_str().unwrap().starts_with("bad request"));
    }
}
