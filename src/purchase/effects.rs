//! Verified interactions shared by shop and Discover. Match the catalogue
//! wording before promising the effect of a particular card.
use super::*;
use crate::hero_stats::Aliases;

pub(super) fn spell_target<'a>(
    s: &'a RecruitSnapshot,
    c: &RecruitCard,
    focus: &Focus,
) -> Option<&'a RecruitCard> {
    focus
        .spell_target(s, c)
        .or_else(|| match c.card_id.as_deref()? {
            "BG28_814" => echoing_roar_target(s, focus),
            _ => None,
        })
        .filter(|b| b.slot > 0)
}

pub(super) fn interaction<'a>(
    card: &RecruitCard,
    s: &'a RecruitSnapshot,
    db: &Aliases,
    linked: &mut Vec<&'a RecruitCard>,
) -> Option<(&'static str, String)> {
    let text = |c: &RecruitCard| db.faces.get(c.card_id.as_ref()?).map(|f| f.text.as_str());
    let id = card.card_id.as_deref()?;
    match (id, text(card)?) {
        ("BG26_ICC_901", "Your end of turn effects trigger twice.")
            if !s.board.iter().any(|b| {
                matches!(
                    b.card_id.as_deref(),
                    Some("BG26_ICC_901" | "BG26_ICC_901_G")
                )
            }) =>
        {
            linked.extend(
                s.board
                    .iter()
                    .filter(|b| text(b).is_some_and(|t| t.starts_with("At the end of your turn,"))),
            );
            let first = linked.first()?;
            let n = linked.len();
            let reason = if n == 1
                && first.card_id.as_deref() == Some("BG37_012")
                && text(first) == Some("At the end of your turn, get a random Chromadrake.")
            {
                let name = db
                    .localized_name("BG37_012")
                    .unwrap_or(tr!("Путешественница", "Twilight Traverser"));
                tf!(
                    "{name} даст двух драконов вместо одного в конце хода.",
                    "{name} gives two Dragons instead of one at turn end."
                )
            } else {
                tf!(
                    "Удвоит эффекты конца хода у существ на столе · {n}.",
                    "Doubles end-of-turn effects on your board · {n} minions."
                )
            };
            Some((tr!("Конец хода ×2", "End of turn ×2"), reason))
        }
        ("BG_LOE_077", "Your Battlecries trigger twice.")
            if !s.board.iter().any(|b| {
                matches!(
                    b.card_id.as_deref(),
                    Some("BG_LOE_077" | "TB_BaconUps_045" | "BG_LOE_077_G")
                )
            }) =>
        {
            linked.extend(
                s.actions
                    .hand_minions
                    .iter()
                    .filter(|b| text(b).is_some_and(|t| t.starts_with("Battlecry:"))),
            );
            let n = linked.len();
            (n > 0).then(|| {
                (
                    tr!("Кличи ×2", "Battlecries ×2"),
                    tf!(
                        "Удвоит боевые кличи карт в руке · {n}.",
                        "Doubles Battlecries in your hand · {n} cards."
                    ),
                )
            })
        }
        (
            "BG37_318",
            "At the end of your turn, give a friendly minion of each type +3/+3 and improve this.",
        ) if s.board.iter().any(|b| b.race.is_some()) => {
            linked.extend(s.board.iter().filter(|b| b.race.is_some()));
            Some((
                tr!("По расам", "Each type"),
                tr!(
                    "В конце хода даст +3/+3 одному существу каждой расы.",
                    "At turn end, gives +3/+3 to one minion of each type."
                )
                .into(),
            ))
        }
        ("BG34_636t", "Battlecry: Give your other Dragons +1/+3.")
        | ("BG34_637t", "Battlecry: Give your other Dragons +3/+1.") => {
            linked.extend(
                s.board
                    .iter()
                    .filter(|b| matches!(b.race.as_deref(), Some("DRAGON" | "ALL"))),
            );
            let n = linked.len();
            let buff = if id == "BG34_636t" { "+1/+3" } else { "+3/+1" };
            (n > 0).then(|| {
                (
                    tr!("Драконам", "Dragons"),
                    tf!(
                        "Даст {buff} каждому дракону на столе · целей {n}.",
                        "Gives each Dragon on board {buff} · {n} targets."
                    ),
                )
            })
        }
        _ => None,
    }
}
