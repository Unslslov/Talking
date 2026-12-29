use anyhow::{ensure, Result};
use serde_json::{json, Value as V};
use std::io::{BufRead, Write};
mod runner;
fn rpc(q: V, client: &str) -> V {
    let id = &q["id"];
    let p = &q["params"];
    let result = match q["method"].as_str().unwrap_or("") {
        "initialize" => {
            json!({"protocolVersion":p["protocolVersion"].as_str().filter(|v|matches!(*v,"2024-11-05"|"2025-03-26"|"2025-06-18"|"2025-11-25")).unwrap_or("2025-11-25"),"serverInfo":{"name":"Talking","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":talking::tools()}),
        "tools/call" => match talking::request(
            "mcp",
            json!({"client":client,"name":p["name"],"arguments":p["arguments"]}),
        ) {
            Ok(v) => {
                json!({"content":[{"type":"text","text":v.to_string()}],"structuredContent":v})
            }
            Err(e) => json!({"isError":true,"content":[{"type":"text","text":e.to_string()}]}),
        },
        _ => {
            return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method"}})
        }
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn main() -> Result<()> {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg.starts_with("chrome-extension://") {
        ensure!(arg == talking::origin()?, "Extension");
        return talking::chrome_host();
    }
    if arg == "--sandbox" {
        std::process::exit(runner::run()?)
    }
    ensure!(arg == "--mcp", "Use --mcp");
    let client = talking::id();
    for line in std::io::stdin().lock().lines() {
        let q: V = serde_json::from_str(&line?)?;
        if q.get("id").is_some() {
            println!("{}", rpc(q, &client));
            std::io::stdout().flush()?
        }
    }
    let _ = talking::request("mcp", json!({"name":"_disconnect","client":client}));
    Ok(())
}
