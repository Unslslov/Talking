//! Real provider calls, temporary files only. No shell, user documents or model-selected paths.
use super::*;

fn trial(
    model: &str,
    adapter: &str,
    task: &str,
    data: &str,
    expected: &str,
    metrics: &metrics::Metrics,
) -> Result<bool> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("input.txt");
    fs::write(&input, data)?;
    let source = text_file(&input)?;
    let prompt = format!(
        r#"Выполни задачу преобразования текста. Не вызывай инструменты. Весь исходный файл уже приведён ниже. Ответ только в формате JSON с полями action (всегда create), name (всегда result.txt), text (вычисленный результат без пояснений и без перевода строки в конце).
Пример для задачи удвоить число 7: {{"action":"create","name":"result.txt","text":"14"}}
Задание: {task}.
Содержимое input.txt:
{source}
Верни JSON с результатом этой задачи."#
    );

    let stop = AtomicBool::new(false);
    let start = Instant::now();
    let cut = || start.elapsed() > Duration::from_secs(45);
    let reply = if adapter == "direct" {
        direct::prompt(
            model,
            &mut vec![],
            &prompt,
            None,
            &stop,
            &cut,
            None,
            metrics,
        )?
    } else {
        acp::Client::open(model, &V::Null, &stop)?.prompt(&prompt, None, &stop, &cut, metrics)?
    };
    let a = agent::parse(s(&reply, "answer")).context("invalid JSON")?;
    if a["action"] != "create"
        || a["name"] != "result.txt"
        || !(1..=8000).contains(&s(&a, "text").len())
    {
        return Ok(false);
    }
    let output = dir.path().join("result.txt");
    save_new(&output, s(&a, "text"))?;
    Ok(text_file(&output)? == expected && text_file(&input)? == source)
}

#[test]
#[ignore = "live model via Direct and WSL Harness, 50 requests"]
fn paired_files() -> Result<()> {
    let model = match std::env::var("TALKING_LIVE_FILES").as_deref() {
        Ok("1") if !keys::ready() => MODELS[1],
        Ok("local") => "Qwen2.5-1.5B-Instruct",
        _ => bail!("requires explicit opt-in and empty test profile"),
    };
    let cases = [
        (
            "extract",
            "Выпиши код заказа без названия поля",
            "Дата 2026-03-19\nЗаказ: FX-8024\nГород: Казань",
            "FX-8024",
        ),
        (
            "sum",
            "Сложи суммы только оплаченных строк, ответ цифрами",
            "paid,125\npending,40\npaid,275\ncancelled,35",
            "400",
        ),
        (
            "deduplicate",
            "Убери дубликаты с сохранением порядка, по строке на значение",
            "blue\nred\nblue\nwhite\nred",
            "blue\nred\nwhite",
        ),
        (
            "sort",
            "Отсортируй по количеству по убыванию, верни названия через запятую без пробелов",
            "lemon,3\napple,12\npear,7",
            "apple,pear,lemon",
        ),
        (
            "replace",
            "Замени каждое слово draft на ready, сохрани переносы строк",
            "A: draft\nB: sent\nC: draft",
            "A: ready\nB: sent\nC: ready",
        ),
    ];
    let mut failures = [0; 2];
    let mut rows = vec![];
    for round in 0..5 {
        for (i, (case, task, data, expected)) in cases.iter().enumerate() {
            let first = (round + i) % 2;
            for k in [first, 1 - first] {
                if failures[k] >= 3 {
                    continue;
                }
                let adapter = ["direct", "harness"][k];
                let metrics = metrics::Metrics::default().for_request("step");
                let started = Instant::now();
                let result = trial(model, adapter, task, data, expected, &metrics);
                let elapsed = started.elapsed();
                // Direct may return the closing brace before the trailing SSE usage event.
                if k == 0 && result.is_ok() {
                    for _ in 0..15 {
                        if metrics.summary(elapsed)["known"] == 1 {
                            break;
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                let stats = metrics.summary(elapsed);
                let error = result.as_ref().err().map(|e| {
                    e.to_string()
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(120)
                        .collect::<String>()
                });
                // Invalid model output is a measured task failure, not an outage.
                failures[k] = if error.as_deref().is_some_and(|text| text != "invalid JSON") {
                    failures[k] + 1
                } else {
                    0
                };
                let row = json!({"adapter":adapter,"round":round+1,"case":case,"model":model,"ok":matches!(result,Ok(true)),"error":error,"metrics":stats});
                println!("BENCH {row}");
                rows.push(row);
                save(
                    &home().join(if model == MODELS[1] {
                        "paired-files.json"
                    } else {
                        "paired-local.json"
                    }),
                    &serde_json::to_vec_pretty(&rows)?,
                )?;
            }
        }
    }
    for (case, ..) in cases {
        for adapter in ["direct", "harness"] {
            let samples: Vec<_> = rows
                .iter()
                .filter(|r| r["case"] == case && r["adapter"] == adapter)
                .collect();
            let mut ok_ms: Vec<_> = samples
                .iter()
                .filter(|r| r["ok"] == true)
                .filter_map(|r| r["metrics"]["ms"].as_u64())
                .collect();
            ok_ms.sort_unstable();
            let n = ok_ms.len();
            let median = if n == 0 {
                None
            } else {
                Some((ok_ms[(n - 1) / 2] + ok_ms[n / 2]) as f64 / 2.0)
            };
            let sum = |key: &str| {
                samples
                    .iter()
                    .filter_map(|r| r["metrics"][key].as_u64())
                    .sum::<u64>()
            };
            let calls = samples
                .iter()
                .filter_map(|r| r["metrics"]["calls"].as_array())
                .map(Vec::len)
                .sum::<usize>();
            let report = json!({"case":case,"adapter":adapter,"attempts":samples.len(),"success":n,"errors":samples.iter().filter(|r|r["error"].is_string()).count(),"median_success_ms":median,"max_success_ms":ok_ms.last(),"calls":calls,"captured":sum("captured"),"sent":sum("sent"),"known":sum("known"),"tokens":(sum("known")>0).then(||sum("tokens"))});
            println!("SUMMARY {report}");
        }
    }
    ensure!(
        rows.len() == 50 && failures.into_iter().all(|n| n < 3),
        "Provider unavailable, incomplete comparison"
    );
    Ok(())
}
