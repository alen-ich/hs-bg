mod cleanup;
mod coach;
pub(crate) mod episode;
pub(crate) use coach::highlight;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use eframe::egui::{self, RichText, Ui};
use serde::{Deserialize, Serialize};

use crate::{
    art::Art,
    companion::{strip, surface},
    compositions::Build,
    hero_log::{LogReader, MatchLog},
    hud::{self, GOLD, GREEN, MUTED, TEXT},
    recruit::{RecruitCard, RecruitSnapshot},
};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Turn {
    #[serde(default)]
    kinds: Option<Vec<Kind>>,
    #[serde(default)]
    rules: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    episodes: Vec<episode::Episode>,
    #[serde(default)]
    evidence: Option<coach::Evidence>,
    pub turn: u32,
    tier: Option<i32>,
    slots: usize,
    gold: Option<i32>,
    power: Option<String>,
    triple: bool,
    actions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    action_ids: Vec<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    option: Option<coach::OptionAtEnd>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Kind {
    Buy,
    Sell,
    Roll,
    Upgrade,
    Power,
}

fn action_list(turn: &Turn) -> String {
    turn.actions
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let name = |n: &str| {
                turn.action_ids
                    .get(i)
                    .and_then(Option::as_deref)
                    .map_or_else(|| crate::i18n::name(n), |id| crate::i18n::card(id, n))
            };
            if let Some(n) = a.strip_prefix("Купил ") {
                return tf!("Купил {}", "Bought {}", name(n));
            }
            if let Some(n) = a.strip_prefix("Продал ") {
                return tf!("Продал {}", "Sold {}", name(n));
            }
            match a.as_str() {
                "Ролл" => tr!("Ролл", "Refresh"),
                "Поднял таверну" => tr!("Поднял таверну", "Leveled Tavern"),
                "Сила героя" => tr!("Сила героя", "Hero Power"),
                _ => a,
            }
            .to_owned()
        })
        .collect::<Vec<_>>()
        .join(" → ")
}

impl Turn {
    pub fn partial(turn: u32, episodes: Vec<episode::Episode>) -> Self {
        Self {
            turn,
            episodes,
            tier: None,
            slots: 0,
            gold: None,
            power: None,
            triple: false,
            actions: vec![],
            action_ids: vec![],
            kinds: None,
            option: None,
            rules: coach::VERSION,
            evidence: None,
        }
    }
    pub fn interrupted(
        turn: u32,
        episodes: Vec<episode::Episode>,
        actions: Vec<String>,
        action_ids: Vec<Option<String>>,
    ) -> Self {
        Self {
            actions,
            action_ids,
            ..Self::partial(turn, episodes)
        }
    }

    pub fn review(
        s: &RecruitSnapshot,
        actions: Vec<String>,
        log: &crate::recruit::RecruitLog,
    ) -> Self {
        let gold = s.gold.filter(|&g| g >= 0);
        let power = s
            .hero_power
            .as_ref()
            .filter(|p| {
                !matches!(s.actions.power_targets,crate::recruit::PowerTargets::Unknown)&&!matches!(&s.actions.power_targets,crate::recruit::PowerTargets::Required(ids) if ids.is_empty()) && p.cost
                    .zip(gold)
                    .is_some_and(|(cost, g)| cost > 0 && cost <= g)
            })
            .map(|p| p.name.clone());
        let third = s.shop.iter().find(|c| {
            let Some(id) = c.triple_id else { return false };
            !c.spell
                && s.actions.hand_size < 10
                && c.health_cost.is_none()
                && !s.actions.frozen.contains(&c.entity_id)
                && c.buy_cost
                    .zip(gold)
                    .is_some_and(|(cost, g)| (0..=g).contains(&cost))
                && s.board.iter().filter(|b| b.triple_id == Some(id)).count()
                    + s.hand_triples.iter().filter(|&&v| v == id).count()
                    >= 2
        });
        let mut t = Self {
            evidence: None,
            rules: coach::VERSION,
            episodes: log.episodes.clone(),
            kinds: (log.interrupted_turn != Some(s.turn)).then(|| log.action_kinds.clone()),
            turn: s.turn,
            tier: s.tier,
            slots: s.board.len(),
            gold,
            triple: third.is_some(),
            option: coach::OptionAtEnd::capture(s, log, third, power.as_deref()),
            power,
            action_ids: log.action_ids.clone(),
            actions,
        };
        t.evidence = Some(coach::Evidence::capture(&t, s));
        t
    }

