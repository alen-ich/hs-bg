use super::{Focus, Pivot, RecruitCard, RecruitSnapshot, Role};
use std::collections::BTreeSet;

fn base(card: &RecruitCard) -> &str {
    let id = card.card_id.as_deref().unwrap_or_default();
    id.strip_suffix("_G").unwrap_or(id)
}

fn payoff(card: &RecruitCard) -> bool {
    // Mantid Queen, Eclectic Musician, The Last One Standing and
    // Gatekeeper Amalgam (casts Misplaced Tea Set on a targeted spell).
    matches!(
        base(card),
        "BG22_402" | "BG37_318" | "BG34_320" | "BG36_640"
    )
}

pub(super) fn named(title: &str) -> bool {
    let title = title.to_lowercase();
    ["menagerie", "солянк", "разные расы"]
        .iter()
        .any(|k| title.contains(k))
}

pub(super) fn detected(board: &[RecruitCard]) -> bool {
    if board.len() < 5 {
        return false;
    }
    let mut races = BTreeSet::new();
    let mut anchors = BTreeSet::new();
    for c in board.iter().filter(|c| !c.spell) {
        if let Some(race) = c
            .race
            .as_deref()
            .filter(|r| crate::tribes::name(r).is_some())
        {
            races.insert(race);
        }
        if payoff(c) {
            anchors.insert(base(c));
        }
    }
    // ALL, typeless cards, repeated types and golden copies cannot pad the count.
    (races.len() >= 4 && !anchors.is_empty()) || (races.len() >= 3 && anchors.len() >= 2)
}

pub(super) fn gatekeeper(s: &RecruitSnapshot) -> Option<&RecruitCard> {
    s.board
        .iter()
        .filter(|c| !c.spell && base(c) == "BG36_640" && c.slot > 0)
        .max_by_key(|c| c.card_id.as_deref() == Some("BG36_640_G"))
}

pub(super) fn apply(
    focus: &mut Focus,
    s: &RecruitSnapshot,
    offers: &[RecruitCard],
    has_build: bool,
) -> Pivot {
    focus.menagerie = true;
    focus.established = true;
    focus.race = None;
    if !has_build {
        focus.title = Some(tr!("Солянка", "Menagerie").into());
    }
    let amalgam = gatekeeper(s);
    let end_of_turn = s
        .board
        .iter()
        .any(|c| matches!(base(c), "BG37_318" | "BG32_821"));
    for c in s
        .board
        .iter()
        .chain(offers)
        .chain(&s.actions.playable)
        .filter(|c| !c.spell)
    {
        let Some(id) = c.card_id.as_ref() else {
            continue;
        };
        let role = if payoff(c) {
            if s.board.iter().any(|b| base(b) == base(c)) {
                Role::Core
            } else {
                Role::MissingCore
            }
        } else if (amalgam.is_some() && base(c) == "BG32_821")
            || (end_of_turn && base(c) == "BG26_ICC_901")
        {
            Role::Support
        } else {
            continue;
        };
        focus.roles.entry(id.clone()).or_insert(role);
    }
    let reason = if let Some(target) = amalgam {
        tf!(
            "Направляй усиления на амальгаму №{} на столе",
            "Target Amalgam #{} on board with buffs",
            target.slot
        )
    } else {
        tr!(
            "Ищи усиления для существ разных рас",
            "Find buffs for multiple minion types"
        )
        .into()
    };
    Pivot {
        title: focus
            .title
            .clone()
            .unwrap_or_else(|| tr!("Солянка", "Menagerie").into()),
        reason,
    }
}
