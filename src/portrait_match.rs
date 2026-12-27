//! Resolution-independent grayscale portrait matching primitives.
//! Input images must be cropped to the same portrait bounds. This is an
//! offline baseline, not yet connected to capture or the region editor.

#[derive(Clone, Debug)]
pub struct Portrait {
    pub hero: String,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub hero: String,
    /// Mean absolute pixel error, normalized to 0..=1 (lower is better).
    pub distance: f32,
}

/// Compare equally sized grayscale crops. Reject empty and mismatched inputs.
pub fn distance(a: &[u8], b: &[u8]) -> Option<f32> {
    if a.is_empty() || a.len() != b.len() { return None; }
    let sum: u64 = a.iter().zip(b).map(|(&x, &y)| u64::from(x.abs_diff(y))).sum();
    Some(sum as f32 / (a.len() as f32 * 255.0))
}

/// Rank reference crops by distance. Multiple references per hero are
/// collapsed to that hero's best score. Invalid crops are skipped.
pub fn rank(crop: &[u8], references: &[Portrait]) -> Vec<Match> {
    use std::collections::BTreeMap;
    let mut best = BTreeMap::<String, f32>::new();
    for reference in references {
        if reference.hero.trim().is_empty() { continue; }
        if let Some(d) = distance(crop, &reference.pixels) {
            best.entry(reference.hero.clone()).and_modify(|v| *v = v.min(d)).or_insert(d);
        }
    }
    let mut matches: Vec<_> = best.into_iter().map(|(hero, distance)| Match { hero, distance }).collect();
    matches.sort_by(|a,b| a.distance.total_cmp(&b.distance).then_with(|| a.hero.cmp(&b.hero)));
    matches
}

/// Accept only a sufficiently close, unambiguous best match. Thresholds
/// must be calibrated on actual scoreboard crops, not assumed universal.
pub fn accepted(matches: &[Match], max_distance: f32, min_margin: f32) -> Option<&Match> {
    if !max_distance.is_finite() || !min_margin.is_finite()
        || max_distance < 0.0 || max_distance > 1.0 || min_margin < 0.0 { return None; }
    let first = matches.first()?;
    if !first.distance.is_finite() || first.distance > max_distance { return None; }
    if let Some(second) = matches.get(1) {
        if !second.distance.is_finite() || second.distance <= first.distance || second.distance - first.distance < min_margin { return None; }
    }
    Some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_dimensions() {
        assert_eq!(distance(&[], &[]), None);
        assert_eq!(distance(&[1], &[1,2]), None);
    }
    #[test]
    fn ranks_and_deduplicates() {
        let refs = vec![
            Portrait { hero: "A".into(), pixels: vec![0,0] },
            Portrait { hero: "A".into(), pixels: vec![10,10] },
            Portrait { hero: "B".into(), pixels: vec![255,255] },
        ];
        let ranked = rank(&[0,0], &refs);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].hero, "A");
        assert_eq!(ranked[0].distance, 0.0);
        assert!(accepted(&ranked, 0.1, 0.1).is_some());
    }
    #[test]
    fn rejects_ambiguous_matches() {
        let matches = vec![Match { hero: "A".into(), distance: 0.1 },
            Match { hero: "B".into(), distance: 0.11 }];
        assert!(accepted(&matches, 0.2, 0.05).is_none());
    }
}

/// A conservative decision with the best and runner-up retained for preview.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub best: Option<Match>,
    pub runner_up: Option<Match>,
    pub accepted: bool,
}

/// Rank once and retain diagnostic scores even when the result is rejected.
/// A single known hero cannot establish a margin against another hero.
pub fn decide(crop: &[u8], references: &[Portrait], max_distance: f32, min_margin: f32) -> Decision {
    let matches = rank(crop, references);
    let accepted = matches.len() >= 2 && accepted(&matches, max_distance, min_margin).is_some();
    Decision { best: matches.first().cloned(), runner_up: matches.get(1).cloned(), accepted }
}

#[cfg(test)]
mod decision_tests {
    use super::*;
    #[test]
    fn unknown_and_single_hero_are_not_accepted() {
        assert!(!decide(&[], &[], 0.1, 0.05).accepted);
        let refs = vec![Portrait { hero: "A".into(), pixels: vec![0] }];
        assert!(!decide(&[0], &refs, 0.1, 0.05).accepted);
    }
    #[test]
    fn ambiguous_result_keeps_diagnostics() {
        let refs = vec![
            Portrait { hero: "A".into(), pixels: vec![0] },
            Portrait { hero: "B".into(), pixels: vec![0] },
        ];
        let d = decide(&[0], &refs, 0.1, 0.05);
        assert!(!d.accepted);
        assert!(d.best.is_some() && d.runner_up.is_some());
    }
    #[test]
    fn clear_result_is_accepted() {
        let refs = vec![
            Portrait { hero: "A".into(), pixels: vec![0] },
            Portrait { hero: "B".into(), pixels: vec![255] },
        ];
        assert!(decide(&[0], &refs, 0.1, 0.05).accepted);
    }
}
