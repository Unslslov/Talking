//! One ledger per task. Network readers retain only their own attempt.
use super::*;
use std::sync::atomic::AtomicU64;

#[derive(Default, Clone)]
pub struct Metrics {
    calls: Arc<Mutex<Vec<Arc<Mutex<Call>>>>>,
    frames: Arc<AtomicU64>,
    purpose: &'static str,
}
struct Call {
    purpose: &'static str,
    start: Instant,
    first: Option<u64>,
    elapsed: Option<u64>,
    tokens: Option<u64>,
    image: bool,
    kind: &'static str,
}
pub struct Attempt(Arc<Mutex<Call>>);
impl Metrics {
    pub fn for_request(&self, purpose: &'static str) -> Self {
        Self {
            purpose,
            ..self.clone()
        }
    }
    pub fn capture(&self) {
        self.frames.fetch_add(1, SeqCst);
    }
    pub fn adopt(&self, earlier: &Self) {
        self.calls
            .lock()
            .unwrap()
            .append(&mut earlier.calls.lock().unwrap());
    }
    pub fn begin(&self, kind: &'static str, image: bool) -> Attempt {
        let call = Arc::new(Mutex::new(Call {
            purpose: self.purpose,
            start: Instant::now(),
            first: None,
            elapsed: None,
            tokens: None,
            image,
            kind,
        }));
        self.calls.lock().unwrap().push(call.clone());
        Attempt(call)
    }
    pub fn summary(&self, elapsed: Duration) -> V {
        let calls = self.calls.lock().unwrap();
        let (mut sent, mut tokens, mut known) = (0, 0u64, 0);
        let mut details = vec![];
        for call in calls.iter() {
            let c = call.lock().unwrap();
            sent += usize::from(c.image);
            if let Some(n) = c.tokens {
                tokens = tokens.saturating_add(n);
                known += 1;
            }
            details.push(json!({"kind":c.kind,"purpose":c.purpose,"first":c.first,"ms":c.elapsed,"tokens":c.tokens,"image":c.image}));
        }
        json!({"ms":elapsed.as_millis() as u64,"captured":self.frames.load(SeqCst),"sent":sent,
            "known":known,"tokens":(known>0 || calls.is_empty()).then_some(tokens),"calls":details})
    }
}
impl Attempt {
    pub fn first(&self) {
        let mut c = self.0.lock().unwrap();
        if c.first.is_none() {
            c.first = Some(c.start.elapsed().as_millis() as u64);
        }
    }
    #[cfg(test)]
    pub fn tokens(&self, n: u64) {
        self.0.lock().unwrap().tokens = Some(n);
    }
    pub fn reader(&self) -> impl Fn(u64) + Send + 'static + use<> {
        let call = self.0.clone();
        move |n| call.lock().unwrap().tokens = Some(n)
    }
}
impl Drop for Attempt {
    fn drop(&mut self) {
        let mut c = self.0.lock().unwrap();
        c.elapsed = Some(c.start.elapsed().as_millis() as u64);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_and_late_usage() {
        let m = Metrics::default();
        let snapshot = || m.summary(Duration::ZERO);
        assert_eq!(snapshot()["tokens"], 0);
        let pre = Metrics::default();
        let a = pre.begin("direct", false);
        a.tokens(100);
        a.tokens(100);
        m.adopt(&pre);
        m.adopt(&pre);
        m.capture();
        let b = m.begin("direct", true);
        b.first();
        b.tokens(150);
        drop(b);
        let _side = m.begin("harness", false);
        let v = snapshot();
        assert_eq!(v["calls"].as_array().unwrap().len(), 3);
        assert_eq!(v["tokens"], 250);
        assert_eq!(v["known"], 2);
        assert_eq!(v["captured"], 1);
        assert_eq!(v["sent"], 1);
        let next = Metrics::default();
        let _unknown = next.begin("harness", false);
        a.tokens(900);
        assert!(next.summary(Duration::ZERO)["tokens"].is_null());
        assert_eq!(v["tokens"], 250);
    }
}
