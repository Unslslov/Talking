//! What a press will really do. The words on a button tell it only sometimes: an
//! arrow sends a message too, and "Confirm the transfer" is about money. So a
//! press that the words say nothing about is looked at by a separate request to
//! the model. Its answer can only add a question to the user, never remove one.
use super::*;
use std::collections::HashMap;
const KINDS: [&str; 4] = ["send", "pay", "delete", "access"];
/// Answers about buttons with a name of their own: the place, the step and the
/// name. They live until Talking is closed.
static KNOWN: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);
const NOTHING: &str = "nothing";
/// Whether something that could be sent has been entered lately.
fn typed<'a>(steps: impl Iterator<Item = &'a V>) -> bool {
    steps.into_iter().any(|a| {
        matches!(s(a, "action"), "type" | "fill")
            || s(a, "action") == "key" && s(a, "text").eq_ignore_ascii_case("ctrl+v")
    })
}
/// The rows around the element, or the beginning of the window without one.
fn near(state: &V, a: &V) -> Vec<V> {
    let rows = state["controls"].as_array().map_or(&[][..], |v| v);
    let at = policy::row(state, a).and_then(|r| rows.iter().position(|v| v == r));
    let from = at.unwrap_or(0).saturating_sub(12);
    rows.iter().skip(from).take(25).cloned().collect()
}
fn clip(v: impl std::fmt::Display, most: usize) -> String {
    v.to_string().chars().take(most).collect()
}
/// The answer for every step in order. An incomplete one is not an answer.
fn verdict(v: &V, count: usize) -> Option<Vec<&'static str>> {
    let all = v["steps"].as_array()?;
    (0..count)
        .map(|i| {
            let row = all.iter().find(|r| r["id"] == i)?;
            let does = row["does"].as_str()?;
            KINDS.into_iter().chain([NOTHING]).find(|k| *k == does)
        })
        .collect()
}
fn ask(
    rt: &Runtime,
    place: &str,
    state: &V,
    recent: &[&V],
    steps: &[V],
) -> Result<Vec<&'static str>> {
    let facts = json!({
        "place": place, "title": state["title"], "url": clip(s(state, "url"), 300),
        "message": state["status"], "recent": clip(json!(recent), 2500),
    });
    let prompt = format!(
        "{}{facts}\nШаги: {}",
        include_str!("../prompts/risk.txt"),
        json!(steps)
    );
    for _ in 0..2 {
        let answer = remarks::aside(rt, &prompt, "risk");
        check(&rt.stop)?;
        if let Some(v) = answer.ok().and_then(|v| verdict(&v, steps.len())) {
            return Ok(v);
        }
    }
    // Nothing is pressed blindly: the user decides what to do next.
    bail!("Не удалось проверить, что сделает этот шаг")
}
/// Finds out what the steps do and writes it to their effects, where the usual
/// rules see it.
pub fn vet(
    rt: &Runtime,
    mode: &str,
    state: &V,
    pc: Option<&pc::Computer>,
    past: &[&V],
    acts: &mut [V],
) -> Result<()> {
    let options = rt.lock().options.clone();
    let program = pc.and_then(|p| p.place());
    let here = trust::here(mode, state, program.clone());
    let trust = here.as_deref().map(trust::of).unwrap_or_default();
    let place = match mode {
        "chrome" => lessons::site(s(state, "url")),
        _ => program,
    }
    .unwrap_or_default();
    let mut found: Vec<Option<&str>> = vec![None; acts.len()];
    let (mut open, mut steps) = (vec![], vec![]);
    for i in 0..acts.len() {
        // It will be refused anyway.
        if pc.is_some_and(|p| p.barred(&acts[i]).is_err()) {
            continue;
        }
        if let Some(p) = pc.filter(|_| pc::pointing(s(&acts[i], "action"))) {
            if let Some(name) = p.under(&acts[i]) {
                acts[i]["under"] = json!(name)
            }
        }
        let a = &acts[i];
        if !policy::unclear(&options, trust, mode, a, state) || pc.is_some_and(|p| p.passive(a)) {
            continue;
        }
        let name = policy::name(mode, a, state);
        // A press on a picture without a name: a game or a player has many, and
        // there is nothing to send before something has been typed.
        if name.is_empty() && mode != "chrome" && !typed(past.iter().copied().chain(&acts[..i])) {
            continue;
        }
        let key = policy::telling(mode, &name).then(|| {
            let press = s(a, "action") == "enter" || s(a, "action") == "key";
            format!("{place}\n{press}\n{name}")
        });
        let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = (key.as_ref()).and_then(|k| known.as_ref()?.get(k).copied()) {
            found[i] = Some(v);
            continue;
        }
        steps.push(json!({
            "id": steps.len(), "step": {"action":a["action"],"text":clip(s(a, "text"), 300)},
            "element": policy::row(state, a).cloned().unwrap_or_else(|| a["under"].clone()),
            "around": clip(json!(near(state, a)), 2500),
        }));
        open.push((i, key))
    }
    if !steps.is_empty() {
        let recent: Vec<&V> = past.iter().copied().chain(acts.iter()).collect();
        let answers = ask(rt, &place, state, &recent, &steps)?;
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        let known = known.get_or_insert_default();
        if known.len() > 3000 {
            known.clear()
        }
        for ((i, key), does) in open.into_iter().zip(answers) {
            found[i] = Some(does);
            if let Some(key) = key {
                known.insert(key, does);
            }
        }
    }
    for (a, does) in acts.iter_mut().zip(found) {
        let Some(does) = does.filter(|d| *d != NOTHING) else {
            continue;
        };
        match a["effects"].as_array_mut() {
            Some(list) => list.push(json!(does)),
            None => a["effects"] = json!([does]),
        }
        policy::allowed(&options, mode, a, state)?
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers() {
        let v = json!({"steps":[{"id":1,"does":"nothing"},{"id":0,"does":"send"}]});
        assert_eq!(verdict(&v, 2), Some(vec!["send", "nothing"]));
        // A missing step, an unknown word or another form is not a permission.
        assert_eq!(verdict(&v, 3), None);
        for v in [
            json!({}),
            json!({"steps":[{"id":0}]}),
            json!({"steps":[{"id":0,"does":"safe"}]}),
            json!({"steps":{"id":0,"does":"nothing"}}),
        ] {
            assert_eq!(verdict(&v, 1), None, "{v}")
        }
        let raw = "```json\n{\"steps\":[{\"id\":0,\"does\":\"pay\"}]}\n```";
        assert_eq!(verdict(&agent::object(raw).unwrap(), 1), Some(vec!["pay"]));
    }
    #[test]
    fn something_to_send() {
        let step = |op: &str, text: &str| json!({"action":op,"text":text});
        assert!(!typed([step("point", ""), step("key", "enter")].iter()));
        assert!(typed([step("type", "привет"), step("point", "")].iter()));
        assert!(typed([step("key", "Ctrl+V")].iter()));
    }
    #[test]
    fn surroundings() {
        let rows: Vec<_> = (0..90).map(|i| json!([i + 500, "BUTTON"])).collect();
        let state = json!({"controls":rows});
        let some = near(&state, &json!({"id":540}));
        assert_eq!(
            (some.len(), &some[0][0], &some[12][0]),
            (25, &json!(528), &json!(540))
        );
        assert_eq!(near(&state, &json!({"action":"point"}))[0][0], 500);
        assert!(near(&V::Null, &V::Null).is_empty());
    }
}
