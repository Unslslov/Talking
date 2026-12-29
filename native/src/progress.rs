//! A repeated proposal is a reason to look again, never a probe by clicking.
use super::*;

// UIA recycles numeric handles. Never count a fresh id as evidence of a change.
#[derive(Default)]
pub struct Audit {
    previous: Option<V>,
    pub missing: Option<String>,
}
impl Audit {
    pub fn record(&mut self, mode: &str, actions: &[V], state: &mut V) {
        let controls = state["controls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_array)
            .map(|r| &r[1.min(r.len())..])
            .collect::<Vec<_>>();
        let label = if mode == "chrome" { 0 } else { 1 };
        let count = |rows: &V, name: &str| {
            rows.as_array()
                .into_iter()
                .flatten()
                .filter(|row| row[label] == name)
                .count()
        };
        let now = json!({"mode":mode,"url":state["url"],"title":state["title"],"tab":state["tabId"],"rows":controls,"media":state["media"],"text":state["text"],"windows":state["windows"]});
        let Some(old) = self.previous.replace(now.clone()) else {
            return;
        };
        if let Some(name) = &self.missing {
            if old["mode"] == mode && count(&now["rows"], name) == 1 {
                self.missing = None;
            }
        }
        let expected = actions
            .last()
            .map(|a| s(a, "expect").trim())
            .unwrap_or_default();
        if !expected.is_empty() {
            self.missing = Some(expected.into());
        }
        let result = if state["error"].is_string()
            || state["terminal"]["code"].as_i64().is_some_and(|n| n != 0)
        {
            "error"
        } else if !expected.is_empty() {
            if count(&old["rows"], expected) == 0 && count(&now["rows"], expected) == 1 {
                self.missing = None;
                "verified"
            } else {
                "unconfirmed"
            }
        } else if actions.len() == 1
            && actions[0]["action"] == "fill"
            && (matches!(mode, "computer" | "window") && state["completed_steps"] == 1
                || mode == "chrome" && state["valueVerified"] == true)
        {
            "verified"
        } else if state["terminal"].is_object()
            || state["files"].is_object()
            || state["note"]["installed"].is_boolean()
            || now != old
        {
            "observed"
        } else {
            "unconfirmed"
        };
        state["verification"] = json!({"outcome":result,"actions":actions.iter().map(|a|s(a,"action")).collect::<Vec<_>>(),"waiting_for":self.missing});
    }
}
pub const STUCK: &str = "Интерфейс не изменился. Остановился, чтобы не повторять действие.";
pub const SENT: &str =
    "Не могу подтвердить результат отправки. Проверь его вручную, повторять не буду.";

#[derive(Debug)]
pub struct Halt(pub String);
impl std::fmt::Display for Halt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Halt {}

#[derive(Default)]
pub struct Progress {
    pub waiting: bool,
    pub once: bool,
    recent: VecDeque<V>,
    checked: Vec<V>,
    // A clarification can replace the plan but cannot undo a submission.
    submitted: Vec<V>,
}

impl Progress {
    pub fn revised(&mut self) {
        self.waiting = false;
        self.recent.clear();
        self.checked.clear();
    }

