//! Pool eligibility for recommendations and personal builds.
use crate::hero_stats::PoolMinion;
use std::collections::BTreeMap;
pub(crate) fn available(card: &PoolMinion, races: Option<&BTreeMap<String, bool>>) -> bool {
    let complete = races.is_some_and(|m| m.values().filter(|&&v| v).count() == 5);
    card.races.is_empty()
        || card
            .races
            .iter()
            .any(|r| r == "ALL" || races.and_then(|m| m.get(r)).copied().unwrap_or(!complete))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_confirmed_exclusions_hide_cards() {
        let mut card = PoolMinion {
            id: "test".into(),
            golden: None,
            races: vec!["BEAST".into(), "DRAGON".into()],
        };
        let mut races = BTreeMap::from([("BEAST".into(), false)]);
        assert!(available(&card, Some(&races)));
        races.insert("DRAGON".into(), false);
        assert!(!available(&card, Some(&races)));
        let complete = ["NAGA", "ABERRATION", "MECHANICAL", "PIRATE", "MURLOC"]
            .into_iter()
            .map(|r| (r.to_owned(), true))
            .collect();
        assert!(!available(&card, Some(&complete)));
        card.races.clear();
        assert!(available(&card, Some(&races)));
    }
}
