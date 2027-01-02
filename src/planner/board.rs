use super::{Build, RecruitCard, RecruitSnapshot, direction};
use crate::{strength, tribes};

#[derive(Default, Debug, Clone, Copy)]
pub(super) struct Board {
    pub race: Option<&'static str>,
    pub count: usize,
    pub invested: bool,
    pub growing: usize,
    pub scaling: bool,
}

impl Board {
    pub fn read(s: &RecruitSnapshot) -> Self {
        let mut count = 0;
        let mut dominant = None;
        for &(race, _) in tribes::TRIBES {
            let n = s
                .board
                .iter()
                .filter(|c| !c.spell && c.race.as_deref() == Some(race))
                .count();
            if n >= 3 && n >= count {
                dominant = (n > count).then_some(race);
                count = n;
            }
        }
        let allies = s
            .board
            .iter()
            .filter(|c| !c.spell && dominant.is_none_or(|r| c.race.as_deref() == Some(r)));
        let growing = allies
            .clone()
            .filter(|c| s.actions.growing.contains(&c.entity_id))
            .count();
        let scaling = growing >= 2
            || allies.clone().any(direction::is_engine)
            || (strength::next_two(&s.board) != [0, 0]
                && allies
                    .clone()
                    .any(|c| strength::lost_growth(&s.board, c, None) > 0));
        let majority_power = strength::total(&s.board).is_some_and(|total| {
            total > 0. && allies.filter_map(strength::power).sum::<f64>() >= total * 0.6
        });
        // A clear type can guide early purchases. Require more evidence before
        // discarding speculative guides, especially on a partially filled board.
        let invested = if dominant.is_some() {
            scaling
                || count >= 5
                || (s.board.len() >= 5 && majority_power && (count >= 4 || s.turn >= 8))
        } else {
            s.board.len() >= 5 && growing >= 3
        };
        Self {
            race: dominant,
            count,
            invested,
            growing,
            scaling,
        }
    }

    pub fn fits<'a>(
        &self,
        b: &Build,
        board: &'a [RecruitCard],
        name: &impl Fn(&'a RecruitCard) -> &'a str,
    ) -> bool {
        let Some(race) = self.race else { return true };
        if self.invested && super::menagerie::named(&b.title) {
            return false;
        }
        if !b.has_race(race) && b.race.is_some() {
            // A few early bodies should not outweigh two distinct pieces of
            // another tribe's actual core. Shop cards and duplicates don't count.
            return !self.invested
                && b.core
                    .iter()
                    .filter(|key| {
                        board.iter().any(|c| {
                            !c.spell
                                && c.race.as_deref() == b.race
                                && b.matches_card(key, c.card_id.as_deref(), name(c))
                        })
                    })
                    .take(2)
                    .count()
                    == 2;
        }
        // Shared economy pieces alone cannot establish the other half of a hybrid.
        b.guide.as_ref().is_none_or(|guide| {
            guide.races.iter().all(|&other| {
                other == race
                    || board.iter().any(|c| {
                        !c.spell
                            && c.race.as_deref() == Some(other)
                            && b.has_core(c.card_id.as_deref(), name(c))
                    })
            })
        })
    }
}