    /// False means discard the rest of this plan and inspect after a delay.
    pub fn allow(
        &mut self,
        mode: &str,
        state: &V,
        a: &V,
        window: Option<(isize, u32)>,
    ) -> Result<bool> {
        self.once = false;
        let op = s(a, "action");
        if !matches!(
            op,
            "click"
                | "fill"
                | "enter"
                | "right"
                | "hover"
                | "point"
                | "double"
                | "key"
                | "inspect"
                | "screenshot"
                | "open"
                | "go"
                | "find"
                | "launch"
                | "type"
        ) {
            return Ok(true);
        }
        // Arrow and Tab sequences navigate even if no control is added or removed.
        if op == "key"
            && matches!(
                s(a, "text").to_lowercase().as_str(),
                "tab" | "shift+tab" | "down" | "up" | "left" | "right"
            )
        {
            return Ok(true);
        }
        let row = policy::row(state, a);
        let target = json!([
            mode,
            if mode == "chrome" { None } else { window },
            state["tabId"],
            state["url"],
            state["title"]
        ]);
        let key = s(a, "text").trim().to_lowercase();
        let submit = op == "click"
            && state["submit"]
                .as_array()
                .is_some_and(|ids| ids.contains(&a["id"]))
            || op == "enter"
            || op == "key" && key == "ctrl+enter"
            || matches!(op, "click" | "point" | "double" | "key")
                && policy::detect(mode, a, state)
                    .iter()
                    .any(|e| matches!(*e, "send" | "pay"));
        self.once = submit;
        if submit {
            let destination = if state["tabId"].is_number() || window.is_some() {
                json!([
                    mode,
                    if mode == "chrome" { None } else { window },
                    state["tabId"],
                    state["url"]
                ])
            } else {
                target.clone()
            };
            ensure!(!self.submitted.contains(&destination), Halt(SENT.into()));
            self.submitted.push(destination);
        }
        // Strip transient UIA IDs, cursor positions, frames, status and timing.
        let controls = state["controls"].as_array().into_iter().flatten();
        let mut shape = vec![];
        let mut at = None;
        for control in controls {
            let Some(fields) = control.as_array() else {
                continue;
            };
            if fields.len() < 2
                || fields
                    .get(3)
                    .is_some_and(|ops| ops.as_array().is_some_and(Vec::is_empty))
            {
                continue;
            }
            if row == Some(control) {
                at = Some(shape.len())
            }
            shape.push(&fields[1..]);
        }
        let arg = match op {
            "click" | "right" | "hover" | "inspect" | "screenshot" => V::Null,
            "point" | "double" => json!([a["x"], a["y"], a["text"]]),
            _ => a["text"].clone(),
        };
        let signature = json!([target, op, at, arg, shape, state["media"]["playing"]]);
        if self.recent.contains(&signature) {
            ensure!(!self.checked.contains(&signature), Halt(STUCK.into()));
            self.waiting = true;
            self.checked.push(signature);
            return Ok(false);
        }
        if self.recent.len() == 8 {
            let expired = self.recent.pop_front().unwrap();
            self.checked.retain(|v| v != &expired);
        }
        self.recent.push_back(signature);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn click(p: &mut Progress, id: u32, open: bool) -> Result<bool> {
        let mut view =
            json!({"controls":[[id,"Button","Menu",["click"]],[92,"Text",id,[]]],"cursor":id});
        if open {
            view["controls"].as_array_mut().unwrap().push(json!([
                93,
                "MenuItem",
                "Save",
                ["click"]
            ]))
        }
        p.allow(
            "window",
            &view,
            &json!({"action":"click","id":id}),
            Some((3, 4)),
        )
    }
    #[test]
    fn checks_new_labels_not_ids() {
        let mut audit = Audit::default();
        for (i, name, want) in [
            (1, "Open", ""),
            (2, "Open", "unconfirmed"),
            (3, "Saved", "verified"),
        ] {
            let mut state = json!({"controls":[[i,"Button",name]]});
            audit.record(
                "window",
                &[json!({"action":"click","expect":"Saved"})],
                &mut state,
            );
            assert_eq!(s(&state["verification"], "outcome"), want);
        }
        assert!(audit.missing.is_none());
    }
    #[test]
    fn unchanged_success_is_not_replayed() {
        let mut p = Progress::default();
        assert!(click(&mut p, 1, false).unwrap());
        assert!(!click(&mut p, 2, false).unwrap());
        assert_eq!(click(&mut p, 3, false).unwrap_err().to_string(), STUCK);
        p.revised();
        assert!(click(&mut p, 4, false).unwrap());
    }
    #[test]
    fn slow_menu_changes_after_wait() {
        let mut p = Progress::default();
        assert!(click(&mut p, 1, false).unwrap());
        assert!(!click(&mut p, 2, false).unwrap());
        assert!(click(&mut p, 3, true).unwrap());
    }
    #[test]
    fn unlabelled_form_is_submitted_once() {
        let mut p = Progress::default();
        let mut state =
            json!({"tabId":4,"title":"Start","submit":[1],"controls":[[1,"BUTTON Continue"]]});
        let action = json!({"action":"click","id":1});
        assert!(p.allow("chrome", &state, &action, None).unwrap());
        assert!(p.once);
        state["title"] = json!("Working");
        assert!(p
            .allow("chrome", &state, &action, None)
            .unwrap_err()
            .is::<Halt>());
    }
    #[test]
    fn uncertain_send_survives_correction_and_new_ids() {
        let mut p = Progress::default();
        let page = json!({"tabId":4,"controls":[[1,"BUTTON Submit"]]});
        assert!(p
            .allow("chrome", &page, &json!({"action":"click","id":1}), None)
            .unwrap());
        p.revised();
        let mut next = json!({"tabId":4,"controls":[[7,"BUTTON Submit"]],"error":"timeout"});
        let enter = json!({"action":"enter","id":7});
        assert_eq!(
            p.allow("chrome", &next, &enter, None)
                .unwrap_err()
                .to_string(),
            SENT
        );
        next["tabId"] = json!(5);
        assert!(p.allow("chrome", &next, &enter, None).unwrap());
    }
}
