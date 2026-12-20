// The agent socket: how MingClip's CLI and MCP server (agent/, the four-ounces-agent kit) talk to the running app.
//
// Newline-delimited JSON over a Unix socket at
//   ~/Library/Application Support/live.fourounces.mingclip/agent.sock   (owner-only, 0600)
// Request:  {"cmd":"clips.recent","args":{"limit":10}}
// Response: {"ok":true,"result":…}   or   {"ok":false,"error":"…"}
// One request per line; a connection may send several. The commands themselves are in lib.rs (`agent_call`).
// Local only: a Unix socket in the user's own Library is reachable by that user's processes and nobody else.
//
// Windows has no such socket in the user's folder, so (as the hub does) MingClip listens on 127.0.0.1 and writes
// "<port>\n<token>\n" to agent.port in its data folder (%APPDATA%\live.fourounces.mingclip, the user's own). Every
// request there must carry {"token":"…"}: other accounts on the PC can reach the port but not read the file.

use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize)]
struct Request {
    cmd: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    token: Option<String>,
}

#[cfg_attr(not(unix), allow(dead_code))]
pub fn handle_line<F: Fn(&str, &Value) -> Result<Value, String>>(line: &str, call: &F) -> String {
    handle_line_with(line, call, None)
}

/// As handle_line, but when `token` is set a request without that token is refused.
pub fn handle_line_with<F: Fn(&str, &Value) -> Result<Value, String>>(line: &str, call: &F, token: Option<&str>) -> String {
    let reply = match serde_json::from_str::<Request>(line) {
        Ok(r) if token.is_some() && r.token.as_deref() != token => json!({"ok": false, "error": "wrong or missing token"}),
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

/// Windows: a loopback port, named with a token in agent.port beside where the Unix socket would be.
#[cfg(not(unix))]
pub fn serve<F>(path: PathBuf, call: F)
where
    F: Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static,
{
    use std::io::{BufRead, BufReader, Write};
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::Arc;

    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("MingClip: agent port: {e}");
            return;
        }
    };
    let Ok(port) = listener.local_addr().map(|a| a.port()) else { return };
    let mut t = [0u8; 16];
    getrandom::fill(&mut t).expect("random");
    let token: String = t.iter().map(|b| format!("{b:02x}")).collect();
    let file = path.with_file_name("agent.port");
    let tmp = file.with_extension("tmp");
    if std::fs::write(&tmp, format!("{port}\n{token}\n")).and_then(|_| std::fs::rename(&tmp, &file)).is_err() {
        eprintln!("MingClip: couldn't write {}", file.display());
        return;
    }
    let call = Arc::new(call);
    let token = Arc::new(token);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (call, token) = (call.clone(), token.clone());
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
                    let reply = handle_line_with(&line, &*call, Some(token.as_str()));
                    if out.write_all(reply.as_bytes()).and_then(|_| out.write_all(b"\n")).is_err() {
                        break;
                    }
                }
            });
        }
    });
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

    #[test]
    fn a_token_is_required_when_set() {
        let call = |_: &str, _: &Value| -> Result<Value, String> { Ok(json!(1)) };
        let none: Value = serde_json::from_str(&handle_line_with(r#"{"cmd":"x"}"#, &call, Some("t1"))).unwrap();
        assert_eq!(none["ok"], false);
        let wrong: Value = serde_json::from_str(&handle_line_with(r#"{"cmd":"x","token":"t2"}"#, &call, Some("t1"))).unwrap();
        assert_eq!(wrong["ok"], false);
        let right: Value = serde_json::from_str(&handle_line_with(r#"{"cmd":"x","token":"t1"}"#, &call, Some("t1"))).unwrap();
        assert_eq!(right["ok"], true);
    }
}
