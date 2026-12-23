//! Takes finished steps out of an answer that is still being written.
use super::*;
/// Receives the beginning of the answer and one finished step. It returns
/// whether the step was carried out. After a refusal the rest is dropped.
pub type Sink<'a> = dyn FnMut(&V, &str) -> bool + 'a;
#[derive(Default)]
pub struct Series {
    text: String,
    /// Where scanning goes on, and what surrounds this place.
    at: usize,
    depth: usize,
    quoted: bool,
    escaped: bool,
    /// The last string at the top level and its end: a key if a colon follows.
    string: usize,
    key: Option<(usize, usize)>,
    /// The end of `"steps":[`.
    list: Option<usize>,
    closed: bool,
    step: Option<usize>,
    head: V,
    ran: Vec<String>,
    refused: Option<String>,
}
impl Series {
    /// Adds text and hands over every step that became complete. Returns false
    /// when the rest of the answer is not needed.
    pub fn feed(&mut self, part: &str, sink: &mut Sink) -> bool {
        self.text += part;
        while let Some(step) = self.next() {
            if self.head.is_null() {
                let open = self.text.find('{').unwrap_or(0);
                let head = format!("{}]}}", &self.text[open..self.list.unwrap()]);
                self.head = serde_json::from_str(&head).unwrap_or(json!({}));
            }
            // Something else may follow the same way, but only a series runs early.
            if self.head["action"] != "batch" {
                self.closed = true;
                return true;
            }
            if self.ran.len() == 8 || !sink(&self.head, &step) {
                self.refused = Some(step);
                return false;
            }
            self.ran.push(step)
        }
        true
    }
    /// Adds text without carrying anything out.
    pub fn push(&mut self, part: &str) {
        self.text += part
    }
    pub fn ran(&self) -> bool {
        !self.ran.is_empty()
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    /// The answer as it was really carried out, for the memory of the model.
    pub fn answer(&self) -> String {
        let steps = match (&self.refused, self.ran.is_empty()) {
            (Some(step), true) => step.clone(),
            (None, true) => return self.text.clone(),
            _ => self.ran.join(","),
        };
        let open = self.text.find('{').unwrap_or(0);
        format!("{}{steps}]}}", &self.text[open..self.list.unwrap()])
    }
    fn next(&mut self) -> Option<String> {
        while let Some(&c) = self.text.as_bytes().get(self.at) {
            let i = self.at;
            self.at += 1;
            if self.closed {
                continue;
            }
            if self.quoted {
                match c {
                    _ if self.escaped => self.escaped = false,
                    b'\\' => self.escaped = true,
                    b'"' => {
                        self.quoted = false;
                        if self.depth == 1 {
                            self.key = Some((self.string, i))
                        }
                    }
                    _ => (),
                }
                continue;
            }
            match c {
                b'"' => {
                    self.quoted = true;
                    self.string = i + 1;
                    self.key = None
                }
                b'{' | b'[' => {
                    self.depth += 1;
                    if self.depth == 2 && c == b'[' && self.list.is_none() {
                        if self.key.is_some_and(|(a, b)| &self.text[a..b] == "steps") {
                            self.list = Some(i + 1)
                        }
                    } else if self.depth == 3 && c == b'{' && self.list.is_some() {
                        self.step = Some(i)
                    }
                }
                b'}' | b']' => {
                    self.depth = self.depth.saturating_sub(1);
                    if self.depth == 1 && self.list.is_some() {
                        self.closed = true
                    }
                    if self.depth == 2 {
                        if let Some(from) = self.step.take() {
                            return Some(self.text[from..=i].to_owned());
                        }
                    }
                }
                // Only a colon may stand between a key and its value.
                b',' => self.key = None,
                _ => (),
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Feeds the answer in pieces of n bytes and reports when each step appeared.
    fn play(text: &str, n: usize, limit: usize) -> (Vec<(usize, String)>, Series) {
        let mut series = Series::default();
        let mut out = vec![];
        let mut seen = 0;
        let chars: Vec<char> = text.chars().collect();
        for part in chars.chunks(n) {
            let part: String = part.iter().collect();
            seen += part.len();
            let go = series.feed(&part, &mut |_, step| {
                if out.len() == limit {
                    return false;
                }
                out.push((seen, step.to_owned()));
                true
            });
            if !go {
                break;
            }
        }
        (out, series)
    }
    const TEXT: &str = r#"```json {"now":"Пишу \"steps\":[{","action":"batch","steps":[{"action":"click","id":4}, {"action":"fill","id":7,"text":"}],{ \"Привет\" \\"},{"action":"point","effects":[{"a":1}],"id":9}]}"#;
    #[test]
    fn early() {
        for n in [1, 3, 7, 1000] {
            let (steps, series) = play(TEXT, n, 9);
            assert_eq!(steps.len(), 3, "{n}");
            for (_, step) in &steps {
                assert!(serde_json::from_str::<V>(step).is_ok(), "{step}")
            }
            assert!(series.answer().ends_with(r#""id":9}]}"#));
            assert_eq!(series.head["now"], r#"Пишу "steps":[{"#);
        }
        // A step is ready as soon as its own bracket closes.
        let (steps, _) = play(TEXT, 1, 9);
        assert_eq!(steps[0].0, TEXT.find("4}").unwrap() + 2);
    }
    #[test]
    fn rest_is_dropped() {
        let (steps, series) = play(TEXT, 5, 1);
        assert_eq!(steps.len(), 1);
        let v: V = serde_json::from_str(&series.answer()).unwrap();
        assert_eq!(v["steps"], json!([{"action":"click","id":4}]));
        // Nothing ran: the refused step stays, so the model sees its own mistake.
        let (_, series) = play(TEXT, 5, 0);
        let v: V = serde_json::from_str(&series.answer()).unwrap();
        assert_eq!(v["steps"][0]["id"], 4);
        assert!(!series.ran());
    }
    #[test]
    fn long_and_foreign() {
        let many = format!(
            r#"{{"action":"batch","steps":[{}]}}"#,
            [r#"{"action":"click","id":1}"#; 12].join(",")
        );
        assert_eq!(play(&many, 4, 99).0.len(), 8);
        for other in [
            r#"{"action":"done","text":"steps","steps":[{"action":"click","id":1}]}"#,
            r#"{"steps":[{"action":"click","id":1}],"action":"batch"}"#,
            r#"{"action":"batch","x":{"steps":[{"action":"click","id":1}]}}"#,
            r#"{"action":"show","marks":[{"id":1,"label":"a"}]}"#,
            r#"{"action":"steps","marks":[{"id":1}]}"#,
        ] {
            let (steps, series) = play(other, 3, 9);
            assert!(steps.is_empty(), "{other}");
            assert_eq!(series.answer(), other);
        }
    }
}
