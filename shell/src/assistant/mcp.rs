//! MCP, both ways: the servers the person added (Settings › Assistant › MCP servers), whose tools the assistant gets;
//! and Perseus' own, on this computer's loopback, by which Claude Code and Codex reach the browser's tools for the
//! length of one answer, with a token only that run has.
use super::*;
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, process::{Child, ChildStdin, Command, Stdio}};

enum Line {
    Process { child: Child, stdin: Mutex<ChildStdin>, answers: Mutex<mpsc::Receiver<Value>> },
    Http { url: String, token: Option<String>, session: Mutex<Option<String>> },
}
pub struct Server { line: Line, next: AtomicU64, pub tools: Vec<Value> }
impl Drop for Server { fn drop(&mut self) { if let Line::Process { child, .. } = &mut self.line { end(child) } } }

/// Ends a process and what it started.
pub fn end(child: &mut Child) {
    use std::os::windows::process::CommandExt as _;
    let _ = Command::new("taskkill").args(["/PID", &child.id().to_string(), "/T", "/F"]).creation_flags(0x0800_0000).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}

/// The servers up now, by id: kept from one answer to the next.
static UP: Mutex<Option<HashMap<String, Arc<Server>>>> = Mutex::new(None);
pub fn forget(id: &str) { if let Some(m) = UP.lock().unwrap().as_mut() { m.remove(id); } }

/// The server of a settings entry, started if it isn't.
pub fn server(c: &Value) -> Result<Arc<Server>, String> {
    let id = text(c, "id");
    if let Some(s) = UP.lock().unwrap().get_or_insert_default().get(&id) { return Ok(s.clone()) }
    let s = Arc::new(connect(c)?);
    UP.lock().unwrap().get_or_insert_default().insert(id, s.clone());
    Ok(s)
}
fn connect(c: &Value) -> Result<Server, String> {
    let at = text(c, "at");
    let line = if at.starts_with("http://") || at.starts_with("https://") {
        if !safe_url(&at) { return Err("Its address must start with https".into()) }
        Line::Http { url: at, token: unseal(&c["token"]), session: Default::default() }
    } else {
        use std::os::windows::process::CommandExt as _;
        let words = words(&at);
        let (exe, args) = words.split_first().ok_or("No command to start it with")?;
        // npx and the like are scripts: Windows starts those through cmd.
        let mut cmd = match which(exe) { Some(p) => Command::new(p), None => Command::new(exe) };
        let mut child = cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| format!("{exe}: {e}"))?;
        let (stdin, out) = (child.stdin.take().ok_or("no stdin")?, child.stdout.take().ok_or("no stdout")?);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || for l in BufReader::new(out).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str(&l) { if tx.send(v).is_err() { break } }
        });
        Line::Process { child, stdin: Mutex::new(stdin), answers: Mutex::new(rx) }
    };
    let mut s = Server { line, next: AtomicU64::new(1), tools: vec![] };
    s.call("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "Perseus", "version": env!("CARGO_PKG_VERSION")}}))?;
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
    s.tools = s.call("tools/list", json!({}))?["tools"].as_array().cloned().unwrap_or_default();
    Ok(s)
}
impl Server {
    /// A message sent; over HTTP, its answer.
    fn send(&self, m: Value) -> Result<Option<Value>, String> {
        match &self.line {
            Line::Process { stdin, .. } => {
                let mut i = stdin.lock().unwrap();
                writeln!(i, "{m}").and_then(|_| i.flush()).map_err(|e| format!("The server stopped: {e}"))?;
                Ok(None)
            }
            Line::Http { url, token, session } => {
                let mut r = ureq::post(url).timeout(Duration::from_secs(90)).set("content-type", "application/json").set("accept", "application/json, text/event-stream").set("mcp-protocol-version", "2025-06-18");
                if let Some(t) = token { r = r.set("authorization", &format!("Bearer {t}")) }
                if let Some(s) = session.lock().unwrap().as_ref() { r = r.set("mcp-session-id", s) }
                let a = r.send_string(&m.to_string()).map_err(|e| match e { ureq::Error::Status(c, _) => format!("The server answered {c}"), e => e.to_string() })?;
                if let Some(s) = a.header("mcp-session-id") { *session.lock().unwrap() = Some(s.to_string()) }
                let stream = a.content_type() == "text/event-stream";
                let body = BufReader::new(a.into_reader().take(8 << 20));
                if !stream { return Ok(serde_json::from_reader(body).ok()) }
                Ok(body.lines().map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(l.strip_prefix("data:")?.trim()).ok()).find(|v| v["id"] == m["id"]))
            }
        }
    }
    fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Relaxed);
        let m = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let v = match &self.line {
            Line::Http { .. } => self.send(m)?.ok_or("The server gave no answer")?,
            Line::Process { answers, .. } => {
                // One at a time: what comes back late for another is let go.
                let rx = answers.lock().unwrap();
                self.send(m)?;
                loop {
                    let v = rx.recv_timeout(Duration::from_secs(90)).map_err(|_| "The server didn't answer in time")?;
                    if v["id"] == id { break v }
                }
            }
        };
        if let Some(e) = v["error"]["message"].as_str() { return Err(e.to_string()) }
        Ok(v["result"].clone())
    }
    pub fn use_tool(&self, name: &str, args: &Value) -> Result<String, String> {
        let r = self.call("tools/call", json!({"name": name, "arguments": args}))?;
        let said: Vec<&str> = r["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
        let said = cut(&said.join("\n"), 40_000);
        if r["isError"] == true { Err(said) } else { Ok(said) }
    }
}
/// https, or this computer.
pub fn safe_url(u: &str) -> bool {
    if u.starts_with("https://") { return true }
    let host = u.strip_prefix("http://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or_default();
    let host = host.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(host, |(h, _)| h);
    ["localhost", "127.0.0.1", "[::1]"].contains(&host)
}
/// A command line's words, "quoted ones" whole.
fn words(s: &str) -> Vec<String> {
    let (mut out, mut w, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => { quoted = !quoted; any = true }
            c if c.is_whitespace() && !quoted => { if any || !w.is_empty() { out.push(std::mem::take(&mut w)) } any = false }
            c => w.push(c),
        }
    }
    if any || !w.is_empty() { out.push(w) }
    out
}
/// A program on the PATH, by name.
pub fn which(name: &str) -> Option<PathBuf> {
    if name.contains(['\\', '/']) { return Some(PathBuf::from(name)).filter(|p| p.is_file()) }
    std::env::split_paths(&std::env::var_os("PATH")?).flat_map(|d| ["exe", "cmd", "bat"].map(|e| d.join(format!("{name}.{e}")))).find(|p| p.is_file())
}

