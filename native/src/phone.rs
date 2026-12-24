use super::*;
use audio::Output;
use rand::Rng;
use rustls::{
    pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
    ServerConfig, ServerConnection, StreamOwned,
};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    process::Stdio,
};

fn host(value: &str) -> Result<Ipv4Addr> {
    let addr = value.parse::<Ipv4Addr>()?;
    ensure!(addr.is_private(), "Нужен IPv4-адрес домашней сети");
    Ok(addr)
}
fn endpoint(value: &str) -> Result<SocketAddrV4> {
    let a = value
        .parse::<SocketAddrV4>()
        .context("Нужен адрес и порт телефона")?;
    ensure!(
        a.ip().is_private() && a.port() > 0,
        "Нужен локальный IPv4 и порт"
    );
    Ok(a)
}
fn valid(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|c| c.is_ascii_digit())
}
fn tools() -> PathBuf {
    root().join("bin/scrcpy-win64-v5.0.1")
}
fn adb(args: &[&str], code: &str, stop: &AtomicBool) -> Result<String> {
    let output = process::run(
        process::cmd(tools().join("adb.exe")).args(args),
        format!("{code}\n").into_bytes(),
        stop,
        18,
    )
    .map_err(|e| {
        if code.is_empty() {
            e
        } else {
            anyhow::anyhow!("Проверь код и порт сопряжения")
        }
    })?;
    Ok(String::from_utf8_lossy(&output).trim().to_owned())
}
fn devices() -> Result<Vec<String>> {
    Ok(adb(&["devices"], "", &AtomicBool::new(false))?
        .lines()
        .filter_map(|row| {
            let mut cols = row.split_whitespace();
            let serial = cols.next()?;
            (cols.next()? == "device").then(|| serial.into())
        })
        .collect())
}
pub fn ui(rt: &Core, op: &str, a: &V) -> Result<V> {
    let stop = AtomicBool::new(false);
    match op {
        "addresses" => {
            let mut ips = if_addrs::get_if_addrs()?
                .into_iter()
                .map(|i| i.ip().to_string())
                .filter(|v| host(v).is_ok())
                .collect::<Vec<_>>();
            ips.sort();
            ips.dedup();
            ips.sort_by_key(|x| !x.starts_with("192.168."));
            Ok(json!(ips))
        }
        "devices" => Ok(json!(devices()?)),
        "pair" => {
            let addr = endpoint(s(a, "host"))?.to_string();
            let pin = s(a, "pin");
            ensure!(valid(pin), "Нужен шестизначный код");
            ensure!(
                adb(&["pair", &addr], pin, &stop)?
                    .to_lowercase()
                    .contains("successfully paired"),
                "Не удалось создать пару"
            );
            Ok(json!("Пара создана. Укажи основной адрес отладки."))
        }
        "connect" => {
            let addr = endpoint(s(a, "host"))?.to_string();
            ensure!(
                adb(&["connect", &addr], "", &stop)?
                    .to_lowercase()
                    .contains("connected to"),
                "Нет соединения"
            );
            Ok(json!(addr))
        }
        "download" | "closeDownload" => {
            if let Some(flag) = rt.lock().download.take() {
                flag.store(true, SeqCst)
            }
            if op == "closeDownload" {
                return Ok(V::Null);
            }
            let ip = host(s(a, "host"))?;
            let apk = fs::read(root().join("TalkingMic.apk"))?;
            let listener = TcpListener::bind((ip, 48766))?;
            listener.set_nonblocking(true)?;
            let token = id() + &id();
            let url = format!("http://{ip}:48766/{token}/TalkingMic.apk");
            let cancel = Flag::default();
            rt.lock().download = Some(cancel.clone());
            thread::spawn(move || {
                let start = Instant::now();
                while start.elapsed().as_secs() < 300 && !cancel.load(SeqCst) {
                    if let Ok((mut sock, peer)) = listener.accept() {
                        if host(&peer.ip().to_string()).is_err() {
                            continue;
                        }
                        let _ = sock.set_read_timeout(Some(Duration::from_secs(3)));
                        let _ = sock.set_write_timeout(Some(Duration::from_secs(5)));
                        let mut line = String::new();
                        let mut reader = BufReader::new((&sock).take(8192));
                        if reader.read_line(&mut line).is_ok()
                            && line.starts_with(&format!("GET /{token}/TalkingMic.apk HTTP/1."))
                        {
                            for _ in 0..60 {
                                line.clear();
                                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                                    break;
                                }
                            }
                            if cancel.load(SeqCst) {
                                break;
                            }
                            let _=write!(sock,"HTTP/1.1 200 OK\r\nContent-Type: application/vnd.android.package-archive\r\nContent-Disposition: attachment; filename=\"TalkingMic.apk\"\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",apk.len());
                            let _ = sock.write_all(&apk);
                        }
                    } else {
                        thread::sleep(Duration::from_millis(100))
                    }
                }
            });
            Ok(json!(url))
        }
        _ => bail!("Функция Android"),
    }
}
fn tls_config() -> Result<Arc<ServerConfig>> {
    let pem = fs::read(
        talking::base()
            .parent()
            .unwrap()
            .join("TalkingMic/server.pem"),
    )
    .context("Нет server.pem для TalkingMic. Собери APK по инструкции.")?;
    let certs = CertificateDer::pem_slice_iter(&pem).collect::<Result<Vec<_>, _>>()?;
    let key = PrivateKeyDer::from_pem_slice(&pem)?;
    // Match the existing Android TLS client using the ring provider available on Windows.
    #[allow(deprecated)]
    let config = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(certs, key)?,
    );
    Ok(config)
}
fn wifi(rt: &Core, ip: Ipv4Addr, out: &Output) -> Result<()> {
    let config = tls_config()?;
    let listener = TcpListener::bind((ip, 48765))?;
    listener.set_nonblocking(true)?;
    let pin = format!("{:06}", rand::rng().random_range(0..1000000));
    rt.emit("pin", json!({"host":ip,"pin":pin}));
    receive(&rt.listen_stop, listener, config, &pin, out)
}
fn receive(
    stop: &AtomicBool,
    listener: TcpListener,
    config: Arc<ServerConfig>,
    pin: &str,
    out: &Output,
) -> Result<()> {
    let start = Instant::now();
    let mut attempts = 0;
    while start.elapsed().as_secs() < 300 {
        check(stop)?;
        let Ok((sock, peer)) = listener.accept() else {
            thread::sleep(Duration::from_millis(90));
            continue;
        };
        if host(&peer.ip().to_string()).is_err() && !(cfg!(test) && peer.ip().is_loopback()) {
            continue;
        }
        sock.set_nonblocking(false)?;
        sock.set_nodelay(true)?;
        sock.set_read_timeout(Some(Duration::from_secs(5)))?;
        sock.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut tls = StreamOwned::new(ServerConnection::new(config.clone())?, sock);
        let mut code = [0; 6];
        if tls.read_exact(&mut code).is_err() {
            continue;
        }
        if !bool::from(subtle::ConstantTimeEq::ct_eq(
            pin.as_bytes(),
            code.as_slice(),
        )) {
            attempts += 1;
            let _ = tls.write_all(&[0]);
            ensure!(attempts < 5, "Исчерпаны попытки ввода PIN");
            continue;
        }
        drop(listener);
        tls.write_all(&[1])?;
        tls.flush()?;
        let mut buf = [0; 960];
        while !stop.load(SeqCst) {
            tls.read_exact(&mut buf).context("Телефон отключился")?;
            let samples = buf
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| i16::from_le_bytes([p[0], p[1]]))
                .collect();
            if let Err(mpsc::TrySendError::Disconnected(_)) =
                out.try_send(Ok((Instant::now(), 16000, samples)))
            {
                break;
            }
            tls.write_all(&[1])?;
            tls.flush()?
        }
        return Ok(());
    }
    bail!("Пять минут истекли. Создай новый PIN.")
}
fn packet(sock: &mut impl Read) -> Result<Vec<i16>> {
    let mut head = [0; 12];
    sock.read_exact(&mut head)?;
    let n = u32::from_be_bytes(head[8..].try_into()?) as usize;
    ensure!(
        n > 0 && n <= 262144 && n.is_multiple_of(4),
        "Неверный размер пакета"
    );
    let mut data = vec![0; n];
    sock.read_exact(&mut data)?;
    if head[0] & 64 != 0 {
        return Ok(vec![]);
    }
    Ok(data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            ((i16::from_le_bytes([p[0], p[1]]) as i32 + i16::from_le_bytes([p[2], p[3]]) as i32)
                / 2) as i16
        })
        .collect())
}
pub fn stream(rt: &Core, source: &str, out: &Output) -> Result<()> {
    if let Some(addr) = source.strip_prefix("wifi:") {
        return wifi(rt, host(addr)?, out);
    }
    let serial = source.strip_prefix("adb:").context("Выбери микрофон")?;
    ensure!(
        devices()?.iter().any(|d| d == serial),
        "Подключи Android через ADB"
    );
    let jar = tools().join("scrcpy-server");
    ensure!(
        format!("{:x}", Sha256::digest(fs::read(&jar)?))
            == "764eb6f79811d5211fe9df341120882ba9994c7a61b897d7bf3fb662e53bc536",
        "Проверка scrcpy-server не прошла"
    );
    let remote = "/data/local/tmp/talking-mic-5.0.1.jar";
    adb(
        &["-s", serial, "push", &jar.to_string_lossy(), remote],
        "",
        &rt.listen_stop,
    )?;
    let cid = format!("{:08x}", rand::random::<u32>() & 0x7fffffff);
    let port = adb(
        &[
            "-s",
            serial,
            "forward",
            "tcp:0",
            &format!("localabstract:scrcpy_{cid}"),
        ],
        "",
        &rt.listen_stop,
    )?
    .parse::<u16>()?;
    let result = (|| -> Result<()> {
        let mut child = process::Proc(
            process::cmd(tools().join("adb.exe"))
                .args([
                    "-s",
                    serial,
                    "shell",
                    &format!("CLASSPATH={remote}"),
                    "app_process",
                    "/",
                    "com.genymobile.scrcpy.Server",
                    "5.0.1",
                    &format!("scid={cid}"),
                    "video=false",
                    "audio=true",
                    "control=false",
                    "audio_source=mic-camcorder",
                    "audio_codec=raw",
                    "tunnel_forward=true",
                    "cleanup=false",
                    "power_on=false",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let start = Instant::now();
        let mut sock = loop {
            check(&rt.listen_stop)?;
            ensure!(
                start.elapsed().as_secs() < 12 && child.0.try_wait()?.is_none(),
                "Не запускается scrcpy"
            );
            if let Ok(mut s) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
                s.set_read_timeout(Some(Duration::from_secs(3)))?;
                let mut header = [0; 69];
                if s.read_exact(&mut header).is_ok() {
                    ensure!(
                        header[0] == 0 && &header[65..] == b"\0raw",
                        "Нет доступа к микрофону Android"
                    );
                    break s;
                }
            }
            thread::sleep(Duration::from_millis(150))
        };
        while !rt.listen_stop.load(SeqCst) {
            let samples = packet(&mut sock)?;
            if samples.is_empty() {
                continue;
            }
            if let Err(mpsc::TrySendError::Disconnected(_)) =
                out.try_send(Ok((Instant::now(), 48000, samples)))
            {
                break;
            }
        }
        Ok(())
    })();
    let _ = adb(
        &["-s", serial, "forward", "--remove", &format!("tcp:{port}")],
        "",
        &AtomicBool::new(false),
    );
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses the local certificate and APK on loopback"]
    fn android_tls() -> Result<()> {
        let receiver = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = receiver.local_addr()?.port();
        let config = tls_config()?;
        let (tx, rx) = mpsc::sync_channel(3);
        receiver.set_nonblocking(true)?;
        let cancel = Flag::default();
        let stop = cancel.clone();
        let server = thread::spawn(move || receive(&stop, receiver, config, "123456", &tx));
        let client=process::run(process::cmd("python.exe").args(["-I","-c",r#"
import socket, ssl, sys, zipfile
context=ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
context.check_hostname=False
with zipfile.ZipFile("TalkingMic.apk") as apk:
    context.load_verify_locations(cadata=apk.read("assets/pc.crt").decode())
for pin, expected in [(b"999999",0),(b"123456",1)]:
    with context.wrap_socket(socket.create_connection(("127.0.0.1",int(sys.argv[1])),timeout=4)) as tls:
        tls.sendall(pin)
        assert tls.recv(1)==bytes([expected])
        if expected:
            tls.sendall(bytes([42,0])*480)
            assert tls.recv(1)==bytes([1])
"#,&port.to_string()]),vec![],&cancel,12);
        cancel.store(true, SeqCst);
        let _ = server.join();
        client?;
        let (_, hz, samples) = rx.recv_timeout(Duration::from_secs(2))??;
        assert_eq!(hz, 16000);
        assert_eq!(samples, vec![42; 480]);
        Ok(())
    }
    #[test]
    fn pairing() {
        assert!(endpoint("192.168.1.1:5000").is_ok());
        assert!(endpoint("127.0.0.1:0").is_err());
        assert!(host("8.8.8.8").is_err());
        assert!(valid("000100"));
        assert!(!valid("1234567"))
    }
    #[test]
    fn stereo() {
        let mut data = vec![0; 12];
        data[11] = 4;
        data.extend([8, 0, 4, 0]);
        assert_eq!(packet(&mut data.as_slice()).unwrap(), vec![6]);
        data[11] = 3;
        assert!(packet(&mut data.as_slice()).is_err())
    }
}