    fn show(&self, ui: &mut Ui, id: &str) {
        if self.evidence.is_none() && self.rules == coach::VERSION && self.gold.is_none() {
            hud::small(
                ui,
                tf!(
                    "Ход {} · итог хода неизвестен",
                    "Turn {} · outcome unknown",
                    self.turn
                ),
            );
            if !self.actions.is_empty() {
                hud::small(ui, action_list(self));
            }
            return;
        }
        let mut note = vec![tf!("стол {}/7", "board {}/7", self.slots)];
        if self.evidence.is_some() && self.kinds.is_none() {
            note.push(tr!("неполная запись действий", "incomplete action log").into());
        }
        if let Some(g) = self.gold {
            note.push(tf!("{g} зол.", "{g} gold"));
        }
        if let Some(p) = &self.power {
            let p = crate::i18n::name(p);
            note.push(tf!("доступна {p}", "{p} available"));
        }
        if self.triple {
            note.push(tr!("можно собрать триплет", "triple available").into());
        }
        let color = if self.signals().contains(&true) {
            GOLD
        } else {
            MUTED
        };
        let summary = tf!(
            "Ход {}  ·  Т{}  ·  {}",
            "Turn {}  ·  T{}  ·  {}",
            self.turn,
            self.tier.map_or("—".into(), |v| v.to_string()),
            note.join("  ·  ")
        );
        if self.actions.is_empty() {
            ui.colored_label(color, summary);
        } else {
            egui::CollapsingHeader::new(RichText::new(summary).color(color))
                .id_salt((id, self.turn))
                .show(ui, |ui| {
                    ui.label(action_list(self));
                });
        }
    }