// ---------------------------------------------------------------- Perseus' own

/// The browser's tools for one run, at an address and a token of its own, gone when dropped.
pub struct Own { pub url: String, pub token: String, over: Arc<AtomicBool>, port: u16 }
impl Drop for Own {
    fn drop(&mut self) {
        self.over.store(true, Relaxed);
        // Wakes `accept`, which then ends.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}
pub fn serve(ctx: &Ctx, tools: Vec<Value>) -> Result<Own, String> {
    let l = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let mut raw = [0u8; 32];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut raw).map_err(|_| "no random numbers")?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let over = Arc::new(AtomicBool::new(false));
    let own = Own { url: format!("http://127.0.0.1:{port}/mcp"), token: token.clone(), over: over.clone(), port };
    let (ctx, tools) = (ctx.clone(), Arc::new(tools));
    std::thread::spawn(move || for c in l.incoming().map_while(Result::ok) {
        if over.load(Relaxed) { break }
        let (ctx, tools, token) = (ctx.clone(), tools.clone(), token.clone());
        std::thread::spawn(move || { let _ = answer(c, &ctx, &tools, &token); });
    });
    Ok(own)
}
fn answer(mut c: TcpStream, ctx: &Ctx, tools: &[Value], token: &str) -> std::io::Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut r = BufReader::new(c.try_clone()?);
    let (mut first, mut len, mut let_in, mut line) = (String::new(), 0usize, false, String::new());
    r.by_ref().take(16_384).read_line(&mut first)?;
    loop {
        line.clear();
        if r.by_ref().take(16_384).read_line(&mut line)? == 0 { return Ok(()) }
        let Some((k, v)) = line.trim_end().split_once(':') else { break };
        match k.to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().unwrap_or(0),
            "authorization" => let_in = v.trim() == format!("Bearer {token}"),
            // A web page asking: none has business here.
            "origin" => { return reply(&mut c, "403 Forbidden", "") }
            _ => {}
        }
    }
    if !let_in { return reply(&mut c, "401 Unauthorized", "") }
    if !first.starts_with("POST ") { return reply(&mut c, "405 Method Not Allowed", "") }
    if len > 4 << 20 { return reply(&mut c, "413 Content Too Large", "") }
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;
    let m: Value = serde_json::from_slice(&body).unwrap_or_default();
    if m["id"].is_null() { return reply(&mut c, "202 Accepted", "") }
    let result = match m["method"].as_str().unwrap_or_default() {
        "initialize" => json!({"protocolVersion": m["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "perseus", "version": env!("CARGO_PKG_VERSION")}}),
        "tools/list" => json!({"tools": tools.iter().map(|t| json!({"name": t["name"], "description": t["description"], "inputSchema": t["input_schema"]})).collect::<Vec<_>>()}),
        "tools/call" => {
            let mut out = tools::call(ctx, m["params"]["name"].as_str().unwrap_or_default(), &m["params"]["arguments"]);
            for s in ctx.steer() { out.text += &format!("\n\n{}", tools::said_meanwhile(&s)) }
            let mut content = vec![json!({"type": "text", "text": out.text})];
            if let Some(i) = out.image { content.push(json!({"type": "image", "data": i, "mimeType": "image/jpeg"})) }
            json!({"content": content, "isError": !out.ok})
        }
        "ping" => json!({}),
        _ => return reply(&mut c, "200 OK", &json!({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": "no such method"}}).to_string()),
    };
    reply(&mut c, "200 OK", &json!({"jsonrpc": "2.0", "id": m["id"], "result": result}).to_string())
}
fn reply(c: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    write!(c, "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len())?;
    c.flush()
}

#[test]
fn addresses_and_command_lines() {
    assert!(safe_url("https://x.com/mcp") && safe_url("http://localhost:3000/mcp") && safe_url("http://127.0.0.1/"));
    assert!(!safe_url("http://x.com") && !safe_url("http://localhost.evil.com") && !safe_url("http://localhost@evil.com"));
    assert_eq!(words(r#"npx -y "a b" c"#), ["npx", "-y", "a b", "c"]);
}
