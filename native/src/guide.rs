//! Read-only hints and step-by-step guidance with a native overlay. No general action dispatcher,
//! shared model history, streaming step sink, screenshots or lesson writes.
use super::*;
use policy::Guidance;

const CHANGED: &str = "Цель изменилась. Выбери окно или вкладку заново";
const CHROME: &str = "Открой активную вкладку сайта в Chrome и проверь расширение Talking";

fn tab(rt: &Runtime) -> Result<V> {
    // A legacy extension must never receive an unknown action or auto-reload.
    let caps = chrome_step(rt, json!({"action":"ping"})).context(CHROME)?;
    ensure!(
        caps["guide"] == true,
        "Перезагрузи расширение Talking в Chrome для подсказок"
    );
    let v = chrome_step(rt, json!({"action":"guide_tab"})).context(CHROME)?;
    ensure!(
        v["id"].is_u64() && !s(&v, "document").is_empty() && !s(&v, "title").is_empty(),
        CHROME
    );
    Ok(v)
}
pub fn tab_check(info: &V) -> V {
    json!({"action":"guide_tab","tab":info["id"],"document":info["document"]})
}
fn chrome_window(info: &V) -> Result<Target> {
    let name = s(info, "title");
    let mut list = windows()?.into_iter().filter(|w| {
        let h = hwnd(w.h);
        browser(h)
            && title(h).strip_prefix(name).is_some_and(|tail| {
                tail.starts_with(" - ") || tail.starts_with(" – ") || tail.is_empty()
            })
    });
    let target = list
        .next()
        .context("Не удалось сопоставить вкладку с окном Chrome")?;
    ensure!(
        list.next().is_none(),
        "Несколько окон Chrome с таким заголовком. Оставь одно"
    );
    Ok(target)
}

