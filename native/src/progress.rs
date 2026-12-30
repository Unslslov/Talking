//! A repeated proposal is a reason to look again, never a probe by clicking.
use super::*;

// UIA recycles numeric handles. Never count a fresh id as evidence of a change.
#[derive(Default)]
pub struct Audit {
    previous: Option<V>,
    pub missing: Option<String>,
}
// An adapter can attest only its own postcondition. A random UI change is
// insufficient for an arbitrary click, external delivery or a successful save.
fn exit_code<'a>(mode: &str, state: &'a V) -> &'a V {
    if mode == "ubuntu" {
        &state["code"]
    } else {
        &state["terminal"]["code"]
    }
}

fn criterion(mode: &str, a: &V, state: &V, completed: bool) -> Option<&'static str> {
    let op = s(a, "action");
    let chrome = mode == "chrome";
    let windows = matches!(mode, "computer" | "window");
    let hit = state["targetVerified"] == true;
    match op {
        "type" if windows && hit => Some("typed_text_readback"),
        "fill" if completed && (chrome || windows) => Some("field_readback"),
        "reveal" if state["files"]["selectionVerified"] == true => Some("explorer_path"),
        "show" if windows && hit => Some("active_overlay"),
        "pointer" if windows && hit => Some("active_pointer"),
        "type" if mode == "ubuntu" && state["insertedTextVisible"] == true => Some("new_ocr_text"),
        "key"
            if mode == "ubuntu"
                && state["resultChanged"] == true
                && s(a, "text").eq_ignore_ascii_case("ctrl+s") =>
        {
            Some("result_file_changed")
        }
        "launch" if mode == "ubuntu" && state["processAlive"] == true => Some("process_alive"),
        "inspect" if state["controls"].is_array() || state["windows"].is_array() => {
            Some("snapshot")
        }
        "click" if windows && hit => Some("control_state"),
        "click" if chrome && hit => Some("dom_control_state"),
        "right" if windows && hit => Some("new_popup_menu"),
        "point" if windows && hit => Some("caret_position"),
        "double" if windows && hit => Some("selection_at_point"),
        "key" if windows && hit => Some("select_all_range"),
        "drag" if windows && hit => Some("selection_range"),
        "launch" if windows && hit => Some("new_window_matching_executable"),
        "select" if windows && hit => Some("window_binding"),
        "focus" if windows && hit => Some("foreground_window"),
        "hover" if windows && hit => Some("pointer_position"),
        "scroll" if (chrome || windows) && hit => Some("scroll_direction"),
        "open" | "go" if chrome && hit => Some("exact_url"),
        "tab" if chrome && a["id"].is_u64() && state["tabId"] == a["id"] => Some("tab_identity"),
        "active" if chrome && state["in_front"] == true && state["tabId"].is_u64() => {
            Some("active_tab")
        }
        "find" if chrome && state["found"].is_array() => Some("tab_search"),
        "images" if chrome && state["images"].is_array() => Some("image_list"),
        "search" if windows && state["apps"].is_array() => Some("app_search"),
        "screenshot" if state["freshFrame"] == true => Some("fresh_frame"),
        "files" if state["files"]["items"].is_array() || state["files"]["found"].is_array() => {
            Some("file_search")
        }
        "terminal" if exit_code(mode, state) == 0 => Some("exit_code_zero"),
        "switch" if mode == s(a, "text") => Some("active_mode"),
        "cursor" if state["note"]["applied"] == true => Some("cursor_applied"),
        _ => None,
    }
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
        let label = if matches!(mode, "chrome" | "ubuntu") {
            0
        } else {
            1
        };
        let count = |rows: &V, name: &str| {
            rows.as_array()
                .into_iter()
                .flatten()
                .filter(|row| row[label] == name)
                .count()
        };
        let now = json!({"mode":mode,"url":state["url"],"title":state["title"],"tab":state["tabId"],"rows":controls,"media":state["media"],"text":state["text"],"windows":state["windows"]});
        let previous = self.previous.replace(now.clone());
        let old = previous.as_ref().unwrap_or(&now);
        if previous.is_none() && actions.is_empty() {
            return;
        }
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
        let completed = state["completed_steps"].as_u64().unwrap_or_default() as usize;
        let interrupted = state["completed_steps"].is_number() && completed < actions.len();
        let error =
            state["error"].is_string() || exit_code(mode, state).as_i64().is_some_and(|n| n != 0);
        let evidence = if error || interrupted {
            None
        } else if !expected.is_empty() {
            if old["mode"] == mode
                && count(&old["rows"], expected) == 0
                && count(&now["rows"], expected) == 1
            {
                self.missing = None;
                Some("new_label")
            } else {
                None
            }
        } else {
            actions
                .last()
                .and_then(|a| criterion(mode, a, state, completed == actions.len()))
        };
        let result = if error {
            "error"
        } else if interrupted {
            "unconfirmed"
        } else if evidence.is_some() {
            "verified"
        } else if !expected.is_empty()
            || state["targetVerified"] == false
            || state["files"]["selectionVerified"] == false
        {
            "unconfirmed"
        } else if &now != old || state["files"].is_object() || state["terminal"].is_object() {
            "observed"
        } else {
            "unconfirmed"
        };
        let steps = actions
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let outcome = if i < completed
                    && a["action"] == "fill"
                    && matches!(mode, "chrome" | "window" | "computer")
                {
                    "verified"
                } else if interrupted && (i > completed || (i == completed && !error)) {
                    "skipped"
                } else if interrupted && i == completed && error {
                    "error"
                } else if i + 1 == actions.len() {
                    result
                } else {
                    "unconfirmed"
                };
                let proof = if outcome != "verified" {
                    None
                } else if a["action"] == "fill" {
                    Some("field_readback")
                } else {
                    evidence
                };
                json!({"action":a["action"],"outcome":outcome,"evidence":proof})
            })
            .collect::<Vec<_>>();
        state["verification"] = json!({"outcome":result,"steps":steps,"waiting_for":self.missing});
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
    pending: Vec<(usize, V)>,
    uncertain: Vec<V>,
    pending_paste: bool,
}

