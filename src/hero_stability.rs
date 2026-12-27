//! Debounce portrait decisions across consecutive capture samples.
//! This is deliberately independent of the UI and capture backend.
#[derive(Clone, Debug)]
pub struct StableHero {
    required: usize,
    pending: Option<String>,
    count: usize,
    confirmed: Option<String>,
}
impl StableHero {
    pub fn new(required: usize) -> Self {
        Self { required: required.max(1), pending: None, count: 0, confirmed: None }
    }
    /// A rejected observation clears the pending streak, but preserves the
    /// last confirmed identity until a new identity is confirmed or reset.
    pub fn observe(&mut self, accepted_hero: Option<&str>) -> Option<&str> {
        match accepted_hero.filter(|s| !s.trim().is_empty()) {
            None => { self.pending = None; self.count = 0; }
            Some(hero) => {
                if self.pending.as_deref() == Some(hero) {
                    self.count = self.count.saturating_add(1);
                } else {
                    self.pending = Some(hero.to_owned());
                    self.count = 1;
                }
                if self.count >= self.required {
                    self.confirmed = self.pending.clone();
                }
            }
        }
        self.confirmed.as_deref()
    }
    pub fn confirmed(&self) -> Option<&str> { self.confirmed.as_deref() }
    /// Call on match reset, profile change, or slot reassignment.
    pub fn reset(&mut self) {
        self.pending = None;
        self.count = 0;
        self.confirmed = None;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_consecutive_samples() {
        let mut s = StableHero::new(2);
        assert_eq!(s.observe(Some("Ana")), None);
        assert_eq!(s.observe(None), None);
        assert_eq!(s.observe(Some("Ana")), None);
        assert_eq!(s.observe(Some("Ana")), Some("Ana"));
    }
    #[test]
    fn retains_identity_until_replacement_or_reset() {
        let mut s = StableHero::new(2);
        s.observe(Some("Ana")); s.observe(Some("Ana"));
        assert_eq!(s.observe(Some("Ashe")), Some("Ana"));
        assert_eq!(s.observe(None), Some("Ana"));
        s.observe(Some("Ashe"));
        assert_eq!(s.observe(Some("Ashe")), Some("Ashe"));
        s.reset();
        assert_eq!(s.confirmed(), None);
    }
    #[test]
    fn zero_requirement_means_one() {
        let mut s = StableHero::new(0);
        assert_eq!(s.observe(Some("Ana")), Some("Ana"));
    }
}