struct View {
    target: Target,
    title: String,
    tab: Option<V>,
    ui: UIAutomation,
    items: Vec<Control>,
    actions: Vec<V>,
}
impl View {
    fn open(rt: &Runtime, mode: &str, selected: Option<Target>) -> Result<Self> {
        let ui = UIAutomation::new()?;
        let (target, tab) = match (mode, selected.clone()) {
            ("window", Some(t)) if !browser(t.valid()?) => (t, None),
            ("computer", None) | ("window", Some(_)) => {
                let info = tab(rt)?;
                let active = chrome_window(&info)?;
                if let Some(selected) = selected {
                    ensure!(
                        selected.h == active.h && selected.pid == active.pid,
                        CHANGED
                    );
                }
                (active, Some(info))
            }
            _ => bail!("Выбери окно"),
        };
        let h = target.valid()?;
        Ok(Self {
            title: title(h),
            target,
            tab,
            ui,
            items: vec![],
            actions: vec![],
        })
    }
    fn check(&self, rt: &Runtime) -> Result<HWND> {
        check(&rt.stop)?;
        let h = self.target.valid()?;
        ensure!(
            unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() },
            "Окно свёрнуто"
        );
        ensure!(title(h) == self.title, CHANGED);
        if let Some(info) = &self.tab {
            ensure!(chrome_step(rt, tab_check(info))? == *info, CHANGED);
        }
        Ok(h)
    }
    fn read(&mut self, rt: &Runtime) -> Result<V> {
        self.check(rt)?;
        let mut root = self.ui.element_from_handle(self.target.h.into())?;
        if let Some(tab) = &self.tab {
            // Exclude Chrome's toolbar and other tab titles.
            let docs = self.ui.create_property_condition(
                UIProperty::ControlType,
                Variant::from(ControlType::Document as i32),
                None,
            )?;
            let list = root.find_all(TreeScope::Descendants, &docs)?;
            root = list
                .into_iter()
                .find(|e| {
                    e.is_offscreen() == Ok(false)
                        && e.get_name().is_ok_and(|name| name == s(tab, "title"))
                })
                .context("Chrome не передал видимые элементы страницы")?;
        }
        let nodes = root.find_all(
            TreeScope::Descendants,
            &self.ui.get_control_view_condition()?,
        )?;
        self.items.clear();
        self.actions.clear();
        let (walk, executing) = {
            let d = rt.lock();
            (d.walk, d.walk && !d.guide)
        };
        ensure!(
            !executing || nodes.len() <= 450,
            "Слишком много элементов для безопасного выполнения"
        );
        let mut rows = vec![];
        for e in nodes.into_iter().take(450) {
            check(&rt.stop)?;
            let Ok(item) = Control::inspect(e) else {
                continue;
            };
            if item.name.is_empty() || item.e.is_password() != Ok(false) {
                continue;
            }
            let role = item.e.get_localized_control_type().unwrap_or_default();
            let mut row = json!([self.items.len(), role, item.name]);
            if walk && (item.fill || !item.click.is_empty()) {
                // A control may support Invoke and Toggle at once. The preferred
                // way of clicking it says nothing about its observable state.
                let flag = item
                    .e
                    .get_pattern::<UITogglePattern>()
                    .and_then(|p| p.get_toggle_state())
                    .map(|v| format!("{v:?}"))
                    .or_else(|_| {
                        item.e
                            .get_pattern::<UIExpandCollapsePattern>()
                            .and_then(|p| p.get_state())
                            .map(|v| format!("{v:?}"))
                    })
                    .or_else(|_| {
                        item.e
                            .get_pattern::<UISelectionItemPattern>()
                            .and_then(|p| p.is_selected())
                            .map(|v| format!("selected={v}"))
                    })
                    .ok();
                if let Some(flag) = &flag {
                    row.as_array_mut().unwrap().push(json!(flag))
                }
                self.actions
                    .push(json!([role, item.name, item.click, item.fill, flag]));
            }
            rows.push(row);
            self.items.push(item);
            if !executing && rows.len() == 110 {
                break;
            }
        }
        self.check(rt)?;
        Ok(json!({"title":self.title,"controls":rows}))
    }
    fn mark(&self, rt: &Core, id: usize) -> Result<()> {
        let h = self.check(rt)?;
        let item = self.items.get(id).context("Устаревший ID")?;
        let e = &item.e;
        ensure!(
            !e.is_password()?
                && !e.is_offscreen()?
                && ancestry(&self.ui, e, h, false)?
                && e.get_name()?.chars().take(145).eq(item.name.chars()),
            "Элемент изменился"
        );
        let r = area(e)?;
        let bounds = rect(h)?;
        ensure!(
            r.left < r.right && r.top < r.bottom && holds(&bounds, middle(&r)),
            CHANGED
        );
        let shapes = markers(r, bounds);
        rt.idle()?;
        ensure!(
            !rt.overruled() && self.check(rt)? == h && area(e)? == r,
            CHANGED
        );
        rt.draw(h, &shapes, self.tab.is_some(), self.tab.clone())
    }
}
fn markers(r: RECT, bounds: RECT) -> Vec<draw::Shape> {
    let mut shapes = vec![draw::Shape {
        kind: "box",
        points: vec![(r.left, r.top), (r.right, r.bottom)],
        label: String::new(),
        color: "violet",
    }];
    let c = middle(&r);
    let sides = [
        (r.left - bounds.left, -1, 0),
        (bounds.right - r.right, 1, 0),
        (r.top - bounds.top, 0, -1),
        (bounds.bottom - r.bottom, 0, 1),
    ];
    if let Some((room, x, y)) = sides.into_iter().max_by_key(|s| s.0).filter(|s| s.0 >= 48) {
        let distance = room.min(92) - 8;
        let edge = match (x, y) {
            (-1, _) => r.left,
            (1, _) => r.right,
            (_, -1) => r.top,
            _ => r.bottom,
        };
        let start = if x != 0 {
            (edge + x * distance, c.y)
        } else {
            (c.x, edge + y * distance)
        };
        shapes.push(draw::Shape {
            kind: "arrow",
            points: vec![start, (c.x, c.y)],
            label: String::new(),
            color: "violet",
        });
    }
    shapes
}
pub fn next(text: &str) -> bool {
    matches!(
        text.trim()
            .trim_end_matches(['.', '!', '?'])
            .to_lowercase()
            .as_str(),
        "дальше" | "next"
    )
}

