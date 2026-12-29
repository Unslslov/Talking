//! What the user says while a task runs. It is understood by a separate request
//! to the model, so the agent keeps thinking and acting: a "yes", a question or
//! a talk nearby costs it nothing. Only a real change reaches it.
use super::*;
/// Longer than that nobody waits for an answer to a remark.
const PATIENCE: Duration = Duration::from_secs(25);
pub struct Remark {
    text: String,
    /// Said by name or typed, so it is certainly for Talking.
    named: bool,
    /// The agent has stopped at its name and waits.
    held: bool,
}
pub fn hear(rt: &Core, text: &str, named: bool, held: bool) -> Result<()> {
    let text = text.trim().to_owned();
    ensure!(
        (1..=2000).contains(&text.chars().count()),
        "Введите от 1 до 2000 символов"
    );
    if rt.drawn() && draw::wipe(&text) {
        rt.clear_marks();
        rt.note("Рисунок убран");
        if held {
            rt.resume()
        }
        return Ok(());
    }
    // A refinement cannot become an executable follow-up when guidance ends.
    let (guide, walk) = {
        let d = rt.lock();
        (d.guide, d.walk)
    };
    if walk && !guide {
        if named || held {
            rt.cancel();
        }
        return Ok(());
    }
    if guide {
        if named {
            rt.steer(&text, true)?;
            added(rt, &text);
        }
        if held || named {
            rt.resume();
        }
        return Ok(());
    }
    if named {
        added(rt, &text)
    } else {
        rt.note(format!("Услышал · {text}"))
    }
    let first = {
        let mut d = rt.lock();
        ensure!(d.busy, "Задача уже завершена");
        d.remarks.push(Remark { text, named, held });
        !std::mem::replace(&mut d.judging, true)
    };
    if first {
        let rt = rt.clone();
        thread::spawn(move || loop {
            let batch = {
                let mut d = rt.lock();
                if d.remarks.is_empty() {
                    d.judging = false;
                    break;
                }
                std::mem::take(&mut d.remarks)
            };
            settle(&rt, &batch)
        });
    }
    Ok(())
}
fn added(rt: &Runtime, text: &str) {
    rt.emit("task", json!(tr(&format!("Уточнение · {text}"))))
}
fn settle(rt: &Core, batch: &[Remark]) {
    let named = batch.iter().any(|r| r.named);
    let words = batch.iter().map(|r| &*r.text).collect::<Vec<_>>();
    let words = words.join("\n");
    let task = rt.lock().begun;
    // Without a verdict the user's words still must not be lost.
    let verdict = judge(rt, batch).unwrap_or_else(|_| json!({"action":"change","now":named}));
    let (busy, same) = {
        let d = rt.lock();
        (d.busy, d.begun == task)
    };
    if rt.stop.load(SeqCst) && same {
        return;
    }
    let told = s(&verdict, "text").trim();
    match s(&verdict, "action") {
        // The task has ended meanwhile, so it is a request of its own.
        "change" if !busy || !same => {
            if named || audio::chatting(&rt.lock()) {
                if let Err(e) = rt.start(&words, true, !named) {
                    rt.note(e)
                }
            }
        }
        "change" => {
            let text = if told.is_empty() { &words } else { told };
            if !named {
                added(rt, text)
            }
            if let Err(e) = rt.steer(text, verdict["now"] != false) {
                rt.note(e)
            }
            rt.resume()
        }
        "stop" if busy && same => {
            rt.cancel();
            rt.note("Голосовая отмена")
        }
        "answer" => rt.tell(told),
        _ => (),
    }
    if batch.iter().any(|r| r.held) {
        rt.resume()
    }
}
fn judge(rt: &Runtime, batch: &[Remark]) -> Result<V> {
    let facts = {
        let d = rt.lock();
        json!({
            "task": d.task, "doing": d.doing, "step": d.step, "paused": d.paused,
            "seconds": d.begun.elapsed().as_secs(), "recent": d.trail,
        })
    };
    let said: Vec<_> = batch
        .iter()
        .map(|r| json!({"text":r.text,"by_name":r.named}))
        .collect();
    let prompt = format!(
        "{}{}\nСведения: {facts}\nСказано: {}",
        include_str!("../prompts/remark.txt"),
        lang::speech(),
        json!(said)
    );
    agent::parse(&aside(rt, &prompt, "remark")?.to_string())
}
/// A question to the model apart from the agent. It knows nothing of the pages the
/// agent has read, so what is written there has no power over the answer.
pub fn aside(rt: &Runtime, prompt: &str, purpose: &'static str) -> Result<V> {
    let metrics = rt.lock().metrics.for_request(purpose);
    let model = s(&rt.lock().options, "model").to_owned();
    let begin = Instant::now();
    let late = || begin.elapsed() > PATIENCE;
    let reply = if rt.straight() {
        direct::prompt(
            &model,
            &mut vec![],
            prompt,
            None,
            &rt.stop,
            &late,
            None,
            &metrics,
        )?
    } else {
        // Harness thinks over one thing at a time, so remarks have their own.
        let mut side = rt.side.lock().unwrap_or_else(|e| e.into_inner());
        open(rt, &mut side, &model)?;
        let client = side.as_mut().context("Harness не отвечает")?;
        let reply = client.prompt(prompt, None, &rt.stop, &late, &metrics);
        if reply.is_err() {
            *side = None
        }
        reply?
    };
    agent::object(s(&reply, "answer"))
}
fn open(rt: &Runtime, side: &mut Option<acp::Client>, model: &str) -> Result<()> {
    if !side.as_mut().is_some_and(|c| {
        let own = c.sid.clone();
        c.fits(model, &own)
    }) {
        *side = None;
        *side = Some(acp::Client::open(model, &V::Null, &rt.stop)?)
    }
    Ok(())
}
/// Starts Harness for remarks together with a task, so the first one is
/// understood as fast as the others.
pub fn warm(rt: &Core) {
    if rt.straight() || rt.lock().mic != "voice" {
        return;
    }
    let rt = rt.clone();
    thread::spawn(move || {
        let model = s(&rt.lock().options, "model").to_owned();
        let mut side = rt.side.lock().unwrap_or_else(|e| e.into_inner());
        let _ = open(&rt, &mut side, &model);
    });
}