    fn signals(&self) -> [bool; 3] {
        [
            self.gold.is_some_and(|g| g >= 2),
            self.power.is_some(),
            self.triple,
        ]
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Record {
    session: String,
    start: String,
    hero: String,
    hero_id: String,
    build: Option<u32>,
    place: Option<u8>,
    turn: u32,
    tier: Option<i32>,
    board: Vec<RecruitCard>,
    names: BTreeMap<String, String>,
    composition: String,
    matched: bool,
    reviews: Vec<Turn>,
}

impl Record {
    pub(crate) fn capture(game: &MatchLog, session: &str) -> Option<Self> {
        // A partial session can be a spectator's view of another player.
        if !game.pick.confirmed {
            return None;
        }
        let (_, Some(s)) = game.result()? else {
            return None;
        };
        let id = game.pick.selected.as_deref().or_else(|| game.hero_id())?;
        let log = &game.recruit;
        let names = s
            .board
            .iter()
            .filter_map(|c| Some((c.card_id.clone()?, log.card_name(c).to_owned())))
            .collect();
        let plan = crate::planner::evaluate_offers(
            s,
            &[],
            None,
            Some(&[]),
            |_| true,
            |c| log.card_name(c),
        );
        Some(Self {
            session: session.to_owned(),
            start: game.started.clone(),
            hero: log.hero_name(id).to_owned(),
            hero_id: id.split("_SKIN_").next()?.to_owned(),
            build: game.pick.build,
            place: log.placement(),
            turn: s.turn,
            tier: s.tier,
            board: s.board.clone(),
            names,
            matched: false,
            composition: crate::i18n::build_key(
                plan.focus.title.as_deref().unwrap_or("Без направления"),
            )
            .to_owned(),
            reviews: {
                let mut rows = log.reviews.clone();
                if !log.episodes.is_empty() && rows.last().is_none_or(|t| t.turn < s.turn) {
                    rows.push(Turn::partial(s.turn, log.episodes.clone()));
                }
                rows
            },
        })
    }

    fn name(&self, card: &RecruitCard) -> &str {
        card.card_id
            .as_ref()
            .and_then(|id| self.names.get(id))
            .map_or("?", String::as_str)
    }

    fn match_build(&mut self, rows: &[Build]) {
        let mut best = 1;
        let mut title = None;
        for b in rows {
            let n = b
                .core
                .iter()
                .filter(|key| {
                    self.board
                        .iter()
                        .any(|c| b.matches_card(key, c.card_id.as_deref(), self.name(c)))
                })
                .count();
            if n > best {
                best = n;
                title = Some(&b.title);
            } else if n == best {
                title = None;
            }
        }
        if let Some(t) = title {
            self.matched = true;
            self.composition.clone_from(t);
        }
    }

    fn day(&self) -> Option<time::Date> {
        let mut parts = self.session.split('_');
        let mut date = time::Date::from_calendar_date(
            parts.next()?.parse().ok()?,
            time::Month::try_from(parts.next()?.parse::<u8>().ok()?).ok()?,
            parts.next()?.parse().ok()?,
        )
        .ok()?;
        if self.start.get(..8)? < self.session.get(11..19)?.replace('_', ":").as_str() {
            date = date.next_day()?;
        }
        Some(date)
    }
    fn date(&self) -> String {
        let day = self.day().map_or_else(String::new, |d| d.to_string());
        format!("{day}  {}", self.start.get(..5).unwrap_or(&self.start))
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Book {
    #[serde(default)]
    goal: Option<usize>,
    games: BTreeMap<String, Record>,
    imported: BTreeMap<String, u64>,
}

impl Book {
    fn add(&mut self, mut r: Record, rows: &[Build]) -> bool {
        let key = format!(
            "{}-{}-{}",
            r.day().map_or(0, |d| d.to_julian_day()),
            r.start,
            r.session
        );
        let entry = match self.games.entry(key) {
            std::collections::btree_map::Entry::Vacant(entry) => entry,
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                // Backfill only a matching, previously stored turn. Keep the
                // recorded result, composition and player actions unchanged.
                let mut changed = false;
                if entry.get().build != r.build {
                    return false;
                }
                for new in r.reviews.iter().filter(|t| !t.episodes.is_empty()) {
                    if !entry.get().reviews.iter().any(|t| t.turn == new.turn) {
                        entry
                            .get_mut()
                            .reviews
                            .push(Turn::partial(new.turn, new.episodes.clone()));
                        entry.get_mut().reviews.sort_by_key(|t| t.turn);
                        changed = true;
                    }
                }
                for old in &mut entry.get_mut().reviews {
                    if let Some(new) = r.reviews.iter().find(|t| {
                        t.turn == old.turn
                            && t.gold == old.gold
                            && t.tier == old.tier
                            && t.slots == old.slots
                    }) {
                        if old.rules == 0
                            && old.evidence.is_none()
                            && new.evidence.is_some()
                            && old.actions == new.actions
                            && old.power == new.power
                            && old.triple == new.triple
                        {
                            old.evidence = new.evidence.clone();
                            old.kinds = new.kinds.clone();
                            old.rules = new.rules;
                            changed = true;
                        }
                        if old.option.is_none() && new.option.is_some() {
                            old.option = new.option.clone();
                            changed = true;
                        }
                        for e in &new.episodes {
                            if old.episodes.len() < 3
                                && !old.episodes.iter().any(|p| p.moment == e.moment)
                            {
                                old.episodes.push(e.clone());
                                changed = true;
                            }
                        }
                    }
                }
                return changed;
            }
        };
        r.match_build(rows);
        entry.insert(r);
        true
    }
}

#[derive(Default)]
struct Stats {
    games: usize,
    places: usize,
    total: usize,
    top: usize,
    wins: usize,
    signals: [usize; 3],
}

impl Stats {
    fn add(&mut self, game: &Record) {
        self.games += 1;
        if let Some(p) = game.place {
            self.places += 1;
            self.total += usize::from(p);
            self.top += usize::from(p <= 4);
            self.wins += usize::from(p == 1);
        }
        for (i, n) in self.signals.iter_mut().enumerate() {
            *n += usize::from(game.reviews.iter().any(|t| t.signals()[i]));
        }
    }
    fn avg(&self) -> String {
        if self.places == 0 {
            "—".into()
        } else {
            format!("{:.2}", self.total as f64 / self.places as f64)
        }
    }
    fn top4(&self) -> String {
        if self.places == 0 {
            "—".into()
        } else {
            format!("{:.0}%", self.top as f64 * 100. / self.places as f64)
        }
    }
}

type Import = io::Result<(String, u64, Vec<Record>)>;

#[derive(Default)]
pub(crate) struct History {
    trainer: coach::Trainer,
    cleanup: cleanup::Cleanup,
    path: Option<PathBuf>,
    data: Arc<Book>,
    classified: Option<u32>,
    dirty: bool,
    saving: Option<thread::JoinHandle<bool>>,
    failed: Option<Instant>,
    last: Option<PathBuf>,
    pending: Option<Receiver<Import>>,
    error: Option<String>,
    page: usize,
    shown: usize,
}

impl History {
    pub fn load(settings: Option<&Path>) -> Self {
        let mut h = Self::default();
        h.path = settings.map(|p| p.with_file_name("history-v1.json"));
        if let Some(path) = &h.path {
            match fs::read(path).and_then(|v| Ok(serde_json::from_slice(&v)?)) {
                Ok(book) => h.data = Arc::new(book),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => {
                    h.error = Some(
                        tr!(
                            "Файл истории повреждён. Новые матчи видны до выхода.",
                            "History file is damaged. New matches are available until you exit."
                        )
                        .into(),
                    );
                    h.path = None;
                }
            }
        }
        h
    }

    fn import(&mut self, live: &Path) {
        let Some(root) = live.parent().and_then(Path::parent).map(Path::to_owned) else {
            return;
        };
        let (tx, rx) = mpsc::sync_channel(1);
        let done = self.data.imported.clone();
        let current = live.to_owned();
        self.last = Some(current.clone());
        self.pending = Some(rx);
        thread::spawn(move || {
            let dirs = match fs::read_dir(root) {
                Ok(dirs) => dirs,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            for dir in dirs.flatten() {
                let key = dir.file_name().to_string_lossy().into_owned();
                let file = dir.path().join("Power.log");
                if !key.starts_with("Hearthstone_") || file == current || !file.is_file() {
                    continue;
                }
                let Ok(meta) = file.metadata() else { continue };
                let size = meta.len();
                // Re-read locally available older logs once for coaching data.
                let key = format!("coach2/{key}");
                if done.get(&key) == Some(&size) {
                    continue;
                }
                if tx
                    .send(LogReader::archive(file).map(|records| (key, size, records)))
                    .is_err()
                {
                    break;
                }
            }
        });
    }

    pub fn poll(&mut self, log: &mut LogReader, rows: &[Build]) {
        if self.pending.is_none()
            && let Some(live) = log.source()
            && self.last.as_deref() != Some(live)
        {
            self.import(live);
        }
        let build = log.game.pick.build;
        let rows_for = |r: &Record| {
            if build.is_some() && r.build == build {
                rows
            } else {
                &[]
            }
        };
        if !rows.is_empty() && self.classified != build {
            self.classified = build;
            for r in Arc::make_mut(&mut self.data)
                .games
                .values_mut()
                .filter(|r| !r.matched && r.build == build)
            {
                r.match_build(rows);
                self.dirty |= r.matched;
            }
        }
        for r in log.finished.drain(..) {
            let builds = rows_for(&r);
            self.dirty |= Arc::make_mut(&mut self.data).add(r, builds);
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok((key, size, games))) => {
                    let data = Arc::make_mut(&mut self.data);
                    for r in games {
                        let builds = rows_for(&r);
                        data.add(r, builds);
                    }
                    data.imported.insert(key, size);
                    self.dirty = true;
                }
                Ok(Err(_)) => {
                    self.error = Some(
                        tr!(
                            "Не все прошлые партии удалось импортировать.",
                            "Some past games could not be imported."
                        )
                        .into(),
                    )
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
            }
        }
        if self
            .saving
            .as_ref()
            .is_some_and(thread::JoinHandle::is_finished)
        {
            self.finish_save();
        }
        if self.dirty
            && self.saving.is_none()
            && self.pending.is_none()
            && self
                .failed
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
            && let Some(path) = self.path.clone()
        {
            let book = Arc::clone(&self.data);
            self.dirty = false;
            self.saving = Some(thread::spawn(move || {
                crate::hero_stats::persist_cache(&path, book.as_ref()).is_ok()
            }));
        }
    }

    pub fn cleanup_logs(&mut self, log: &LogReader) {
        // Never discard an import source before its history has reached disk.
        if self.path.is_some()
            && !self.dirty
            && self.pending.is_none()
            && self.saving.is_none()
            && self.failed.is_none()
            && let Some(live) = log.source()
            && self.last.as_deref() == Some(live)
        {
            self.cleanup.schedule(live, &self.data.imported);
        }
    }

    fn finish_save(&mut self) {
        if let Some(job) = self.saving.take() {
            let ok = job.join().unwrap_or(false);
            self.failed = (!ok).then(Instant::now);
            self.dirty |= !ok;
        }
    }

    pub fn show(&mut self, ui: &mut Ui, art: &Art) {
        if self.failed.is_some() {
            ui.colored_label(
                GOLD,
                tr!(
                    "Не удалось сохранить историю. Повторим запись автоматически.",
                    "Could not save history. Will retry automatically."
                ),
            );
        }
        if let Some(error) = &self.error {
            ui.colored_label(GOLD, error);
        }
        if self.pending.is_some() {
            hud::small(ui, tr!("Читаем прошлые партии…", "Reading past games…"));
        }
        if self.data.games.is_empty() {
            surface().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(tr!("Пока нет завершённых партий", "No finished games yet"));
                ui.label(tr!("Открой Hearthstone для импорта прошлых партий. Новые результаты появятся после окончания матча.", "Open Hearthstone to import past games. New results appear after each match."));
            });
            return;
        }
        let mut all = Stats::default();
        for game in self.data.games.values() {
            all.add(game);
        }
        surface().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(4, |cols| {
                for (column, (name, value, color)) in cols.iter_mut().zip([
                    (tr!("Матчи", "Matches"), all.games.to_string(), TEXT),
                    (tr!("Ср. место", "Avg. place"), all.avg(), GOLD),
                    (tr!("Топ-4", "Top 4"), all.top4(), GREEN),
                    (tr!("Победы", "Wins"), all.wins.to_string(), TEXT),
                ]) {
                    hud::small(column, name);
                    column.label(RichText::new(value).font(hud::semibold(23.)).color(color));
                }
            });
            if all.places != all.games {
                hud::small(
                    ui,
                    tf!(
                        "Известных мест — {} из {}. Остальные в расчёт не входят.",
                        "Known placements — {} of {}. Others excluded.",
                        all.places,
                        all.games
                    ),
                );
            }
        });
        ui.horizontal(|ui| {
            for (i, name) in [
                tr!("Партии", "Games"),
                tr!("Герои", "Heroes"),
                tr!("Сборки", "Builds"),
                tr!("Тренер", "Coach"),
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.page, i, *name);
            }
        });
        if self.page == 3 {
            let mut goal = self.data.goal;
            let active = self.trainer.panel(ui, &self.data, &mut goal);
            if goal != self.data.goal {
                Arc::make_mut(&mut self.data).goal = goal;
                self.dirty = true;
            }
            if !active {
                coach::show(ui, &self.data);
            }
            return;
        }
        if self.page > 0 {
            let mut groups = BTreeMap::new();
            for r in self.data.games.values().rev() {
                let (key, name) = if self.page == 1 {
                    (r.hero_id.as_str(), crate::i18n::card(&r.hero_id, &r.hero))
                } else {
                    (
                        crate::i18n::build_key(&r.composition),
                        crate::i18n::build(&r.composition),
                    )
                };
                let (_, stats) = groups.entry(key).or_insert((name, Stats::default()));
                stats.add(r);
            }
            let mut rows: Vec<_> = groups.into_values().collect();
            rows.sort_by_key(|(_, s)| std::cmp::Reverse(s.games));
            hud::small(
                ui,
                tr!(
                    "Сборка определяется по итоговому столу. При нехватке данных указана ведущая раса.",
                    "Builds are inferred from the final board. If data is limited, the leading type is shown."
                ),
            );
            surface().show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("groups")
                    .striped(true)
                    .spacing([16., 10.])
                    .show(ui, |ui| {
                        for label in [
                            tr!("Название", "Name"),
                            tr!("Игр", "Games"),
                            tr!("Ср. место", "Avg. place"),
                            tr!("Топ-4", "Top 4"),
                            tr!("Побед", "Wins"),
                        ] {
                            hud::small(ui, label);
                        }
                        ui.end_row();
                        for (name, s) in rows {
                            ui.strong(name);
                            ui.label(s.games.to_string());
                            ui.colored_label(GOLD, s.avg());
                            ui.colored_label(GREEN, s.top4());
                            ui.label(s.wins.to_string());
                            ui.end_row();
                        }
                    });
            });
            return;
        }
        if all.signals.iter().any(|&n| n >= 2) {
            surface().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(tr!("Повторяется перед боем", "Recurring before combat"));
                for (n, why) in all.signals.into_iter().zip([
                    tr!("Оставалось 2+ золота", "2+ gold left"),
                    tr!("Была доступна платная сила героя", "Paid Hero Power available"),
                    tr!("В магазине оставалась доступная третья копия без заморозки", "An affordable third copy was left unfrozen in the shop"),
                ]) {
                    if n >= 2 {
                        ui.label(tf!("{why}  ·  матчей {n}", "{why}  ·  games {n}"));
                    }
                }
                hud::small(
                    ui,
                    tr!("Проверь эти ходы. По одному логу нельзя оценить выгоду каждого решения.", "Review these turns. The log alone cannot tell how valuable each choice was."),
                );
            });
        }
        let limit = self.shown.max(12);
        for (i, (id, r)) in self.data.games.iter().rev().take(limit).enumerate() {
            surface().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let accent = match r.place {
                        Some(1) => GOLD,
                        Some(2..=4) => GREEN,
                        _ => MUTED,
                    };
                    ui.label(
                        RichText::new(r.place.map_or("—".into(), |n| format!("#{n}")))
                            .font(hud::semibold(21.))
                            .color(accent),
                    );
                    ui.strong(crate::i18n::card(&r.hero_id, &r.hero));
                    ui.label(crate::i18n::build(&r.composition));
                    hud::small(ui, r.date());
                });
                let tier = r.tier.map_or("—".into(), |v| v.to_string());
                let heading = tf!(
                    "Ход {}  ·  Таверна {}  ·  Стол и разбор",
                    "Turn {}  ·  Tavern {}  ·  Board and review",
                    r.turn,
                    tier
                );
                egui::CollapsingHeader::new(heading)
                    .id_salt(id)
                    .default_open(i == 0)
                    .show(ui, |ui| {
                        if !r.board.is_empty() {
                            strip(
                                ui,
                                art,
                                &r.board,
                                |c| {
                                    art.display(c.card_id.as_deref())
                                        .map_or_else(|| r.name(c), |f| &f.name)
                                },
                                None,
                            );
                        }
                        if r.reviews.is_empty() {
                            hud::small(
                                ui,
                                tr!(
                                    "Нет подтверждённых переходов в бой.",
                                    "No confirmed transitions to combat."
                                ),
                            );
                        }
                        coach::review(ui, r);
                        for t in &r.reviews {
                            t.show(ui, id);
                        }
                    });
            });
        }
        if all.games > limit && ui.button(tr!("Ещё 12 матчей", "12 more games")).clicked()
        {
            self.shown = limit + 12;
        }
    }
}