impl View {
    // Ignore transient IDs, text labels such as clocks and the pointer. No frames
    // are captured and no model request is made while the user is deciding.
    fn wait_for_user(&mut self, rt: &Core, id: usize) -> Result<bool> {
        let before = self.actions.clone();
        let item = &self.items[id];
        let name = item.name.clone();
        let bounds = area(&item.e)?;
        let start = Instant::now();
        let mut candidate = None;
        loop {
            for _ in 0..12 {
                rt.idle()?;
                if rt.overruled() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            ensure!(
                start.elapsed() < Duration::from_secs(120),
                "Время ожидания шага истекло"
            );
            self.read(rt)?;
            let changed = &self.actions;
            let present = self
                .items
                .iter()
                .any(|c| c.name == name && area(&c.e).is_ok_and(|r| r == bounds));
            let different = *changed != before || !self.items.iter().any(|c| c.name == name);
            if !present || different {
                rt.clear_marks()
            }
            if rt.overruled() {
                return Ok(different);
            }
            if different {
                if candidate.as_ref() == Some(changed) {
                    return Ok(true);
                }
                candidate = Some(changed.clone());
            } else {
                candidate = None;
            }
        }
    }
}

fn reply(rt: &Runtime, prompt: &str) -> Result<Guidance> {
    let (model, metrics) = {
        let d = rt.lock();
        (
            s(&d.options, "model").to_owned(),
            d.metrics.for_request("guide"),
        )
    };
    let cut = || rt.overruled();
    let v = if rt.straight() {
        direct::prompt(
            &model,
            &mut vec![],
            prompt,
            None,
            &rt.stop,
            &cut,
            None,
            &metrics,
        )?
    } else {
        let mut client = acp::Client::open(&model, &V::Null, &rt.stop)?;
        client.prompt(prompt, None, &rt.stop, &cut, &metrics)?
    };
    policy::guidance(s(&v, "answer"))
}
impl View {
    fn place(&self) -> Option<String> {
        if let Some(tab) = &self.tab {
            let host = tab["host"].as_str()?;
            return Some(format!("site:{host}"));
        }
        Some(format!(
            "app:{}",
            process_name(self.target.pid).ok()?.to_lowercase()
        ))
    }
    fn unique(&self, pair: &V) -> Option<usize> {
        let mut matches = self.items.iter().enumerate().filter(|(_, c)| {
            !c.fill
                && !c.click.is_empty()
                && c.name == pair[1]
                && c.e
                    .get_localized_control_type()
                    .is_ok_and(|role| role == pair[0])
        });
        let index = matches.next()?.0;
        matches.next().is_none().then_some(index)
    }
    fn follow(&mut self, rt: &Core, step: usize, id: usize, text: &str) -> Result<bool> {
        self.mark(rt, id)?;
        rt.lock().guide_step = step;
        rt.sync();
        rt.tell(text);
        let changed = self.wait_for_user(rt, id);
        rt.clear_marks();
        rt.lock().guide_step = 0;
        rt.sync();
        changed
    }
    fn resolve(&mut self, rt: &Core, pair: &V) -> Result<usize> {
        let current = self.read(rt)?;
        let id = self
            .unique(pair)
            .context("Элемент сценария отсутствует или неоднозначен")?;
        ensure!(
            current["controls"][id][3] == pair[2],
            "Состояние элемента изменилось. Проверь настройку"
        );
        let a = json!({"action":"click","id":id,"effects":[]});
        let options = rt.lock().options.clone();
        policy::allowed(&options, "window", &a, &current)?;
        Computer::new(Some(self.target.clone()), &options)?.barred(&a)?;
        Ok(id)
    }
    fn branch(&self, rule: &V, index: usize) -> usize {
        let name = s(rule, "when");
        if !name.is_empty() && !self.items.iter().any(|c| c.name == name) {
            return rule["otherwise"].as_u64().unwrap() as usize - 1;
        }
        index
    }
    fn field(&mut self, rt: &Core, name: &str, value: &str) -> Result<usize> {
        let state = self.read(rt)?;
        let mut fields = self.items.iter().enumerate().filter(|(_, c)| {
            c.name == name && c.fill && c.e.get_control_type() == Ok(ControlType::Edit)
        });
        let id = fields.next().context("Поле недоступно")?.0;
        ensure!(
            fields.next().is_none(),
            "Элемент сценария отсутствует или неоднозначен"
        );
        let a = json!({"action":"fill","id":id,"text":value,"effects":[]});
        let options = rt.lock().options.clone();
        policy::allowed(&options, "window", &a, &state)?;
        let mut computer = Computer::new(Some(self.target.clone()), &options)?;
        computer
            .items
            .insert(id, Control::inspect(self.items[id].e.clone())?);
        computer.barred(&a)?;
        Ok(id)
    }
    fn parameter(&mut self, rt: &Core, rule: &V, step: usize, value: &str) -> Result<()> {
        let name = s(rule, "field");
        ensure!(
            !value.trim().is_empty()
                && value.chars().count() <= 500
                && !value.chars().any(char::is_control),
            "Введи значение параметра"
        );
        let i = self.field(rt, name, value)?;
        let e = &self.items[i].e;
        let uid = e.get_runtime_id()?;
        let bounds = area(e)?;
        let old = e.get_pattern::<UIValuePattern>()?.get_value()?;
        let prompt = format!(
            "{} · {}\n{}\n{}",
            tr("Заполнить поле"),
            name,
            self.title,
            value
        );
        ensure!(
            rt.ask(&prompt, None, false)? == "yes",
            "Сценарий остановлен. Начни новую задачу"
        );
        rt.idle()?;
        let i = self.field(rt, name, value)?;
        ensure!(
            self.branch(rule, step) == step && !rt.lock().paused,
            CHANGED
        );
        let c = &self.items[i];
        let pattern = c.e.get_pattern::<UIValuePattern>()?;
        ensure!(
            !uid.is_empty()
                && c.e.get_runtime_id()? == uid
                && area(&c.e)? == bounds
                && pattern.get_value()? == old,
            CHANGED
        );
        c.act(&self.ui, self.check(rt)?, true, "fill", value)?;
        ensure!(
            pattern.get_value()? == value,
            "Значение поля не подтверждено"
        );
        Ok(())
    }
    fn execute(&mut self, rt: &Core, route: &V) -> Result<String> {
        ensure!(
            self.place().as_deref() == route["place"].as_str(),
            "Открой программу или сайт сохранённого сценария"
        );
        let steps = route["steps"].as_array().context("Нет шагов")?;
        let mut next_step = 0;
        let mut clicks = 0;
        for (i, pair) in steps.iter().enumerate() {
            if i < next_step {
                continue;
            }
            rt.idle()?;
            let rule = &route["rules"][i];
            if !s(rule, "when").is_empty() {
                self.read(rt)?;
                next_step = self.branch(rule, i);
                if next_step != i {
                    rt.note(format!("{} {}", tr("Пропускаю шаг"), i + 1));
                    continue;
                }
            }
            let name = s(rule, "field");
            if !name.is_empty() {
                self.parameter(rt, rule, i, route["values"][i].as_str().unwrap_or(""))?;
            }
            let id = self.resolve(rt, pair)?;
            let e = &self.items[id].e;
            let uid = e.get_runtime_id()?;
            let bounds = area(e)?;
            let before = self.actions.clone();
            let prompt = format!(
                "{} {}/{} · {}\n{}\n{} · {}",
                tr("Выполнить шаг"),
                i + 1,
                steps.len(),
                s(route, "place"),
                self.title,
                pair[0],
                pair[1]
            );
            ensure!(
                rt.ask(&prompt, None, false)? == "yes",
                "Сценарий остановлен. Начни новую задачу"
            );
            rt.idle()?;
            let id = self.resolve(rt, pair)?;
            let item = &self.items[id];
            ensure!(
                !uid.is_empty()
                    && item.e.get_runtime_id()? == uid
                    && area(&item.e)? == bounds
                    && before == self.actions,
                CHANGED
            );
            let h = self.check(rt)?;
            ensure!(!rt.lock().paused, CHANGED);
            check(&rt.stop)?;
            ensure!(self.branch(rule, i) == i, CHANGED);
            item.act(&self.ui, h, true, "click", "")?;
            clicks += 1;
            // A click is never retried, even when its outcome is unknown.
            let start = Instant::now();
            loop {
                thread::sleep(Duration::from_millis(150));
                rt.idle()?;
                let state = self.read(rt)?;
                if before != self.actions
                    && (!s(&route["rules"][i + 1], "field").is_empty()
                        || !s(&route["rules"][i + 1], "when").is_empty()
                        || steps.get(i + 1).is_none_or(|next| {
                            self.unique(next)
                                .is_some_and(|n| state["controls"][n][3] == next[2])
                        }))
                {
                    break;
                }
                ensure!(
                    start.elapsed() < Duration::from_secs(4),
                    "Клик отправлен. Изменение не подтверждено, проверь результат"
                );
            }
        }
        if clicks == 0 {
            return Ok("Условия не совпали. Действий не было".into());
        }
        Ok("Шаги выполнены. Проверь результат".into())
    }
    fn replay(&mut self, rt: &Core, route: &V) -> Result<String> {
        ensure!(
            self.place().as_deref() == route["place"].as_str(),
            "Открой программу или сайт сохранённого сценария"
        );
        let steps = route["steps"].as_array().context("Нет шагов")?;
        for (i, pair) in steps.iter().enumerate() {
            rt.idle()?;
            let current = self.read(rt)?;
            let id = self
                .unique(pair)
                .context("Элемент сценария отсутствует или неоднозначен")?;
            ensure!(
                current["controls"][id][3] == pair[2],
                "Состояние элемента изменилось. Проверь настройку"
            );
            let label = format!("{} · {}", i + 1, pair[1].as_str().unwrap_or_default());
            let changed = self.follow(rt, i + 1, id, &label)?;
            let notes = rt.heed();
            ensure!(
                notes.iter().all(|n| next(n)),
                "Сценарий остановлен. Начни новую задачу"
            );
            if !changed {
                let yes = tr("Шаг выполнен");
                ensure!(
                    rt.help(
                        "Не вижу результата шага. Что изменилось?",
                        vec![yes.clone()]
                    )? == yes,
                    "Сценарий остановлен. Начни новую задачу"
                );
            }
        }
        Ok("Подсказки закончились. Проверь результат".into())
    }
}
pub fn run(
    rt: &Core,
    mut task: String,
    mode: &str,
    selected: Option<Target>,
    route: Option<(V, bool)>,
) -> Result<String> {
    agent::forget(rt);
    if rt.lock().stray {
        // Classify ambient speech before requesting access to any window.
        if agent::route(rt, &mut task, true)?["action"] == "ignore" {
            return Err(Stray.into());
        }
        rt.accept(&task);
    }
    let walk = rt.lock().walk;
    rt.now(if walk {
        "По шагам"
    } else {
        "Только показать"
    });
    if let Some((route, execute)) = route {
        if execute {
            rt.approve("Прочитать элементы для выполнения сценария?")?;
            return View::open(rt, mode, selected)?.execute(rt, &route);
        }
        rt.approve("Прочитать элементы для локального показа сценария?")?;
        return View::open(rt, mode, selected)?.replay(rt, &route);
    }
    agent::connect(
        rt,
        if mode == "computer" {
            "chrome"
        } else {
            "window"
        },
    )?;
    let mut view = View::open(rt, mode, selected)?;
    let mut asked = false;
    let mut trail = Vec::new();
    let mut path = vec![];
    let mut verified = walk;
    let mut last = None;
    let mut turns = 0;
    let mut stale = 0;
    loop {
        rt.idle()?;
        for note in rt.heed() {
            verified = false;
            task += &format!("\nУточнение пользователя: {note}");
        }
        let state = view.read(rt)?;
        turns += 1;
        ensure!(
            turns <= 24,
            "Достигнут предел подсказок. Начни новую задачу"
        );
        let rules = if walk {
            format!(
                "{}\nПредыдущие подсказки: {}\n",
                include_str!("../prompts/walk.txt"),
                json!(trail)
            )
        } else {
            include_str!("../prompts/guide.txt").into()
        };
        let prompt = format!(
            "{}{}\nЗапрос: {}\nЭлементы: {state}",
            rules,
            lang::speech(),
            json!(task)
        );
        let answer = reply(rt, &prompt);
        rt.idle()?;
        if rt.overruled() {
            continue;
        }
        view.check(rt)?;
        // A slow response may refer to a menu that has already closed.
        if walk && answer.is_ok() {
            let previous = view.actions.clone();
            let latest = view.read(rt)?;
            if rt.overruled() {
                continue;
            }
            let shifted = if let Ok(Guidance::Show { id, .. }) = &answer {
                let original = state["controls"].get(*id).context("Устаревший ID")?;
                latest["controls"].get(*id) != Some(original)
            } else {
                false
            };
            if view.actions != previous || shifted {
                stale += 1;
                ensure!(
                    stale < 3,
                    "Интерфейс постоянно меняется. Повтори запрос, когда он загрузится"
                );
                continue;
            }
            stale = 0;
        }
        match answer? {
            Guidance::Answer { text } => {
                if verified && path.len() == trail.len() {
                    if let Some(mut draft) =
                        view.place().and_then(|place| lessons::route(&place, &path))
                    {
                        draft["route"] = json!(id());
                        rt.lock().draft_route = Some(draft);
                    }
                }
                return Ok(text);
            }
            Guidance::Show { id, text } => {
                if !walk {
                    view.mark(rt, id)?;
                    return Ok(text);
                }
                let row = state["controls"].get(id).context("Устаревший ID")?;
                let key = json!([row[1], row[2], view.actions]);
                if last.as_ref() == Some(&key) {
                    verified = false;
                    ensure!(
                        !asked,
                        "Не вижу результата шага. Проверь окно и начни заново"
                    );
                    asked = true;
                    let response = rt.help("Не вижу результата шага. Что изменилось?", vec![])?;
                    task += &format!("\nОтвет пользователя: {response}");
                    continue;
                }
                let pair = json!([row[1], row[2], row[3]]);
                if view.unique(&pair) == Some(id) {
                    path.push(pair)
                }
                last = Some(key);
                asked = false;
                trail.push(json!({"element":row[2],"hint":text}));
                let changed = view.follow(rt, trail.len(), id, &text)?;
                verified &= changed;
                let mut manual = false;
                let mut corrected = false;
                for note in rt.heed() {
                    if next(&note) {
                        manual = true
                    } else {
                        task += &format!("\nУточнение пользователя: {note}");
                        corrected = true;
                    }
                }
                if manual && !changed && !corrected {
                    let response = rt.help("Не вижу результата шага. Что изменилось?", vec![])?;
                    task += &format!("\nОтвет пользователя: {response}");
                    asked = true;
                }
                if corrected {
                    verified = false;
                    last = None;
                }
            }
            Guidance::Ask { text } => {
                verified = false;
                ensure!(!asked, "Уточни команду целиком");
                asked = true;
                let response = rt.help(&text, vec![])?;
                task += &format!("\nВопрос: {text}\nОтвет пользователя: {response}");
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn next_is_a_standalone_instruction() {
        assert!(next(" Дальше! "));
        assert!(next("Next."));
        assert!(!next("Что дальше?"));
        assert!(!next("дальше нажми сам"));
    }
    #[test]
    fn arrow_targets_the_selected_element_on_a_left_monitor() {
        let r = RECT {
            left: -905,
            right: -815,
            top: 25,
            bottom: 55,
        };
        let shapes = markers(
            r,
            RECT {
                left: -910,
                right: -10,
                top: 0,
                bottom: 700,
            },
        );
        assert_eq!(shapes[1].points[1], (-860, 40));
        assert!(shapes[1].points[0].0 > r.right);
    }
}
