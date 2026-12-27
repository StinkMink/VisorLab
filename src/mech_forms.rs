//! Resolve the two mech heroes' portrait identities to metadata entries.
//! Display names are not always the exact keys in the bundled database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MechForm { Mech, Pilot }

/// Return the database key for a known mech hero. Other heroes are unchanged
/// by this helper and should be looked up directly by the caller.
pub fn mech_key(hero: &str, form: MechForm) -> Option<&'static str> {
    match (hero.trim().to_ascii_lowercase().as_str(), form) {
        ("d.va", MechForm::Mech) => Some("D.Va"),
        ("d.va", MechForm::Pilot) => Some("D.VA (Pilot)"),
        ("d.mon", MechForm::Mech) => Some("D.Mon"),
        ("d.mon", MechForm::Pilot) => Some("D.MON (Pilot)"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_forms_to_distinct_keys() {
        assert_eq!(mech_key("D.Va", MechForm::Mech), Some("D.Va"));
        assert_eq!(mech_key("d.va", MechForm::Pilot), Some("D.VA (Pilot)"));
        assert_eq!(mech_key("D.Mon", MechForm::Mech), Some("D.Mon"));
        assert_eq!(mech_key("D.Mon", MechForm::Pilot), Some("D.MON (Pilot)"));
        assert_eq!(mech_key("Ana", MechForm::Pilot), None);
    }
}