impl Drop for History {
    fn drop(&mut self) {
        self.finish_save();
        if self.dirty
            && let Some(path) = &self.path
        {
            let _ = crate::hero_stats::persist_cache(path, self.data.as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn sample() -> Record {
        Record {
            session: "2026_12_29_16_44_43".into(),
            start: "18:58:57".into(),
            hero: "A".into(),
            hero_id: "A".into(),
            build: Some(42),
            place: Some(1),
            turn: 5,
            tier: Some(3),
            board: vec![],
            names: Default::default(),
            matched: false,
            composition: "Звери".into(),
            reviews: vec![Turn {
                evidence: None,
                episodes: vec![],
                rules: 0,
                kinds: None,
                turn: 4,
                tier: Some(3),
                slots: 3,
                gold: Some(2),
                power: None,
                triple: false,
                actions: vec!["Ролл".into()],
                action_ids: vec![],
                option: None,
            }],
        }
    }

    #[test]
    fn legacy_and_new_turns_keep_their_original_actions() {
        use crate::i18n::{Language, set};
        let mut turn = sample().reviews.remove(0);
        turn.actions = vec!["Ролл".into(), "Купил A".into(), "Поднял таверну".into()];
        let saved = serde_json::to_string(&turn).unwrap();
        let restored: Turn = serde_json::from_str(&saved).unwrap();
        set(Language::English);
        assert_eq!(
            action_list(&restored),
            "Refresh → Bought A → Leveled Tavern"
        );
        set(Language::Russian);
        assert_eq!(action_list(&restored), "Ролл → Купил A → Поднял таверну");
        assert_eq!(saved, serde_json::to_string(&restored).unwrap());
    }
    #[test]
    fn backfill_preserves_manual_history_and_only_merges_matching_balances() {
        let mut book = Book::default();
        let mut game = sample();
        assert!(book.add(game.clone(), &[]));
        game.place = Some(8);
        let t = &mut game.reviews[0];
        t.option = Some(coach::OptionAtEnd {
            facts: None,
            cost: 1,
            action: "Ролл".into(),
        });
        t.gold = Some(5);
        assert!(!book.add(game.clone(), &[]));
        game.reviews[0].gold = Some(2);
        assert!(book.add(game.clone(), &[]));
        assert!(!book.add(game, &[]));
        assert_eq!(book.games.values().next().unwrap().place, Some(1));
    }

    #[test]
    fn unversioned_episode_and_session_goal_round_trip() {
        let mut r = sample();
        let mut b = Book {
            goal: Some(2),
            ..Default::default()
        };
        let legacy = r#"{"moment":1,"gold":3,"tier":1,"board":[],"choices":[],"picked":0}"#;
        let e: episode::Episode = serde_json::from_str(legacy).unwrap();
        assert_eq!(e.rules, 0);
        assert!(b.add(r.clone(), &[]));
        r.reviews.push(Turn::partial(9, vec![e]));
        assert!(b.add(r.clone(), &[]));
        assert!(!b.add(r, &[]));
        let loaded: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert_eq!(loaded.goal, Some(2));
        assert_eq!(
            loaded
                .games
                .values()
                .next()
                .unwrap()
                .reviews
                .last()
                .unwrap()
                .episodes
                .len(),
            1
        );
    }
    #[test]
    fn sorts_midnight_games_on_the_following_day() {
        let mut book = Book::default();
        book.add(sample(), &[]);
        let mut late = sample();
        late.start = "00:08:23".into();
        book.add(late, &[]);
        assert_eq!(
            book.games.values().next_back().unwrap().date(),
            "2026-12-30  00:08"
        );
    }

    #[test]
    fn late_build_feed_reclassifies_matching_boards_only() {
        let mut game = sample();
        for id in ["A", "B"] {
            game.board.push(RecruitCard {
                card_id: Some(id.into()),
                ..Default::default()
            });
            game.names.insert(id.into(), id.into());
        }
        let mut log = LogReader::default();
        log.game.pick.build = Some(42);
        log.finished.push(game);
        let mut h = History::default();
        h.poll(&mut log, &[]);
        let row = Build {
            guide: None,
            description: None,
            title: "Test build".into(),
            core: vec!["A".into(), "B".into()],
            card_ids: Default::default(),
            race: None,
            tier: None,
            difficulty: None,
            synergy: vec![],
            commit: vec![],
        };
        log.game.pick.build = Some(43);
        h.poll(&mut log, std::slice::from_ref(&row));
        assert!(!h.data.games.values().next().unwrap().matched);
        log.game.pick.build = Some(42);
        h.poll(&mut log, &[row]);
        assert_eq!(
            h.data.games.values().next().unwrap().composition,
            "Test build"
        );
    }

    #[test]
    fn counts_distinct_games_and_only_known_places() {
        let mut all = Stats::default();
        let mut game = sample();
        game.reviews.push(game.reviews[0].clone());
        for place in [Some(1), None, Some(7)] {
            game.place = place;
            all.add(&game);
        }
        assert_eq!((all.games, all.wins, all.signals), (3, 1, [3, 0, 0]));
        assert_eq!(all.avg(), "4.00");
        assert_eq!(all.top4(), "50%");
    }

    #[test]
    fn round_trip_and_reimport_avoid_duplicates() {
        let path = std::env::temp_dir()
            .join(format!("hs-bg-history-{}", std::process::id()))
            .join("settings.json");
        let mut h = History::load(Some(&path));
        let mut log = LogReader::default();
        log.finished.push(sample());
        h.poll(&mut log, &[]);
        drop(h);
        let mut h = History::load(Some(&path));
        assert!(!Arc::make_mut(&mut h.data).add(sample(), &[]));
        let file = h.path.clone().unwrap();
        fs::write(&file, b"incomplete").unwrap();
        let mut h = History::load(Some(&path));
        log.finished.push(sample());
        h.poll(&mut log, &[]);
        assert_eq!(fs::read(&file).unwrap(), b"incomplete");
        fs::remove_file(file).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }

    #[test]
    #[ignore = "read-only local HS_BG_TEST_HISTORY and HS_BG_TEST_NAMES"]
    fn bilingual_history() {
        use crate::i18n::{self, Language};
        let load = |key| fs::read(std::env::var_os(key).unwrap()).unwrap();
        let book: Book = serde_json::from_slice(&load("HS_BG_TEST_HISTORY")).unwrap();
        assert!(!book.games.is_empty());
        let saved = serde_json::to_vec(&book).unwrap();
        let mut h = History::default();
        h.data = Arc::new(book);
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let mut art = Art::new(None);
        art.catalogue = Some(Arc::new(
            serde_json::from_slice(&load("HS_BG_TEST_NAMES")).unwrap(),
        ));
        i18n::catalogue(art.catalogue.as_ref());
        let mut reviewed = 0;
        for lang in [Language::English, Language::Russian] {
            i18n::set(lang);
            art.russian = !i18n::english();
            for game in h.data.games.values() {
                let check = |label: &str| {
                    assert_eq!(
                        label.chars().any(|c| ('А'..='я').contains(&c)),
                        art.russian,
                        "{label}"
                    )
                };
                check(&i18n::build(&game.composition));
                check(&i18n::card(&game.hero_id, &game.hero));
                for turn in &game.reviews {
                    if !turn.actions.is_empty() {
                        check(&action_list(turn));
                    }
                    for ep in &turn.episodes {
                        for choice in &ep.choices {
                            check(&choice.display_name());
                            check(&choice.display_reason());
                            reviewed += 1;
                        }
                    }
                }
            }
            for page in 0..4 {
                h.page = page;
                let out = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| h.show(ui, &art));
                });
                assert!(!out.shapes.is_empty());
            }
        }
        assert_eq!(saved, serde_json::to_vec(&*h.data).unwrap());
        eprintln!(
            "{} games, {} bilingual choice checks",
            h.data.games.len(),
            reviewed
        );
    }

