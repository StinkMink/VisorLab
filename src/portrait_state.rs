//! 0.8.6 state policy. Overlay classification is not yet implemented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortraitState { Unknown, Alive, Respawning, Concealed }
#[derive(Clone, Debug, Default)]
pub struct PortraitTracker {
    pub state: Option<PortraitState>,
    pub last_confirmed: Option<String>,
    candidate: Option<String>,
    streak: u32,
}
impl PortraitTracker {
    pub fn observe(&mut self, overlay: Option<PortraitState>, accepted: Option<&str>, required: u32) {
        if let Some(state @ (PortraitState::Respawning | PortraitState::Concealed)) = overlay {
            self.state = Some(state); self.candidate = None; self.streak = 0; return;
        }
        if let Some(hero) = accepted {
            if self.candidate.as_deref() == Some(hero) { self.streak = self.streak.saturating_add(1); }
            else { self.candidate = Some(hero.to_owned()); self.streak = 1; }
            if self.streak >= required.max(1) {
                self.last_confirmed = self.candidate.clone(); self.state = Some(PortraitState::Alive);
            } else { self.state = Some(PortraitState::Unknown); }
        } else {
            self.candidate = None; self.streak = 0; self.state = Some(PortraitState::Unknown);
        }
    }
    pub fn reset(&mut self) { *self = Self::default(); }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn death_and_switch() {
        let mut t=PortraitTracker::default();
        t.observe(None,Some("Ana"),2); t.observe(None,Some("Ana"),2);
        t.observe(Some(PortraitState::Respawning),Some("Mercy"),2);
        assert_eq!(t.last_confirmed.as_deref(),Some("Ana"));
        t.observe(None,Some("Mercy"),2); assert_eq!(t.last_confirmed.as_deref(),Some("Ana"));
        t.observe(None,Some("Mercy"),2); assert_eq!(t.last_confirmed.as_deref(),Some("Mercy"));
    }
}
