use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::hero_log::{number, token};

pub(crate) mod recording;

// A summoned attacker can have only a numeric Entity. Never borrow the
// target's id when both references are on the same BLOCK_START line.
fn block_entity(event: &str) -> Option<u32> {
    let (_, reference) = event.split_once(" Entity=")?;
    if let Some(details) = reference.strip_prefix('[') {
        number(details.split_once(']')?.0, "id=")
    } else {
        reference.split_ascii_whitespace().next()?.parse().ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecruitSnapshot {
    pub(crate) turn: u32,
    pub(crate) tier: Option<i32>,
    pub(crate) gold: Option<i32>,
    pub(crate) effective_health: Option<i32>,
    pub(crate) upgrade: Option<TavernUpgrade>,
    pub(crate) roll_cost: Option<i32>,
    pub(crate) hero_power: Option<HeroPowerAction>,
    pub(crate) board: Vec<RecruitCard>,
    pub(crate) shop: Vec<RecruitCard>,
    pub(crate) excavation_ready: bool,
    pub(crate) hand_triples: Vec<u32>,
    pub(crate) actions: TurnOptions,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TurnOptions {
    // Projection only. The option was explicitly rejected for insufficient gold.
    pub(crate) short_upgrade: Option<TavernUpgrade>,
    pub(crate) short_power: Option<HeroPowerAction>,
    pub(crate) power_uses: u32,
    pub(crate) power_targets: PowerTargets,
    pub(crate) power_funded_by_sale: bool,
    pub(crate) sell: Vec<u32>,
    pub(crate) playable: Vec<RecruitCard>,
    pub(crate) freeze: bool,
    pub(crate) frozen: Vec<u32>,
    // Ownership is separate from legal play options, especially with a full board.
    pub(crate) hand_minions: Vec<RecruitCard>,
    pub(crate) hand_size: usize,
    pub(crate) growing: Vec<u32>,
    pub(crate) activations: Vec<Activation>,
    pub(crate) threatened: bool,
    pub(crate) counters: Counters,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Activation {
    entity: u32,
    cost: u32,
    first_option: u32,
    confirmed: bool,
    valid_target: Option<bool>,
}

// A rejected option often omits all its target rows. Keep the last evidence
// for the same active power this turn, never as permission to activate it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum PowerTargets {
    #[default]
    Unknown,
    Untargeted,
    Required(Vec<u32>),
}

impl RecruitSnapshot {
    pub(crate) fn activations(&self) -> impl Iterator<Item = (&RecruitCard, u32)> {
        self.board.iter().filter_map(|c| {
            let a = self
                .actions
                .activations
                .iter()
                .find(|a| a.entity == c.entity_id)?;
            (a.confirmed
                && a.valid_target != Some(false)
                && (a.cost == 0 || self.gold.is_some_and(|g| g >= 0 && g as u32 >= a.cost)))
            .then_some((c, a.cost))
        })
    }

    fn inherit_power_context(&mut self, previous: &Self, active: &str) {
        let old = previous
            .hero_power
            .as_ref()
            .or(previous.actions.short_power.as_ref());
        if self.turn != previous.turn || old.is_none_or(|p| p.card_id != active) {
            return;
        }
        self.actions.power_targets = previous.actions.power_targets.clone();
        if let PowerTargets::Required(ids) = &mut self.actions.power_targets {
            // A purchased shop target may have changed sides, or transformed.
            ids.retain(|id| {
                [(&previous.board, &self.board), (&previous.shop, &self.shop)]
                    .into_iter()
                    .any(|(then, now)| {
                        let target = |c: &&RecruitCard| c.entity_id == *id;
                        then.iter()
                            .find(target)
                            .zip(now.iter().find(target))
                            .is_some_and(|(a, b)| a.card_id == b.card_id)
                    })
            });
        }
        // Only continue a sale plan if a sellable minion disappeared and the
        // actual balance rose. The next options must still accept the power.
        self.actions.power_funded_by_sale = previous.actions.short_power.is_some()
            && self
                .gold
                .zip(previous.gold)
                .is_some_and(|(now, before)| now > before)
            && previous
                .actions
                .sell
                .iter()
                .any(|id| !self.board.iter().any(|c| c.entity_id == *id));
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Counters {
    tavern_casts: i32,
    free: i32,
    next_gold: i32,
    spells: [i32; 2],
    gems: [i32; 2],
    shop: [i32; 2],
    undead: i32,
    beasts: [i32; 2],
}

impl Counters {
    pub(crate) fn free_rolls(&self) -> i32 {
        self.free
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.free > 0 {
            out.push(tf!("Бесплатных роллов {}", "Free refreshes {}", self.free));
        }
        if self.next_gold > 0 {
            out.push(tf!(
                "След. ход +{} зол.",
                "Next turn +{} gold",
                self.next_gold
            ));
        }
        for (label, [a, h]) in [
            (tr!("Спеллы", "Spells"), self.spells),
            (tr!("Самоцветы", "Blood Gems"), self.gems),
            (tr!("Таверна", "Tavern"), self.shop),
            (tr!("Звери", "Beasts"), self.beasts),
        ] {
            if a > 0 || h > 0 {
                out.push(format!("{label} +{a}/+{h}"));
            }
        }
        if self.undead > 0 {
            out.push(tf!("Нежить +{} атаки", "Undead +{} Attack", self.undead));
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HeroPowerAction {
    pub(crate) card_id: String,
    pub(crate) name: String,
    pub(crate) cost: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TavernUpgrade {
    pub(crate) tier: i32,
    pub(crate) cost: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct RecruitCard {
    pub(crate) entity_id: u32,
    pub(crate) slot: u32,
    pub(crate) card_id: Option<String>,
    pub(crate) attack: Option<i32>,
    pub(crate) health: Option<i32>,
    pub(crate) spell: bool,
    pub(crate) tavern_tier: Option<u8>,
    pub(crate) sell_value: Option<i32>,
    pub(crate) buy_cost: Option<i32>,
    pub(crate) health_cost: Option<i32>,
    // Only for an explicit insufficient-gold rejection. Never an executable buy.
    pub(crate) short_cost: Option<i32>,
    pub(crate) race: Option<String>,
    pub(crate) triple_id: Option<u32>,
    pub(crate) combat: CombatTraits,
    // Capture the per-card amount before combat. Do not use later buff events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) elemental_buff: Option<[i32; 2]>,
    #[serde(default)]
    pub(crate) battle_values: [i32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) resilient: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stealth: Option<bool>,
}

pub(crate) const EXCAVATION: &str = "BG28_571";
// An upgrade target belongs to the ordinary copy. It is not proof of a triple.
fn golden_label(id: &str) -> Option<&'static str> {
    match id {
        "BG32_236" => Some(tr!("Золотая", "Golden")),
        id if id.ends_with("_G") || id.starts_with("TB_BaconUps_") => {
            Some(tr!("Триплет", "Triple"))
        }
        _ => None,
    }
}

impl RecruitCard {
    pub(crate) fn finish(&self) -> Option<&'static str> {
        self.card_id.as_deref().and_then(golden_label)
    }
    pub(crate) fn effects(&self) -> impl Iterator<Item = &'static str> {
        let c = self.combat;
        [
            (c.divine_shield, tr!("Божественный щит", "Divine Shield")),
            (c.taunt, tr!("Провокация", "Taunt")),
            (c.reborn, tr!("Перерождение", "Reborn")),
            (c.poisonous, tr!("Ядовитость", "Poisonous")),
            (c.venomous && !c.poisonous, tr!("Яд", "Venomous")),
            (c.windfury, tr!("Неистовство ветра", "Windfury")),
            (c.deathrattle, tr!("Предсмертный хрип", "Deathrattle")),
            (c.magnetic, tr!("Магнетизм", "Magnetic")),
            (self.stealth == Some(true), tr!("Маскировка", "Stealth")),
            (self.resilient == Some(true), tr!("Стойкость", "Persistent")),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
    }
    pub(crate) fn price_label(&self) -> Option<String> {
        self.health_cost
            .map(|hp| tf!("{hp} ОЗ", "{hp} HP"))
            .or_else(|| {
                self.buy_cost
                    .or(self.short_cost)
                    .map(|n| tf!("{n} зол.", "{n} gold"))
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpponentBoard {
    pub(crate) undead_bonus: i32,
    pub(crate) player: u32,
    pub(crate) turn: u32,
    pub(crate) cards: Vec<RecruitCard>,
}

impl OpponentBoard {
    pub(crate) fn recent(&self, turn: u32) -> bool {
        (1..=3).contains(&turn.saturating_sub(self.turn))
    }

    pub fn added_since<'a>(&'a self, old: &Self) -> Vec<&'a RecruitCard> {
        if self.player != old.player
            || self
                .cards
                .iter()
                .chain(&old.cards)
                .any(|c| c.card_id.is_none())
        {
            return vec![];
        }
        let mut prior = old.cards.iter().map(|c| &c.card_id).collect::<Vec<_>>();
        self.cards
            .iter()
            .filter(|c| {
                if let Some(i) = prior.iter().position(|id| **id == c.card_id) {
                    prior.swap_remove(i);
                    false
                } else {
                    true
                }
            })
            .collect()
    }
    fn stronger_than(&self, board: &[RecruitCard], turn: u32) -> bool {
        use crate::strength::total;
        (1..=2).contains(&turn.saturating_sub(self.turn))
            && !board.is_empty()
            && total(&self.cards)
                .zip(total(board))
                .is_some_and(|(a, b)| a > b * 1.4)
    }
}

#[derive(Default)]
pub(crate) struct OpponentPreview<'a> {
    pub(crate) player: u32,
    pub(crate) hero: Option<&'a str>,
    pub(crate) hero_id: Option<&'a str>,
    pub(crate) board: Option<&'a OpponentBoard>,
    pub(crate) previous: Option<&'a OpponentBoard>,
    pub(crate) current_turn: Option<u32>,
    pub(crate) tier: Option<i32>,
    pub(crate) triples: Option<u32>,
    pub(crate) next: bool,
    pub(crate) stronger: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CombatTraits {
    pub(crate) divine_shield: bool,
    pub(crate) magnetic: bool,
    pub(crate) reborn: bool,
    pub(crate) taunt: bool,
    pub(crate) venomous: bool,
    pub(crate) poisonous: bool,
    pub(crate) windfury: bool,
    pub(crate) deathrattle: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TimewarpShop {
    pub(crate) chronum: Option<i32>,
    pub(crate) visit: Option<u32>,
    pub(crate) context: Option<RecruitSnapshot>,
    pub(crate) offers: Vec<RecruitCard>,
}

pub(crate) enum RecruitView<'a> {
    Waiting,
    Timewarp(&'a TimewarpShop),
    Tavern(&'a RecruitSnapshot),
    Combat(Option<&'a RecruitSnapshot>),
}

#[derive(Default)]
struct Entity {
    creator: Option<u32>,
    set_aside: bool,
    secret: bool,
    shields: u8,
    component: u32,
    deity_id: u32,
    deity_stats: [i32; 2],
    card_id: Option<String>,
    controller: Option<u32>,
    player_id: Option<u32>,
    kind: CardKind,
    in_play: bool,
    in_hand: bool,
    frozen: bool,
    slot: u32,
    attack: Option<i32>,
    health: Option<i32>,
    armor: i32,
    damage: i32,
    player_tier: Option<i32>,
    triples: Option<u32>,
    next_player: Option<u32>,
    script: [i32; 2],
    resilient: Option<bool>,
    stealth: Option<bool>,
    attached: Option<u32>,
    tavern_tier: Option<u8>,
    hero: Option<u32>,
    hero_power: Option<u32>,
    power_uses: u32,
    turn: Option<u32>,
    resources: Option<i32>,
    resources_used: i32,
    temp_resources: i32,
    cost: Option<i32>,
    buy_target: Option<u32>,
    sell_value: Option<i32>,
    exhausted: bool,
    has_activate: bool,
    interactable: bool,
    activate_cost: u32,
    costs_health: bool,
    race: Option<String>,
    triple_id: Option<u32>,
    combat: CombatTraits,
}

#[derive(Default, PartialEq, Eq)]
enum CardKind {
    #[default]
    Other,
    Minion,
    TavernSpell,
    Spell,
    Hero,
    HeroPower,
}

#[derive(Clone, Copy)]
enum BuyAction {
    Power { first_target: bool },
    Activate(u32),
    Sell,
    Minion(i32),
    Spell,
}

// GameState can already contain next turn's options during the client's attack
// animations. Keep just the first attack for display, never for action scoring.
#[derive(Default)]
enum ClientBoard {
    #[default]
    Unknown,
    Combat(std::time::Instant),
    Tavern,
}
#[derive(Default)]
struct Playback {
    board: ClientBoard,
    frame: Option<(RecruitSnapshot, crate::battle::Opening)>,
}

#[derive(Default)]
pub(crate) struct RecruitLog {
    anomaly: Option<u32>,
    playback: Playback,
    entities: HashMap<u32, Entity>,
    players: HashMap<u32, u32>,
    player_names: HashMap<String, u32>,
    card_names: HashMap<String, String>,
    game_entity: Option<u32>,
    game_seed: Option<i64>,
    current_entity: Option<u32>,
    tavern_player: Option<u32>,
    local_player: Option<u32>,
    combat_visual: bool,
    in_combat: bool,
    pending_returns: BTreeMap<u32, RecruitCard>,
    salvaged: BTreeMap<u32, RecruitCard>,
    shop_ready: bool,
    choice_open: bool,
    collecting_choices: bool,
    choice_cards: Vec<RecruitCard>,
    pub(crate) complete: bool,
    pub(crate) reviews: Vec<crate::history::Turn>,
    pub(crate) interrupted_turn: Option<u32>,
    actions_this_turn: Vec<String>,
    pub(crate) action_ids: Vec<Option<String>>,
    decision: Option<u32>,
    pending_choice: Option<crate::history::episode::Episode>,
    preparing: bool,
    pub(crate) episodes: Vec<crate::history::episode::Episode>,
    pub(crate) spending: crate::history::episode::Spending,
    pub(crate) action_kinds: Vec<crate::history::Kind>,
    combat_spells: Vec<(u32, String)>,
    final_state: Option<&'static str>,
    ended: bool,
    latest: Option<RecruitSnapshot>,
    tavern_starts: [(u32, Vec<RecruitCard>); 2],
    buy_action: Option<BuyAction>,
    timewarp_active: bool,
    timewarp_visit: Option<u32>,
    pub(crate) choice_id: Option<u32>,
    timewarp_choice: Option<u32>,
    timewarp: TimewarpShop,
    current_opponent: Option<u32>,
    // Combat buffs can use a renamed tavern player in TAG_CHANGE events.
    combat_proxy: Option<String>,
    combat_captured: bool,
    opening: Option<crate::battle::Opening>,
    finished_opening: Option<crate::battle::Opening>,
    damage_cap: Option<i32>,
    cap_enabled: Option<bool>,
    // Hero entity -> current leaderboard row. Only these few entities need a cursor lookup.
    leaderboard: BTreeMap<u32, u8>,
    player_effects: BTreeMap<u32, Counters>,
    opponents: BTreeMap<u32, Vec<OpponentBoard>>,
    last_inputs: BTreeMap<u32, crate::battle::Inputs>,
    observed_races: BTreeSet<String>,
    lobby_races: BTreeMap<String, bool>,
    manual_races: BTreeSet<String>,
    ocr_races: Option<BTreeSet<String>>,
}

impl RecruitLog {
    pub(crate) fn replay_seed(&self) -> Option<i64> {
        self.game_seed.filter(|&seed| seed != 0)
    }

    pub(crate) fn ready_to_resume(&self, old: &Self) -> bool {
        self.spatial_shop_ready()
            && self.continuity_key().is_some()
            && self
                .latest
                .as_ref()
                .is_some_and(|s| old.reviews.last().is_none_or(|t| s.turn > t.turn))
    }

    fn continuity_key(&self) -> Option<(i64, u32, u32, &str)> {
        let local = self.local_id()?;
        let hero = self.entities.get(self.players.get(&local)?)?.hero?;
        Some((
            self.game_seed.filter(|n| *n != 0)?,
            local,
            hero,
            self.local_hero_id()?,
        ))
    }

    // A reconnect publishes fresh entities and options. Only observations and
    // confirmed actions may cross the boundary, never pending purchases.
    pub(crate) fn resume_observations(&mut self, old: Self) -> bool {
        let Some(key) = self.continuity_key() else {
            return false;
        };
        let Some((before, after)) = old.latest.as_ref().zip(self.latest.as_ref()) else {
            return false;
        };
        if old.ended
            || old.continuity_key() != Some(key)
            || after.turn < before.turn
            || old.reviews.last().is_some_and(|t| t.turn >= after.turn)
        {
            return false;
        }
        self.reviews = old.reviews;
        self.interrupted_turn = Some(after.turn);
        if before.turn == after.turn {
            self.episodes = old.episodes;
            self.action_kinds = old.action_kinds;
            self.actions_this_turn = old.actions_this_turn;
            self.action_ids = old.action_ids;
        } else if (!old.episodes.is_empty() || !old.actions_this_turn.is_empty())
            && self.reviews.last().is_none_or(|t| t.turn < before.turn)
        {
            self.reviews.push(crate::history::Turn::interrupted(
                before.turn,
                old.episodes,
                old.actions_this_turn,
                old.action_ids,
            ));
        }
        if self.finished_opening.is_none() && before.turn == after.turn {
            self.finished_opening = old.finished_opening;
        }
        self.spending = old.spending;
        self.observed_races.extend(old.observed_races);
        self.lobby_races = old.lobby_races;
        self.manual_races = old.manual_races;
        self.ocr_races = old.ocr_races;
        for (player, mut boards) in old.opponents {
            let new = self.opponents.entry(player).or_default();
            boards.retain(|b| new.first().is_none_or(|n| b.turn < n.turn));
            boards.append(new);
            *new = boards;
        }
        for (id, name) in old.card_names {
            self.card_names.entry(id).or_insert(name);
        }
        true
    }

    pub(crate) fn placement(&self) -> Option<u8> {
        let hero = self
            .entities
            .get(self.players.get(&self.local_id()?)?)?
            .hero?;
        // Combat copies can keep a stale rank. HERO_ENTITY is the owner's actual hero.
        self.leaderboard.get(&hero).copied()
    }

    fn local_hero(&self) -> Option<&Entity> {
        let player = self.entities.get(self.players.get(&self.local_id()?)?)?;
        let hero = self.entities.get(&player.hero?)?;
        (hero.kind == CardKind::Hero).then_some(hero)
    }

    pub(crate) fn local_hero_id(&self) -> Option<&str> {
        self.local_hero()?.card_id.as_deref()
    }

    pub(crate) fn local_hero_power_id(&self) -> Option<&str> {
        let local = self.local_id()?;
        let active = |entity: &&Entity| {
            entity.kind == CardKind::HeroPower && entity.controller == Some(local) && entity.in_play
        };
        if let Some(power) = self
            .local_hero()
            .and_then(|hero| hero.hero_power)
            .and_then(|entity| self.entities.get(&entity))
            .filter(active)
        {
            return power.card_id.as_deref();
        }
        // Initial hero powers often lack HERO_POWER_ENTITY until a power is swapped.
        // A unique local, in-play HERO_POWER is sufficient; never guess between two.
        let mut powers = self.entities.values().filter(active);
        let power = powers.next()?;
        powers
            .next()
            .is_none()
            .then_some(power.card_id.as_deref())
            .flatten()
    }

    pub(crate) fn hero_name(&self, id: &str) -> &str {
        self.card_names
            .get(id)
            .map_or("Выбранный герой", String::as_str)
    }
    pub(crate) fn opponents(&self) -> impl Iterator<Item = &OpponentBoard> {
        self.opponents.values().filter_map(|history| history.last())
    }
    pub(crate) fn encounters(&self, player: u32) -> &[OpponentBoard] {
        self.opponents.get(&player).map_or(&[], Vec::as_slice)
    }

    fn next_player(&self) -> Option<u32> {
        if self.ended || self.in_combat || self.combat_visual {
            return None;
        }
        let local = self.local_id()?;
        self.entities
            .get(self.players.get(&local)?)?
            .next_player
            .filter(|&id| id != local && Some(id) != self.tavern_player)
    }

    pub(crate) fn next_board(&self) -> Option<&OpponentBoard> {
        self.encounters(self.next_player()?).last()
    }

    pub(crate) fn next_preview(&self) -> Option<OpponentPreview<'_>> {
        let player = self.next_player()?;
        let mut matches = self
            .leaderboard
            .iter()
            .filter(|(id, _)| self.entities.get(id).and_then(|e| e.player_id) == Some(player));
        if let Some((_, &place)) = matches.next()
            && matches.next().is_none()
            && let Some(preview) = self.opponent_at(place)
        {
            return Some(preview);
        }
        // A rank change can temporarily leave us with just the verified player ID.
        Some(self.opponent_history(player))
    }

    fn opponent_history(&self, player: u32) -> OpponentPreview<'_> {
        let history = self.encounters(player);
        let board = history.last();
        OpponentPreview {
            player,
            board,
            previous: history.iter().rev().nth(1),
            current_turn: self.latest.as_ref().map(|s| s.turn),
            next: self.next_player() == Some(player),
            stronger: board
                .zip(self.latest.as_ref())
                .is_some_and(|(enemy, ours)| enemy.stronger_than(&ours.board, ours.turn)),
            ..Default::default()
        }
    }

    pub(crate) fn opponent_at(&self, place: u8) -> Option<OpponentPreview<'_>> {
        if self.ended {
            return None;
        }
        let mut matches = self.leaderboard.iter().filter(|(_, row)| **row == place);
        let (&entity, _) = matches.next()?;
        // During a rank swap two heroes can briefly occupy the same row.
        if matches.next().is_some() {
            return None;
        }
        let hero = self.entities.get(&entity)?;
        // The tavern controls the other heroes. PLAYER_ID identifies the actual opponent.
        let player = hero.player_id?;
        if hero.kind != CardKind::Hero
            || player == self.local_id()?
            || Some(player) == self.tavern_player
        {
            return None;
        }
        Some(OpponentPreview {
            hero_id: hero.card_id.as_deref(),
            hero: hero
                .card_id
                .as_ref()
                .and_then(|id| self.card_names.get(id))
                .map(String::as_str),
            tier: hero.player_tier,
            triples: hero.triples,
            ..self.opponent_history(player)
        })
    }

    pub(crate) fn task_power(&mut self, event: &str) {
        match event {
            "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=2" => {
                self.playback.board = ClientBoard::Combat(std::time::Instant::now());
            }
            "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1"
            | "TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=1"
            | "TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE" => {
                self.end_playback();
            }
            _ if self.animating() && event.starts_with("BLOCK_START BlockType=ATTACK ") => {
                self.playback.board = ClientBoard::Combat(std::time::Instant::now());
            }
            _ => {}
        }
    }

    fn end_playback(&mut self) {
        self.playback = Playback {
            board: ClientBoard::Tavern,
            frame: None,
        };
    }

    pub(crate) fn expire_playback(&mut self, now: std::time::Instant) {
        // A truncated client sequence must not hide the next shop or final result.
        if (self.ended || !self.in_combat || self.timewarp_active)
            && let ClientBoard::Combat(last) = self.playback.board
            && now.saturating_duration_since(last).as_secs() >= 15
        {
            self.end_playback();
        }
    }

    pub(crate) fn animating(&self) -> bool {
        matches!(self.playback.board, ClientBoard::Combat(_))
    }

    pub(crate) fn playback_view(&self) -> Option<RecruitView<'_>> {
        match self.playback.board {
            ClientBoard::Combat(_) => Some(RecruitView::Combat(
                self.playback.frame.as_ref().map(|(s, _)| s),
            )),
            ClientBoard::Tavern
                if !self.ended
                    && !self.timewarp_active
                    && (self.in_combat || self.combat_visual) =>
            {
                Some(RecruitView::Waiting)
            }
            _ => None,
        }
    }

    // A complete fight can be read in one batch while the overlay catches up.
    pub(crate) fn strip_opening(&self) -> Option<&crate::battle::Opening> {
        if self.in_combat || self.animating() || self.combat_visual {
            return self
                .playback
                .frame
                .as_ref()
                .map(|(_, o)| o)
                .or(self.opening.as_ref());
        }
        self.finished_opening.as_ref()
    }

    pub(crate) fn hud_battle(&self) -> Option<crate::battle::Opening> {
        if self.animating() {
            return self.playback.frame.as_ref().map(|(_, o)| o.clone());
        }
        self.battle()
            .filter(|o| !o.live || !matches!(self.playback.board, ClientBoard::Tavern))
    }

    pub(crate) fn hud_opponent(&self) -> Option<&OpponentBoard> {
        if self.animating() {
            let (_, o) = self.playback.frame.as_ref()?;
            return self
                .encounters(o.player)
                .last()
                .filter(|b| b.turn == o.turn);
        }
        if matches!(self.playback.board, ClientBoard::Tavern) {
            return None;
        }
        self.current_opponent()
    }

    pub(crate) fn current_opponent(&self) -> Option<&OpponentBoard> {
        if self.ended || self.timewarp_active || !self.in_combat || !self.combat_captured {
            return None;
        }
        self.encounters(self.current_opponent?).last()
    }

    pub(crate) fn observed_races(&self) -> &BTreeSet<String> {
        &self.observed_races
    }

    pub(crate) fn lobby_races(&self) -> &BTreeMap<String, bool> {
        &self.lobby_races
    }

    pub(crate) fn set_race(&mut self, race: &str, available: Option<bool>) {
        if crate::tribes::name(race).is_none() {
            return;
        }
        self.manual_races.insert(race.to_owned());
        if let Some(available) = available {
            self.lobby_races.insert(race.to_owned(), available);
        } else {
            self.lobby_races.remove(race);
        }
    }

    pub(crate) fn ocr_confirmed(&self) -> bool {
        self.ocr_races.is_some()
    }

    pub(crate) fn race_source(&self, race: &str) -> &'static str {
        if self.manual_races.contains(race) {
            "Manual"
        } else if self.ocr_confirmed() {
            "OCR"
        } else {
            "—"
        }
    }

    pub(crate) fn apply_ocr_races(&mut self, races: BTreeSet<String>) -> bool {
        if races.len() != 5 || races.iter().any(|race| crate::tribes::name(race).is_none()) {
            return false;
        }
        if self.manual_races.iter().any(|race| {
            self.lobby_races
                .get(race)
                .is_some_and(|confirmed| *confirmed != races.contains(race))
        }) {
            return false;
        }
        for &(key, _) in crate::tribes::TRIBES {
            if !self.manual_races.contains(key) {
                self.lobby_races.insert(key.to_owned(), races.contains(key));
            }
        }
        self.ocr_races = Some(races);
        true
    }

    pub(crate) fn result(&self) -> Option<(&'static str, Option<&RecruitSnapshot>)> {
        self.ended.then_some((
            match self.final_state {
                Some("Победа") => tr!("Победа", "Win"),
                Some("Ничья") => tr!("Ничья", "Tie"),
                Some("Вы сдались") => tr!("Вы сдались", "You conceded"),
                _ => tr!("Матч завершён", "Match ended"),
            },
            self.latest.as_ref(),
        ))
    }

    pub(crate) fn hud_choices(&self) -> Option<(&[RecruitCard], Option<&RecruitSnapshot>)> {
        if self.animating() {
            return None;
        }
        self.choices()
    }

    pub(crate) fn choices(&self) -> Option<(&[RecruitCard], Option<&RecruitSnapshot>)> {
        (self.choice_open
            && self.collecting_choices
            && !self.timewarp_active
            && !self.ended
            && !self.in_combat
            && !self.combat_visual)
            .then_some((&self.choice_cards, self.latest.as_ref()))
    }

    pub(crate) fn spatial_shop_ready(&self) -> bool {
        self.shop_ready
            && !self.choice_open
            && !self.timewarp_active
            && !self.ended
            && !self.in_combat
            && !self.combat_visual
    }

    pub(crate) fn view(&self, confirmed_hero: bool) -> Option<RecruitView<'_>> {
        if self.ended {
            return None;
        }
        // The server keeps BACON_IN_COMBAT_PHASE=1 until the Timewarp shop closes.
        if self.timewarp_active {
            return Some(RecruitView::Timewarp(&self.timewarp));
        }
        if self.combat_visual || self.in_combat {
            return Some(RecruitView::Combat(self.latest.as_ref()));
        }
        if self.shop_ready
            && let Some(snapshot) = &self.latest
        {
            return Some(RecruitView::Tavern(snapshot));
        }
        (confirmed_hero || self.latest.is_some()).then_some(RecruitView::Waiting)
    }

    pub(crate) fn card_name<'a>(&'a self, card: &'a RecruitCard) -> &'a str {
        let Some(id) = &card.card_id else {
            return "Неизвестная карта";
        };
        self.card_names.get(id).map_or(id, String::as_str)
    }

    pub(crate) fn player_metadata(&mut self, event: &str) {
        if let Some((player, name)) = event
            .strip_prefix("PlayerID=")
            .and_then(|entry| entry.split_once(", PlayerName="))
            && let Ok(player) = player.parse()
        {
            self.player_names.insert(name.to_owned(), player);
        }
    }

    pub(crate) fn choice_entity(&mut self, event: &str) {
        // The hand entries in the local mulligan identify the player whose HUD we show.
        self.local_player = token(event, "player=")
            .and_then(|value| value.trim_end_matches(']').parse().ok())
            .or(self.local_player);
    }

    pub(crate) fn entity_choices(&mut self, event: &str) {
        self.note_card_names(event);
        if event.starts_with("id=") {
            self.choice_id = number(event, "id=");
            self.choice_open = true;
            self.choice_cards.clear();
            self.collecting_choices = token(event, "ChoiceType=") == Some("GENERAL")
                && self.choice_id.is_some()
                && self.local_id().is_some();
            if self.collecting_choices
                && !self.in_combat
                && !self.combat_visual
                && let Some(current) = self.snapshot()
            {
                self.latest = Some(current);
            }
            self.timewarp_choice = None;
            self.timewarp.offers.clear();
            self.suspend_purchases();
        } else if event.starts_with("Source=")
            && token(event, "cardId=") == Some("BG34_BlackMarket")
            && self.local_id().is_some_and(|local| {
                token(event, "player=").and_then(|v| v.trim_end_matches(']').parse().ok())
                    == Some(local)
            })
            && self.choice_id.is_some()
            && !self.ended
            && !self.combat_visual
        {
            self.collecting_choices = false;
            self.timewarp_active = true;
            self.timewarp_choice = self.choice_id;
            self.timewarp.context = self.snapshot();
            self.timewarp.chronum = self
                .timewarp
                .context
                .as_ref()
                .and_then(|s| s.gold)
                .filter(|n| *n >= 0);
            self.timewarp.visit = self.timewarp_visit;
            self.shop_ready = false;
        } else if let Some(index) = event
            .strip_prefix("Entities[")
            .and_then(|v| v.split_once("]="))
            .and_then(|(v, _)| v.parse::<u32>().ok())
            && (self.timewarp_choice.is_some() || self.collecting_choices)
            && let Some(entity_id) = number(event, "id=")
            && let Some(card_id) = token(event, "cardId=").filter(|id| !id.is_empty())
            && !self
                .timewarp
                .offers
                .iter()
                .any(|c| c.entity_id == entity_id || c.slot == index + 1)
        {
            if self.timewarp_choice.is_none() {
                if index < 8
                    && token(event, "player=").and_then(|v| v.trim_end_matches(']').parse().ok())
                        == self.local_id()
                    && !self
                        .choice_cards
                        .iter()
                        .any(|c| c.slot == index + 1 || c.entity_id == entity_id)
                {
                    let mut card = self
                        .entities
                        .get(&entity_id)
                        .map_or_else(RecruitCard::default, |e| e.recruit_card(entity_id));
                    card.spell = self
                        .entities
                        .get(&entity_id)
                        .is_some_and(|e| matches!(e.kind, CardKind::TavernSpell | CardKind::Spell));
                    card.card_id = Some(card_id.into());
                    card.entity_id = entity_id;
                    card.slot = index + 1;
                    self.choice_cards.push(card);
                    self.choice_cards.sort_by_key(|c| c.slot);
                }
                return;
            }
            let state = self.entities.get(&entity_id);
            let mut card = state.map_or_else(RecruitCard::default, |e| e.recruit_card(entity_id));
            card.entity_id = entity_id;
            card.slot = index + 1;
            card.card_id = Some(card_id.into());
            card.buy_cost = state.and_then(|e| e.cost);
            // Timewarp offers can use SPELL as well as BATTLEGROUND_SPELL.
            card.spell =
                state.is_some_and(|e| matches!(e.kind, CardKind::TavernSpell | CardKind::Spell));
            self.timewarp.offers.push(card);
            self.timewarp.offers.sort_by_key(|c| c.slot);
        }
    }

    pub(crate) fn entities_chosen(&mut self, event: &str) {
        if event.starts_with("id=")
            && self.choice_id.is_some()
            && number(event, "id=") == self.choice_id
        {
            self.collecting_choices = false;
            self.choice_cards.clear();
        }
        if event.starts_with("id=")
            && self.timewarp_choice.is_some()
            && number(event, "id=") == self.timewarp_choice
        {
            self.timewarp_choice = None;
            self.timewarp.offers.clear();
            self.timewarp.chronum = None;
        }
    }

    fn close_timewarp(&mut self) {
        self.timewarp_active = false;
        self.timewarp_choice = None;
        self.choice_id = None;
        self.timewarp = TimewarpShop::default();
        self.shop_ready = false;
    }

    pub(crate) fn options(&mut self, event: &str) {
        self.note_card_names(event);
        if self.timewarp_active {
            return;
        }
        if event
            .strip_prefix("id=")
            .is_some_and(|id| id.parse::<u32>().is_ok())
        {
            self.decision = None;
            self.pending_choice = None;
            self.buy_action = None;
            self.choice_open = false;
            self.collecting_choices = false;
            self.choice_cards.clear();
            if !self.ended
                && !self.combat_visual
                && !self.in_combat
                && let Some(mut snapshot) = self.snapshot()
            {
                if self.tavern_starts[0].0 != snapshot.turn {
                    self.tavern_starts.rotate_right(1);
                    self.tavern_starts[0] = (snapshot.turn, snapshot.board.clone());
                }
                if let (Some(prev), Some(power)) = (&self.latest, self.local_hero_power_id()) {
                    snapshot.inherit_power_context(prev, power);
                }
                // Observations are not proof of lobby membership: effects can create cards.
                self.observed_races
                    .extend(snapshot.shop.iter().filter_map(|card| {
                        (!card.spell)
                            .then_some(card.race.as_ref())
                            .flatten()
                            .filter(|race| crate::tribes::name(race).is_some())
                            .cloned()
                    }));
                if self
                    .latest
                    .as_ref()
                    .is_none_or(|last| last.turn != snapshot.turn)
                {
                    if !self.episodes.is_empty()
                        && let Some(prev) = &self.latest
                        && self.reviews.last().is_none_or(|t| t.turn < prev.turn)
                    {
                        self.reviews.push(crate::history::Turn::partial(
                            prev.turn,
                            std::mem::take(&mut self.episodes),
                        ));
                    }
                    self.actions_this_turn.clear();
                    self.episodes.clear();
                    self.action_kinds.clear();
                    self.action_ids.clear();
                }
                self.preparing = true;
                self.decision = event.strip_prefix("id=").and_then(|id| id.parse().ok());
                self.latest = Some(snapshot);
                self.shop_ready = true;
            }
        } else if self.shop_ready && !self.ended {
            self.buy_option(event);
        }
    }

    fn buy_option(&mut self, event: &str) {
        if event.starts_with("option ") || event.starts_with("subOption ") {
            // The shop minion's own option also reports NONE when the player cannot buy it.
            // Use the separate buy action and its accepted target to confirm a purchase.
            self.buy_action = None;
            let Some((_, reference)) = event.split_once(" type=POWER mainEntity=[") else {
                return;
            };
            let Some(card_id) = token(reference, "cardId=") else {
                return;
            };
            let Some(id) = number(reference, "id=") else {
                return;
            };
            let Some(entity) = self.entities.get(&id) else {
                return;
            };
            let error = token(event, "error=");
            if entity.kind == CardKind::HeroPower {
                if entity.controller == self.local_id()
                    && entity.in_play
                    && !entity.costs_health
                    && self.local_hero_power_id() == Some(card_id)
                    && let Some(snapshot) = &mut self.latest
                {
                    snapshot.actions.power_uses = entity.power_uses;
                    let power = HeroPowerAction {
                        card_id: card_id.to_owned(),
                        name: self
                            .card_names
                            .get(card_id)
                            .cloned()
                            .unwrap_or_else(|| card_id.to_owned()),
                        cost: entity.cost,
                    };
                    match error {
                        Some("NONE") => {
                            snapshot.hero_power = Some(power);
                            snapshot.actions.short_power = None;
                            snapshot.actions.power_targets = PowerTargets::Untargeted;
                            self.buy_action = Some(BuyAction::Power { first_target: true });
                        }
                        Some("REQ_ENOUGH_MANA" | "REQ_NOT_ENOUGH_MANA")
                            if snapshot.hero_power.is_none()
                                && !entity.exhausted
                                && matches!((power.cost,snapshot.gold),(Some(p),Some(g)) if g>=0 && p>g) =>
                        {
                            snapshot.actions.short_power = Some(power);
                            self.buy_action = Some(BuyAction::Power { first_target: true });
                        }
                        _ => {}
                    }
                }
                return;
            }
            if let Some(tier) = card_id
                .strip_prefix("TB_BaconShopTechUp")
                .and_then(|id| id.strip_suffix("_Button"))
                .and_then(|tier| tier.parse::<i32>().ok())
                && let Some(cost) = entity.cost
                && !entity.costs_health
                && let Some(snapshot) = &mut self.latest
                && snapshot.tier.is_some_and(|current| current + 1 == tier)
            {
                let upgrade = TavernUpgrade { tier, cost };
                match error {
                    Some("NONE") => {
                        snapshot.upgrade = Some(upgrade);
                        snapshot.actions.short_upgrade = None;
                    }
                    Some("REQ_ENOUGH_MANA" | "REQ_NOT_ENOUGH_MANA")
                        if snapshot.upgrade.is_none()
                            && snapshot.gold.is_some_and(|g| g >= 0 && cost > g) =>
                    {
                        snapshot.actions.short_upgrade = Some(upgrade)
                    }
                    _ => {}
                }
                return;
            }
            if error != Some("NONE") {
                // Rejected DragBuy options have no target rows. Tag 2442 links
                // the action to the physical offer, even after slots shift.
                if matches!(error, Some("REQ_ENOUGH_MANA" | "REQ_NOT_ENOUGH_MANA"))
                    && card_id == "TB_BaconShop_DragBuy"
                    && !entity.costs_health
                    && entity.controller == self.local_id()
                    && let (Some(id), Some(price)) = (entity.buy_target, entity.cost)
                    && let Some(snapshot) = &mut self.latest
                    && let Some(card) = snapshot
                        .shop
                        .iter_mut()
                        .find(|c| c.entity_id == id && !c.spell)
                {
                    card.short_cost = Some(price);
                }
                return;
            }
            if entity.kind == CardKind::Minion && entity.in_play
                && entity.has_activate && entity.interactable
                && entity.controller == self.local_id()
                && entity.card_id.as_deref() == Some(card_id)
                // First options after combat can still describe a restored
                // minion as SETASIDE. The live board below confirms ownership.
                && matches!(token(reference, "zone="), Some("PLAY" | "SETASIDE"))
                && let Some(option) = event.strip_prefix("option ")
                    .and_then(|s| s.split_ascii_whitespace().next()?.parse::<u32>().ok())
                && let Some(snapshot) = &mut self.latest
                && snapshot.board.iter().any(|c| c.entity_id == id)
            {
                // A board minion always has a movement option. Activate adds a
                // separate accepted POWER row, even for a zero-cost ability.
                let actions = &mut snapshot.actions.activations;
                if let Some(a) = actions.iter_mut().find(|a| a.entity == id) {
                    a.confirmed |= a.first_option != option;
                } else {
                    actions.push(Activation {
                        entity: id,
                        cost: entity.activate_cost,
                        first_option: option,
                        confirmed: false,
                        valid_target: None,
                    });
                }
                self.buy_action = Some(BuyAction::Activate(id));
                return;
            }
            if card_id == EXCAVATION
                && token(reference, "zone=") == Some("HAND")
                && entity.controller == self.local_id()
                && entity.in_hand
                && let Some(snapshot) = &mut self.latest
            {
                snapshot.excavation_ready = true;
            }
            if entity.in_hand
                && entity.controller == self.local_id()
                && token(reference, "zone=") == Some("HAND")
                && (matches!(entity.kind, CardKind::Minion | CardKind::TavernSpell)
                    || (entity.kind == CardKind::Spell
                        && matches!(
                            card_id,
                            "BG28_810"
                                | "BG33_815"
                                | "BGS_Treasures_014"
                                | "BG36_303"
                                | "BGS_Treasures_025"
                                | "BG34_Treasure_932"
                                | EXCAVATION
                        )))
                && let Some(id) = number(reference, "id=")
                && let Some(snapshot) = &mut self.latest
            {
                let mut card = entity.recruit_card(id);
                card.spell = entity.kind != CardKind::Minion;
                card.slot = number(reference, "zonePos=").unwrap_or(card.slot);
                snapshot.actions.playable.push(card);
                return;
            }
            match card_id {
                "TB_BaconShop_DragSell" => self.buy_action = Some(BuyAction::Sell),
                "TB_BaconShopLockAll_Button" => {
                    if let Some(s) = &mut self.latest {
                        s.actions.freeze = true;
                    }
                }
                "TB_BaconShop_DragBuy" => self.buy_action = entity.cost.map(BuyAction::Minion),
                // The spell purchase action may have no COST tag; its target carries the price.
                "TB_BaconShop_DragBuy_Spell" => self.buy_action = Some(BuyAction::Spell),
                "TB_BaconShop_8p_Reroll_Button" => {
                    if let Some(snapshot) = &mut self.latest {
                        snapshot.roll_cost = entity.cost;
                    }
                }
                _ => {}
            }
        } else if event.starts_with("target ")
            && let Some(BuyAction::Activate(id)) = self.buy_action
            && let Some(snapshot) = &mut self.latest
            && let Some(a) = snapshot
                .actions
                .activations
                .iter_mut()
                .find(|a| a.entity == id)
        {
            let valid = token(event, "error=") == Some("NONE") && number(event, "id=").is_some();
            *a.valid_target.get_or_insert(false) |= valid;
        } else if event.starts_with("target ")
            && let Some(BuyAction::Power { first_target }) = &mut self.buy_action
            && let Some(snapshot) = &mut self.latest
        {
            if *first_target {
                snapshot.actions.power_targets = PowerTargets::Required(Vec::new());
                *first_target = false;
            }
            if token(event, "error=") == Some("NONE")
                && let Some(id) = number(event, "id=")
                && let PowerTargets::Required(valid) = &mut snapshot.actions.power_targets
            {
                valid.push(id);
            }
        } else if event.starts_with("target ")
            && token(event, "error=") == Some("NONE")
            && let Some(id) = number(event, "id=")
            && let Some(action) = self.buy_action
            && let Some(snapshot) = &mut self.latest
        {
            if matches!(action, BuyAction::Sell) {
                if snapshot.board.iter().any(|c| c.entity_id == id) {
                    snapshot.actions.sell.push(id);
                }
                return;
            }
            let Some(card) = snapshot.shop.iter_mut().find(|card| card.entity_id == id) else {
                return;
            };
            match action {
                BuyAction::Minion(cost) if !card.spell => card.buy_cost = Some(cost),
                BuyAction::Spell if card.spell => {
                    if let Some(offer) = self.entities.get(&id) {
                        if offer.costs_health || card.card_id.as_deref() == Some(EXCAVATION) {
                            card.health_cost = offer.cost;
                        } else {
                            card.buy_cost = offer.cost;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn suspend_purchases(&mut self) {
        self.decision = None;
        self.pending_choice = None;
        self.buy_action = None;
        if let Some(snapshot) = &mut self.latest {
            snapshot.upgrade = None;
            snapshot.roll_cost = None;
            snapshot.hero_power = None;
            snapshot.excavation_ready = false;
            snapshot.actions = TurnOptions {
                growing: std::mem::take(&mut snapshot.actions.growing),
                hand_minions: std::mem::take(&mut snapshot.actions.hand_minions),
                hand_size: snapshot.actions.hand_size,
                ..Default::default()
            };
            for card in &mut snapshot.shop {
                card.buy_cost = None;
                card.health_cost = None;
                card.short_cost = None;
            }
        }
    }

    pub(crate) fn prepare_choice(&mut self) {
        if !std::mem::take(&mut self.preparing) {
            return;
        }
        if self.episodes.len() < 3
            && self.spatial_shop_ready()
            && let Some((s, moment)) = self.latest.as_ref().zip(self.decision)
        {
            self.pending_choice =
                crate::history::episode::Episode::capture(s, moment, |c| self.card_name(c));
        }
    }
    pub(crate) fn power(&mut self, event: &str) {
        self.prepare_choice();
        self.note_card_names(event);
        if let Some((tag, value)) = tag_value(event)
            && let Some(entity) = self.current_entity
        {
            self.apply_tag(entity, tag, value);
            return;
        }
        self.current_entity = None;

        // Opponent tags can reference player names not represented by local player entities.
        if let Some(change) = event.strip_prefix("TAG_CHANGE Entity=")
            && let Some((reference, value)) =
                change.rsplit_once(" tag=BACON_CURRENT_COMBAT_PLAYER_ID value=")
            && let Ok(id) = value.parse::<u32>()
            && self.in_combat
            && !self.combat_captured
            && id > 0
            && Some(id) != self.local_id()
            && Some(id) != self.tavern_player
        {
            self.current_opponent = Some(id);
            self.combat_proxy = Some(reference.to_owned());
        }

        let moment = if event.starts_with("BLOCK_START BlockType=PLAY ") {
            if let Some(snapshot) = &mut self.latest {
                snapshot.actions.activations.clear();
            }
            self.decision.take()
        } else {
            None
        };
        if event.starts_with("BLOCK_START BlockType=PLAY ")
            && self.spatial_shop_ready()
            && let Some(id) = number(event, "id=")
            && let Some(source) = self.entities.get(&id)
            && source.controller.is_some()
            && source.controller == self.local_id()
            && let Some(card) = token(event, "cardId=")
        {
            if matches!(
                card,
                "BG28_519"
                    | "BG28_573"
                    | "BG28_603"
                    | "BG28_641"
                    | "BG28_843"
                    | "BG31_889"
                    | "BG34_889"
                    | "BG34_991"
                    | "TB_BaconShop_HP_103"
            ) && !self.combat_spells.iter().any(|(seen, _)| *seen == id)
            {
                self.combat_spells.push((id, card.to_owned()));
            }
            let target = || {
                event
                    .split_once("Target=[entityName=")?
                    .1
                    .split_once(" id=")
                    .map(|x| x.0)
            };
            use crate::history::Kind;
            let action = match card {
                "TB_BaconShop_DragBuy" | "TB_BaconShop_DragBuy_Spell" => {
                    Some((Kind::Buy, format!("Купил {}", target().unwrap_or("карту"))))
                }
                "TB_BaconShop_DragSell" => Some((
                    Kind::Sell,
                    format!("Продал {}", target().unwrap_or("существо")),
                )),
                "TB_BaconShop_8p_Reroll_Button" => Some((Kind::Roll, "Ролл".into())),
                id if id.starts_with("TB_BaconShopTechUp") => {
                    Some((Kind::Upgrade, "Поднял таверну".into()))
                }
                _ if source.kind == CardKind::HeroPower => Some((Kind::Power, "Сила героя".into())),
                _ => None,
            };
            if let Some((kind, action)) = action {
                if self.animating() {
                    self.end_playback();
                }
                if kind == Kind::Roll {
                    self.spending
                        .add(moment.and_then(|_| self.latest.as_ref()?.roll_cost));
                }
                if self.episodes.len() < 3
                    && let Some(moment) = moment
                    && !self.episodes.iter().any(|e| e.moment == moment)
                    && let Some(p) = self.pending_choice.take().filter(|p| p.moment == moment)
                    && let Some(e) = p.confirm(
                        kind,
                        event
                            .split_once("Target=[")
                            .and_then(|(_, tail)| number(tail.split_once(']')?.0, "id=")),
                        card,
                    )
                {
                    self.episodes.push(e);
                }
                let target_id = event
                    .split_once("Target=[")
                    .and_then(|(_, tail)| number(tail.split_once(']')?.0, "id="));
                self.action_ids
                    .push(target_id.and_then(|id| self.entities.get(&id)?.card_id.clone()));
                self.action_kinds.push(kind);
                self.actions_this_turn.push(action);
            }
        }
        if event.starts_with("BLOCK_START BlockType=ATTACK ") {
            self.capture_opponent(block_entity(event));
        }

        if event.starts_with("GameEntity ") {
            self.game_entity = number(event, "EntityID=");
            self.current_entity = self.game_entity;
        } else if event.starts_with("Player ") {
            if let (Some(entity), Some(player)) =
                (number(event, "EntityID="), number(event, "PlayerID="))
            {
                self.players.insert(player, entity);
                self.current_entity = Some(entity);
            }
        } else if let Some(creation) = event.strip_prefix("FULL_ENTITY - Creating ") {
            if let Some(entity) = number(creation, "ID=") {
                self.apply_card_id(entity, token(creation, "CardID="));
            }
        } else if let Some(update) = ["SHOW_ENTITY", "CHANGE_ENTITY", "FULL_ENTITY"]
            .iter()
            .find_map(|kind| {
                event
                    .strip_prefix(kind)
                    .and_then(|event| event.strip_prefix(" - Updating Entity="))
            })
        {
            if let Some((reference, card)) = update.rsplit_once(" CardID=")
                && let Some(entity) = self.reference(reference)
            {
                self.apply_card_id(entity, Some(card));
            }
        } else if let Some(change) = event
            .strip_prefix("TAG_CHANGE Entity=")
            .or_else(|| event.strip_prefix("HIDE_ENTITY - Entity="))
            && let Some((reference, tag)) = change.rsplit_once(" tag=")
            && let Some((tag, value)) = tag.split_once(" value=")
            && let Some(entity) = self
                .buff_owner(reference, tag)
                .or_else(|| self.reference(reference))
        {
            if let Some(card_id) = token(reference, "cardId=").filter(|id| !id.is_empty()) {
                let state = self.entities.entry(entity).or_default();
                if state.card_id.is_none() {
                    state.card_id = Some(card_id.to_owned());
                }
            }
            self.apply_tag(entity, tag, value);
        }
    }

    fn apply_card_id(&mut self, entity: u32, card_id: Option<&str>) {
        let card = self.entities.entry(entity).or_default();
        let next = card_id.filter(|id| !id.is_empty());
        if card.card_id.as_deref() != next {
            card.has_activate = false;
            card.interactable = false;
            card.activate_cost = 0;
            card.card_id = next.map(str::to_owned);
        }
        self.current_entity = Some(entity);
    }

    fn buff_owner(&self, reference: &str, tag: &str) -> Option<u32> {
        if matches!(
            tag,
            "3088"
                | "BACON_BLOODGEMBUFFATKVALUE"
                | "BACON_BLOODGEMBUFFHEALTHVALUE"
                | "TAVERN_SPELL_ATTACK_INCREASE"
                | "TAVERN_SPELL_HEALTH_INCREASE"
        ) && self.in_combat
            && !self.combat_captured
            && self.combat_proxy.as_deref() == Some(reference)
        {
            return self.players.get(&self.tavern_player?).copied();
        }
        None
    }

    fn reference(&self, reference: &str) -> Option<u32> {
        if reference == "GameEntity" {
            self.game_entity
        } else if reference.starts_with('[') {
            number(reference, "id=")
        } else {
            reference.parse().ok().or_else(|| {
                let player = self.player_names.get(reference)?;
                self.players.get(player).copied()
            })
        }
    }

    fn note_card_names(&mut self, event: &str) {
        for description in event.split("[entityName=").skip(1) {
            if let Some((name, tags)) = description.split_once(" id=")
                && let Some(id) = token(tags, "cardId=").filter(|id| !id.is_empty())
                && !name.is_empty()
                && name != "UNKNOWN ENTITY"
                && self.card_names.get(id).is_none_or(|known| known != name)
            {
                self.card_names.insert(id.to_owned(), name.to_owned());
            }
        }
    }

    fn apply_tag(&mut self, entity: u32, tag: &str, value: &str) {
        if matches!(tag, "INTERACTABLE_OBJECT" | "HAS_ACTIVATE_POWER")
            && value == "0"
            && let Some(s) = &mut self.latest
        {
            s.actions.activations.retain(|a| a.entity != entity);
        }
        if matches!(
            tag,
            "COST"
                | "ZONE"
                | "ZONE_POSITION"
                | "CONTROLLER"
                | "RESOURCES"
                | "RESOURCES_USED"
                | "TEMP_RESOURCES"
                | "FROZEN"
                | "BACON_FREE_REFRESH_COUNT"
                | "TURN"
                | "ATK"
                | "HEALTH"
        ) {
            self.decision = None;
            self.pending_choice = None;
        }
        if Some(entity) == self.game_entity {
            if matches!(
                (tag, value),
                ("BOARD_VISUAL_STATE", "2") | ("BACON_IN_COMBAT_PHASE", "1")
            ) && self.spatial_shop_ready()
                && let Some(s) = &self.latest
                && self.reviews.last().is_none_or(|t| t.turn < s.turn)
            {
                let actions = std::mem::take(&mut self.actions_this_turn);
                let mut end = s.clone();
                end.actions.frozen = s
                    .shop
                    .iter()
                    .filter(|c| {
                        self.entities.get(&c.entity_id).map_or_else(
                            || s.actions.frozen.contains(&c.entity_id),
                            |entity| entity.frozen,
                        )
                    })
                    .map(|c| c.entity_id)
                    .collect();
                self.reviews
                    .push(crate::history::Turn::review(&end, actions, self));
                self.episodes.clear();
                self.action_kinds.clear();
                self.action_ids.clear();
            }
            match tag {
                "BACON_GLOBAL_ANOMALY_DBID" => {
                    self.anomaly = value.parse().ok().filter(|&id| id > 0)
                }
                "GAME_SEED" => self.game_seed = value.parse().ok(),
                "BACON_ALT_TAVERN_IN_PROGRESS" if value == "1" => {
                    self.timewarp_active = true;
                    self.shop_ready = false;
                    self.suspend_purchases();
                }
                "BACON_ALT_TAVERN_IN_PROGRESS" if value == "0" => self.close_timewarp(),
                "BACON_TIMES_VISITED_ALT_TAVERN" => self.timewarp_visit = value.parse().ok(),
                "BACON_COMBAT_DAMAGE_CAP" => {
                    self.damage_cap = value.parse().ok().filter(|n| *n > 0)
                }
                "BACON_COMBAT_DAMAGE_CAP_ENABLED" => {
                    self.cap_enabled = match value {
                        "0" => Some(false),
                        "1" => Some(true),
                        _ => None,
                    }
                }
                "BOARD_VISUAL_STATE" => {
                    self.combat_visual = value == "2";
                    if self.combat_visual && (!self.animating() || self.playback.frame.is_some()) {
                        self.playback = Playback::default();
                    }
                }
                "BACON_IN_COMBAT_PHASE" => {
                    let in_combat = value == "1";
                    if in_combat
                        && !self.in_combat
                        && !self.combat_visual
                        && (!self.animating() || self.playback.frame.is_some())
                    {
                        self.playback = Playback::default();
                    }
                    if self.in_combat != in_combat {
                        self.pending_returns.clear();
                        self.salvaged.clear();
                        self.current_opponent = None;
                        self.combat_proxy = None;
                        if let Some(owner) = self.tavern_player.and_then(|id| self.players.get(&id))
                        {
                            self.player_effects.remove(owner);
                        }
                        self.combat_captured = false;
                        self.finished_opening = if in_combat { None } else { self.opening.take() };
                        self.opening = None;
                    }
                    if self.in_combat && !in_combat {
                        self.combat_spells.clear();
                    }
                    self.in_combat = in_combat;
                }
                "STATE" if value == "COMPLETE" => {
                    self.ended = true;
                    self.complete = true;
                }
                "STEP" if value == "FINAL_GAMEOVER" => self.ended = true,
                _ => {}
            }
            if self.ended
                || (tag == "BOARD_VISUAL_STATE" && value == "2")
                || (tag == "BACON_IN_COMBAT_PHASE" && value == "1")
            {
                self.close_timewarp();
            } else if self.combat_visual || self.in_combat {
                self.shop_ready = false;
            }
        }
        if tag == "BACON_DUMMY_PLAYER" && value == "1" {
            self.tavern_player = self
                .players
                .iter()
                .find_map(|(&player, &id)| (id == entity).then_some(player));
        }
        if tag == "PLAYSTATE"
            && matches!(value, "WON" | "LOST" | "TIED" | "CONCEDED")
            && self.local_id().and_then(|id| self.players.get(&id)) == Some(&entity)
        {
            self.final_state = Some(match value {
                "WON" => "Победа",
                "CONCEDED" => "Вы сдались",
                "TIED" => "Ничья",
                _ => "Матч завершён",
            });
            self.ended = true;
        }

        if tag == "BACON_FREE_REFRESH_COUNT"
            && let Some(local) = self.local_id()
            && let Some(&player) = self.players.get(&local)
            && (entity == player
                || self
                    .entities
                    .get(&entity)
                    .is_some_and(|e| e.controller == Some(local)))
        {
            // The refresh button and player enchantment report the same total.
            self.player_effects.entry(player).or_default().free = value.parse().unwrap_or_default();
        }
        if self.in_combat
            && !self.combat_captured
            && matches!((tag, value), ("ZONE", "GRAVEYARD") | ("ZONE_POSITION", "0"))
            && let Some(c) = self.entities.get(&entity)
            && c.in_play
            && c.kind == CardKind::Minion
            && let Some(owner) = c.controller
        {
            for (&id, v) in &self.entities {
                if tag == "ZONE"
                    && v.attached == Some(entity)
                    && v.card_id.as_deref() == Some("BG25_HERO_103pe")
                {
                    self.pending_returns.insert(owner, c.recruit_card(entity));
                }
                if tag == "ZONE_POSITION"
                    && c.slot > 0
                    && v.in_play
                    && v.controller == Some(owner)
                    && v.slot == c.slot
                    && matches!(v.card_id.as_deref(), Some("BG31_999" | "BG31_999_G"))
                {
                    self.salvaged.insert(id, c.recruit_card(entity));
                }
            }
        }
        let card = self.entities.entry(entity).or_default();
        match tag {
            "3088"
            | "BACON_PLAYER_EXTRA_GOLD_NEXT_TURN"
            | "BACON_BLOODGEMBUFFATKVALUE"
            | "BACON_BLOODGEMBUFFHEALTHVALUE"
            | "TAVERN_SPELL_ATTACK_INCREASE"
            | "TAVERN_SPELL_HEALTH_INCREASE" => {
                let c = self.player_effects.entry(entity).or_default();
                let n = value.parse::<i32>().unwrap_or_default().max(0);
                match tag {
                    "3088" => c.tavern_casts = n,
                    "BACON_PLAYER_EXTRA_GOLD_NEXT_TURN" => c.next_gold = n,
                    "BACON_BLOODGEMBUFFATKVALUE" => c.gems[0] = n,
                    "BACON_BLOODGEMBUFFHEALTHVALUE" => c.gems[1] = n,
                    "TAVERN_SPELL_ATTACK_INCREASE" => c.spells[0] = n,
                    _ => c.spells[1] = n,
                }
            }
            "ATTACHED" => card.attached = value.parse().ok(),
            "MODULAR_ENTITY_PART_1" | "471" => card.component = value.parse().unwrap_or_default(),
            "CREATOR" => card.creator = value.parse().ok(),
            "BACON_EVOLUTION_CARD_ID" => card.deity_id = value.parse().unwrap_or_default(),
            "BACON_EVOLUTION_CARD_OVERWRITE_ATK" => {
                card.deity_stats[0] = value.parse().unwrap_or_default()
            }
            "BACON_EVOLUTION_CARD_OVERWRITE_HEALTH" => {
                card.deity_stats[1] = value.parse().unwrap_or_default()
            }
            "TAG_SCRIPT_DATA_NUM_1" => card.script[0] = value.parse().unwrap_or_default(),
            "TAG_SCRIPT_DATA_NUM_2" => card.script[1] = value.parse().unwrap_or_default(),
            "PLAYER_TRIPLES" => card.triples = value.parse().ok(),
            "NEXT_OPPONENT_PLAYER_ID" => card.next_player = value.parse().ok().filter(|id| *id > 0),
            "PLAYER_ID" => card.player_id = value.parse().ok().filter(|id| *id > 0),
            "PLAYER_LEADERBOARD_PLACE" => {
                if let Ok(place @ 1..=8) = value.parse::<u8>() {
                    self.leaderboard.insert(entity, place);
                } else {
                    self.leaderboard.remove(&entity);
                }
            }
            "CONTROLLER" => card.controller = value.parse().ok(),
            "CARDTYPE" => {
                card.kind = match value {
                    "MINION" => CardKind::Minion,
                    "BATTLEGROUND_SPELL" => CardKind::TavernSpell,
                    "SPELL" => CardKind::Spell,
                    "HERO" => CardKind::Hero,
                    "HERO_POWER" => CardKind::HeroPower,
                    _ => CardKind::Other,
                }
            }
            "ZONE" => {
                card.in_play = value == "PLAY";
                card.in_hand = value == "HAND";
                card.secret = value == "SECRET";
                card.set_aside = value == "SETASIDE";
            }
            "FROZEN" => card.frozen = value == "1",
            "ZONE_POSITION" => card.slot = value.parse().unwrap_or_default(),
            "ATK" => card.attack = value.parse().ok(),
            "HEALTH" => card.health = value.parse().ok(),
            "ARMOR" => card.armor = value.parse().unwrap_or_default(),
            "DAMAGE" => card.damage = value.parse().unwrap_or_default(),
            "PLAYER_TECH_LEVEL" => card.player_tier = value.parse().ok().filter(|tier| *tier > 0),
            "TECH_LEVEL" => {
                card.tavern_tier = value.parse().ok().filter(|tier| (1..=7).contains(tier))
            }
            "HERO_ENTITY" => card.hero = value.parse().ok(),
            "HERO_POWER_ENTITY" => card.hero_power = value.parse().ok(),
            "HEROPOWER_ACTIVATIONS_THIS_TURN" => {
                card.power_uses = value.parse().unwrap_or_default()
            }
            "TURN" => card.turn = value.parse().ok(),
            "RESOURCES" => card.resources = value.parse().ok(),
            "RESOURCES_USED" => card.resources_used = value.parse().unwrap_or_default(),
            "TEMP_RESOURCES" => card.temp_resources = value.parse().unwrap_or_default(),
            "2442" => card.buy_target = value.parse().ok(),
            "EXHAUSTED" => card.exhausted = value == "1",
            "HAS_ACTIVATE_POWER" => card.has_activate = value == "1",
            "INTERACTABLE_OBJECT" => card.interactable = value == "1",
            "INTERACTABLE_OBJECT_COST" => card.activate_cost = value.parse().unwrap_or_default(),
            "BACON_SELL_VALUE" => card.sell_value = value.parse().ok(),
            "BACON_COSTS_HEALTH_TO_BUY" => card.costs_health = value == "1",
            "COST" => card.cost = value.parse().ok().filter(|cost| *cost >= 0),
            "CARDRACE" => {
                card.race = (!matches!(value, "INVALID" | "NONE" | "0")).then(|| value.to_owned());
            }
            "BACON_TRIPLE_UPGRADE_MINION_ID" => {
                card.triple_id = value.parse().ok().filter(|id| *id > 0);
            }
            "RESILIENT" | "KEYWORD_RESILIENT" => card.resilient = Some(value == "1"),
            "STEALTH" => card.stealth = Some(value == "1"),
            "DEATHRATTLE" => card.combat.deathrattle = value == "1",
            "DIVINE_SHIELD" => {
                card.shields = value.parse::<u32>().unwrap_or_default().min(255) as u8;
                card.combat.divine_shield = card.shields > 0;
            }
            "MAGNETIC" => card.combat.magnetic = value == "1",
            "REBORN" => card.combat.reborn = value == "1",
            "TAUNT" => card.combat.taunt = value == "1",
            "VENOMOUS" => card.combat.venomous = value == "1",
            "POISONOUS" => card.combat.poisonous = value == "1",
            "WINDFURY" => card.combat.windfury = value == "1",
            _ => {}
        }
    }

    fn local_id(&self) -> Option<u32> {
        self.local_player.or_else(|| {
            let tavern = self.tavern_player?;
            (self.players.len() == 2)
                .then(|| self.players.keys().copied().find(|&id| id != tavern))
                .flatten()
        })
    }

    fn battle_inputs(&self, s: &RecruitSnapshot, live: bool) -> [crate::battle::Inputs; 2] {
        let mut sides: [crate::battle::Inputs; 2] = Default::default();
        let mut secrets: [Vec<_>; 2] = Default::default();
        let mut returned = [false; 2];
        let Some(local) = self.local_id() else {
            return sides;
        };
        sides[0].banned = self
            .lobby_races
            .iter()
            .filter(|(_, available)| !**available)
            .map(|(race, _)| race.clone())
            .collect();
        sides[0].spells_bonus = s.actions.counters.spells;
        sides[0].tavern_casts = s.actions.counters.tavern_casts;
        sides[0].beasts = s.actions.counters.beasts;
        if live
            && let Some(foe) = self.tavern_player.and_then(|id| self.players.get(&id))
            && let Some(c) = self.player_effects.get(foe)
        {
            sides[1].spells_bonus = c.spells;
            sides[1].tavern_casts = c.tavern_casts;
        }
        if !live {
            sides[0].spells = self
                .combat_spells
                .iter()
                .map(|(_, id)| id.clone())
                .collect();
        }
        for (&id, c) in &self.entities {
            // A copied enchantment can retain its original controller.
            // Only inspect buffs on the opponent's visible Scout on board.
            if live
                && c.in_play
                && matches!(c.card_id.as_deref(), Some("BG29_300e" | "BG26_360e"))
                && let Some(u) = c.attached.and_then(|id| self.entities.get(&id))
                && u.in_play
                && u.kind == CardKind::Minion
                && u.slot > 0
                && u.controller.is_some()
                && u.controller == self.tavern_player
                && matches!(u.card_id.as_deref(), Some("BG32_330" | "BG32_330_G"))
            {
                let (index, step) = if c.card_id.as_deref() == Some("BG29_300e") {
                    (0, 1)
                } else {
                    (1, 10)
                };
                let stacks = (c.script[1] / step).clamp(0, u8::MAX.into()) as u8;
                sides[1].scout_buffs[index] = sides[1].scout_buffs[index].max(stacks);
            }
            let side = if c.controller == Some(local) {
                0
            } else if live && c.controller.is_some() && c.controller == self.tavern_player {
                1
            } else {
                continue;
            };
            let input = &mut sides[side];
            if live
                && c.kind == CardKind::Minion
                && let Some(creator) = c.creator
                && let Some(power) = self.entities.get(&creator)
                && power.in_play
            {
                match power.card_id.as_deref() {
                    Some("BG31_999" | "BG31_999_G" | "BG35_MagicItem_732") if c.set_aside => {
                        // Set-aside copies carry a base body and separate stat enchantments.
                        let mut saved = c.recruit_card(id);
                        for effect in self
                            .entities
                            .values()
                            .filter(|e| e.in_play && e.attached == Some(id))
                        {
                            if matches!(
                                effect.card_id.as_deref(),
                                Some(
                                    "BG28_503e"
                                        | "BG_DEEP_015e"
                                        | "BG33_811e"
                                        | "BG33_812e"
                                        | "BG28_845e"
                                        | "BG28_168e"
                                        | "EBG_Spell_014e"
                                        | "BG28_897e"
                                        | "BG20_GEMe"
                                )
                            ) {
                                saved.attack =
                                    saved.attack.map(|v| v.saturating_add(effect.script[0]));
                                saved.health =
                                    saved.health.map(|v| v.saturating_add(effect.script[1]));
                            }
                        }
                        if power.card_id.as_deref() == Some("BG35_MagicItem_732") {
                            input.souls.push(saved);
                        } else {
                            input.stored.push((creator, saved));
                        }
                    }
                    Some("BG22_HERO_000p_Alt") if c.in_play => input.launched = Some(id),
                    Some("BG25_HERO_103p") if c.in_play => returned[side] = true,
                    Some("BG27_556" | "BG27_556_G") if c.in_play => {
                        input.from_hand.push(creator);
                        input.forager_summons.push(id);
                    }
                    Some("BG37_018" | "BG37_018_G") if c.in_play => {
                        input.built.push(creator);
                    }
                    Some("BG25_HERO_103p") if c.set_aside => {
                        input.pending_id = Some(id);
                        if !input.pending_buffed {
                            input.pending = Some(c.recruit_card(id));
                        }
                    }
                    _ => {}
                }
            }
            if c.in_hand && c.slot > 0 {
                input.hand_size += 1;
                if c.card_id.as_deref() == Some("BG36_520t") {
                    input.lockbox_turns = c.script[0].clamp(1, 5) as u8;
                }
                if side == 0 && c.kind == CardKind::Minion {
                    input.hand.push(c.recruit_card(id));
                }
            }
            // A Scout copy publicly links back to its source. Only use the
            // copy's visible stats, not the opponent's hidden card data.
            if side == 1
                && c.in_play
                && matches!(c.card_id.as_deref(), Some("BG32_330" | "BG32_330_G"))
                && let Some(source) = c.creator.and_then(|id| self.entities.get(&id))
                && source.in_hand
                && source.controller == c.controller
            {
                input.scouts.push(id);
            }
            if c.secret
                && let Some(key) = c.card_id.as_deref()
            {
                if let Some(secret) = crate::battle::Secret::parse(key) {
                    secrets[side].push((id, secret));
                } else if key == "BG_OldGod"
                    && matches!(
                        c.deity_id,
                        130610 | 132510 | 132532 | 134633 | 134634 | 135991
                    )
                    && c.script[0] > 0
                    && c.deity_stats[1] > 0
                {
                    input.sigil = Some(crate::battle::Sigil {
                        id: c.deity_id,
                        remaining: c.script[0],
                        stats: c.deity_stats.map(i64::from),
                    });
                }
            }
            if !c.in_play {
                continue;
            }
            let Some(key) = c.card_id.as_deref() else {
                continue;
            };
            match key {
                "BG33_HERO_001p_ALT" => input.inspiration = c.script[0].clamp(0, 15) as u8,
                "BG22_HERO_000p_Alt" if live && c.script[0] > 0 => input.loaded_cannon = true,
                "BG22_HERO_003p" => input.storm = c.script[0] > 0,
                "BG22_HERO_002p" => input.frostwolf = c.script[0] > 0,
                "BG20_HERO_100p" => input.glory = true,
                "BG27_Reward_803" => input.tombs = true,
                "BG25_008pe" => input.knights = i64::from(c.script[0].max(0)),
                "BG23_HERO_201p" => input.tentacle = i64::from(c.script[0].max(0)),
                "TB_BaconShop_HP_107" => input.roots = true,
                "BG25_HERO_103p" if live && c.script[0] > 0 => {
                    input.return_slot = Some(c.script[0] as usize - 1);
                    if let Some(card) = c.controller.and_then(|p| self.pending_returns.get(&p)) {
                        input.first_death = Some(card.clone());
                        input.pending = Some(card.clone());
                        input.pending_buffed = true;
                    }
                }
                "BG22_HERO_305p" => input.whelp = i64::from(c.script[0].max(1)),
                "BG30_MagicItem_442" => input.blood_golem = true,
                "BG30_MagicItem_540" => input.beast_doublers += 1,
                _ => {}
            }
            if !live
                && c.kind == CardKind::HeroPower
                && matches!(key, "TB_BaconShop_HP_069" | "TB_BaconShop_HP_086")
            {
                input.powers.push(key.to_owned());
            }
            if c.shields > 1 {
                input.shields.push((id, c.shields));
            }
            if c.component != 0 {
                input.stitched.push((id, c.component));
            }
            let Some(target) = c.attached else {
                continue;
            };
            match key {
                "BG34_Giant_362pe"
                    if c.controller.and_then(|p| self.players.get(&p)) == Some(&target) =>
                {
                    input.beasts = c.script;
                }
                "BG36_305pe"
                    if c.controller.and_then(|p| self.players.get(&p)) == Some(&target) =>
                {
                    input.ooze_level = i64::from(c.script[0].max(0));
                }
                "BG_TTN_401pe"
                    if c.controller.and_then(|p| self.players.get(&p)) == Some(&target) =>
                {
                    input.automata = i64::from(c.script[0].max(0));
                }
                "BG28_843e" | "BG28_603e"
                    if c.controller.and_then(|p| self.players.get(&p)) == Some(&target) =>
                {
                    let spell = key.trim_end_matches('e');
                    if !input.spells.iter().any(|v| v == spell) {
                        input.spells.push(spell.to_owned());
                    }
                }
                "BG26_805pe" if live => input.bird = input.bird.saturating_add(c.script[0]),
                "BG26_805e" if live => input.bird_targets.push(target),
                "BG31_HERO_801ptde" => input.cannons.push((target, c.script[0])),
                "BG32_172e" => {
                    // Identical magnetics can share an enchantment. Buffed shop bodies
                    // make the stack size ambiguous, so only infer small symmetric stacks.
                    let [a, h] = c.script;
                    let count = if a == h && matches!(a, 4 | 6) { 2 } else { 1 };
                    for _ in 0..count {
                        input.attached.push((target, key.to_owned()));
                    }
                }
                "BG36_MidGameEffect_000t22e"
                | "BG36_MidGameEffect_000t12e"
                | "BG22_HERO_001p_t1e" => input.attached.push((target, key.to_owned())),
                "BG20_GEMe" => input.gem_stats.push((target, c.script)),
                "BG26_354e" => input.choral.push((target, c.script)),
                "BG20_HERO_282e2"
                | "BG36_MidGameEffect_000t29e"
                | "TB_BaconShop_HP_069e"
                | "BG37_900e"
                | "BG36_MidGameEffect_000te2"
                | "BG36_MidGameEffect_000t2e2"
                | "BG37_400e"
                | "BG36_MidGameEffect_000t61e"
                | "BG32_172_Ge"
                | "BG25_HERO_103pe"
                | "TB_BaconShop_HP_024e2" => input.attached.push((target, key.to_owned())),
                _ => {}
            }
        }
        for (side, ((input, mut known), was_returned)) in
            sides.iter_mut().zip(secrets).zip(returned).enumerate()
        {
            if was_returned {
                input.pending = None;
                input.return_slot = None;
                input.pending_buffed = false;
            }
            input.beasts[0] = input.beasts[0].saturating_add(input.bird);
            input.bird_targets.sort();
            input.stored.sort_by_key(|(_, card)| card.entity_id);
            for (&id, card) in &self.salvaged {
                if !input.stored.iter().any(|(creator, _)| *creator == id)
                    && self.entities.get(&id).is_some_and(|v| {
                        v.in_play
                            && v.controller
                                == if side == 0 {
                                    Some(local)
                                } else {
                                    self.tavern_player
                                }
                    })
                {
                    input.stored.push((id, card.clone()));
                    input.salvaged.push(id);
                }
            }
            input.souls.sort_by_key(|card| card.entity_id);
            input.built.sort();
            input.scouts.sort();
            input.cannons.sort();
            input.shields.sort();
            input.stitched.sort();
            input.from_hand.sort();
            input.forager_summons.sort();
            known.sort_by_key(|(id, _)| *id);
            input.secrets = known.into_iter().map(|(_, secret)| secret).collect();
            input.anomaly = self.anomaly;
            input.hand.sort_by_key(|c| c.slot);
            input.attached.sort();
            input.gem_stats.sort();
            input.choral.sort();
            input.powers.sort();
        }
        sides
    }

    fn matchup(
        &self,
        s: &RecruitSnapshot,
        o: &OpponentBoard,
        attacker: Option<u32>,
        live: bool,
    ) -> crate::battle::Opening {
        let foe = self
            .leaderboard
            .keys()
            .filter_map(|id| self.entities.get(id))
            .find(|h| h.kind == CardKind::Hero && h.player_id == Some(o.player));
        let enemy_life = foe.and_then(|h| h.health.map(|hp| hp - h.damage + h.armor));
        crate::battle::Opening {
            turn: s.turn,
            seen: o.turn,
            player: o.player,
            live,
            rows: [s.board.clone(), o.cards.clone()],
            // Current visible stats already include auras. Apply the undead
            // counter only to new summons, never to the starting board.
            undead: [s.actions.counters.undead, o.undead_bonus],
            inputs: {
                let mut inputs = self.battle_inputs(s, live);
                if !live && let Some(last) = self.last_inputs.get(&o.player) {
                    inputs[1] = last.clone();
                }
                inputs
            },
            gems: [
                s.actions.counters.gems,
                live.then(|| {
                    self.tavern_player
                        .and_then(|id| self.players.get(&id))
                        .and_then(|owner| self.player_effects.get(owner))
                })
                .flatten()
                .map_or([0; 2], |c| c.gems),
            ],
            tier: [
                s.tier,
                foe.and_then(|h| h.player_tier).or_else(|| {
                    if !live {
                        return None;
                    }
                    // The combat player has the current tier even when no
                    // leaderboard entry is present in a replay or reconnect.
                    let id = self.players.get(&self.tavern_player?)?;
                    self.entities.get(id)?.player_tier
                }),
            ],
            life: [s.effective_health, enemy_life],
            cap: match self.cap_enabled {
                Some(false) => Some(i32::MAX),
                Some(true) => self.damage_cap,
                None => None,
            },
            attacker,
        }
    }

    pub(crate) fn battle(&self) -> Option<crate::battle::Opening> {
        if self.ended || self.timewarp_active || self.choice_open {
            return None;
        }
        if self.in_combat {
            return self.opening.clone();
        }
        if !self.spatial_shop_ready() {
            return None;
        }
        let s = self.latest.as_ref()?;
        let o = self.next_board()?;
        if !o.recent(s.turn) {
            return None;
        }
        let mut opening = self.matchup(s, o, None, false);
        opening.inputs[1].growth = crate::strength::rival_growth(self.encounters(o.player), s.turn);
        Some(opening)
    }

    fn capture_opponent(&mut self, attacker: Option<u32>) {
        if !self.in_combat || self.combat_captured || self.ended {
            return;
        }
        // Never take a later attack as the starting board if the first one lacks metadata.
        self.combat_captured = true;
        let Some((player, controller, local)) = self
            .current_opponent
            .take()
            .zip(self.tavern_player)
            .zip(self.local_id())
            .map(|((a, b), c)| (a, b, c))
        else {
            return;
        };
        let Some(turn) = self
            .players
            .get(&local)
            .and_then(|entity| self.entities.get(entity))
            .and_then(|state| state.turn)
            .filter(|turn| *turn > 0)
        else {
            return;
        };
        let mut cards: Vec<_> = self
            .entities
            .iter()
            .filter(|(_, card)| {
                card.controller == Some(controller)
                    && card.kind == CardKind::Minion
                    && card.in_play
                    && card.slot > 0
            })
            .map(|(&id, card)| card.recruit_card(id))
            .collect();
        cards.sort_by_key(|card| card.slot);
        if cards.len() > 7 || cards.windows(2).any(|pair| pair[0].slot == pair[1].slot) {
            return;
        }
        // During combat the opponent's enchantment is attached to the
        // tavern player. Save it with this row before that proxy is reused.
        let undead_bonus = self
            .players
            .get(&controller)
            .and_then(|&owner| {
                self.entities.values().find(|c| {
                    c.in_play
                        && c.controller == Some(controller)
                        && c.attached == Some(owner)
                        && c.card_id.as_deref() == Some("BG25_011pe")
                })
            })
            .map_or(0, |c| c.script[0].max(0));
        let history = self.opponents.entry(player).or_default();
        // Preserve the first confirmed attack snapshot per encounter.
        if history.last().is_none_or(|last| last.turn < turn) {
            history.push(OpponentBoard {
                undead_bonus,
                player,
                turn,
                cards,
            });
        }
        self.current_opponent = Some(player);
        if let Some(s) = self.snapshot()
            && let Some(o) = self.current_opponent().filter(|o| o.turn == s.turn)
        {
            let opening = self.matchup(&s, o, attacker, true);
            self.last_inputs.insert(player, opening.inputs[1].clone());
            self.playback.frame = Some((s, opening.clone()));
            self.opening = Some(opening);
        }
    }

    fn snapshot(&self) -> Option<RecruitSnapshot> {
        let local_id = self.local_id()?;
        let tavern_id = self.tavern_player?;
        let player = self.entities.get(self.players.get(&local_id)?)?;
        let turn = player.turn.filter(|turn| *turn > 0)?;
        let mut board = Vec::new();
        let mut shop = Vec::new();
        let mut hand_triples = Vec::new();
        let owner = *self.players.get(&local_id)?;
        let mut actions = TurnOptions {
            counters: self.player_effects.get(&owner).cloned().unwrap_or_default(),
            ..Default::default()
        };
        for (&entity_id, card) in &self.entities {
            if card.in_play && card.controller == Some(local_id) && card.attached == Some(owner) {
                let c = &mut actions.counters;
                match card.card_id.as_deref() {
                    Some("BG_ShopBuff") => c.shop = card.script,
                    Some("BG25_011pe") => c.undead = card.script[0],
                    Some("BG34_Giant_362pe") => c.beasts = card.script,
                    _ => {}
                }
            }
            let is_minion = card.kind == CardKind::Minion;
            let is_spell = card.kind == CardKind::TavernSpell;
            if !card.in_play || card.slot == 0 {
                if card.in_hand && card.controller == Some(local_id) {
                    actions.hand_size += 1;
                    if is_minion {
                        hand_triples.extend(card.merge_target());
                        actions.hand_minions.push(card.recruit_card(entity_id));
                    }
                }
                continue;
            }
            let target = match card.controller {
                Some(id) if id == local_id && is_minion => &mut board,
                Some(id) if id == tavern_id && (is_minion || is_spell) => &mut shop,
                _ => continue,
            };
            if card.frozen && card.controller == Some(tavern_id) {
                actions.frozen.push(entity_id);
            }
            target.push(card.recruit_card(entity_id));
        }
        board.sort_by_key(|card| card.slot);
        // Compare Tavern snapshots only. Buffs from the previous shopping phase
        // are still relevant before the first purchase of this turn.
        actions.growing = crate::strength::growing(&board, turn, &self.tavern_starts);
        shop.sort_by_key(|card| card.slot);
        hand_triples.sort_unstable();
        actions.hand_minions.sort_by_key(|c| (c.slot, c.entity_id));
        actions.threatened = self
            .next_player()
            .and_then(|id| self.encounters(id).last())
            .is_some_and(|enemy| enemy.stronger_than(&board, turn));
        Some(RecruitSnapshot {
            actions,
            turn,
            tier: player
                .player_tier
                .or_else(|| self.entities.get(&player.hero?)?.player_tier),
            gold: player
                .resources
                .map(|base| base + player.temp_resources - player.resources_used),
            effective_health: player
                .hero
                .and_then(|id| self.entities.get(&id))
                .and_then(|hero| {
                    hero.health
                        .map(|health| (health - hero.damage + hero.armor).max(0))
                }),
            upgrade: None,
            roll_cost: None,
            hero_power: None,
            board,
            shop,
            excavation_ready: false,
            hand_triples,
        })
    }
}

impl Entity {
    fn merge_target(&self) -> Option<u32> {
        if self.card_id.as_deref().and_then(golden_label).is_some() {
            None
        } else {
            self.triple_id
        }
    }

    fn recruit_card(&self, entity_id: u32) -> RecruitCard {
        RecruitCard {
            entity_id,
            slot: self.slot,
            card_id: self.card_id.clone(),
            attack: self.attack,
            health: self.health.map(|health| health - self.damage),
            spell: self.kind == CardKind::TavernSpell,
            tavern_tier: self.tavern_tier,
            race: self.race.clone(),
            triple_id: self.merge_target(),
            combat: CombatTraits {
                venomous: self.combat.venomous || self.combat.poisonous,
                ..self.combat
            },
            elemental_buff: (matches!(self.card_id.as_deref(), Some("BG37_014" | "BG37_014_G"))
                && self.script.iter().all(|&v| v > 0))
            .then_some(self.script),
            battle_values: self.script,
            resilient: self.resilient,
            stealth: self.stealth,
            sell_value: self.sell_value,
            buy_cost: None,
            health_cost: None,
            short_cost: None,
        }
    }
}

fn tag_value(event: &str) -> Option<(&str, &str)> {
    event.strip_prefix("tag=")?.split_once(" value=")
}

#[cfg(test)]
type ReplayEntity = (u32, String, BTreeMap<String, String>);

// Feed the frozen HSReplay state through the same tag and board conversion as Power.log.
#[cfg(test)]
#[derive(serde::Deserialize)]
pub(crate) struct ReplayBoard {
    #[serde(default)]
    salvaged: Vec<(u32, ReplayEntity)>,
    #[serde(default)]
    pending: Vec<ReplayEntity>,
    game: u32,
    owners: [u32; 2],
    players: [u32; 2],
    entities: Vec<ReplayEntity>,
}

#[cfg(test)]
impl ReplayBoard {
    pub(crate) fn opening(&self, attacker: u32) -> Option<crate::battle::Opening> {
        let mut log = RecruitLog {
            game_entity: Some(self.game),
            local_player: Some(self.owners[0]),
            tavern_player: Some(self.owners[1]),
            ..Default::default()
        };
        log.players
            .extend(self.owners.into_iter().zip(self.players));
        for (creator, (id, card, tags)) in &self.salvaged {
            log.apply_card_id(*id, Some(card));
            for (tag, value) in tags {
                log.apply_tag(*id, tag, value);
            }
            let old = log.entities.remove(id)?;
            log.salvaged.insert(*creator, old.recruit_card(*id));
        }
        for (id, card, tags) in &self.pending {
            log.apply_card_id(*id, Some(card));
            for (tag, value) in tags {
                log.apply_tag(*id, tag, value);
            }
            let old = log.entities.remove(id)?;
            log.pending_returns
                .insert(old.controller?, old.recruit_card(*id));
        }
        for (id, card, tags) in &self.entities {
            log.apply_card_id(*id, Some(card));
            for (tag, value) in tags {
                log.apply_tag(*id, tag, value);
            }
        }
        log.current_opponent = Some(log.next_player()?);
        log.in_combat = true;
        log.capture_opponent(Some(attacker));
        log.opening
    }
}

// Replay labels are collected after the opening is frozen. Indices follow
// Report::outcomes (friendly win, enemy win, draw).
#[derive(Default)]
pub(crate) struct ReplayOutcome {
    empty_at_end: Option<(u64, u32)>,
}

impl ReplayOutcome {
    pub(crate) fn observe(
        &mut self,
        game: &crate::hero_log::MatchLog,
        line: &str,
    ) -> Option<((u64, u32), usize)> {
        let log = &game.recruit;
        let key = (game.id, log.opening.as_ref()?.turn);
        if !line.contains("GameState.DebugPrintPower()") {
            return None;
        }
        // Build 258741 ends minion combat with 3534=0 before hero damage.
        // Only confirm empty boards after a later return to the tavern.
        if line.contains("TAG_CHANGE Entity=GameEntity tag=3534 value=0") {
            self.empty_at_end = (!log.entities.values().any(|c| {
                c.kind == CardKind::Minion
                    && c.in_play
                    && c.slot > 0
                    && (c.controller == log.local_id() || c.controller == log.tavern_player)
            }))
            .then_some(key);
        } else if line.contains("TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1") {
            return (self.empty_at_end.take() == Some(key)).then_some((key, 2));
        } else if line.contains("BLOCK_START BlockType=ATTACK ") && log.in_combat {
            let attacker = log.entities.get(&block_entity(line)?)?;
            if attacker.kind == CardKind::Hero {
                let controller = attacker.controller?;
                let local = log.local_id()?;
                return Some((key, usize::from(controller != local)));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::File,
        io::{BufRead, BufReader},
    };

    use serde::Deserialize;

    use super::*;
    use crate::hero_log::MatchLog;
    use crate::purchase::{PurchaseHint, recommend};

    fn feed(game: &mut MatchLog, method: &str, events: &[&str]) {
        for event in events {
            game.line(&format!("D 00 GameState.{method}() - {event}"));
        }
    }

    #[test]
    fn opponent_buffs_follow_the_active_combat_alias_only() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "GameEntity EntityID=1",
                "Player EntityID=5 PlayerID=2",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "TAG_CHANGE Entity=5 tag=BACON_BLOODGEMBUFFATKVALUE value=8",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "TAG_CHANGE Entity=Opponent A tag=BACON_CURRENT_COMBAT_PLAYER_ID value=3",
                "TAG_CHANGE Entity=Opponent A tag=BACON_BLOODGEMBUFFATKVALUE value=5",
                "TAG_CHANGE Entity=Other tag=BACON_BLOODGEMBUFFHEALTHVALUE value=99",
                "TAG_CHANGE Entity=Opponent A tag=TAVERN_SPELL_HEALTH_INCREASE value=2",
                "FULL_ENTITY - Creating ID=90 CardID=BG31_149",
                "tag=KEYWORD_RESILIENT value=1",
            ],
        );
        assert_eq!(game.recruit.player_effects[&5].gems, [8, 0]);
        assert_eq!(game.recruit.player_effects[&6].gems, [5, 0]);
        assert_eq!(game.recruit.player_effects[&6].spells, [0, 2]);
        assert_eq!(game.recruit.entities[&90].resilient, Some(true));
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "TAG_CHANGE Entity=Opponent B tag=BACON_CURRENT_COMBAT_PLAYER_ID value=4",
                "TAG_CHANGE Entity=Opponent A tag=BACON_BLOODGEMBUFFATKVALUE value=7",
                "TAG_CHANGE Entity=90 tag=KEYWORD_RESILIENT value=0",
            ],
        );
        assert!(!game.recruit.player_effects.contains_key(&6));
        assert_eq!(game.recruit.entities[&90].resilient, Some(false));
    }

    #[test]
    fn hand_buff_estimate_uses_only_public_scout_copies() {
        let mut log = RecruitLog {
            local_player: Some(1),
            tavern_player: Some(9),
            game_entity: Some(1),
            ..Default::default()
        };
        log.players.extend([(1, 2), (9, 3)]);
        log.apply_tag(2, "TURN", "8");
        for (target, zone, bonus) in [(20, "PLAY", "5"), (21, "HAND", "50")] {
            log.apply_card_id(target, Some("BG32_330"));
            log.apply_tag(target, "ZONE", zone);
            log.apply_tag(target, "CONTROLLER", "9");
            log.apply_tag(target, "CARDTYPE", "MINION");
            log.apply_tag(target, "ZONE_POSITION", "1");
            let id = target + 10;
            log.apply_card_id(id, Some("BG29_300e"));
            log.apply_tag(id, "ZONE", "PLAY");
            log.apply_tag(id, "CONTROLLER", "1");
            log.apply_tag(id, "TAG_SCRIPT_DATA_NUM_2", bonus);
            log.apply_tag(id, "ATTACHED", &target.to_string());
        }
        let inputs = log.battle_inputs(&log.snapshot().unwrap(), true);
        assert_eq!(inputs[1].scout_buffs, [5, 0]);
    }

    #[test]
    fn combat_flags_use_current_zones_both_players_and_positive_shield_counts() {
        let mut log = RecruitLog {
            local_player: Some(1),
            tavern_player: Some(9),
            game_entity: Some(1),
            ..Default::default()
        };
        log.players.extend([(1, 2), (9, 3)]);
        log.apply_tag(2, "TURN", "4");
        log.apply_tag(1, "BACON_GLOBAL_ANOMALY_DBID", "102177");
        for (id, card, zone) in [
            (20, "TB_Bacon_Secrets_15", "SECRET"),
            (21, "BG_TTN_401pe", "PLAY"),
            (22, "BG_OldGod", "SECRET"),
            (23, "BG34_Giant_362pe", "PLAY"),
        ] {
            log.apply_card_id(id, Some(card));
            log.apply_tag(id, "ZONE", zone);
            log.apply_tag(id, "CONTROLLER", "9");
            log.apply_tag(id, "TAG_SCRIPT_DATA_NUM_1", "4");
            log.apply_tag(id, "ATTACHED", "3");
        }
        log.apply_tag(22, "BACON_EVOLUTION_CARD_ID", "132532");
        log.apply_tag(22, "BACON_EVOLUTION_CARD_OVERWRITE_ATK", "41");
        log.apply_tag(22, "BACON_EVOLUTION_CARD_OVERWRITE_HEALTH", "17");
        let snap = log.snapshot().unwrap();
        let inputs = log.battle_inputs(&snap, true);
        assert_eq!(inputs[1].automata, 4);
        assert_eq!(inputs[1].beasts, [4, 0]);
        assert_eq!(inputs[1].sigil.unwrap().stats, [41, 17]);
        assert_eq!(inputs[1].secrets, [crate::battle::Secret::Pack]);
        assert_eq!(inputs[0].anomaly, Some(102177));
        assert!(inputs[0].secrets.is_empty());
        log.apply_tag(20, "ZONE", "GRAVEYARD");
        assert!(log.battle_inputs(&snap, true)[1].secrets.is_empty());
        for (value, expected) in [("1", true), ("3", true), ("0", false)] {
            log.apply_tag(24, "DIVINE_SHIELD", value);
            assert_eq!(log.entities[&24].combat.divine_shield, expected);
            assert_eq!(log.entities[&24].shields, value.parse::<u8>().unwrap());
        }
        log.apply_card_id(25, Some("BG26_805pe"));
        for (key, value) in [
            ("ZONE", "PLAY"),
            ("CONTROLLER", "9"),
            ("ATTACHED", "3"),
            ("TAG_SCRIPT_DATA_NUM_1", "2"),
        ] {
            log.apply_tag(25, key, value);
        }
        assert_eq!(log.battle_inputs(&snap, true)[1].beasts, [6, 0]);
    }

    #[test]
    fn discover_slots_clear_only_when_the_active_choice_is_confirmed() {
        let mut log = RecruitLog {
            local_player: Some(1),
            shop_ready: true,
            ..Default::default()
        };
        log.entity_choices("id=77 ChoiceType=GENERAL CountMin=1 CountMax=1");
        for index in [2, 0, 1] {
            log.entity_choices(&format!(
                "Entities[{index}]=[entityName=Test id={} cardId=C{index} player=1]",
                index + 10
            ));
        }
        log.entities_chosen("id=76");
        let (offers, _) = log.hud_choices().unwrap();
        assert_eq!(offers.iter().map(|c| c.slot).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(!log.spatial_shop_ready());
        log.entities_chosen("id=77");
        assert!(log.hud_choices().is_none());
        assert!(!log.spatial_shop_ready());
    }

    #[test]
    #[ignore = "requires a real Solo Battlegrounds Power.log with card choices"]
    fn verifies_live_log_card_choices_suspend_shop_markers()
    -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let (mut choices, mut shops, mut rows) = (0, 0, 0);
        let mut discoveries = 0;
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1920., 1080.),
        );
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            game.line(&line);
            if line.contains("GameState.DebugPrintEntityChoices() -   Entities[")
                && let Some((items, _)) = game.recruit.choices()
            {
                assert!(!game.recruit.spatial_shop_ready());
                assert!(!matches!(
                    game.recruit_view(),
                    Some(RecruitView::Timewarp(_))
                ));
                if items.len() == 3
                    && let Some((_, Some(context))) = game.recruit.choices()
                {
                    let plan = crate::planner::evaluate_offers(
                        context,
                        &[],
                        None,
                        Some(items),
                        |_| true,
                        |_| "",
                    );
                    if let Some((card, reason)) =
                        crate::purchase::discover(items, context, &plan.focus, None, None)
                    {
                        assert!(items.contains(card) && !reason.is_empty());
                        discoveries += 1;
                    }
                }
                if items.len() == 2 {
                    choices += 1;
                }
            }
            if line.contains("GameState.DebugPrintOptions() - id=")
                && game.recruit.spatial_shop_ready()
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
            {
                assert!(game.recruit.choices().is_none());
                shops += 1;
                if let Some(rects) =
                    crate::spatial::RowLayout::default().placements(screen, &s.shop)
                {
                    assert_eq!(rects.len(), s.shop.len());
                    rows += 1;
                }
            }
        }
        println!("Ranked three-card choices: {discoveries}");
        assert!(discoveries > 0);
        println!("Card choices: {choices}, tavern snapshots: {shops}, complete rows: {rows}");
        assert!(choices > 0 && rows > 0);
        Ok(())
    }

    fn test_catalogue() -> Result<Option<crate::hero_stats::Aliases>, Box<dyn std::error::Error>> {
        env::var_os("HS_BG_TEST_NAMES")
            .map(
                |path| -> Result<crate::hero_stats::Aliases, Box<dyn std::error::Error>> {
                    Ok(serde_json::from_reader(BufReader::new(File::open(path)?))?)
                },
            )
            .transpose()
    }

    #[test]
    #[ignore = "requires a recorded Battlegrounds Power.log"]
    fn verifies_live_log_planning_and_encounters() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let catalogue = test_catalogue()?;
        let mut game = MatchLog::default();
        let mut boards = std::collections::BTreeSet::new();
        let (mut repeats, mut shops, mut tips) = (0, 0, 0);
        let (mut focused, mut protected, mut compared) = (0, 0, 0);
        let mut options = false;
        let mut chains = [0usize; 3];
        let mut changed = 0;
        let mut income_plans = 0;
        let mut ranked = [0usize; 6];
        let mut reviews = [0usize; 3];
        let mut reasons = BTreeMap::new();
        let mut winners = [0usize; 5];
        let mut planning_time = std::time::Duration::ZERO;
        let mut strategic = [0usize; 6];
        let mut cache = crate::battle::Cache::default();
        let mut offered_counters = 0;
        let mut checks = [0usize; 6];
        let mut impact_checks = [0usize; 5];
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            // The id line starts an empty price list. Wait for all accepted buy targets.
            let in_options = line.contains("GameState.DebugPrintOptions()");
            let start = line.contains("GameState.DebugPrintOptions() - id=");
            if options
                && (!in_options || start)
                && game.recruit.spatial_shop_ready()
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
            {
                shops += 1;
                let mut plan =
                    crate::planner::evaluate(s, &[], None, |c| game.recruit.card_name(c));
                plan.strategize(s, &[], &game.recruit, |c| game.recruit.card_name(c));
                if let Some(o) = &plan.focus.outlook {
                    strategic[0] += 1;
                    strategic[1] += usize::from(o.tempo);
                    strategic[2] += usize::from(o.rivals > 0);
                }
                if let Some(cards) = &catalogue {
                    for c in &s.board {
                        let text = c
                            .card_id
                            .as_ref()
                            .and_then(|id| cards.faces.get(id))
                            .map(|f| f.text.as_str());
                        plan.focus.consider_sale(c, false, text);
                    }
                }
                plan.focus.counter =
                    crate::planner::counter::suggest(s, game.recruit.next_board(), |_| true);
                let next = (1..=8)
                    .filter_map(|row| game.recruit.opponent_at(row))
                    .filter(|p| p.next)
                    .count();
                assert!(next <= 1);
                checks[0] += next;
                checks[1] += usize::from(!s.actions.counters.labels().is_empty());
                let advice = crate::purchase::Advice {
                    focus: &plan.focus,
                    meta: None,
                    hero: None,
                };
                let now = std::time::Instant::now();
                let turn = crate::purchase::TurnPlan::build(s, advice);
                planning_time += now.elapsed();
                changed += usize::from(turn.changed());
                let primary = turn.first(s, advice);
                if let Some(mut opening) = game.recruit.battle().filter(|o| !o.live) {
                    strategic[3] += 1;
                    strategic[4] += usize::from(opening.inputs[1].growth.is_some());
                    opening.inputs[0].preview =
                        crate::purchase::Preview::new(s, &primary).or_else(|| {
                            turn.options(s, advice)
                                .iter()
                                .find_map(|h| crate::purchase::Preview::new(s, h))
                        });
                    cache.refresh(Some(opening), catalogue.as_ref(), |id| {
                        catalogue.as_ref()?.faces.get(id)
                    });
                    if let Some(r) = &cache.result {
                        strategic[5] += usize::from(r.details.contains("Лавка №"));
                        assert_eq!(r.odds.iter().sum::<u32>(), 100);
                    }
                }
                checks[2] += usize::from(matches!(primary, PurchaseHint::Play(_)));
                for c in &s.board {
                    let row = crate::purchase::sale::review(s, c, &plan.focus, &primary);
                    *reasons.entry(row.reason).or_insert(0usize) += 1;
                    reviews[0] += 1;
                    reviews[1] += usize::from(row.protected);
                    reviews[2] += usize::from(row.selected);
                    assert!(!row.reason.is_empty());
                    assert!(row.share.is_none_or(|v| (0.0..=100.0001).contains(&v)));
                    if row.selected {
                        assert!(!row.protected && row.gold.is_some_and(|n| n > 0));
                        assert!(s.actions.sell.contains(&c.entity_id));
                    }
                }
                let steps = turn.rest(s, advice, &primary, false);
                let options = turn.options(s, advice);
                for opt in &options {
                    assert!(crate::purchase::balance(opt, &[]).is_some_and(|g| g >= 0));
                }
                assert!(options.len() <= 5);
                ranked[options.len()] += 1;
                let mut seen = [false; 5];
                for (i, opt) in options.iter().enumerate() {
                    let kind = match opt {
                        PurchaseHint::Buy { .. }
                        | PurchaseHint::BuySpell { .. }
                        | PurchaseHint::SellFor { .. } => 0,
                        PurchaseHint::Roll { cost, .. } => {
                            assert_eq!(s.roll_cost, Some(*cost));
                            1
                        }
                        PurchaseHint::Upgrade { cost, tier, .. } => {
                            assert!(
                                s.upgrade
                                    .is_some_and(|u| u.cost == *cost && u.tier == *tier)
                            );
                            2
                        }
                        PurchaseHint::HeroPower { cost, .. } => {
                            assert_eq!(crate::purchase::power_cost(s, None), Some(*cost));
                            3
                        }
                        PurchaseHint::SellForPower { .. } => {
                            assert!(s.actions.short_power.is_some());
                            3
                        }
                        PurchaseHint::Income { .. } => 4,
                        _ => panic!("unexpected ranked choice"),
                    };
                    assert!(!seen[kind]);
                    seen[kind] = true;
                    winners[kind] += usize::from(i == 0);
                }
                assert!(crate::purchase::balance(&primary, &steps).is_none_or(|n| n >= 0));
                impact_checks[0] += usize::from(
                    crate::strength::summary(&s.board, s.turn, game.recruit.next_board()).is_some(),
                );
                impact_checks[1] += usize::from(crate::strength::forecast(&s.board).is_some());
                impact_checks[2] += usize::from(
                    plan.focus
                        .competition(s.turn, game.recruit.opponents())
                        .is_some(),
                );
                if let Some(alt) = turn.alternative(s, advice, &primary) {
                    let rest = turn.rest(s, advice, &alt, true);
                    assert!(crate::purchase::balance(&alt, &rest).is_none_or(|n| n >= 0));
                    impact_checks[3] += 1;
                }
                for step in std::iter::once(&primary).chain(&steps) {
                    if let PurchaseHint::SellFor {
                        sell,
                        target,
                        triple: false,
                        ..
                    }
                    | PurchaseHint::MakeRoom { sell, play: target } = step
                    {
                        assert!(s.actions.sell.contains(&sell.entity_id));
                        assert!(
                            crate::strength::power(target).unwrap()
                                > crate::strength::power(sell).unwrap()
                        );
                        impact_checks[4] += 1;
                    }
                }
                chains[0] += usize::from(steps.len() >= 2);
                chains[1] = chains[1].max(steps.len() + 1);
                if let Some(counter) = &plan.focus.counter {
                    chains[2] += 1;
                    assert!((1..=3).contains(&(s.turn - counter.turn)));
                    if let Some(slot) = counter.slot {
                        offered_counters += 1;
                        assert!(s.shop.iter().any(|c| c.slot == slot && counter.matches(c)));
                    }
                }
                if !steps.is_empty()
                    && matches!(
                        primary,
                        PurchaseHint::Buy { .. } | PurchaseHint::Upgrade { .. }
                    )
                {
                    checks[3] += 1;
                }
                let mut previous = &primary;
                let mut bought = std::collections::BTreeSet::new();
                let mut used = std::collections::BTreeSet::new();
                let mut hp = s.effective_health;
                let mut budget = s.gold;
                for step in std::iter::once(&primary).chain(&steps) {
                    use crate::purchase::IncomeSource;
                    if let PurchaseHint::Income {
                        card,
                        source,
                        gain,
                        left,
                    } = step
                    {
                        assert!(used.insert(card.entity_id));
                        assert_eq!(budget.unwrap() + gain, *left);
                        match source {
                            IncomeSource::Sale => assert!(s.actions.sell.contains(&card.entity_id)),
                            IncomeSource::Hand | IncomeSource::PlaySell => assert!(
                                s.actions.playable.contains(card)
                                    || bought.contains(&card.entity_id)
                            ),
                            IncomeSource::Health(cost) => {
                                assert!(bought.insert(card.entity_id));
                                hp = Some(hp.unwrap() - cost);
                                assert!(hp.unwrap() > 0);
                            }
                        }
                    }
                    if let PurchaseHint::Excavate {
                        spell: Some((card, cost)),
                        ..
                    } = step
                    {
                        assert!(bought.insert(card.entity_id));
                        hp = Some(hp.unwrap() - cost);
                        assert!(hp.unwrap() > 0);
                    }
                    budget = crate::purchase::balance(step, &[]);
                    if let PurchaseHint::Buy { card, .. }
                    | PurchaseHint::BuySpell { card, .. }
                    | PurchaseHint::Coins { minion: card, .. }
                    | PurchaseHint::Excavate { minion: card, .. }
                    | PurchaseHint::SellFor { target: card, .. } = step
                    {
                        assert!(bought.insert(card.entity_id));
                    }
                }
                income_plans += usize::from(!used.is_empty());
                for step in &steps {
                    let remaining = crate::purchase::balance(previous, &[])
                        .expect("known budget before a continuation");
                    previous = step;
                    match *step {
                        PurchaseHint::Buy {
                            cost, gold_left, ..
                        }
                        | PurchaseHint::BuySpell {
                            cost, gold_left, ..
                        } => {
                            assert!(gold_left >= 0 && gold_left + cost == remaining);
                        }
                        PurchaseHint::SellFor {
                            sell, cost, left, ..
                        } => assert!(
                            s.actions.sell.contains(&sell.entity_id)
                                && left + cost == remaining + crate::purchase::sale::proceeds(sell)
                        ),
                        PurchaseHint::SellForPower {
                            sell,
                            second,
                            cost,
                            left,
                            ..
                        } => {
                            let mut available = remaining;
                            for c in std::iter::once(sell).chain(second) {
                                assert!(
                                    s.actions.sell.contains(&c.entity_id)
                                        && used.insert(c.entity_id)
                                );
                                available += crate::purchase::sale::proceeds(c);
                            }
                            assert_eq!(available, cost + left);
                            assert!(remaining < cost);
                        }
                        PurchaseHint::Freeze(_) => assert!(s.actions.freeze),
                        PurchaseHint::Upgrade {
                            cost, gold_left, ..
                        }
                        | PurchaseHint::Roll {
                            cost, gold_left, ..
                        } => assert!(gold_left >= 0 && gold_left + cost == remaining),
                        PurchaseHint::Play(card) | PurchaseHint::KeepInHand { card, .. } => {
                            assert!(
                                s.actions.playable.contains(card)
                                    || bought.contains(&card.entity_id)
                            )
                        }
                        PurchaseHint::HeroPower {
                            cost, gold_left, ..
                        } => assert_eq!(cost + gold_left, remaining),
                        PurchaseHint::Coins {
                            left,
                            cost,
                            coins,
                            bounties,
                            ..
                        } => assert_eq!(cost + left, remaining + coins + 2 * bounties),
                        PurchaseHint::Excavate { cost, .. } => assert_eq!(cost, remaining + 1),
                        PurchaseHint::Income { gain, left, .. } => {
                            assert_eq!(left, remaining + gain)
                        }
                        _ => panic!("unexpected continuation"),
                    }
                }
                if let Some(tip) = crate::planner::arrange(
                    &s.board,
                    &plan.focus,
                    game.recruit.next_board(),
                    |_| "",
                ) {
                    let mut order = tip.order();
                    order.sort_unstable();
                    assert_eq!(order, s.board.iter().map(|c| c.slot).collect::<Vec<_>>());
                    checks[4] += 1;
                }
                checks[5] += usize::from(game.recruit.next_board().is_some());
                if plan.focus.established {
                    use crate::{
                        planner::Role,
                        purchase::{PurchaseHint, alternative, recommend_action},
                    };
                    focused += 1;
                    let primary = recommend_action(s, None, None, &plan.focus);
                    let secondary = alternative(s, None, None, &plan.focus, &primary);
                    for action in std::iter::once(&primary).chain(secondary.as_ref()) {
                        if let PurchaseHint::Buy { card, .. } = action
                            && plan.focus.role(card) == Role::Other
                        {
                            let pair = card.triple_id.is_some_and(|id| {
                                s.hand_triples.contains(&id)
                                    || s.board.iter().any(|c| c.triple_id == Some(id))
                            });
                            assert!(
                                pair || card.combat.magnetic
                                    || card.combat.venomous
                                    || plan.focus.counters_enemy(card)
                            );
                        }
                    }
                    if let PurchaseHint::Buy { card, .. } =
                        recommend_action(s, None, None, &Default::default())
                    {
                        compared += 1;
                        if !matches!(primary,PurchaseHint::Buy{card:actual,..} if actual.entity_id==card.entity_id)
                        {
                            protected += 1;
                        }
                    }
                }
                if plan.position.is_some() {
                    tips += 1;
                    assert!(
                        s.board
                            .iter()
                            .enumerate()
                            .all(|(i, c)| c.slot == i as u32 + 1 && c.card_id.is_some())
                    );
                }
            }
            options = in_options && (options || start);
            game.line(&line);
            if line.contains("BLOCK_START BlockType=ATTACK ")
                && let Some(o) = game.recruit.current_opponent()
                && boards.insert((game.id, o.player, o.turn))
            {
                let history = game.recruit.encounters(o.player);
                assert_eq!(history.last(), Some(o));
                assert!(history.windows(2).all(|pair| pair[0].turn < pair[1].turn));
                assert!(
                    o.cards.len() <= 7
                        && o.cards.windows(2).all(|pair| pair[0].slot < pair[1].slot)
                );
                repeats += usize::from(history.len() > 1);
            }
        }
        println!(
            "Strength, forecast, competition, budget comparisons, upgrades by replacement: {impact_checks:?}"
        );
        println!(
            "Strategy, tempo, competitors, practice, growth scenarios, purchase comparisons: {strategic:?}"
        );
        println!("Visible counters: {offered_counters}");
        println!(
            "Lookahead: {changed} changed openings over {shops} snapshots in {planning_time:?}"
        );
        println!(
            "Plans with explicit income: {income_plans}. Candidate counts 0-5: {ranked:?}, winners buy/roll/level/power/income: {winners:?}"
        );
        println!("Board cards assessed, protected, selected: {reviews:?}, reasons: {reasons:?}");
        println!("Three-step plans, longest plan, opponent tips: {chains:?}");
        assert!(chains[0] > 0);
        println!(
            "Encounters {}, repeat encounters {repeats}, positioning tips {tips} in {shops} tavern snapshots",
            boards.len()
        );
        println!(
            "Board-only focus active in {focused} snapshots, changed {protected} of {compared} previous minion picks"
        );
        println!("Next opponent, counters, hand, continuation, order, known rival: {checks:?}");
        assert!(shops > 0 && !boards.is_empty());
        assert!(checks[0] > 0 && checks[3] > 0 && checks[4] > 0);
        assert!(focused == 0 || compared > 0, "No priced buys to compare");
        Ok(())
    }

    #[test]
    fn timewarp_choice_tracks_budget_remaining_offers_and_phase() {
        let mut game = MatchLog::default();
        feed(&mut game, "DebugPrintGame", &["GameType=GT_BATTLEGROUNDS"]);
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "GameEntity EntityID=1",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=6",
                "tag=RESOURCES value=8",
                "tag=PLAYER_TECH_LEVEL value=3",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=101 CardID=BG34_Giant_071",
                "tag=CONTROLLER value=2",
                "tag=CARDTYPE value=MINION",
                "tag=COST value=1",
                "tag=CARDRACE value=MURLOC",
                "tag=TECH_LEVEL value=3",
                "FULL_ENTITY - Creating ID=102 CardID=BG34_HeroPowerSpell_015",
                "tag=CONTROLLER value=2",
                "tag=CARDTYPE value=SPELL",
                "tag=COST value=1",
                "tag=TECH_LEVEL value=3",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1",
                "TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=1",
                "TAG_CHANGE Entity=GameEntity tag=BACON_TIMES_VISITED_ALT_TAVERN value=1",
                "TAG_CHANGE Entity=5 tag=RESOURCES value=2",
            ],
        );
        feed(
            &mut game,
            "DebugPrintEntityChoices",
            &[
                "id=2 Player=Local TaskList=1 ChoiceType=GENERAL CountMin=1 CountMax=1",
                "Source=[entityName=Timewarped Tavern System id=200 zone=PLAY zonePos=0 cardId=BG34_BlackMarket player=2]",
                "Entities[0]=[entityName=Timewarped Bassgill id=101 zone=SETASIDE zonePos=0 cardId=BG34_Giant_071 player=2]",
                "Entities[1]=[entityName=Power of Guff id=102 zone=SETASIDE zonePos=0 cardId=BG34_HeroPowerSpell_015 player=2]",
            ],
        );
        let Some(RecruitView::Timewarp(shop)) = game.recruit_view() else {
            panic!("expected Timewarp")
        };
        assert_eq!(shop.chronum, Some(2));
        assert_eq!(shop.visit, Some(1));
        assert_eq!(shop.offers.len(), 2);
        assert_eq!(shop.offers[0].buy_cost, Some(1));
        assert!(shop.offers[1].spell);
        feed(
            &mut game,
            "DebugPrintEntitiesChosen",
            &["id=2 Player=Local EntitiesCount=1"],
        );
        assert!(
            matches!(game.recruit_view(), Some(RecruitView::Timewarp(s)) if s.offers.is_empty())
        );
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=5 tag=RESOURCES_USED value=1"],
        );
        feed(
            &mut game,
            "DebugPrintEntityChoices",
            &[
                "id=3 Player=Local TaskList=2 ChoiceType=GENERAL CountMin=1 CountMax=1",
                "Source=[entityName=Timewarped Tavern System id=200 zone=PLAY zonePos=0 cardId=BG34_BlackMarket player=2]",
                "Entities[0]=[entityName=Power of Guff id=102 zone=SETASIDE zonePos=0 cardId=BG34_HeroPowerSpell_015 player=2]",
            ],
        );
        assert!(
            matches!(game.recruit_view(), Some(RecruitView::Timewarp(s)) if s.chronum == Some(1) && s.offers.len() == 1 && s.offers[0].entity_id == 102)
        );
        feed(&mut game, "DebugPrintOptions", &["id=3"]);
        assert!(matches!(
            game.recruit_view(),
            Some(RecruitView::Timewarp(_))
        ));
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=0",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
                "TAG_CHANGE Entity=5 tag=RESOURCES_USED value=0",
                "TAG_CHANGE Entity=5 tag=RESOURCES value=8",
            ],
        );
        feed(&mut game, "DebugPrintOptions", &["id=4"]);
        assert!(matches!(game.recruit_view(), Some(RecruitView::Tavern(s)) if s.gold == Some(8)));
        feed(
            &mut game,
            "DebugPrintEntityChoices",
            &[
                "id=4 Player=Local TaskList=3 ChoiceType=GENERAL CountMin=1 CountMax=1",
                "Source=[entityName=Other id=201 zone=PLAY zonePos=0 cardId=OTHER player=2]",
                "Entities[0]=[entityName=Timewarped Bassgill id=101 zone=SETASIDE zonePos=0 cardId=BG34_Giant_071 player=2]",
            ],
        );
        assert!(!matches!(
            game.recruit_view(),
            Some(RecruitView::Timewarp(_))
        ));
    }

    #[test]
    #[ignore = "requires a real Solo Battlegrounds Power.log"]
    fn verifies_live_log_timewarp_choices() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut collecting = false;
        let mut offered = 0;
        let mut shops = 0;
        let mut first_balances = Vec::new();
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            if collecting && !line.contains("GameState.DebugPrintEntityChoices() -   Entities[") {
                let Some(RecruitView::Timewarp(shop)) = game.recruit_view() else {
                    panic!("missing live Timewarp view")
                };
                assert_eq!(shop.offers.len(), offered);
                assert!(shop.chronum.is_some_and(|n| n > 0), "missing budget");
                assert!(
                    shop.offers.iter().all(|card| card
                        .buy_cost
                        .is_some_and(|cost| cost <= shop.chronum.unwrap())),
                    "missing or unaffordable offer cost"
                );
                assert!(shop.context.is_some());
                shops += 1;
                if first_balances.len() < 4 {
                    first_balances.push(shop.chronum.unwrap());
                }
                collecting = false;
            }
            game.line(&line);
            if line.contains("GameState.DebugPrintEntityChoices() -   Source=")
                && line.contains("cardId=BG34_BlackMarket ")
            {
                collecting = true;
                offered = 0;
            } else if collecting {
                offered += 1;
            }
        }
        assert!(shops > 0);
        println!("Verified {shops} Timewarp choice lists; first balances: {first_balances:?}");
        Ok(())
    }

    #[test]
    fn tracks_local_hero_and_only_accepted_local_power_options() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "GameEntity EntityID=1",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=1",
                "tag=RESOURCES value=3",
                "tag=PLAYER_TECH_LEVEL value=1",
                "tag=HERO_ENTITY value=80",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=80 CardID=LOCAL_HERO",
                "tag=CARDTYPE value=HERO",
                "tag=CONTROLLER value=2",
                "tag=HERO_POWER_ENTITY value=81",
                "FULL_ENTITY - Creating ID=81 CardID=LOCAL_POWER",
                "tag=CARDTYPE value=HERO_POWER",
                "tag=CONTROLLER value=2",
                "tag=ZONE value=PLAY",
                "tag=COST value=1",
                "FULL_ENTITY - Creating ID=82 CardID=OTHER_POWER",
                "tag=CARDTYPE value=HERO_POWER",
                "tag=CONTROLLER value=13",
                "tag=ZONE value=PLAY",
                "tag=COST value=0",
                "FULL_ENTITY - Creating ID=91 CardID=BODY",
                "tag=CONTROLLER value=2",
                "tag=CARDTYPE value=MINION",
                "tag=ZONE value=PLAY",
                "tag=ZONE_POSITION value=1",
                "tag=BACON_SELL_VALUE value=5",
            ],
        );
        feed(&mut game, "DebugPrintGame", &["GameType=GT_BATTLEGROUNDS"]);
        assert_eq!(game.hero_id(), Some("LOCAL_HERO"));
        assert_eq!(game.recruit.local_hero_power_id(), Some("LOCAL_POWER"));
        feed(
            &mut game,
            "DebugPrintOptions",
            &[
                "id=1",
                "option 1 type=POWER mainEntity=[entityName=Other id=82 zone=PLAY zonePos=0 cardId=OTHER_POWER player=13] error=NONE",
                "option 2 type=POWER mainEntity=[entityName=Local id=81 zone=PLAY zonePos=0 cardId=LOCAL_POWER player=2] error=REQ_NOT_ENOUGH_MANA",
            ],
        );
        let Some(RecruitView::Tavern(snapshot)) = game.recruit_view() else {
            panic!("missing snapshot");
        };
        assert_eq!(snapshot.hero_power, None);
        feed(
            &mut game,
            "DebugPrintOptions",
            &[
                "id=2",
                "option 2 type=POWER mainEntity=[entityName=Local id=81 zone=PLAY zonePos=0 cardId=LOCAL_POWER player=2] error=NONE",
            ],
        );
        let Some(RecruitView::Tavern(snapshot)) = game.recruit_view() else {
            panic!("missing snapshot");
        };
        assert_eq!(snapshot.hero_power.as_ref().unwrap().card_id, "LOCAL_POWER");
        assert_eq!(snapshot.hero_power.as_ref().unwrap().cost, Some(1));
        let blocked = "option 2 type=POWER mainEntity=[entityName=Local id=81 zone=PLAY zonePos=0 cardId=LOCAL_POWER player=2] error=REQ_ENOUGH_MANA";
        feed(
            &mut game,
            "DebugPrintOptions",
            &[
                "target 0 entity=[entityName=Body id=91 zone=PLAY zonePos=1 cardId=BODY player=2] error=NONE",
                "target 1 entity=[entityName=Body id=92 zone=PLAY zonePos=2 cardId=OTHER player=2] error=REQ_FRIENDLY_TARGET",
            ],
        );
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=5 tag=RESOURCES_USED value=3"],
        );
        feed(&mut game, "DebugPrintOptions", &["id=3", blocked]);
        let Some(RecruitView::Tavern(s)) = game.recruit_view() else {
            panic!()
        };
        assert!(s.hero_power.is_none());
        assert_eq!(s.actions.short_power.as_ref().unwrap().cost, Some(1));
        assert_eq!(s.actions.power_targets, PowerTargets::Required(vec![91]));
        assert_eq!(s.board[0].sell_value, Some(5));
        let mut changed = s.clone();
        changed.actions = TurnOptions::default();
        changed.shop.append(&mut changed.board);
        changed.inherit_power_context(s, "LOCAL_POWER");
        assert_eq!(
            changed.actions.power_targets,
            PowerTargets::Required(vec![])
        );
        changed.actions = TurnOptions::default();
        changed.inherit_power_context(s, "NEW_POWER");
        assert_eq!(changed.actions.power_targets, PowerTargets::Unknown);
        changed.turn += 1;
        changed.inherit_power_context(s, "LOCAL_POWER");
        assert_eq!(changed.actions.power_targets, PowerTargets::Unknown);
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=81 tag=EXHAUSTED value=1"],
        );
        feed(&mut game, "DebugPrintOptions", &["id=4", blocked]);
        assert!(
            game.recruit
                .latest
                .as_ref()
                .unwrap()
                .actions
                .short_power
                .is_none()
        );
        feed(&mut game, "DebugPrintOptions", &["id=5"]);
        let Some(RecruitView::Tavern(snapshot)) = game.recruit_view() else {
            panic!("missing snapshot");
        };
        assert!(snapshot.hero_power.is_none());
        feed(&mut game, "DebugPrintPower", &["CREATE_GAME"]);
        assert!(game.hero_id().is_none());
    }

    #[test]
    #[ignore = "requires a real Solo Battlegrounds Power.log"]
    fn verifies_local_hero_identity_in_real_log() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut heroes = BTreeSet::new();
        let mut powers = BTreeSet::new();
        let mut accepted = 0;
        for line in BufReader::new(File::open(path)?).lines() {
            game.line(&line?);
            if let Some(selected) = &game.pick.selected {
                heroes.insert(selected.clone());
                if let Some(RecruitView::Tavern(snapshot)) = game.recruit_view() {
                    assert!(game.hero_id().is_some(), "missing local hero in tavern");
                    if let Some(id) = game.recruit.local_hero_power_id() {
                        powers.insert(id.to_owned());
                    }
                    if let Some(power) = &snapshot.hero_power {
                        assert!(power.cost.is_none_or(|cost| cost >= 0));
                        powers.insert(power.card_id.clone());
                        accepted += 1;
                    }
                }
            }
        }
        assert!(!heroes.is_empty());
        assert!(!powers.is_empty());
        println!(
            "Confirmed hero cards: {heroes:?}; observed powers: {powers:?}; accepted power observations: {accepted}"
        );
        Ok(())
    }

    #[test]
    fn hand_ownership_survives_discover_and_ends_on_play() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=13",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=101 CardID=BG35_883",
                "tag=CONTROLLER value=2",
                "tag=CARDTYPE value=MINION",
                "tag=ZONE value=HAND",
                "FULL_ENTITY - Creating ID=102 CardID=BG35_883",
                "tag=CONTROLLER value=13",
                "tag=CARDTYPE value=MINION",
                "tag=ZONE value=HAND",
                "FULL_ENTITY - Creating ID=103 CardID=BG34_HeroPowerSpell_015",
                "tag=CONTROLLER value=2",
                "tag=CARDTYPE value=SPELL",
                "tag=ZONE value=HAND",
            ],
        );
        game.recruit.entity_choices(
            "id=2 Player=Local TaskList=1 ChoiceType=GENERAL CountMin=1 CountMax=1",
        );
        let a = &game.recruit.latest.as_ref().unwrap().actions;
        assert!(a.playable.is_empty());
        assert_eq!(a.hand_size, 2);
        assert_eq!(a.hand_minions.len(), 1);
        assert_eq!(a.hand_minions[0].entity_id, 101);
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=101 tag=ZONE value=PLAY",
                "TAG_CHANGE Entity=101 tag=ZONE_POSITION value=1",
            ],
        );
        let s = game.recruit.snapshot().unwrap();
        assert!(s.actions.hand_minions.is_empty());
        assert_eq!(s.board[0].entity_id, 101);
    }

    #[test]
    fn counters_are_local_absolute_values_and_reset() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=2",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "TAG_CHANGE Entity=5 tag=TAVERN_SPELL_ATTACK_INCREASE value=3",
                "TAG_CHANGE Entity=6 tag=TAVERN_SPELL_ATTACK_INCREASE value=20",
                "TAG_CHANGE Entity=5 tag=BACON_PLAYER_EXTRA_GOLD_NEXT_TURN value=2",
                "FULL_ENTITY - Creating ID=11 CardID=BG25_011pe",
                "tag=CONTROLLER value=2",
                "tag=ATTACHED value=5",
                "tag=ZONE value=PLAY",
                "tag=TAG_SCRIPT_DATA_NUM_1 value=9",
                "FULL_ENTITY - Creating ID=12 CardID=TB_BaconShop_8p_Reroll_Button",
                "tag=CONTROLLER value=2",
                "tag=BACON_FREE_REFRESH_COUNT value=2",
                "TAG_CHANGE Entity=12 tag=BACON_FREE_REFRESH_COUNT value=1",
            ],
        );
        let c = game.recruit.snapshot().unwrap().actions.counters;
        assert_eq!((c.spells, c.free, c.next_gold, c.undead), ([3, 0], 1, 2, 9));
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=12 tag=BACON_FREE_REFRESH_COUNT value=0",
                "TAG_CHANGE Entity=11 tag=ZONE value=REMOVEDFROMGAME",
            ],
        );
        let c = game.recruit.snapshot().unwrap().actions.counters;
        assert_eq!((c.free, c.undead), (0, 0));
        feed(&mut game, "DebugPrintPower", &["CREATE_GAME"]);
        assert!(game.recruit.player_effects.is_empty());
    }

    #[test]
    fn leaderboard_waits_for_unique_rows_and_ignores_local_hero() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "Player EntityID=5 PlayerID=2",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=90 CardID=TEST_LOCAL",
                "tag=CARDTYPE value=HERO",
                "tag=PLAYER_ID value=2",
                "tag=PLAYER_LEADERBOARD_PLACE value=1",
                "FULL_ENTITY - Creating ID=91 CardID=TEST_OTHER",
                "tag=CARDTYPE value=HERO",
                "tag=CONTROLLER value=13",
                "tag=PLAYER_LEADERBOARD_PLACE value=2",
            ],
        );
        assert!(game.recruit.opponent_at(1).is_none());
        assert!(game.recruit.opponent_at(2).is_none());
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=91 tag=PLAYER_ID value=6",
                "TAG_CHANGE Entity=91 tag=PLAYER_LEADERBOARD_PLACE value=1",
            ],
        );
        assert!(game.recruit.opponent_at(1).is_none());
        assert!(game.recruit.opponent_at(2).is_none());
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=90 tag=PLAYER_LEADERBOARD_PLACE value=2"],
        );
        let preview = game.recruit.opponent_at(1).unwrap();
        assert_eq!(preview.player, 6);
        assert!(preview.board.is_none());
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=91 tag=PLAYER_LEADERBOARD_PLACE value=0"],
        );
        assert!(game.recruit.opponent_at(1).is_none());
        assert!(game.recruit.opponent_at(0).is_none());
    }

    #[test]
    fn reconnect_requires_the_same_unfinished_solo_game_and_local_hero() {
        fn create(game: &mut MatchLog, seed: i64, hero: &str, turn: u32) {
            feed(
                game,
                "DebugPrintPower",
                &[
                    "CREATE_GAME",
                    "GameEntity EntityID=1",
                    &format!("tag=GAME_SEED value={seed}"),
                    "Player EntityID=5 PlayerID=2",
                    &format!("tag=TURN value={turn}"),
                    "tag=HERO_ENTITY value=80",
                    "Player EntityID=6 PlayerID=13",
                    "tag=BACON_DUMMY_PLAYER value=1",
                    &format!("FULL_ENTITY - Creating ID=80 CardID={hero}"),
                    "tag=CARDTYPE value=HERO",
                    "tag=CONTROLLER value=2",
                ],
            );
            feed(
                game,
                "DebugPrintGame",
                &["BuildNumber=258741", "GameType=GT_BATTLEGROUNDS"],
            );
            feed(game, "DebugPrintOptions", &["id=53"]);
        }
        for (seed, hero, turn, complete, expected) in [
            (23, "LOCAL", 7, false, true),
            (24, "LOCAL", 7, false, false),
            (0, "LOCAL", 7, false, false),
            (23, "OTHER", 7, false, false),
            (23, "LOCAL", 6, false, false),
            (23, "LOCAL", 7, true, false),
        ] {
            let mut game = MatchLog::default();
            create(&mut game, 23, "LOCAL", 7);
            game.pick.confirmed = true;
            game.started = "original".into();
            game.recruit.complete = complete;
            game.recruit
                .reviews
                .push(crate::history::Turn::partial(6, vec![]));
            game.recruit.actions_this_turn.push("Ролл".into());
            game.recruit.latest.as_mut().unwrap().roll_cost = Some(1);
            create(&mut game, seed, hero, turn);
            assert_eq!(game.pick.confirmed, expected);
            assert_eq!(game.started == "original", expected);
            assert_eq!(game.recruit.reviews.len(), usize::from(expected));
            assert_eq!(game.recruit.actions_this_turn.len(), usize::from(expected));
            assert_eq!(game.recruit.latest.as_ref().unwrap().roll_cost, None);
        }

        let mut game = MatchLog::default();
        create(&mut game, 23, "LOCAL", 7);
        game.pick.confirmed = true;
        game.started = "original".into();
        game.recruit.actions_this_turn.push("Ролл".into());
        feed(&mut game, "DebugPrintPower", &["CREATE_GAME"]);
        feed(
            &mut game,
            "DebugPrintGame",
            &["BuildNumber=258741", "GameType=GT_BATTLEGROUNDS"],
        );
        feed(&mut game, "DebugPrintOptions", &["id=54"]);
        assert!(!game.pick.confirmed);
        create(&mut game, 23, "LOCAL", 8);
        assert_eq!(game.started, "original");
        assert!(game.pick.confirmed);
        assert_eq!(game.recruit.reviews[0].turn, 7);
        assert_eq!(game.recruit.interrupted_turn, Some(8));
        assert!(game.recruit.actions_this_turn.is_empty());
    }

    #[test]
    #[ignore = "needs recorded Xavius reconnect in turn 7"]
    fn replay_xavius_reconnect() {
        let file = File::open(env::var_os("HS_BG_TEST_POWER_LOG").unwrap()).unwrap();
        let mut game = MatchLog::default();
        let mut original = None;
        let mut reconnect = false;
        for line in BufReader::new(file).lines() {
            let line = line.unwrap();
            if line.contains("GameState.DebugPrintPower() - CREATE_GAME")
                && game.pick.selected.as_deref() == Some("BG36_HERO_105")
                && !game.recruit.complete
            {
                reconnect = true;
            }
            game.line(&line);
            if game.pick.selected.as_deref() == Some("BG36_HERO_105") && game.pick.confirmed {
                original.get_or_insert_with(|| game.started.clone());
            }
            if line.contains("GameState.DebugPrintOptions() - id=53")
                && game.recruit.local_hero_id() == Some("BG36_HERO_105")
                && game.recruit.latest.as_ref().is_some_and(|s| s.turn == 7)
                && reconnect
            {
                assert_eq!(Some(&game.started), original.as_ref());
                assert!(game.pick.confirmed);
                assert_eq!(
                    game.recruit
                        .reviews
                        .iter()
                        .map(|t| t.turn)
                        .collect::<Vec<_>>(),
                    (1..=6).collect::<Vec<_>>()
                );
                assert!(!game.recruit.opponents.is_empty());
                return;
            }
        }
        panic!("No Xavius reconnect found");
    }

    #[test]
    fn attack_uses_the_source_entity_in_both_log_formats() {
        for source in ["3856", "[entityName=Summoned minion id=3856 zone=PLAY]"] {
            let event =
                format!("BLOCK_START BlockType=ATTACK Entity={source} Target=[id=2535 zone=PLAY]");
            assert_eq!(block_entity(&event), Some(3856));
        }
        assert_eq!(
            block_entity("BLOCK_START BlockType=ATTACK Entity=[unknown] Target=[id=1 zone=PLAY]"),
            None
        );
    }

    #[test]
    fn client_combat_keeps_the_first_attack_until_the_board_switches() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &["CREATE_GAME", "GameEntity EntityID=1"],
        );
        feed(&mut game, "DebugPrintGame", &["GameType=GT_BATTLEGROUNDS"]);
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=1",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=2",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "TAG_CHANGE Entity=Other tag=BACON_CURRENT_COMBAT_PLAYER_ID value=6",
            ],
        );
        game.line("D 00 PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=2");
        assert!(game.recruit.hud_battle().is_none());
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "BLOCK_START BlockType=ATTACK Entity=100",
                "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
                "TAG_CHANGE Entity=5 tag=TURN value=2",
            ],
        );
        feed(&mut game, "DebugPrintOptions", &["id=8"]);
        feed(
            &mut game,
            "DebugPrintPower",
            &["BLOCK_START BlockType=PLAY Entity=9999"],
        );
        assert!(matches!(game.recruit_view(),Some(RecruitView::Tavern(s)) if s.turn == 2));
        assert!(matches!(game.hud_view(),Some(RecruitView::Combat(Some(s))) if s.turn == 1));
        assert!(game.recruit.hud_battle().unwrap().live);
        assert_eq!(game.recruit.hud_opponent().unwrap().player, 6);
        game.line("D 00 PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1");
        assert!(matches!(game.hud_view(),Some(RecruitView::Tavern(s)) if s.turn == 2));
        assert!(game.recruit.hud_battle().is_none());
        assert!(game.recruit.hud_opponent().is_none());
        assert_eq!(game.recruit.strip_opening().unwrap().turn, 1);
        assert_eq!(game.recruit.strip_opening().unwrap().attacker, Some(100));
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1"],
        );
        assert!(game.recruit.strip_opening().is_none());
    }

    #[test]
    fn client_exit_can_precede_server_or_be_missing() {
        let mut r = RecruitLog::default();
        r.power("GameEntity EntityID=1");
        let start = "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=2";
        r.task_power(start);
        r.power(start);
        r.power("TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1");
        assert!(r.animating());
        r.task_power("TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1");
        assert!(matches!(r.playback_view(), Some(RecruitView::Waiting)));
        r.power("TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1");
        r.power("TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0");
        assert!(r.playback_view().is_none());
        r.task_power(start);
        let now = std::time::Instant::now();
        r.expire_playback(now);
        assert!(r.animating());
        r.expire_playback(now + std::time::Duration::from_secs(16));
        assert!(r.playback_view().is_none());
    }

    #[test]
    #[ignore = "needs Solo Power.log with PowerTaskList board transitions"]
    fn replay_animation_timing() {
        let file = File::open(env::var_os("HS_BG_TEST_POWER_LOG").unwrap()).unwrap();
        let mut game = MatchLog::default();
        let mut matched = 0;
        let mut delayed = 0;
        let mut closed = 0;
        for line in BufReader::new(file).lines() {
            let line = line.unwrap();
            game.line(&line);
            if !line.contains("PowerTaskList.DebugPrintPower()") {
                continue;
            }
            if line.contains("BLOCK_START BlockType=ATTACK ")
                && game.recruit.playback.frame.is_some()
            {
                let b = game.recruit.hud_battle().unwrap();
                assert!(b.live);
                assert!(
                    matches!(game.hud_view(),Some(RecruitView::Combat(Some(s))) if s.turn == b.turn)
                );
                assert_eq!(game.recruit.hud_opponent().unwrap().player, b.player);
                matched += 1;
                if !game.recruit.in_combat {
                    delayed += 1;
                }
            }
            if line.contains("tag=BOARD_VISUAL_STATE value=1") {
                assert!(!game.recruit.animating());
                assert!(game.recruit.playback.frame.is_none());
                closed += 1;
            }
        }
        println!(
            "Animated attacks {matched}, after server phase {delayed}, closed boards {closed}"
        );
        assert!(matched > 0 && delayed > 0 && closed > 0);
    }

    #[test]
    fn captures_each_opponent_once_and_resets_match_history_and_races() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "GameEntity EntityID=1",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=1",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=91 CardID=TEST_OTHER",
                "tag=CARDTYPE value=HERO",
                "tag=PLAYER_ID value=6",
                "tag=PLAYER_LEADERBOARD_PLACE value=8",
                "FULL_ENTITY - Creating ID=100 CardID=TEST_MINION",
                "tag=CONTROLLER value=13",
                "tag=CARDTYPE value=MINION",
                "tag=ZONE value=PLAY",
                "tag=ZONE_POSITION value=1",
                "tag=ATK value=2",
                "tag=HEALTH value=3",
                "FULL_ENTITY - Creating ID=105 CardID=BG25_011pe",
                "tag=CONTROLLER value=13",
                "tag=ATTACHED value=6",
                "tag=ZONE value=PLAY",
                "tag=TAG_SCRIPT_DATA_NUM_1 value=34",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "TAG_CHANGE Entity=Local tag=BACON_CURRENT_COMBAT_PLAYER_ID value=2",
                "TAG_CHANGE Entity=Other tag=BACON_CURRENT_COMBAT_PLAYER_ID value=6",
                "BLOCK_START BlockType=ATTACK Entity=100",
                "TAG_CHANGE Entity=100 tag=ATK value=5",
                "TAG_CHANGE Entity=105 tag=ZONE value=REMOVEDFROMGAME",
                "BLOCK_START BlockType=ATTACK Entity=100",
            ],
        );
        let snapshot = game.recruit.current_opponent().unwrap();
        assert_eq!(
            (snapshot.player, snapshot.turn, snapshot.cards[0].attack),
            (6, 1, Some(2))
        );
        assert_eq!(game.recruit.opponent_at(8).unwrap().board, Some(snapshot));
        game.recruit.set_race("BEAST", Some(false));
        assert_eq!(game.recruit.lobby_races().get("BEAST"), Some(&false));
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
                "TAG_CHANGE Entity=5 tag=TURN value=2",
                "TAG_CHANGE Entity=[entityName=Pool Hero id=91 zone=SETASIDE zonePos=0 cardId=TEST_OTHER player=13] tag=PLAYER_LEADERBOARD_PLACE value=3",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "BLOCK_START BlockType=ATTACK Entity=100",
                "TAG_CHANGE Entity=Other tag=BACON_CURRENT_COMBAT_PLAYER_ID value=6",
                "BLOCK_START BlockType=ATTACK Entity=100",
            ],
        );
        assert!(game.recruit.current_opponent().is_none());
        assert_eq!(game.recruit.opponents().next().unwrap().turn, 1);
        assert!(game.recruit.opponent_at(8).is_none());
        let preview = game.recruit.opponent_at(3).unwrap();
        assert_eq!(preview.hero, Some("Pool Hero"));
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
                "TAG_CHANGE Entity=5 tag=NEXT_OPPONENT_PLAYER_ID value=6",
                "TAG_CHANGE Entity=91 tag=PLAYER_TECH_LEVEL value=4",
                "TAG_CHANGE Entity=91 tag=PLAYER_TRIPLES value=2",
            ],
        );
        let preview = game.recruit.opponent_at(3).unwrap();
        assert_eq!(
            (preview.tier, preview.triples, preview.next),
            (Some(4), Some(2), true)
        );
        assert_eq!(preview.board.unwrap().turn, 1);
        let next = game.recruit.next_preview().unwrap();
        assert_eq!(next.hero_id, Some("TEST_OTHER"));
        assert_eq!(next.player, 6);
        assert_eq!(next.board, preview.board);
        for [w, h] in [[1280, 720], [1366, 768], [1920, 1080], [3440, 1440]] {
            use crate::windows::ClientBounds;
            let game_area = ClientBounds::for_test([-w, 0], [w, h]);
            let panel = ClientBounds::for_test([-332, 0], [332, 430]);
            let mut labels = vec![];
            crate::widgets::portrait_labels(game_area, panel, &game.recruit, &[], &mut labels);
            assert!(
                labels
                    .iter()
                    .any(|m| m.valid() && m.marker.title.contains("Далее")),
                "{w}x{h}"
            );
        }
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
                "TAG_CHANGE Entity=5 tag=TURN value=3",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "TAG_CHANGE Entity=Other tag=BACON_CURRENT_COMBAT_PLAYER_ID value=6",
                "BLOCK_START BlockType=ATTACK Entity=100",
            ],
        );
        let snapshot = game.recruit.current_opponent().unwrap();
        assert_eq!((snapshot.turn, snapshot.cards[0].attack), (3, Some(5)));
        assert!(game.recruit.next_preview().is_none());
        assert_eq!(
            game.recruit.opponent_at(3).unwrap().previous.unwrap().turn,
            1
        );
        assert_eq!(game.recruit.opponent_at(3).unwrap().board, Some(snapshot));
        let history = game.recruit.encounters(6);
        assert_eq!(history.iter().map(|o| o.turn).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(history[0].cards[0].attack, Some(2));
        assert_eq!((history[0].undead_bonus, history[1].undead_bonus), (34, 0));
        assert_eq!(game.recruit.opponents().count(), 1);
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE"],
        );
        assert!(game.recruit.current_opponent().is_none());
        assert!(game.recruit.opponent_at(3).is_none());
        assert_eq!(game.recruit.encounters(6).len(), 2);
        feed(&mut game, "DebugPrintPower", &["CREATE_GAME"]);
        assert!(game.recruit.opponents().next().is_none());
        assert!(game.recruit.encounters(6).is_empty());
        assert!(game.recruit.leaderboard.is_empty());
        assert!(game.recruit.lobby_races().is_empty());
    }

    #[test]
    fn activate_requires_a_second_legal_option_and_a_valid_target_when_targeted() {
        let mut log = RecruitLog::default();
        for event in [
            "Player EntityID=5 PlayerID=2",
            "tag=TURN value=8",
            "tag=RESOURCES value=1",
            "Player EntityID=6 PlayerID=13",
            "tag=BACON_DUMMY_PLAYER value=1",
            "FULL_ENTITY - Creating ID=31 CardID=BG37_231",
            "tag=CONTROLLER value=2",
            "tag=CARDTYPE value=MINION",
            "tag=ZONE value=PLAY",
            "tag=ZONE_POSITION value=2",
            "tag=HAS_ACTIVATE_POWER value=1",
            "tag=INTERACTABLE_OBJECT value=1",
            "tag=INTERACTABLE_OBJECT_COST value=1",
            "FULL_ENTITY - Creating ID=32 CardID=BG28_582",
            "tag=CONTROLLER value=2",
            "tag=CARDTYPE value=MINION",
            "tag=ZONE value=PLAY",
            "tag=ZONE_POSITION value=1",
            "tag=HAS_ACTIVATE_POWER value=1",
            "tag=INTERACTABLE_OBJECT value=1",
        ] {
            log.power(event);
        }
        let ready = |log: &RecruitLog| {
            log.latest
                .as_ref()
                .unwrap()
                .activations()
                .map(|(c, cost)| (c.slot, cost))
                .collect::<Vec<_>>()
        };
        let banker = "option 1 type=POWER mainEntity=[entityName=Banker id=31 zone=PLAY zonePos=2 cardId=BG37_231 player=2] error=NONE";
        let bandit = "option 3 type=POWER mainEntity=[entityName=Bandit id=32 zone=PLAY zonePos=1 cardId=BG28_582 player=2] error=NONE";
        log.options("id=1");
        log.options(banker);
        log.options(banker);
        log.options(
            &banker
                .replace("option 1", "option 2")
                .replace("NONE", "REQ_ENOUGH_MANA"),
        );
        assert!(ready(&log).is_empty());
        log.options("id=2");
        log.options(banker);
        log.options(&banker.replace("option 1", "option 2"));
        log.options(bandit);
        log.options("target 0 entity=[entityName=Card id=33 zone=HAND] error=REQ_INVALID_TARGET");
        log.options(&bandit.replace("option 3", "option 4"));
        assert_eq!(ready(&log), [(2, 1)]);
        log.options("id=3");
        log.options(bandit);
        log.options("target 0 entity=[entityName=Card id=33 zone=HAND] error=NONE");
        log.options(&bandit.replace("option 3", "option 4"));
        log.options(banker);
        log.options(&banker.replace("option 1", "option 2"));
        assert_eq!(ready(&log), [(1, 0), (2, 1)]);
        log.latest.as_mut().unwrap().gold = Some(0);
        assert_eq!(ready(&log), [(1, 0)]);
        log.power("TAG_CHANGE Entity=32 tag=INTERACTABLE_OBJECT value=0");
        assert!(ready(&log).is_empty());
        log.options("id=4");
        log.options(bandit);
        log.options(&bandit.replace("option 3", "option 4"));
        assert!(ready(&log).is_empty());
        log.power("TAG_CHANGE Entity=32 tag=INTERACTABLE_OBJECT value=1");
        log.options("id=5");
        log.options(bandit);
        log.options(&bandit.replace("option 3", "option 4"));
        assert_eq!(ready(&log), [(1, 0)]);
        log.power("BLOCK_START BlockType=PLAY Entity=[entityName=Bandit id=32 zone=PLAY cardId=BG28_582 player=2]");
        assert!(ready(&log).is_empty());
    }

    #[test]
    #[ignore = "requires a Solo Power.log with minion activations"]
    fn replay_minion_activations() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut seen = 0;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            if let Some((_, source)) =
                line.split_once("GameState.DebugPrintPower() - BLOCK_START BlockType=PLAY Entity=[")
                && let Some((source, _)) = source.split_once(']')
                && token(source, "zone=") == Some("PLAY")
                && let Some(id) = number(source, "id=")
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
                && s.board.iter().any(|c| c.entity_id == id)
                && game
                    .recruit
                    .entities
                    .get(&id)
                    .is_some_and(|e| e.has_activate)
            {
                assert!(
                    s.activations().any(|(c, _)| c.entity_id == id),
                    "Missed {:?} on turn {} with {:?} gold, options {:?}",
                    token(source, "cardId="),
                    s.turn,
                    s.gold,
                    s.actions.activations
                );
                seen += 1;
            }
            game.line(&line);
        }
        eprintln!("Confirmed {seen} minion activations");
        assert!(seen > 0);
        Ok(())
    }

    #[test]
    fn tracks_stat_gains_between_tavern_options_and_expires_them() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "GameEntity EntityID=1",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=8",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=100 CardID=TEST_MINION",
                "tag=CONTROLLER value=2",
                "tag=CARDTYPE value=MINION",
                "tag=ZONE value=PLAY",
                "tag=ZONE_POSITION value=1",
                "tag=ATK value=2",
                "tag=HEALTH value=3",
            ],
        );
        feed(
            &mut game,
            "DebugPrintGame",
            &["GameType=GT_BATTLEGROUNDS", "PlayerID=2, PlayerName=Local"],
        );
        feed(&mut game, "DebugPrintOptions", &["id=1"]);
        for (event, option, expected) in [
            ("TAG_CHANGE Entity=100 tag=ATK value=12", "id=2", true),
            ("TAG_CHANGE Entity=Local tag=TURN value=9", "id=3", true),
            ("TAG_CHANGE Entity=Local tag=TURN value=10", "id=4", false),
        ] {
            feed(&mut game, "DebugPrintPower", &[event]);
            feed(&mut game, "DebugPrintOptions", &[option]);
            let snapshot = game.recruit.latest.as_ref().unwrap();
            assert_eq!(snapshot.actions.growing.contains(&100), expected, "{event}");
        }
    }

    #[test]
    fn publishes_only_at_options_and_freezes_the_board_during_combat() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "GameEntity EntityID=1",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=1",
                "tag=PLAYER_TECH_LEVEL value=1",
                "tag=RESOURCES value=3",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=100 CardID=TEST_MINION",
                "tag=CONTROLLER value=13",
                "tag=CARDTYPE value=MINION",
                "tag=ZONE value=PLAY",
                "tag=ZONE_POSITION value=1",
                "tag=ATK value=2",
                "tag=HEALTH value=3",
                "FULL_ENTITY - Creating ID=101 CardID=TB_BaconShop_DragBuy",
                "tag=CONTROLLER value=2",
                "tag=COST value=2",
            ],
        );
        feed(
            &mut game,
            "DebugPrintGame",
            &["GameType=GT_BATTLEGROUNDS", "PlayerID=2, PlayerName=Local"],
        );
        feed(&mut game, "DebugPrintOptions", &["id=1"]);
        game.line("D 00 PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1");
        assert!(game.recruit.preparing);
        let Some(RecruitView::Tavern(start)) = game.recruit_view() else {
            panic!("no first tavern");
        };
        assert_eq!(
            (start.turn, start.tier, start.gold, start.shop.len()),
            (1, Some(1), Some(3), 1)
        );
        assert!(matches!(
            recommend(start, None),
            PurchaseHint::NoAffordableMinion
        ));
        feed(
            &mut game,
            "DebugPrintOptions",
            &[
                "option 1 type=POWER mainEntity=[entityName=Test id=100 zone=PLAY cardId=TEST_MINION player=13] error=NONE errorParam=",
                "option 2 type=POWER mainEntity=[entityName=Drag To Buy id=101 zone=PLAY cardId=TB_BaconShop_DragBuy player=2] error=NONE errorParam=",
                "target 0 entity=[entityName=Test id=100 zone=PLAY cardId=TEST_MINION player=13] error=NONE errorParam=",
            ],
        );
        let Some(RecruitView::Tavern(available)) = game.recruit_view() else {
            panic!("no tavern with buy action");
        };
        assert!(matches!(
            recommend(available, None),
            PurchaseHint::Buy {
                cost: 2,
                gold_left: 1,
                ..
            }
        ));

        game.recruit.latest.as_mut().unwrap().roll_cost = Some(1);
        let play = "BLOCK_START BlockType=PLAY Entity=[entityName=Buy id=101 zone=PLAY cardId=TB_BaconShop_DragBuy player=2] EffectCardId= EffectIndex=0 Target=[entityName=Test id=100 zone=PLAY cardId=TEST_MINION player=13]";
        game.recruit.prepare_choice();
        assert!(game.recruit.pending_choice.is_some());
        game.recruit.power(play);
        let recorded = game.recruit.episodes[0].clone();
        assert_eq!(
            (
                recorded.gold,
                recorded.choices[recorded.picked].cost,
                recorded.choices.len()
            ),
            (3, 2, 2)
        );
        game.recruit.power(play);
        assert_eq!(game.recruit.episodes.len(), 1);
        let saved = serde_json::to_string(&recorded).unwrap();
        assert_eq!(recorded, serde_json::from_str(&saved).unwrap());
        let roll = "BLOCK_START BlockType=PLAY Entity=[entityName=Roll id=101 zone=PLAY cardId=TB_BaconShop_8p_Reroll_Button player=2] Target=0";
        for (moment, cost) in [(21, 0), (22, 2), (23, 1)] {
            game.recruit.decision = Some(moment);
            game.recruit.latest.as_mut().unwrap().roll_cost = Some(cost);
            if moment == 23 {
                game.recruit.apply_tag(101, "COST", "3");
            }
            game.recruit.power(roll);
        }
        let spend = game.recruit.spending;
        assert_eq!((spend.free, spend.paid, spend.unknown), (1, 2, 1));

        feed(
            &mut game,
            "DebugPrintOptions",
            &[
                "id=2",
                "option 1 type=POWER mainEntity=[entityName=Test id=100 zone=PLAY cardId=TEST_MINION player=13] error=NONE errorParam=",
                "option 2 type=POWER mainEntity=[entityName=Drag To Buy id=101 zone=PLAY cardId=TB_BaconShop_DragBuy player=2] error=REQ_ENOUGH_MANA errorParam=",
            ],
        );
        let Some(RecruitView::Tavern(unavailable)) = game.recruit_view() else {
            panic!("no tavern with rejected buy action");
        };
        assert_eq!(game.recruit.episodes[0], recorded);
        assert!(matches!(
            recommend(unavailable, None),
            PurchaseHint::NoAffordableMinion
        ));

        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=Local tag=RESOURCES_USED value=3",
                "TAG_CHANGE Entity=100 tag=CONTROLLER value=2",
                "TAG_CHANGE Entity=100 tag=ZONE value=HAND",
                "TAG_CHANGE Entity=100 tag=ZONE value=PLAY",
            ],
        );
        let Some(RecruitView::Tavern(during_purchase)) = game.recruit_view() else {
            panic!("no stable snapshot");
        };
        assert_eq!(
            (
                during_purchase.gold,
                during_purchase.board.len(),
                during_purchase.shop.len()
            ),
            (Some(3), 0, 1)
        );
        feed(&mut game, "DebugPrintOptions", &["id=3"]);
        let Some(RecruitView::Tavern(bought)) = game.recruit_view() else {
            panic!("no purchase snapshot");
        };
        assert_eq!(
            (bought.gold, bought.board.len(), bought.shop.len()),
            (Some(0), 1, 0)
        );

        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=2",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
                "TAG_CHANGE Entity=100 tag=DAMAGE value=3",
            ],
        );
        feed(&mut game, "DebugPrintOptions", &["id=4"]);
        let Some(RecruitView::Combat(Some(frozen))) = game.recruit_view() else {
            panic!("no combat view");
        };
        assert_eq!(frozen.board[0].health, Some(3));

        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1",
                "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
            ],
        );
        assert!(matches!(game.recruit_view(), Some(RecruitView::Waiting)));
        feed(
            &mut game,
            "DebugPrintPower",
            &["TAG_CHANGE Entity=Local tag=PLAYSTATE value=LOST"],
        );
        assert!(game.recruit_view().is_none());
    }

    #[test]
    fn captures_confirmed_upgrade_roll_and_spell_costs_from_options() {
        let mut game = MatchLog::default();
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "CREATE_GAME",
                "GameEntity EntityID=1",
                "Player EntityID=5 PlayerID=2",
                "tag=TURN value=2",
                "tag=PLAYER_TECH_LEVEL value=1",
                "tag=RESOURCES value=4",
                "tag=HERO_ENTITY value=7",
                "FULL_ENTITY - Creating ID=7 CardID=HERO",
                "tag=HEALTH value=30",
                "tag=DAMAGE value=3",
                "tag=ARMOR value=4",
                "Player EntityID=6 PlayerID=13",
                "tag=BACON_DUMMY_PLAYER value=1",
                "FULL_ENTITY - Creating ID=100 CardID=BG28_810",
                "tag=CONTROLLER value=13",
                "tag=CARDTYPE value=BATTLEGROUND_SPELL",
                "tag=ZONE value=PLAY",
                "tag=ZONE_POSITION value=4",
                "tag=COST value=1",
                "FULL_ENTITY - Creating ID=101 CardID=TB_BaconShop_DragBuy_Spell",
                "FULL_ENTITY - Creating ID=102 CardID=TB_BaconShop_8p_Reroll_Button",
                "tag=COST value=0",
                "FULL_ENTITY - Creating ID=103 CardID=TB_BaconShopTechUp02_Button",
                "tag=COST value=4",
                "FULL_ENTITY - Creating ID=104 CardID=BG28_571",
                "tag=CONTROLLER value=13",
                "tag=CARDTYPE value=BATTLEGROUND_SPELL",
                "tag=ZONE value=PLAY",
                "tag=ZONE_POSITION value=5",
                "tag=COST value=3",
            ],
        );
        feed(
            &mut game,
            "DebugPrintGame",
            &["GameType=GT_BATTLEGROUNDS", "PlayerID=2, PlayerName=Local"],
        );
        feed(
            &mut game,
            "DebugPrintOptions",
            &[
                "id=1",
                "option 2 type=POWER mainEntity=[entityName=Refresh id=102 zone=PLAY cardId=TB_BaconShop_8p_Reroll_Button player=2] error=NONE errorParam=",
                "option 12 type=POWER mainEntity=[entityName=Drag To Buy Spell id=101 zone=PLAY cardId=TB_BaconShop_DragBuy_Spell player=2] error=NONE errorParam=",
                "target 0 entity=[entityName=Tavern Coin id=100 zone=PLAY cardId=BG28_810 player=13] error=NONE errorParam=",
                "target 1 entity=[entityName=Hasty Excavation id=104 zone=PLAY cardId=BG28_571 player=13] error=NONE errorParam=",
                "option 16 type=POWER mainEntity=[entityName=Tavern Tier 2 id=103 zone=PLAY cardId=TB_BaconShopTechUp02_Button player=2] error=NONE errorParam=",
            ],
        );
        let Some(RecruitView::Tavern(snapshot)) = game.recruit_view() else {
            panic!("no tavern")
        };
        assert_eq!(snapshot.effective_health, Some(31));
        assert_eq!(snapshot.upgrade, Some(TavernUpgrade { tier: 2, cost: 4 }));
        assert_eq!(snapshot.roll_cost, Some(0));
        assert_eq!(snapshot.shop[0].buy_cost, Some(1));
        assert_eq!(snapshot.shop[1].buy_cost, None);
        assert_eq!(snapshot.shop[1].health_cost, Some(3));
        feed(
            &mut game,
            "DebugPrintPower",
            &[
                "TAG_CHANGE Entity=[entityName=Tavern Tier 2 id=103 zone=PLAY cardId=TB_BaconShopTechUp02_Button player=2] tag=COST value=5",
            ],
        );

        feed(
            &mut game,
            "DebugPrintOptions",
            &[
                "id=2",
                "option 2 type=POWER mainEntity=[entityName=Refresh id=102 zone=PLAY cardId=TB_BaconShop_8p_Reroll_Button player=2] error=REQ_ENOUGH_MANA errorParam=",
                "option 12 type=POWER mainEntity=[entityName=Drag To Buy Spell id=101 zone=PLAY cardId=TB_BaconShop_DragBuy_Spell player=2] error=NONE errorParam=",
                "target 0 entity=[entityName=Tavern Coin id=100 zone=PLAY cardId=BG28_810 player=13] error=REQ_ENOUGH_MANA errorParam=",
                "option 16 type=POWER mainEntity=[entityName=Tavern Tier 2 id=103 zone=PLAY cardId=TB_BaconShopTechUp02_Button player=2] error=REQ_ENOUGH_MANA errorParam=",
            ],
        );
        let Some(RecruitView::Tavern(snapshot)) = game.recruit_view() else {
            panic!("no tavern")
        };
        assert_eq!(snapshot.upgrade, None);
        assert_eq!(
            snapshot.actions.short_upgrade,
            Some(TavernUpgrade { tier: 2, cost: 5 })
        );
        assert_eq!(snapshot.roll_cost, None);
        assert!(snapshot.shop.iter().all(|card| card.buy_cost.is_none()
            && card.health_cost.is_none()
            && card.short_cost.is_none()));
    }

    #[test]
    fn recommends_a_triple_with_a_full_board_when_the_price_fits() {
        let minion = RecruitCard {
            card_id: Some("MINION".into()),
            attack: Some(2),
            health: Some(2),
            triple_id: Some(20),
            ..RecruitCard::default()
        };
        let mut snapshot = RecruitSnapshot {
            turn: 8,
            tier: Some(4),
            gold: Some(2),
            effective_health: None,
            upgrade: None,
            roll_cost: None,
            board: vec![RecruitCard::default(); 7],
            hero_power: None,
            shop: vec![RecruitCard {
                buy_cost: Some(3),
                slot: 1,
                ..minion.clone()
            }],
            excavation_ready: false,
            actions: Default::default(),
            hand_triples: vec![20],
        };
        snapshot.board[0] = minion;
        assert!(matches!(
            recommend(&snapshot, None),
            PurchaseHint::NoAffordableMinion
        ));

        snapshot.shop[0].buy_cost = Some(2);
        assert!(
            matches!(recommend(&snapshot, None), PurchaseHint::Buy { gold_left: 0, needs_slot: false, reason, .. } if reason.contains("triple"))
        );
        snapshot.hand_triples.clear();
        assert!(
            matches!(recommend(&snapshot, None), PurchaseHint::Buy { needs_slot: true, reason, .. } if reason.contains("pair"))
        );
        snapshot.board[0].triple_id = None;
        assert!(matches!(
            recommend(&snapshot, None),
            PurchaseHint::BoardFull
        ));
    }

    #[derive(Deserialize)]
    struct Replay {
        recruit: Vec<ExpectedRecruit>,
        #[serde(default)]
        combats: Vec<ExpectedCombat>,
    }

    #[derive(Deserialize)]
    struct ExpectedCombat {
        line: usize,
        observed_turn: u32,
        opponent_player_id: u32,
        board: Vec<ExpectedCard>,
    }

    #[derive(Deserialize)]
    struct ExpectedRecruit {
        line: usize,
        turn: u32,
        tier: Option<String>,
        gold: Option<i32>,
        board: Vec<ExpectedCard>,
        shop: Vec<ExpectedCard>,
    }

    #[derive(Deserialize)]
    struct ExpectedCard {
        slot: u32,
        card: Option<String>,
        attack: Option<String>,
        health_tag: Option<String>,
        damage: Option<String>,
        #[serde(rename = "type")]
        kind: String,
    }

    impl ExpectedCard {
        fn assert_matches(self, actual: &RecruitCard, line: usize) {
            let parse = |value: Option<String>| value?.parse::<i32>().ok();
            let damage = parse(self.damage).unwrap_or_default();
            assert_eq!(
                (
                    actual.slot,
                    &actual.card_id,
                    actual.attack,
                    actual.health,
                    actual.spell
                ),
                (
                    self.slot,
                    &self.card,
                    parse(self.attack),
                    parse(self.health_tag).map(|health| health - damage),
                    self.kind == "BATTLEGROUND_SPELL"
                ),
                "line {line}"
            );
        }
    }

    #[test]
    #[ignore = "requires a real Power.log and the independent Python replay output"]
    fn real_recruit_snapshots_match_the_replay() -> Result<(), Box<dyn std::error::Error>> {
        let power = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let expected =
            env::var_os("HS_BG_TEST_RECRUIT_JSON").ok_or("Set HS_BG_TEST_RECRUIT_JSON")?;
        let replay: Replay = serde_json::from_reader(BufReader::new(File::open(expected)?))?;
        let mut checkpoints = replay.recruit.into_iter().peekable();
        let mut combats = replay.combats.into_iter().peekable();
        let mut checked = 0;
        let mut combats_checked = 0;
        let mut game = MatchLog::default();
        for (index, line) in BufReader::new(File::open(power)?).lines().enumerate() {
            game.line(&line?);
            if combats
                .peek()
                .is_some_and(|checkpoint| checkpoint.line == index + 1)
            {
                let expected = combats.next().unwrap();
                let actual = game
                    .recruit
                    .current_opponent()
                    .expect("Expected observed opponent board");
                assert_eq!(
                    (actual.turn, actual.player, actual.cards.len()),
                    (
                        expected.observed_turn,
                        expected.opponent_player_id,
                        expected.board.len()
                    ),
                    "combat line {}",
                    index + 1
                );
                for (expected, actual) in expected.board.into_iter().zip(&actual.cards) {
                    expected.assert_matches(actual, index + 1);
                }
                combats_checked += 1;
            }
            if checkpoints
                .peek()
                .is_some_and(|checkpoint| checkpoint.line == index + 1)
            {
                let expected = checkpoints.next().unwrap();
                let Some(RecruitView::Tavern(actual)) = game.recruit_view() else {
                    panic!("Expected a recruit view at line {}", index + 1);
                };
                assert_eq!(
                    (
                        actual.turn,
                        actual.tier,
                        actual.gold,
                        actual.board.len(),
                        actual.shop.len()
                    ),
                    (
                        expected.turn,
                        expected.tier.and_then(|tier| tier.parse().ok()),
                        expected.gold,
                        expected.board.len(),
                        expected.shop.len()
                    ),
                    "line {}",
                    index + 1,
                );
                for (expected, actual) in expected
                    .board
                    .into_iter()
                    .zip(&actual.board)
                    .chain(expected.shop.into_iter().zip(&actual.shop))
                {
                    expected.assert_matches(actual, index + 1);
                }
                checked += 1;
            }
        }
        assert!(checkpoints.next().is_none());
        assert!(combats.next().is_none());
        assert!(checked > 0);
        println!(
            "Verified {checked} recruit checkpoints and {combats_checked} observed opponent boards"
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires a Solo Power.log"]
    fn replay_estimates_battle_openings() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut seen = std::collections::BTreeSet::new();
        let mut cache = crate::battle::Cache::default();
        let mut counts = [0; 7];
        let catalogue = test_catalogue()?;
        let mut results = std::collections::BTreeMap::new();
        let mut decisive = [0; 3];
        let mut coverage = [0; 2];
        if let Some(db) = catalogue.as_ref() {
            crate::battle::check_catalogue(db);
        }
        let mut deferred = 0;
        let mut brier = 0.0;
        let mut draws = [0usize; 2];
        let mut observed = ReplayOutcome::default();
        let mut draw_brier = 0.;
        let mut spell_plays = std::collections::BTreeSet::new();
        let mut unknown = BTreeMap::new();
        let mut opposing_auras = 0;
        let mut time = std::time::Duration::ZERO;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            game.line(&line);
            if line.contains("GameState.DebugPrintPower()")
                && line.contains("BlockType=PLAY ")
                && let Some((id, _)) = game.recruit.combat_spells.last()
            {
                spell_plays.insert((game.id, *id));
            }
            let outcome = observed.observe(&game, &line);
            if let Some((key, 2)) = outcome
                && let Some((_, outcomes, _)) = results.remove(&key)
            {
                let outcomes: [u32; 3] = outcomes;
                let n = f64::from(outcomes.iter().sum::<u32>());
                draw_brier += outcomes
                    .iter()
                    .enumerate()
                    .map(|(i, &k)| (f64::from(k) / n - f64::from(i == 2)).powi(2))
                    .sum::<f64>();
                draws[0] += 1;
                draws[1] += usize::from(outcomes[2] > outcomes[0].max(outcomes[1]));
            }
            let live = line.contains("BLOCK_START BlockType=ATTACK ");
            if !live && !line.contains("GameState.DebugPrintOptions() - id=") {
                continue;
            }
            if game.recruit_view().is_none() {
                continue;
            }
            let Some(open) = game.recruit.battle() else {
                continue;
            };
            // A hero attack is positive evidence of a decisive combat. Never
            // infer a draw from a missing event or feed a result into prediction.
            if open.live
                && let Some((key, winner @ 0..=1)) = outcome
                && let Some((odds, outcomes, partial)) = results.remove(&key)
            {
                let odds: [u32; 3] = odds;
                let outcomes: [u32; 3] = outcomes;
                let n = f64::from(outcomes.iter().sum::<u32>());
                brier += outcomes
                    .iter()
                    .enumerate()
                    .map(|(i, &k)| (f64::from(k) / n - f64::from(i == winner)).powi(2))
                    .sum::<f64>();
                decisive[0] += 1;
                decisive[1] +=
                    usize::from(outcomes[winner] > outcomes[1 - winner].max(outcomes[2]));
                if odds[winner] == 0 {
                    decisive[2] += 1;
                    eprintln!(
                        "Observed side {winner} absent in rounded odds {odds:?}, partial={partial}, turn {} · {:?}",
                        open.turn,
                        open.rows.each_ref().map(|r| r
                            .iter()
                            .map(|c| c.card_id.as_deref().unwrap_or("?"))
                            .collect::<Vec<_>>())
                    );
                }
            }
            if !seen.insert((game.id, open.turn, open.live)) {
                continue;
            }
            assert_eq!(open.live, open.seen == open.turn);
            let i = usize::from(open.live);
            counts[i] += 1;
            counts[4] += usize::from(open.cap.is_some());
            counts[5] += usize::from(open.tier[1].is_some());
            counts[6] += usize::from(open.life[1].is_some());
            let t = std::time::Instant::now();
            cache.refresh(Some(open.clone()), catalogue.as_ref(), |id| {
                catalogue.as_ref()?.faces.get(id)
            });
            time += t.elapsed();
            if let Some(result) = &cache.result {
                if open.live {
                    deferred += result.deferred;
                    assert_eq!(
                        result.deferred + result.rattles[0] + result.unknown.len(),
                        result.rattles[1]
                    );
                    for id in &result.unknown {
                        *unknown.entry(id.clone()).or_insert(0) += 1;
                    }
                    opposing_auras += usize::from(open.undead[1] > 0);
                    assert!(result.rattles[0] <= result.rattles[1]);
                    coverage[0] += result.rattles[0];
                    coverage[1] += result.rattles[1];
                    results.insert(
                        (game.id, open.turn),
                        (result.odds, result.outcomes, result.partial),
                    );
                }
                counts[2 + i] += 1;
                assert_eq!(result.odds.iter().sum::<u32>(), 100);
            }
        }
        eprintln!(
            "Practice/live openings, practice/live estimates, caps, foe tier, foe hp: {counts:?}. Runtime: {time:?}"
        );
        eprintln!(
            "Coverage, deferred {deferred}, unknown effects {unknown:?}, matched and observed live Deathrattle bodies: {coverage:?}, opposing undead auras: {opposing_auras}"
        );
        eprintln!(
            "Hero attacks, most likely outcome matched, rounded zero observed: {decisive:?} Brier sum {brier:.4}, confirmed empty boards {draws:?}"
        );
        let scored = draws[0] + decisive[0];
        if scored > 0 {
            eprintln!(
                "Coverage spell plays {}, scored {scored}, matched {}, total Brier sum {:.4}",
                spell_plays.len(),
                draws[1] + decisive[1],
                brier + draw_brier
            );
        }
        assert!(counts[3] > 0);
        Ok(())
    }

    #[test]
    #[ignore = "requires recorded solo matches and card catalogue"]
    fn replay_economy_for_hero_powers() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let names = env::var_os("HS_BG_TEST_NAMES").ok_or("Set HS_BG_TEST_NAMES")?;
        let cards: crate::hero_stats::Aliases =
            serde_json::from_reader(BufReader::new(File::open(names)?))?;
        let mut game = MatchLog::default();
        let mut options = false;
        let mut totals = BTreeMap::<String, [usize; 3]>::new();
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            let in_options = line.contains("GameState.DebugPrintOptions()");
            if options
                && (!in_options || line.contains("GameState.DebugPrintOptions() - id="))
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
            {
                let power = s.actions.short_power.as_ref().or(s.hero_power.as_ref());
                let id = power.map_or("no active option", |p| p.card_id.as_str());
                let counts = totals.entry(id.to_owned()).or_default();
                let mut plan =
                    crate::planner::evaluate(s, &[], None, |c| game.recruit.card_name(c));
                for c in &s.board {
                    plan.focus.consider_sale(
                        c,
                        false,
                        c.card_id
                            .as_ref()
                            .and_then(|id| cards.faces.get(id))
                            .map(|f| f.text.as_str()),
                    );
                }
                let hint = crate::purchase::recommend_action(s, None, None, &plan.focus);
                if power.is_none() {
                    assert!(!matches!(
                        hint,
                        PurchaseHint::SellForPower { .. } | PurchaseHint::HeroPower { .. }
                    ));
                }
                if let Some(short) = &s.actions.short_power {
                    counts[0] += 1;
                    assert!(short.cost.unwrap() > s.gold.unwrap());
                    assert!(!matches!(hint, PurchaseHint::HeroPower { .. }));
                }
                if let PurchaseHint::SellForPower {
                    sell,
                    second,
                    cost,
                    left,
                    ..
                } = hint
                {
                    counts[1] += 1;
                    assert!(s.hero_power.is_none() && s.actions.short_power.is_some());
                    assert!(second.is_none_or(|other| other.slot < sell.slot));
                    let mut budget = s.gold.unwrap();
                    for card in std::iter::once(sell).chain(second) {
                        assert!(s.actions.sell.contains(&card.entity_id));
                        assert!(!plan.focus.reserved(card));
                        budget += card.sell_value.unwrap_or(
                            if card.card_id.as_deref() == Some("BGS_049") {
                                3
                            } else {
                                1
                            },
                        );
                    }
                    assert_eq!(budget, cost + left);
                    assert!(left >= 0);
                    eprintln!(
                        "{} turn {} gold {:?} sell {:?} {:?} cost {cost}",
                        id,
                        s.turn,
                        s.gold,
                        sell.card_id,
                        second.and_then(|c| c.card_id.as_ref())
                    );
                }
                if s.actions.power_funded_by_sale && matches!(hint, PurchaseHint::HeroPower { .. })
                {
                    counts[2] += 1;
                    assert!(s.hero_power.is_some());
                }
            }
            options = in_options;
            game.line(&line);
        }
        eprintln!("Short, sales, activations after sales {totals:?}");
        assert!(!totals.is_empty());
        Ok(())
    }

    #[test]
    #[ignore = "requires the recorded Blackthorn turn three"]
    fn replay_exact_bloodbound() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut options = false;
        let mut gold = 2;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            let in_options = line.contains("GameState.DebugPrintOptions()");
            if options
                && (!in_options || line.contains("GameState.DebugPrintOptions() - id="))
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
                && s.turn == 3
                && s.gold == Some(gold)
                && s.board.len() == 2
                && s.shop
                    .iter()
                    .map(|c| c.card_id.as_deref().unwrap_or(""))
                    .eq(["BG37_041", "BG24_715", "BGS_004"])
            {
                let plan = crate::planner::evaluate(s, &[], None, |c| game.recruit.card_name(c));
                let advice = crate::purchase::Advice {
                    focus: &plan.focus,
                    meta: None,
                    hero: None,
                };
                let turn = crate::purchase::TurnPlan::build(s, advice);
                let first = turn.first(s, advice);
                if gold == 0 {
                    assert!(s.hero_power.is_none());
                    assert!(!matches!(first, PurchaseHint::HeroPower { .. }));
                    return Ok(());
                }
                assert_eq!(s.hero_power.as_ref().unwrap().card_id, "BG20_HERO_103p");
                assert_eq!(s.actions.power_uses, (2 - gold) as u32);
                assert_eq!(turn.repeats_power(), gold == 2);
                assert!(
                    matches!(first, PurchaseHint::HeroPower { cost: 1, gold_left, .. } if gold_left == gold - 1),
                    "expected Bloodbound with {gold} gold, roll={}",
                    matches!(first, PurchaseHint::Roll { .. })
                );
                let rest = turn.rest(s, advice, &first, false);
                assert_eq!(crate::purchase::balance(&first, &rest), Some(0));
                gold -= 1;
            }
            options = in_options;
            game.line(&line);
        }
        panic!("missing Bloodbound decision with {gold} gold");
    }

    #[test]
    #[ignore = "requires the recorded Y'Shaarj turn four"]
    fn replay_exact_sellemental_power() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut options = false;
        let mut stage = 0;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            let in_options = line.contains("GameState.DebugPrintOptions()");
            if options
                && (!in_options || line.contains("GameState.DebugPrintOptions() - id="))
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
                && s.turn == 4
                && s.shop
                    .iter()
                    .map(|c| c.card_id.as_deref().unwrap_or(""))
                    .eq(["BG26_805", "BG37_314", "BG19_010", "BG37_325", "BG28_805"])
            {
                let mut plan =
                    crate::planner::evaluate(s, &[], None, |c| game.recruit.card_name(c));
                for card in &s.board {
                    plan.focus.consider_sale(
                        card,
                        false,
                        Some("When you sell this, get a 3/3 Elemental."),
                    );
                }
                let hint = crate::purchase::recommend_action(s, None, None, &plan.focus);
                if stage == 0
                    && s.board
                        .iter()
                        .any(|c| c.card_id.as_deref() == Some("BGS_115"))
                {
                    assert_eq!(s.gold, Some(1));
                    assert!(s.hero_power.is_none());
                    assert!(
                        matches!(hint,PurchaseHint::SellForPower{sell,cost:2,..} if sell.slot==3),
                        "power {:?}, sellable {:?}, board {:?}",
                        s.actions.short_power,
                        s.actions.sell,
                        s.board
                    );
                    stage = 1;
                } else if stage == 1 && s.gold == Some(2) {
                    assert!(s.actions.short_power.is_none());
                    assert!(matches!(
                        hint,
                        PurchaseHint::HeroPower {
                            cost: 2,
                            gold_left: 0,
                            ..
                        }
                    ));
                    stage = 2;
                } else if stage == 2 && s.gold == Some(0) {
                    assert!(s.actions.short_power.is_none() && s.hero_power.is_none());
                    assert!(
                        matches!(hint,PurchaseHint::Play(c) if c.card_id.as_deref()==Some("BGS_115t"))
                    );
                    stage = 3;
                    break;
                }
            }
            options = in_options;
            game.line(&line);
        }
        assert_eq!(stage, 3);
        Ok(())
    }

    #[test]
    #[ignore = "requires the recorded two-Abomination board"]
    fn replay_exact_abominations() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut options = false;
        let mut found = 0;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            let in_options = line.contains("GameState.DebugPrintOptions()");
            if options
                && !in_options
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
                && s.board
                    .iter()
                    .map(|c| c.card_id.as_deref().unwrap_or(""))
                    .eq([
                        "BG28_300",
                        "BG37_Giant_900",
                        "BG25_010",
                        "BG37_871",
                        "BG30_124",
                        "BG30_124",
                        "BG30_129",
                    ])
                && s.board[5].attack.zip(s.board[5].health) == Some((119, 84))
            {
                let plan = crate::planner::evaluate(s, &[], None, |c| game.recruit.card_name(c));
                let text = |c: &RecruitCard| match c.card_id.as_deref() {
                    Some("BG28_300") => "Deathrattle: Summon two 1/1 Skeletons.",
                    Some("BG37_Giant_900") => "Deathrattle: Summon two 1/1 Plants.",
                    Some("BG25_010") => "Deathrattle: Summon a 2/1 Hand with Reborn.",
                    Some("BG30_124") => {
                        "Whenever you summon an Undead, gain +2/+2 permanently. (+6/+6 if it doesn't fit!)"
                    }
                    _ => "",
                };
                let tip =
                    crate::planner::arrange(&s.board, &plan.focus, game.recruit.next_board(), text);
                assert_eq!(
                    tip, None,
                    "turn {} · keep both Thundering Abominations behind Bonehead",
                    s.turn
                );
                assert!(crate::planner::arrange(&s.board, &plan.focus, None, |_| "").is_none());
                found += 1;
            }
            options = in_options;
            game.line(&line);
        }
        eprintln!("Recorded 119/84 Abomination positions checked: {found}");
        assert!(found > 0);
        Ok(())
    }

    #[test]
    #[ignore = "requires the recorded Flighty Scout opening"]
    fn replay_exact_flighty_scout_opening() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut in_options = false;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            let options = line.contains("GameState.DebugPrintOptions()");
            if in_options
                && !options
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
                && s.turn == 1
                && s.gold == Some(0)
                && s.board.is_empty()
                && let [scout] = s.actions.playable.as_slice()
                && scout.card_id.as_deref() == Some("BG32_330")
                && scout.slot == 1
            {
                assert!(matches!(crate::purchase::recommend(s, None),
                    PurchaseHint::KeepInHand { card, .. } if card.entity_id == scout.entity_id));
                return Ok(());
            }
            in_options = options;
            game.line(&line);
        }
        Err("No turn-one Flighty Scout in the local player's hand".into())
    }

    #[test]
    #[ignore = "requires the recorded Mantid Queen and Gatekeeper Amalgam match"]
    fn replay_exact_menagerie_shop() -> Result<(), Box<dyn std::error::Error>> {
        use crate::purchase::{offer_fit, recommend_action};
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut options = false;
        let mut found = 0;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            let in_options = line.contains("GameState.DebugPrintOptions()");
            let start = line.contains("GameState.DebugPrintOptions() - id=");
            if options
                && (!in_options || start)
                && let Some(RecruitView::Tavern(s)) = game.recruit_view()
                && s.shop
                    .iter()
                    .map(|c| c.card_id.as_deref().unwrap_or(""))
                    .eq([
                        "BG37_312", "BG26_963", "BG35_341", "BG20_101", "BG24_018", "BGS_041",
                        "BG28_521",
                    ])
                && s.board
                    .iter()
                    .filter(|c| c.card_id.as_deref() == Some("BG32_821"))
                    .count()
                    == 2
            {
                let plan = crate::planner::evaluate(s, &[], None, |_| "");
                assert!(plan.focus.menagerie);
                for i in [1, 2, 5] {
                    assert!(offer_fit(&s.shop[i], s, None, &plan.focus).is_none());
                }
                let hint = recommend_action(s, None, None, &plan.focus);
                assert_eq!(s.gold, Some(0));
                assert!(matches!(hint, PurchaseHint::Stop));

                // Keep the recorded cards, but allow a paid refresh and all purchases.
                let mut funded = s.clone();
                funded.gold = Some(4);
                funded.roll_cost = Some(1);
                for c in &mut funded.shop {
                    c.buy_cost = Some(if c.spell { 4 } else { 3 });
                }
                let plan = crate::planner::evaluate(&funded, &[], None, |_| "");
                assert!(matches!(
                    recommend_action(&funded, None, None, &plan.focus),
                    PurchaseHint::Roll { .. }
                ));
                found += 1;
            }
            options = in_options && (options || start);
            game.line(&line);
        }
        assert!(found > 0);
        Ok(())
    }

    #[test]
    #[ignore = "requires the recorded Hooktusk match"]
    fn replay_engine_and_coins() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut checked = [false; 4];
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            game.line(&line);
            if !line.contains("GameState.DebugPrintOptions()") {
                continue;
            }
            let Some(RecruitView::Tavern(s)) = game.recruit_view() else {
                continue;
            };
            let has = |c: &RecruitCard, id: &str| c.card_id.as_deref() == Some(id);
            let coins = s
                .actions
                .playable
                .iter()
                .filter(|c| has(c, "BG28_810") && c.spell)
                .map(|c| c.entity_id)
                .collect::<BTreeSet<_>>()
                .len();
            checked[0] |= s.turn == 6 && s.gold == Some(0) && coins == 2;
            checked[1] |= s.turn == 7 && s.gold == Some(2) && coins == 4;
            if s.board.iter().any(|c| has(c, "BG32_236"))
                && s.shop.iter().any(|c| has(c, "BG32_236"))
            {
                assert!(
                    s.board
                        .iter()
                        .chain(&s.shop)
                        .filter(|c| has(c, "BG32_236"))
                        .all(|c| c.triple_id.is_none())
                );
                checked[2] = true;
            }
            if s.board.iter().any(|c| has(c, "BG36_344_G"))
                && s.shop.iter().any(|c| c.slot == 4 && has(c, "BG25_032"))
                && s.shop.iter().any(|c| c.slot == 5 && has(c, "BG32_235"))
            {
                let plan = crate::planner::evaluate(s, &[], None, |_| "");
                let d = plan.direction.unwrap();
                assert!(
                    d.title.contains("Hooktusk")
                        && d.reason.contains("№4 Peggy")
                        && d.reason.contains("№5 Surfing")
                );
                assert_eq!(plan.focus.role(&s.shop[3]), crate::planner::Role::Support);
                if coins != 4 || s.shop[3].short_cost.is_none() || s.shop[4].short_cost.is_none() {
                    continue;
                }
                let hint = crate::purchase::recommend_action(s, None, None, &plan.focus);
                let crate::purchase::PurchaseHint::Coins {
                    minion,
                    coins: spent,
                    cost,
                    left,
                    bounties: 0,
                } = hint
                else {
                    panic!("expected coin plan");
                };
                assert!(matches!(minion.slot, 4 | 5));
                assert_eq!((spent, cost, left), (2, 3, 0));
                if !checked[3] {
                    eprintln!(
                        "slot {} · spend {} · observed {:?}",
                        minion.slot,
                        spent,
                        game.recruit.observed_races()
                    );
                    eprintln!(
                        "T{} gold={:?} coins={} {} {}",
                        s.turn, s.gold, coins, d.title, d.reason
                    );
                }
                checked[3] = true;
            }
            if checked.iter().all(|x| *x) {
                break;
            }
        }
        assert_eq!(checked, [true; 4]);
        Ok(())
    }

    #[test]
    #[ignore = "requires the recorded solo match with Buttons (player 8)"]
    fn replay_enemy_portraits() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut combats = 0;
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            game.line(&line);
            if !line.contains("GameState.DebugPrintPower()")
                || !line.contains("tag=BACON_IN_COMBAT_PHASE value=0")
            {
                continue;
            }
            combats += 1;
            // Expected PLAYER_ID by row at the end of individual fights in this log.
            let expected = match combats {
                1 => [3, 2, 4, 7, 1, 8, 6, 5],
                3 => [1, 3, 7, 6, 5, 4, 8, 2],
                8 => [5, 2, 8, 7, 4, 3, 1, 6],
                9 => [5, 2, 4, 3, 8, 7, 1, 6],
                _ => continue,
            };
            for (i, player) in expected.into_iter().enumerate() {
                let preview = game.recruit.opponent_at(i as u8 + 1);
                if player == 8 {
                    assert!(preview.is_none());
                    continue;
                }
                let preview = preview.unwrap();
                assert_eq!(preview.player, player);
                if player == 6 {
                    assert_eq!(preview.board.unwrap().turn, if combats < 8 { 1 } else { 8 });
                    assert!(preview.hero.is_some());
                }
                if player == 4 && combats == 9 {
                    assert_eq!(preview.board.unwrap().turn, 9);
                }
            }
        }
        assert!(combats >= 9);
        Ok(())
    }

    #[test]
    #[ignore = "requires the turn-six Echoing Roar regression log"]
    fn replay_echoing_roar() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            game.line(&line);
            if !line.contains("GameState.DebugPrintOptions") || !line.contains("BG28_814") {
                continue;
            }
            let Some(RecruitView::Tavern(s)) = game.recruit_view() else {
                continue;
            };
            if s.turn != 6
                || s.gold != Some(2)
                || s.board.len() != 6
                || !s.shop.iter().any(|c| {
                    c.slot == 5 && c.buy_cost == Some(2) && c.card_id.as_deref() == Some("BG28_814")
                })
            {
                continue;
            }
            assert_eq!(
                (s.tier, s.effective_health, s.roll_cost),
                (Some(4), Some(37), Some(1))
            );
            assert_eq!(game.recruit.next_player(), Some(5));
            assert!(s.actions.freeze && !s.actions.sell.is_empty());
            let primary = recommend(s, None);
            let PurchaseHint::BuySpell {
                card,
                cost: 2,
                gold_left: 0,
                ref reason,
            } = primary
            else {
                panic!("missing spell")
            };
            assert_eq!(card.slot, 5);
            let focus = crate::planner::evaluate(s, &[], None, |_| "").focus;
            let Some(PurchaseHint::Roll {
                cost: 1,
                gold_left: 1,
                reason: other,
            }) = crate::purchase::alternative(s, None, None, &focus, &primary)
            else {
                panic!("missing roll")
            };
            println!("Spell #{}: {reason}. Roll: {other}", card.slot);
            assert!(other.contains("пара"));
            return Ok(());
        }
        panic!("screenshot shop not found")
    }

    #[test]
    #[ignore = "requires the third-turn Hasty Excavation regression log"]
    fn replay_excavation() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let mut steps = [false; 3];
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            game.line(&line);
            if !line.contains("GameState.DebugPrintOptions()") {
                continue;
            }
            let Some(RecruitView::Tavern(s)) = game.recruit_view() else {
                continue;
            };
            if s.turn != 3
                || !s
                    .shop
                    .iter()
                    .any(|c| c.card_id.as_deref() == Some("BG29_300"))
            {
                continue;
            }
            match recommend(s, None) {
                PurchaseHint::Excavate {
                    spell,
                    minion,
                    cost: 3,
                } if s.gold == Some(2) && minion.slot == 2 => {
                    if let Some((spell, 3)) = spell
                        && spell.slot == 4
                    {
                        steps[0] = true;
                    }
                    if spell.is_none() && steps[0] {
                        steps[1] = true;
                    }
                }
                PurchaseHint::Buy { card, cost: 3, .. }
                    if steps[1] && s.gold == Some(3) && card.slot == 2 =>
                {
                    steps[2] = true;
                    break;
                }
                _ => {}
            }
        }
        assert_eq!(steps, [true; 3]);
        Ok(())
    }
    #[test]
    #[ignore = "requires a real Solo Battlegrounds Power.log"]
    fn verifies_live_log_tavern_actions() -> Result<(), Box<dyn std::error::Error>> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        let (mut upgrades, mut rolls, mut spells, mut health, mut hints) = (0, 0, 0, 0, [0; 4]);
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            if line.contains("GameState.DebugPrintOptions() - id=")
                && let Some(RecruitView::Tavern(snapshot)) = game.recruit_view()
                && let Some(gold) = snapshot.gold
            {
                upgrades += usize::from(snapshot.upgrade.is_some());
                rolls += usize::from(snapshot.roll_cost.is_some());
                spells += snapshot
                    .shop
                    .iter()
                    .filter(|card| card.spell && card.buy_cost.is_some())
                    .count();
                health += usize::from(snapshot.effective_health.is_some());
                match recommend(snapshot, None) {
                    PurchaseHint::Buy {
                        card,
                        cost,
                        gold_left,
                        ..
                    }
                    | PurchaseHint::BuySpell {
                        card,
                        cost,
                        gold_left,
                        ..
                    } => {
                        assert_eq!(card.buy_cost, Some(cost));
                        assert_eq!(gold_left, gold - cost);
                        assert!(gold_left >= 0);
                        hints[usize::from(card.spell)] += 1;
                    }
                    PurchaseHint::Upgrade {
                        tier,
                        cost,
                        gold_left,
                        ..
                    } => {
                        assert_eq!(snapshot.upgrade, Some(TavernUpgrade { tier, cost }));
                        assert_eq!(gold_left, gold - cost);
                        assert!(gold_left >= 0);
                        hints[2] += 1;
                    }
                    PurchaseHint::Roll {
                        cost, gold_left, ..
                    } => {
                        assert_eq!(snapshot.roll_cost, Some(cost));
                        assert_eq!(gold_left, gold - cost);
                        assert!(gold_left >= 0);
                        hints[3] += 1;
                    }
                    _ => {}
                }
            }
            game.line(&line);
        }
        assert!(upgrades > 0 && rolls > 0 && spells > 0 && health > 0);
        println!(
            "Confirmed options: {upgrades} upgrades, {rolls} rolls, {spells} spell offers, {health} hero health snapshots. Hints (minion/spell/upgrade/roll): {hints:?}"
        );
        Ok(())
    }
}