    #[test]
    fn renders_history_and_both_grouped_views() {
        let mut h = History::default();
        Arc::make_mut(&mut h.data).add(sample(), &[]);
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let art = Art::new(None);
        for page in 0..4 {
            h.page = page;
            let out = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| h.show(ui, &art));
            });
            assert!(!out.shapes.is_empty());
        }
    }

    #[test]
    #[ignore = "requires a local solo Power.log"]
    fn replay_history() {
        let path = PathBuf::from(std::env::var_os("HS_BG_TEST_POWER_LOG").unwrap());
        let mut book = Book::default();
        for r in LogReader::archive(path).unwrap() {
            eprintln!(
                "{} {} {:?} {} T{:?} board {} reviews {} turn {}",
                r.date(),
                r.hero,
                r.place,
                r.composition,
                r.tier,
                r.board.len(),
                r.reviews.len(),
                r.turn
            );
            if r.start.starts_with("18:58:57") && r.session == "2026_12_29_16_44_43" {
                assert_eq!(r.place, Some(1));
                let actions = &r.reviews.iter().find(|t| t.turn == 4).unwrap().actions;
                assert!(
                    actions
                        .windows(2)
                        .any(|a| a == ["Продал Sellemental", "Сила героя"])
                );
            }
            let n = r.reviews.iter().map(|t| t.episodes.len()).sum::<usize>();
            eprintln!("Linked choices {n}, build {:?}", r.build);
            for t in &r.reviews {
                assert!(t.episodes.len() <= 3);
                for e in &t.episodes {
                    assert!(
                        e.picked < e.choices.len()
                            && e.choices.len() >= 2
                            && e.choices.iter().all(|c| (0..=e.gold).contains(&c.cost))
                    );
                }
                if let Some(candidate) = &t.option {
                    assert!(t.gold.is_some_and(|g| (0..=g).contains(&candidate.cost)));
                }
            }
            let audit = coach::Audit::of(std::iter::once(&r));
            assert!(audit.spendable <= audit.unspent);
            eprintln!(
                "Coach gold {}, actionable {}, turns {}",
                audit.unspent, audit.spendable, audit.known
            );
            assert!(r.reviews.windows(2).all(|t| t[0].turn < t[1].turn));
            assert!(r.place.is_none_or(|n| (1..=8).contains(&n)));
            assert!(book.add(r, &[]));
        }
        assert!(
            book.games
                .values()
                .any(|r| r.place.is_some() && !r.reviews.is_empty() && !r.board.is_empty())
        );
        let loaded: Book = serde_json::from_slice(&serde_json::to_vec(&book).unwrap()).unwrap();
        for r in loaded.games.into_values() {
            assert!(!book.add(r, &[]));
        }
    }
}
