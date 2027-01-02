use crate::recruit::{OpponentBoard, RecruitCard, RecruitSnapshot};

#[derive(Debug)]
pub(crate) struct Counter {
    pub turn: u32,
    pub threat: &'static str,
    pub label: &'static str,
    pub answer: &'static str,
    pub slot: Option<u32>,
    target: Option<u32>,
}

impl Counter {
    pub fn matches(&self, c: &RecruitCard) -> bool {
        self.target == Some(c.entity_id) && c.entity_id != 0
    }
}

// This is an optional tech choice based on an observed board, not a prediction.
pub(crate) fn suggest(
    s: &RecruitSnapshot,
    opponent: Option<&OpponentBoard>,
    available: impl Fn(&str) -> bool,
) -> Option<Counter> {
    let o = opponent?;
    if !o.recent(s.turn) || o.cards.is_empty() {
        return None;
    }
    let shields = o.cards.iter().filter(|c| c.combat.divine_shield).count();
    let reborn = o.cards.iter().filter(|c| c.combat.reborn).count();
    let high = s.board.iter().filter_map(|c| c.attack).max()?.max(10);
    let large = o.cards.iter().any(|c| {
        !c.combat.divine_shield && c.health.is_some_and(|h| i64::from(h) > i64::from(high) * 2)
    });
    let safe_aoe = s
        .board
        .iter()
        .all(|c| !c.combat.divine_shield && c.health.is_some_and(|hp| hp > 3));
    let mut options = Vec::new();
    if o.cards.iter().any(|c| c.combat.taunt && c.combat.venomous) {
        options.push((
            "BG25_016",
            tr!("Провокация с ядом", "Venomous Taunt"),
            tr!("Против яда", "Vs Venom"),
            tr!(
                "Син'дорай-снайпер · сними яд до размена",
                "Sin'dorei Straight Shot · strip Venomous before trading"
            ),
        ));
    }
    if shields >= 2 && safe_aoe {
        options.push((
            "BG36_620",
            tr!("Несколько щитов", "Multiple shields"),
            tr!("Против щитов", "Vs shields"),
            tr!(
                "Бум-бокс · 3 урона обеим сторонам",
                "Boom-in-a-Box · 3 damage to both sides"
            ),
        ));
    }
    let shield_target = shields >= 2
        || o.cards
            .iter()
            .any(|c| c.combat.taunt && c.combat.divine_shield);
    if shield_target || reborn >= 2 || o.cards.iter().any(|c| c.combat.taunt && c.combat.reborn) {
        options.push((
            "BG25_016",
            if shield_target {
                tr!("Божественный щит", "Divine Shield")
            } else {
                tr!("Перерождение", "Reborn")
            },
            if shield_target {
                tr!("Против щитов", "Vs shields")
            } else {
                tr!("Сними эффект", "Vs Reborn")
            },
            tr!(
                "Син'дорай-снайпер · снимает эффекты цели",
                "Sin'dorei Straight Shot · strips target effects"
            ),
        ));
    }
    if large {
        options.push((
            "BG23_318",
            tr!("Крупная цель без щита", "Large unshielded target"),
            tr!("Против гиганта", "Vs big minion"),
            tr!(
                "Лирой · уничтожает своего убийцу",
                "Leeroy · destroys its killer"
            ),
        ));
        options.push((
            "BGS_131",
            tr!("Крупная цель без щита", "Large unshielded target"),
            tr!("Против гиганта", "Vs big minion"),
            tr!("Смертоносная спора · яд", "Deadly Spore · Venomous"),
        ));
    }
    if o.cards.len() >= 5 && o.cards.iter().any(|c| c.combat.taunt) {
        options.push((
            "BG26_817",
            tr!("Плотный стол с провокацией", "Crowded board with Taunt"),
            tr!("Бей по соседям", "Cleave"),
            tr!(
                "Коллекционер мечей · удар по соседям",
                "Blade Collector · cleave"
            ),
        ));
    }
    let same = |c: &RecruitCard, id: &str| {
        c.card_id
            .as_deref()
            .is_some_and(|key| key.strip_suffix("_G").unwrap_or(key) == id)
    };
    let mut fallback = None;
    for (id, threat, label, answer) in options {
        if s.board
            .iter()
            .chain(&s.actions.playable)
            .any(|c| same(c, id))
        {
            continue;
        }
        let offer = s
            .shop
            .iter()
            .find(|c| !c.spell && same(c, id) && c.slot > 0);
        let counter = Counter {
            turn: o.turn,
            threat,
            label,
            answer,
            slot: offer.map(|c| c.slot),
            target: offer.map(|c| c.entity_id),
        };
        if offer.is_some() {
            return Some(counter);
        }
        if available(id) {
            fallback.get_or_insert(counter);
        }
    }
    fallback
}
