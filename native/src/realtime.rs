use super::*;

pub fn answer(a: &V) -> Result<V> {
    let offer = s(a, "sdp");
    ensure!(
        a["consent"] == true
            && offer.starts_with("v=0\r\n")
            && offer.len() < 65536
            && offer.contains("\r\nm=audio ")
            && !offer.contains("\r\nm=video "),
        "Invalid audio offer"
    );
    let key = std::env::var("OPENAI_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .context("OPENAI_API_KEY")?;
    let boundary = format!(
        "talking{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    ensure!(!offer.contains(&boundary), "Invalid boundary");
    let session =
        json!({"type":"realtime","model":"gpt-realtime-2.1","audio":{"output":{"voice":"marin"}}});
    let body=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"sdp\"\r\n\r\n{offer}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"session\"\r\n\r\n{session}\r\n--{boundary}--\r\n");
    let mut res = direct::agent()
        .post("https://api.openai.com/v1/realtime/calls")
        .config()
        .timeout_global(Some(Duration::from_secs(25)))
        .max_redirects(0)
        .build()
        .header("Authorization", format!("Bearer {}", key.trim()))
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .send(body.as_bytes())?;
    ensure!(
        res.status().is_success(),
        "OpenAI Realtime · HTTP {}",
        res.status().as_u16()
    );
    let answer = res.body_mut().with_config().limit(65536).read_to_string()?;
    ensure!(answer.starts_with("v=0"), "Invalid audio answer");
    Ok(json!({"sdp":answer}))
}
