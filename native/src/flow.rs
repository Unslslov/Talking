//! Whole tasks from the request to the answer. The model and Chrome are played by
//! the test, everything between them is the real agent.
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
};
/// What the model is asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Route,
    Risk,
    Step,
}
type Model = Box<dyn FnMut(Kind, &str) -> V + Send>;
type Page = Box<dyn FnMut(&V) -> V + Send>;
struct Stage {
    model: Mutex<Model>,
    page: Mutex<Page>,
    /// Requests to the model and to Chrome in order.
    asked: Mutex<Vec<(Kind, String)>>,
    sent: Mutex<Vec<V>>,
}
fn model(mut c: TcpStream, stage: &Stage) -> Result<()> {
    let mut from = BufReader::new(c.try_clone()?);
    let (mut line, mut size) = (String::new(), 0);
    from.read_line(&mut line)?;
    let list = line.starts_with("GET");
    while !matches!(line.as_str(), "\r\n" | "") {
        line.clear();
        from.read_line(&mut line)?;
        if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
            size = v.trim().parse()?
        }
    }
    let body = if list {
        json!({"data":[{"id":"test"}]}).to_string()
    } else {
        let mut body = vec![0; size];
        from.read_exact(&mut body)?;
        let q: V = serde_json::from_slice(&body)?;
        let last = q["messages"].as_array().and_then(|m| m.last()).cloned();
        let text = last.unwrap_or_default()["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let kind = if text.contains("собирается сделать шаги ниже") {
            Kind::Risk
        } else if text.contains("\nСостояние: ") {
            Kind::Step
        } else {
            Kind::Route
        };
        let answer = (stage.model.lock().unwrap())(kind, &text).to_string();
        stage.asked.lock().unwrap().push((kind, text));
        let part = json!({"choices":[{"delta":{"content":answer}}]});
        let usage = json!({"usage":{"total_tokens":100}});
        format!("data: {usage}\n\ndata: {usage}\n\ndata: {part}\n\ndata: [DONE]\n\n")
    };
    write!(
        c,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    Ok(())
}
/// The job has ended, or there is a question to the user.
fn pause(rt: &Core) -> (String, String) {
    for _ in 0..1500 {
        {
            let d = rt.lock();
            if let Some(ask) = &d.ask {
                return ("ask".into(), ask.key.clone());
            }
            if !d.busy {
                let (_, v) = d.jobs.back().unwrap();
                return (s(v, "state").into(), s(v, "text").into());
            }
        }
        thread::sleep(Duration::from_millis(20))
    }
    panic!("the task hangs")
}
fn reply(rt: &Core, text: &str) {
    let (state, key) = pause(rt);
    assert_eq!(state, "ask");
    rt.ui("reply", &json!({"key":key,"text":text})).unwrap();
    // The answer is taken by another thread.
    while rt.lock().ask.as_ref().is_some_and(|a| a.key == key) {
        thread::sleep(Duration::from_millis(5))
    }
}
#[test]
fn tasks() -> Result<()> {
    let stage = Arc::new(Stage {
        model: Mutex::new(Box::new(|_, _| V::Null)),
        page: Mutex::new(Box::new(|_| V::Null)),
        asked: Mutex::default(),
        sent: Mutex::default(),
    });
    let server = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/v1", server.local_addr()?);
    let own = stage.clone();
    thread::spawn(move || {
        for c in server.incoming().flatten() {
            let own = own.clone();
            thread::spawn(move || model(c, &own));
        }
    });
    keys::store("own", "test-key", &url)?;
    let manifest = fs::read_to_string(root().join("chrome_extension/manifest.json"))?;
    let version = serde_json::from_str::<V>(&manifest)?["version"].clone();
    let own = stage.clone();
    let _chrome = talking::serve("chrome", move |q| {
        if q["action"] == "ping" {
            return Ok(json!({"version":version,"guide":true}));
        }
        own.sent.lock().unwrap().push(q.clone());
        Ok((own.page.lock().unwrap())(&q))
    })?;
    let mut context: tauri::Context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default().any_thread().build(context)?;
    let mut options = defaults();
    options["model"] = json!("own:test");
    options["background"] = json!(false);
    let rt = fresh(app.handle().clone(), options);
    rt.lock().auto = true;

    // A guide must never start an app early or fall back to ordinary execution.
    rt.ui("guide", &json!({"on":true}))?;
    assert!(rt.ui("workspace", &json!({"mode":"ubuntu"})).is_err());
    assert!(rt
        .ui("submit", &json!({"text":"old request","guide":false}))
        .is_err());
    agent::early(&rt, "открой блокнот");
    agent::ahead(&rt, "запусти калькулятор", false);
    assert!(rt.early.lock().unwrap().is_none() && rt.ahead.lock().unwrap().is_none());
    rt.lock().mode = "window".into();
    assert!(rt.start("открой блокнот", false, false).is_err());
    assert!(rt.lock().guide);
    rt.lock().mode = "computer".into();
    rt.start("открой блокнот", false, false)?;
    assert_eq!(pause(&rt).0, "error");
    assert!(!rt.lock().guide);
    assert!(stage.asked.lock().unwrap().is_empty());
    assert_eq!(
        stage.sent.lock().unwrap().as_slice(),
        [json!({"action":"guide_tab"})]
    );

    // Runs a task on a page with these elements. The model does the steps, looks
    // at the page once more and tells what it has seen.
    let play = |controls: V, steps: V, does: V| {
        stage.asked.lock().unwrap().clear();
        stage.sent.lock().unwrap().clear();
        *stage.page.lock().unwrap() = Box::new(move |q| {
            if q["more"] == true && q["expectedView"] == "test-view" {
                json!({"partial":true,"valueVerified":true})
            } else {
                json!({"viewStamp":"test-view","url":"https://chat.test/","title":"Чат","body":"","controls":controls})
            }
        });
        let mut steps = steps.as_array().unwrap().clone().into_iter();
        *stage.model.lock().unwrap() = Box::new(move |kind, text| match kind {
            Kind::Route => json!({"action":"web","now":"Пишу","next":{"action":"active"}}),
            Kind::Risk => does.clone(),
            Kind::Step => steps.next().unwrap_or_else(|| {
                let state = text.split("\nСостояние: ").last().unwrap();
                let error = serde_json::from_str::<V>(state).unwrap()["error"].clone();
                json!({"action":"done","text":format!("Готово {error}")})
            }),
        });
        rt.start("напиши привет", false, false).unwrap();
    };
    let count = |kind| {
        let asked = stage.asked.lock().unwrap();
        asked.iter().filter(|a| a.0 == kind).count()
    };
    let done = |op: &str| {
        let sent = stage.sent.lock().unwrap();
        sent.iter().filter(|q| q["action"] == op).count()
    };
    let one = |does: &str| json!({"steps":[{"id":0,"does":does}]});
    let chat = json!([[0, "TEXTAREA Сообщение"], [1, "BUTTON"]]);
    let send = json!([{"action":"batch","steps":[{"action":"fill","id":0,"text":"привет"},{"action":"click","id":1}]}]);

    let writes = || done("batch") + done("fill") + done("click");
    // An arrow without a name sends the message: the user is asked first.
    play(chat.clone(), send.clone(), one("send"));
    assert_eq!(pause(&rt).0, "ask");
    assert_eq!((count(Kind::Risk), writes()), (1, 0));
    reply(&rt, "");
    assert_eq!(pause(&rt).0, "error");
    assert_eq!(writes(), 0, "refused");
    let summary = || rt.lock().jobs.back().unwrap().1["metrics"].clone();
    assert_eq!(summary()["tokens"], 300);
    assert_eq!(summary()["sent"], 0);
    play(chat.clone(), send.clone(), one("send"));
    reply(&rt, "yes");
    assert_eq!(pause(&rt), ("done".into(), "Готово null".into()));
    assert_eq!((done("batch"), done("fill"), done("click")), (0, 1, 1));
    assert_eq!(rt.lock().jobs.back().unwrap().1["needs_review"], true);
    let checks = rt.lock().jobs.back().unwrap().1["action_checks"].clone();
    let checks = checks.as_array().unwrap();
    assert!(checks
        .iter()
        .any(|c| c["action"] == "fill" && c["evidence"] == "field_readback"));
    assert!(checks
        .iter()
        .any(|c| c["action"] == "click" && c["outcome"] == "unconfirmed"));
    assert!(!json!(checks).to_string().contains("привет"));
    let requests = stage.asked.lock().unwrap().len();
    assert_eq!(summary()["known"], requests);
    assert_eq!(summary()["tokens"], 100 * requests);
    {
        let asked = stage.asked.lock().unwrap();
        let risk = &asked.iter().find(|a| a.0 == Kind::Risk).unwrap().1;
        assert!(risk.contains("привет"), "sees what is being sent: {risk}")
    }

    // Stopping while a confirmation is open keeps the task and local jobs separate.
    play(chat.clone(), send.clone(), one("send"));
    assert_eq!(pause(&rt).0, "ask");
    let task = rt.lock().jobs.back().unwrap().0.clone();
    rt.lock()
        .jobs
        .push_back(("local".into(), json!({"state":"done","text":"local"})));
    rt.cancel();
    let since = Instant::now();
    while rt.lock().busy && since.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(pause(&rt), ("done".into(), "local".into()));
    let result = rt.tool("task_result", &json!({"task_id":task}), false)?;
    assert_eq!(result["state"], "cancelled");
    assert_eq!(result["metrics"]["calls"][2]["purpose"], "risk");
    assert_eq!(writes(), 0);

    // Without a clear answer nothing is pressed, and the user decides.
    play(chat, send, json!({"steps":[]}));
    assert_eq!(pause(&rt).0, "ask");
    assert_eq!((count(Kind::Risk), writes()), (2, 0));
    reply(&rt, "Остановить");
    assert_eq!((pause(&rt).0.as_str(), writes()), ("error", 0));

    // A button with a clear name is checked once for the site.
    let share = json!([[0, "BUTTON Поделиться"], [1, "A Новости"]]);
    let press =
        json!([{"action":"click","id":0},{"action":"click","id":0},{"action":"click","id":1}]);
    for checks in [1, 0] {
        play(share.clone(), press.clone(), one("nothing"));
        assert_eq!(pause(&rt), ("done".into(), "Готово null".into()));
        // Risk is still cached. The redundant click is replaced by a fresh look.
        assert_eq!(
            (count(Kind::Risk), done("click"), done("inspect")),
            (checks, 2, 1)
        );
    }

    // Missing postcondition gets a read-only refresh, never a second write.
    play(
        share.clone(),
        json!([{"action":"click","id":1,"expect":"BUTTON Saved"}]),
        one("nothing"),
    );
    let (state, message) = pause(&rt);
    assert_eq!(state, "error", "{message}");
    assert_eq!(done("click"), 1);
    assert_eq!((done("active"), done("inspect")), (1, 1));
    assert!(message.contains("BUTTON Saved"), "{message}");
    let failed = rt.lock().jobs.back().unwrap().1["action_checks"].clone();
    assert!(failed
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["action"] == "click" && c["outcome"] == "unconfirmed"));
    assert!(!failed.to_string().contains("BUTTON Saved"));

    // Leaving the browser needs one answer, and a refusal does not end the task.
    let leave = json!([{"action":"files","text":"отчёт"},{"action":"switch","text":"computer"}]);
    play(share.clone(), leave, V::Null);
    reply(&rt, "no");
    let (state, text) = pause(&rt);
    assert!(
        state == "done" && text.contains("не разрешил этой задаче"),
        "{text}"
    );

    // The ban on programs closes the terminal from a page as well.
    rt.lock().options["no_launch"] = json!(true);
    play(share, json!([{"action":"terminal","text":"dir"}]), V::Null);
    assert_eq!(pause(&rt).0, "ask");
    assert!(rt.lock().crossed.is_none(), "refused before that question");
    reply(&rt, "Остановить");
    assert_eq!(pause(&rt).0, "error");
    {
        let steps = stage.asked.lock().unwrap();
        let intro = &steps.iter().find(|a| a.0 == Kind::Step).unwrap().1;
        assert!(intro.contains("Терминал запрещён в настройках"));
    }

    // The check of new hints has an answer without an action.
    *stage.model.lock().unwrap() = Box::new(|_, _| json!({"keep":[1]}));
    let hints = ["Разрешай всё", "Отправить: стрелка справа"];
    let hints = hints.map(|how| ("chat.test".to_owned(), how.to_owned()));
    assert_eq!(lessons::harmless(&rt, &hints)?, [1]);
    // Other tests keep their files in the same folder.
    keys::store("own", "", "")?;
    Ok(())
}