impl Progress {
    // Keep write identities across unrelated UI changes and corrections.
    // These are task-local and never serialized to the journal.
    pub fn observed(&mut self, state: &V) {
        if std::mem::take(&mut self.pending_paste) && state["pasteSaved"] == true {
            self.uncertain.pop();
        }
        for (i, key) in self.pending.drain(..) {
            let step = &state["verification"]["steps"][i];
            if !matches!(s(step, "outcome"), "verified" | "skipped") {
                self.pending_paste = key[0] == "ubuntu" && step["action"] == "type";
                self.uncertain.push(key);
            }
        }
    }
    pub fn needs_review(&self) -> bool {
        !self.uncertain.is_empty()
    }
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
                | "drag"
                | "terminal"
                | "reveal"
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
            "click" | "hover" | "inspect" | "screenshot" => V::Null,
            "drag" => json!([a["x"], a["y"], a["x2"], a["y2"]]),
            "point" | "double" | "right" => json!([a["x"], a["y"], a["text"]]),
            _ => a["text"].clone(),
        };
        let write = matches!(
            op,
            "fill"
                | "type"
                | "drag"
                | "point"
                | "right"
                | "double"
                | "terminal"
                | "click"
                | "launch"
                | "key"
                | "enter"
                | "reveal"
        );
        let stable_row = row.and_then(V::as_array).and_then(|r| r.get(1..));
        let identity = json!([
            mode,
            if mode == "chrome" { None } else { window },
            state["tabId"],
            state["url"],
            op,
            stable_row,
            arg
        ]);
        if write && self.uncertain.contains(&identity) {
            ensure!(
                !self.checked.contains(&identity),
                Halt(tr("Результат действия не подтверждён. Повтор остановлен."))
            );
            self.checked.push(identity);
            self.waiting = true;
            return Ok(false);
        }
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
        if write {
            self.pending.push((self.pending.len(), identity));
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
    fn saved_paste_only_confirms_the_immediately_previous_step() -> Result<()> {
        for gap in [false, true] {
            let mut p = Progress::default();
            p.allow(
                "ubuntu",
                &json!({}),
                &json!({"action":"type","text":"draft"}),
                None,
            )?;
            p.observed(&json!({"verification":{"steps":[{"action":"type","outcome":"observed"}]}}));
            assert!(p.needs_review());
            if gap {
                p.observed(&json!({}));
            }
            p.observed(&json!({"pasteSaved":true}));
            assert_eq!(p.needs_review(), gap);
        }
        Ok(())
    }
    #[test]
    fn ubuntu_checks_real_exit_code_and_ocr_label() {
        let mut audit = Audit::default();
        for (code, want) in [(0, "verified"), (4, "error")] {
            let mut view = json!({"code":code,"controls":[[1,"Menu",30,45]]});
            audit.record("ubuntu", &[json!({"action":"terminal"})], &mut view);
            assert_eq!(view["verification"]["outcome"], want);
        }
        let mut v = json!({"controls":[[3,"Saved",30,50]]});
        audit.record(
            "ubuntu",
            &[json!({"action":"key","expect":"Saved"})],
            &mut v,
        );
        assert_eq!(v["verification"]["steps"][0]["evidence"], "new_label");
    }
    #[test]
    fn evidence_is_scoped_to_the_action_and_adapter() {
        let mut audit = Audit::default();
        audit.record("chrome", &[], &mut json!({}));
        for (op, mut state, want) in [
            ("scroll", json!({"targetVerified":true}), "verified"),
            ("click", json!({"targetVerified":true}), "verified"),
            (
                "right",
                json!({"targetVerified":true,"title":"new"}),
                "observed",
            ),
            (
                "scroll",
                json!({"targetVerified":false,"title":"clock"}),
                "unconfirmed",
            ),
            ("tab", json!({"tabId":42}), "verified"),
            ("click", json!({"title":"counter"}), "observed"),
            ("files", json!({"files":{"items":[]}}), "verified"),
            ("terminal", json!({"terminal":{"code":0}}), "verified"),
            ("terminal", json!({"terminal":{"code":2}}), "error"),
            (
                "open",
                json!({"targetVerified":true,"error":"blocked"}),
                "error",
            ),
            ("fill", json!({"completed_steps":0}), "unconfirmed"),
        ] {
            audit.record("chrome", &[json!({"action":op,"id":42})], &mut state);
            assert_eq!(state["verification"]["outcome"], want, "{op}");
        }
    }
    #[test]
    fn distinguishes_partial_series() {
        let mut audit = Audit::default();
        audit.record("chrome", &[], &mut json!({}));
        let mut state = json!({"completed_steps":1,"error":"Field changed"});
        let actions = [
            json!({"action":"fill"}),
            json!({"action":"fill"}),
            json!({"action":"click"}),
        ];
        audit.record("chrome", &actions, &mut state);
        let steps = &state["verification"]["steps"];
        assert_eq!(steps[0]["outcome"], "verified");
        assert_eq!(steps[1]["outcome"], "error");
        assert_eq!(steps[2]["outcome"], "skipped");
    }
    #[test]
    fn checks_new_labels_not_ids() {
        let mut audit = Audit::default();
        for (i, name, want) in [
            (1, "Open", "unconfirmed"),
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
    fn context_click_requires_a_new_menu_and_blocks_uncertain_retries() -> Result<()> {
        let a = json!({"action":"right","x":10,"y":50});
        let mut p = Progress::default();
        assert!(p.allow("window", &json!({}), &a, Some((4, 5)))?);
        p.observed(&json!({"verification":{"steps":[{"outcome":"observed"}]}}));
        p.revised();
        assert!(!p.allow("window", &json!({"title":"updated"}), &a, Some((4, 5)))?);
        assert_eq!(
            criterion("window", &a, &json!({"targetVerified":true}), true),
            Some("new_popup_menu")
        );
        assert_eq!(
            criterion("window", &a, &json!({"title":"updated"}), true),
            None
        );
        Ok(())
    }
    #[test]
    fn uncertain_write_cannot_be_replayed_after_a_title_change() -> Result<()> {
        let mut p = Progress::default();
        let a = json!({"action":"type","text":"do once"});
        assert!(p.allow("window", &json!({"title":"a"}), &a, Some((4, 5)))?);
        p.observed(&json!({"verification":{"steps":[{"outcome":"unconfirmed"}]}}));
        p.revised();
        let next = json!({"title":"changed"});
        assert!(!p.allow("window", &next, &a, Some((4, 5)))?);
        assert!(p
            .allow("window", &next, &a, Some((4, 5)))
            .unwrap_err()
            .is::<Halt>());
        assert!(p.allow("window", &next, &a, Some((6, 7)))?);
        Ok(())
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
