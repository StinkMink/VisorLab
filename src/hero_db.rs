use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug, Deserialize)]
pub struct HeroDatabase {
    pub format_version: u32,
    pub database_version: String,
    pub heroes: BTreeMap<String, Hero>,
}
#[derive(Debug, Deserialize)]
pub struct Hero {
    pub ultimate_name: String,
    pub ultimate_cost: f64,
    pub passive_charge_per_second: f64,
    pub role: Option<String>,
    pub notes: Option<String>,
    pub source_url: Option<String>,
    pub patch: Option<String>,
    #[serde(default)]
    pub ultimates: Vec<Ultimate>,
}
#[derive(Debug, Deserialize)]
pub struct Ultimate {
    pub name: String,
    pub cost: f64,
    pub max_charge_time: Option<String>,
    pub interrupted_by_hack: Option<String>,
}
impl HeroDatabase {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let data = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&data)
    }
    pub fn parse(data: &str) -> Result<Self, String> {
        let db: Self = serde_json::from_str(data).map_err(|e| format!("Invalid JSON: {e}"))?;
        if db.format_version != 1 { return Err(format!("Unsupported format version {}", db.format_version)); }
        if db.heroes.is_empty() { return Err("Database has no heroes".into()); }
        for (name, hero) in &db.heroes {
            if name.trim().is_empty() || hero.ultimate_name.trim().is_empty()
                || !hero.ultimate_cost.is_finite() || hero.ultimate_cost <= 0.0
                || !hero.passive_charge_per_second.is_finite() || hero.passive_charge_per_second < 0.0 {
                return Err(format!("Invalid hero entry: {name}"));
            }
            for ult in &hero.ultimates {
                if ult.name.trim().is_empty() || !ult.cost.is_finite() || ult.cost <= 0.0 {
                    return Err(format!("Invalid ultimate for {name}"));
                }
            }
        }
        Ok(db)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_database_is_valid() {
        let db = HeroDatabase::parse(include_str!("../data/hero-metadata.json")).unwrap();
        assert!(db.heroes.contains_key("D.VA (Pilot)"));
        assert!(db.heroes.contains_key("D.MON (Pilot)"));
    }
    #[test]
    fn rejects_invalid_format() {
        assert!(HeroDatabase::parse(r#"{"format_version":2,"database_version":"x","heroes":{}}"#).is_err());
    }
}