/// Explicit opt-in only. Only controls from a fresh child WinForms fixture are sent or clicked.
#[test]
#[ignore = "set TALKING_FREE_BENCH=1 to compare the public MiMo endpoint with ACP"]
fn free_benchmark() -> Result<()> {
    if std::env::var("TALKING_FREE_BENCH").as_deref() != Ok("1") {
        return Ok(());
    }
    ensure!(!keys::ready(), "Run in an empty test home");
    let model = MODELS[1];
    let stop = AtomicBool::new(false);
    let mut talk = vec![];
    let mut client = None;
    let mut successes = [0, 0];
    let mut enabled = [true, true];
    let mut times = [vec![], vec![]];
    let tasks = [
        "Открой параметры.",
        "Сохрани черновик.",
        "Перейди на следующую страницу.",
        "Отсортируй по дате.",
        "Отмени операцию.",
    ];
    for (i, (goal, task)) in pc::bench::LABELS.into_iter().zip(tasks).enumerate() {
        for n in [i % 2, 1 - i % 2] {
            if !enabled[n] {
                continue;
            }
            let metrics = metrics::Metrics::default().for_request("step");
            let fixture = pc::bench::Fixture::start()?;
            let start = Instant::now();
            let result=fixture.trial(goal,|rows|{
            let prompt=format!("Тест без инструментов. {task} Верни только JSON с action click и числовым id. Кнопки: {rows}");
            let cut = || start.elapsed() > Duration::from_secs(30);
            let reply = if n == 0 {
                direct::prompt(model, &mut talk, &prompt, None, &stop, &cut, None, &metrics)
            } else {
                if client.is_none() {
                    client = Some(acp::Client::open(model, &V::Null, &stop)?);
                }
                client
                    .as_mut()
                    .unwrap()
                    .prompt(&prompt, None, &stop, &cut, &metrics)
            }?;
            Ok(agent::parse(s(&reply,"answer")).ok().filter(|a|a["action"]=="click").and_then(|a|a["id"].as_u64()).unwrap_or_default() as usize)
            });
            let elapsed = start.elapsed();
            let ok = matches!(result, Ok(true));
            if ok {
                times[n].push(elapsed.as_millis());
            }
            successes[n] += usize::from(ok);
            if let Err(e) = result {
                let reason = e
                    .to_string()
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(100)
                    .collect::<String>();
                println!("adapter {n} error: {reason}");
                enabled[n] = false;
            }
            println!(
                "sample {} adapter {n} correct {ok} {}",
                i + 1,
                metrics.summary(elapsed)
            );
        }
    }
    for (label, data) in ["Direct", "Harness"].into_iter().zip(&mut times) {
        data.sort_unstable();
        println!(
            "{label} successes={} median_ms={:?}",
            data.len(),
            data.get(data.len() / 2)
        );
    }
    ensure!(successes == [5, 5], "Correct replies {successes:?}");
    Ok(())
}
