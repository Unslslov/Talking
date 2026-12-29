use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value as V};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, ServerOptions},
};
pub fn root() -> PathBuf {
    for p in std::env::current_exe().unwrap().ancestors().skip(1) {
        if p.join("runner.sh").is_file() && p.join("native/Cargo.toml").is_file() {
            return p.to_owned();
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}
static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
/// Where the installed app keeps its files.
pub fn base() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Talking")
}
pub fn home() -> PathBuf {
    HOME.get().cloned().unwrap_or_else(base)
}
/// Another folder for this process. Only the first call counts.
pub fn rehome(path: PathBuf) {
    let _ = HOME.set(path);
}
pub fn save(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data)?;
    tmp.flush()?;
    tmp.persist(path)?;
    Ok(())
}
pub fn id() -> String {
    format!("{:032x}", rand::random::<u128>())
}
pub fn origin() -> Result<String> {
    let s = fs::read_to_string(root().join("chrome_extension/manifest.json"))?;
    let key = serde_json::from_str::<V>(s.trim_start_matches('\u{feff}'))?["key"]
        .as_str()
        .context("manifest key")?
        .to_owned();
    let digest = Sha256::digest(STANDARD.decode(key)?);
    let name: String = digest
        .iter()
        .take(16)
        .flat_map(|x| [(97 + (x >> 4)) as char, (97 + (x & 15)) as char])
        .collect();
    Ok(format!("chrome-extension://{name}/"))
}
const LIMIT: usize = 900000;
fn path(kind: &str) -> PathBuf {
    home().join(format!("native-{kind}.json"))
}
pub struct Endpoint {
    kind: String,
    address: String,
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        let p = path(&self.kind);
        if fs::read(&p)
            .ok()
            .and_then(|b| serde_json::from_slice::<V>(&b).ok())
            .is_some_and(|v| v["address"] == self.address)
        {
            let _ = fs::remove_file(p);
        }
    }
}
pub fn serve(
    kind: &str,
    handler: impl Fn(V) -> Result<V> + Send + Sync + 'static,
) -> Result<Endpoint> {
    let address = format!(r"\\.\pipe\talking-{}-{}", kind, id());
    let key = id() + &id();
    let ep = Endpoint {
        kind: kind.into(),
        address: address.clone(),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let make = |a: &str| ServerOptions::new().reject_remote_clients(true).create(a);
    let mut server = {
        let _g = runtime.enter();
        make(&address)?
    };
    save(
        &path(kind),
        &serde_json::to_vec(&json!({"address":address,"key":key}))?,
    )?;
    let handler = std::sync::Arc::new(handler);
    std::thread::spawn(move || {
        runtime.block_on(async move {
            while server.connect().await.is_ok() {
                let Ok(next) = make(&address) else { break };
                let mut peer = std::mem::replace(&mut server, next);
                let k = key.clone();
                let call = handler.clone();
                tokio::spawn(async move {
                    let read = async {
                        let mut provided = [0; 64];
                        peer.read_exact(&mut provided).await?;
                        ensure!(
                            bool::from(subtle::ConstantTimeEq::ct_eq(
                                k.as_bytes(),
                                provided.as_slice()
                            )),
                            "Unauthorized"
                        );
                        let n = peer.read_u32_le().await? as usize;
                        ensure!(n <= LIMIT, "Limit");
                        let mut buf = vec![0; n];
                        peer.read_exact(&mut buf).await?;
                        Ok::<V, anyhow::Error>(serde_json::from_slice(&buf)?)
                    };
                    if let Ok(Ok(q)) = tokio::time::timeout(Duration::from_secs(5), read).await {
                        let Ok(r) = tokio::task::spawn_blocking(move || call(q)).await else {
                            return;
                        };
                        let data = serde_json::to_vec(&match r {
                            Ok(v) => json!({"value":v}),
                            Err(e) => json!({"error":e.to_string()}),
                        })
                        .unwrap();
                        let _ = tokio::time::timeout(Duration::from_secs(5), async {
                            peer.write_u32_le(data.len() as u32).await?;
                            peer.write_all(&data).await
                        })
                        .await;
                    }
                });
            }
        })
    });
    Ok(ep)
}
pub fn request(kind: &str, q: V) -> Result<V> {
    let info: V = serde_json::from_slice(
        &fs::read(path(kind)).with_context(|| format!("Нет подключения к {kind}"))?,
    )?;
    let addr = info["address"].as_str().context("address")?;
    ensure!(
        addr.starts_with(&format!(r"\\.\pipe\talking-{kind}-")),
        "Invalid pipe"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(if kind == "chrome" { 40 } else { 115 }),
            async {
                let mut p = ClientOptions::new().open(addr)?;
                let data = serde_json::to_vec(&q)?;
                p.write_all(info["key"].as_str().context("key")?.as_bytes())
                    .await?;
                p.write_u32_le(data.len() as u32).await?;
                p.write_all(&data).await?;
                let n = p.read_u32_le().await? as usize;
                ensure!(n <= LIMIT + 1024, "Limit");
                let mut buf = vec![0; n];
                p.read_exact(&mut buf).await?;
                let v: V = serde_json::from_slice(&buf)?;
                if let Some(err) = v["error"].as_str() {
                    bail!("{err}")
                }
                Ok(v["value"].clone())
            },
        )
        .await?
    })
}
pub fn chrome_host() -> Result<()> {
    let (tx, rx) = std::sync::mpsc::channel::<V>();
    let inbox = std::sync::Mutex::new(rx);
    let _ep = serve("chrome", move |request| {
        let rx = inbox.lock().unwrap();
        let token = id();
        let data = serde_json::to_vec(&json!({"id":token,"request":request}))?;
        let mut out = std::io::stdout().lock();
        out.write_all(&(data.len() as u32).to_le_bytes())?;
        out.write_all(&data)?;
        out.flush()?;
        drop(out);
        loop {
            let msg = rx.recv_timeout(Duration::from_secs(34))?;
            if msg["id"] == token {
                return Ok(msg["result"].clone());
            }
        }
    })?;
    let mut input = std::io::stdin().lock();
    loop {
        let mut header = [0; 4];
        if input.read_exact(&mut header).is_err() {
            return Ok(());
        }
        let n = u32::from_le_bytes(header) as usize;
        ensure!(n <= LIMIT, "Limit");
        let mut buf = vec![0; n];
        input.read_exact(&mut buf)?;
        tx.send(serde_json::from_slice(&buf)?)?;
    }
}
pub fn tools() -> V {
    let mut list = vec![];
    for (name, description, fields) in [
        (
            "status",
            "Get current settings, mode, activity and available models",
            "",
        ),
        (
            "run_task",
            "Submit a task in the selected workspace",
            "text",
        ),
        ("task_result", "Poll one submitted task", "task_id"),
        ("new_session", "Reset the conversation when idle", ""),
        ("cancel_task", "Cancel the active task", ""),
        (
            "update_settings",
            "Change only the specified status.settings fields after review",
            "changes",
        ),
        (
            "set_cursor",
            "Change the look of Talking's virtual pointer. source is system, talking, off, file for what is already installed, or a direct https link or a full Windows path to a whole set (.zip .rar .7z archive or a folder with .ani and .cur files) or to one .cur .ani .png .gif .webp .svg picture. Prefer the whole set. set is the name of a variant, if the set has several",
            "source set",
        ),
        (
            "show_cursor",
            "Show Talking's virtual pointer to the user on a monitor for a few seconds. monitor is a number from status.monitors, x and y are percent of the screen, the middle by default",
            "monitor x y",
        ),
        (
            "list_themes",
            "List the looks of Talking and tell which one is on. own means that it is in the user's folder",
            "",
        ),
        (
            "read_theme",
            "Read the files of a theme and the guide to making themes. With an empty id only the guide",
            "id",
        ),
        (
            "wear_theme",
            "Put on a theme by its id, dark is the standard look",
            "id",
        ),
        (
            "save_theme",
            "Create a theme and put it on at once. With the id of the user's own theme change that one, with the id of a bundled theme start from its copy. theme is the whole theme.json, css is theme.css, shader is orb.glsl, pictures is an object of file names in the theme and https links or full Windows paths. What is left out stays as it was. wrong in the result lists mistakes to fix",
            "name id theme css shader pictures",
        ),
        ("list_tasks","List recent task IDs and states without task contents.",""),
        ("list_windows","List visible Windows targets with handles and process IDs. Requires desktop access.",""),
        ("create_workspace","Bind a private workspace to a listed window and process for this MCP connection.","h pid"),
        ("plan_window","Start an independent reviewed planner for a bound window. Each step requires approval. Close the workspace to stop.","workspace text"),
        ("window_plan_status","Poll the latest plan returned by plan_window for this workspace.","workspace plan"),
        ("list_workspaces","List this connection's workspaces and virtual cursors.",""),
        ("close_workspace","Release this workspace and all its virtual cursors.","workspace"),
        ("inspect_window","Get a fresh UI Automation snapshot. Bounds and pointer positions are window-relative physical pixels.","workspace"),
        ("watch_window","Wait for a change since a snapshot, up to 10000 ms. Returns the current snapshot.","workspace revision timeout_ms"),
        ("create_cursor","Create a virtual pointer in a workspace at x,y. Does not move the system pointer.","workspace x y"),
        ("move_cursor","Move one virtual pointer independently in window-relative pixels.","workspace cursor x y"),
        ("destroy_cursor","Remove one virtual pointer.","workspace cursor"),
        ("window_action","Request a reviewed click or fill of a control from the current revision. Supply element and optionally cursor. For a cursor use point (left click), double, right, hover, scroll (dy 1..30 down, negative up), or drag (x2,y2 window-relative endpoint, including text selection). Also supports minimize and restore. dry_run validates without dispatch. expect checks for a newly visible control by exact name.","workspace revision action element text cursor x2 y2 dy dry_run expect"),
        ("list_sources", "List editable project sources", ""),
        (
            "search_sources",
            "Find a text in all project sources: file, line number, line. Look here for every place that has to change together",
            "text",
        ),
        (
            "read_source",
            "Read lines from a listed source, 1-based, at most 200 lines",
            "path start lines",
        ),
        (
            "edit_source",
            "Replace one unique exact fragment after local diff approval",
            "path old new",
        ),
        (
            "restore_source",
            "Restore one file from local backup after review",
            "path",
        ),
    ] {
        let mut properties = json!({});
        let mut required = vec![];
        for k in fields.split_whitespace() {
            let t = match k {
                "start" | "lines" | "monitor" | "x" | "y" | "x2" | "y2" | "dy" | "h" | "pid" | "element" | "timeout_ms" => "integer",
                "dry_run"=>"boolean",
                "changes" | "theme" | "pictures" => "object",
                _ => "string",
            };
            properties[k] = json!({"type":t});
            let free = k == "set" || name == "save_theme" && k != "name";
            if k=="action" {properties[k]["enum"]=json!(["click","fill","minimize","restore","point","double","right","hover","scroll","drag"])}
            if k=="timeout_ms" {properties[k]=json!({"type":"integer","minimum":0,"maximum":10000})}
            let needed=match name{
                "window_action"=>matches!(k,"workspace"|"revision"|"action"),
                "create_workspace"|"create_cursor"|"move_cursor"=>true,
                _=>t!="integer" && !free
            };
            if needed {
                required.push(k)
            }
        }
        list.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false}}));
    }
    V::Array(list)
}
