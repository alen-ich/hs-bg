use super::*;

impl OpponentPreview<'_> {
    pub(crate) fn title(&self) -> String {
        let fallback = self
            .hero
            .map(crate::i18n::name)
            .unwrap_or_else(|| tf!("Соперник №{}", "Opponent #{}", self.player));
        self.hero_id
            .map_or_else(|| fallback.clone(), |id| crate::i18n::card(id, &fallback))
    }

    pub(crate) fn info(&self) -> String {
        let mut parts = vec![];
        if let Some(t) = self.tier {
            parts.push(tf!("Таверна {t}", "Tier {t}"));
        }
        if let Some(n) = self.triples {
            parts.push(tf!("Триплеты {n}", "Triples {n}"));
        }
        parts.join(" · ")
    }

    pub(crate) fn age(&self) -> Option<u32> {
        self.current_turn?.checked_sub(self.board?.turn)
    }

    pub(crate) fn stale(&self) -> bool {
        self.age().is_some_and(|a| a > 3)
    }

    pub(crate) fn last_seen(&self) -> String {
        let Some(b) = self.board else {
            return tr!("Стол ещё не видели", "Board not seen yet").into();
        };
        let t = b.turn;
        match self.age() {
            Some(0) => tf!("Ход {t} · начало боя", "Turn {t} · combat opening"),
            Some(1) => tf!("Видели ход назад · ход {t}", "Seen last turn · turn {t}"),
            Some(n @ 2..=3) => tf!(
                "Видели {n} хода назад · ход {t}",
                "Seen {n} turns ago · turn {t}"
            ),
            Some(_) => tf!("Данные устарели · ход {t}", "Outdated board · turn {t}"),
            None => tf!("Ход {t}", "Turn {t}"),
        }
    }
}

pub(crate) fn composition(board: &OpponentBoard) -> String {
    if board.cards.is_empty() {
        return tr!("Пустой стол", "Empty board").into();
    }
    let mut counts = std::collections::BTreeMap::new();
    for race in board
        .cards
        .iter()
        .filter_map(|c| c.race.as_deref())
        .filter(|r| crate::tribes::name(r).is_some())
    {
        *counts.entry(race).or_insert(0) += 1;
    }
    let best = counts.values().max().copied().unwrap_or(0);
    let mut leaders = counts.into_iter().filter(|(_, n)| *n == best);
    match (leaders.next(), leaders.next()) {
        (Some((r, n)), None) if n >= 2 => format!("{} ×{n}", crate::hud::tribe(r)),
        _ => tf!("Карт {}", "Cards {}", board.cards.len()),
    }
}

pub(crate) fn special(art: &Art, c: &RecruitCard) -> Option<&'static str> {
    let id = c.card_id.as_deref();
    if crate::planner::hits_neighbors(c, art.face(id).map_or("", |f| &f.text)) {
        return Some(tr!("Удар по соседям", "Cleave"));
    }
    match id {
        Some("BG27_017" | "BG27_017_G") => Some(tr!("Удар по соседу", "Hits one neighbor")),
        Some("BG25_354" | "BG25_354_G") => Some(tr!("Усиление хрипов", "Extra Deathrattles")),
        _ => None,
    }
}

pub(crate) fn changes<'a>(p: &OpponentPreview<'a>) -> (String, Vec<&'a RecruitCard>) {
    let Some((b, prev)) = p
        .board
        .zip(p.previous)
        .filter(|(b, prev)| b.player == prev.player && b.turn > prev.turn)
    else {
        return Default::default();
    };
    if b.cards
        .iter()
        .chain(&prev.cards)
        .any(|c| c.card_id.is_none())
    {
        return (tr!("Неполные данные", "Incomplete data").into(), vec![]);
    }
    let added = b.added_since(prev);
    let n = added.len();
    let gone = prev.cards.len() + n - b.cards.len();
    let t = prev.turn;
    let summary = match (n, gone) {
        (0, 0) => tf!("Те же карты, что на ходу {t}", "Same cards as turn {t}"),
        (0, _) => tf!("С хода {t} · ушло {gone}", "Since turn {t} · gone {gone}"),
        (_, 0) => tf!("С хода {t} · новых {n}", "Since turn {t} · added {n}"),
        _ => tf!(
            "С хода {t} · новых {n} · ушло {gone}",
            "Since turn {t} · added {n} · gone {gone}"
        ),
    };
    (summary, added)
}
