use super::{Build, Focus, Pivot, RecruitCard, RecruitSnapshot, Role};

// These payoffs also work without a composition feed. Only boost a named
// synergy that is actually offered. Other T5–7 cards require meta evidence.
struct Engine {
    id: &'static str,
    name: &'static str,
    plan: fn() -> &'static str,
    targets: &'static [(&'static str, &'static str)],
}

const ENGINES: &[Engine] = &[
    Engine {
        id: "BG36_344",
        name: "Hooktusk",
        plan: || {
            tr!(
                "Пираты · раскопки усиливают остальных пиратов",
                "Pirates · Discover buffs other Pirates"
            )
        },
        targets: &[
            ("BG28_550", "Rodeo Performer"),
            ("BG26_817", "Blade Collector"),
            ("BG25_032", "Peggy Sturdybone"),
            ("BG32_235", "Surfing Sylvar"),
        ],
    },
    Engine {
        id: "BGS_041",
        name: "Kalecgos",
        plan: || {
            tr!(
                "Драконы · разыгрывай боевые кличи",
                "Dragons · play Battlecries"
            )
        },
        targets: &[
            ("BG_LOE_077", "Brann Bronzebeard"),
            ("BG34_633", "Draconic Warden"),
            ("BG32_820", "Firescale Hoarder"),
        ],
    },
    Engine {
        id: "BG26_523",
        name: "Tichondrius",
        plan: || {
            tr!(
                "Демоны · получай урон с защитой",
                "Demons · take damage with protection"
            )
        },
        targets: &[
            ("BG26_174", "Soul Rewinder"),
            ("BGS_004", "Wrath Weaver"),
            ("BG26_524", "Malchezaar"),
        ],
    },
    Engine {
        id: "BG24_003",
        name: "Nether Drake",
        plan: || {
            tr!(
                "Драконы · усиливай эффекты конца хода",
                "Dragons · amplify end-of-turn effects"
            )
        },
        targets: &[
            ("BG26_ICC_901", "Drakkari Enchanter"),
            ("BG31_301", "Efficient Engineer"),
        ],
    },
    Engine {
        id: "BG26_149",
        name: "Beatboxer",
        plan: || {
            tr!(
                "Механизмы · используй магнетизм на другом механизме",
                "Mechs · Magnetize onto another Mech"
            )
        },
        targets: &[("BG_DEEP_015", "Prosthetic Hand")],
    },
    Engine {
        id: "BG27_017",
        name: "Obsidian Ravager",
        plan: || {
            tr!(
                "Драконы · усиливай атаку перед боем",
                "Dragons · buff Attack before combat"
            )
        },
        targets: &[("BG24_003", "Nether Drake"), ("BGS_041", "Kalecgos")],
    },
    Engine {
        id: "BG35_602",
        name: "Lurking Leviathan",
        plan: || {
            tr!(
                "Звери · усиливай призывы в бою",
                "Beasts · buff combat summons"
            )
        },
        targets: &[
            ("BG35_604", "Sewer Lord"),
            ("BG19_010", "Sewer Rat"),
            ("BG26_800", "Manasaber"),
        ],
    },
    Engine {
        id: "BGS_018",
        name: "Goldrinn, the Great Wolf",
        plan: || {
            tr!(
                "Звери · повторяй предсмертный хрип",
                "Beasts · repeat Deathrattles"
            )
        },
        targets: &[
            ("BG25_354", "Titus Rivendare"),
            ("BGS_078", "Monstrous Macaw"),
            ("BG35_604", "Sewer Lord"),
        ],
    },
    Engine {
        id: "BG34_322",
        name: "Stalwart Kodo",
        plan: || {
            tr!(
                "Звери · призывай существ после начала боя",
                "Beasts · summon after combat starts"
            )
        },
        targets: &[("BG35_604", "Sewer Lord"), ("BG19_010", "Sewer Rat")],
    },
    Engine {
        id: "BG32_892",
        name: "Dream Inquisitor",
        plan: || {
            tr!(
                "Демоны · заклинания таверны с защитой от урона",
                "Demons · Tavern spells with damage protection"
            )
        },
        targets: &[("BG26_174", "Soul Rewinder"), ("BG26_523", "Tichondrius")],
    },
    Engine {
        id: "BG31_871",
        name: "Batty Terrorguard",
        plan: || {
            tr!(
                "Демоны · усиливай лавку перед поглощением",
                "Demons · buff the shop before consuming"
            )
        },
        targets: &[
            ("BG35_152", "Void Pup Trainer"),
            ("BG32_892", "Dream Inquisitor"),
        ],
    },
    Engine {
        id: "BG27_016",
        name: "Champion of Sargeras",
        plan: || {
            tr!(
                "Демоны · поглощай усиленную лавку",
                "Demons · consume the buffed shop"
            )
        },
        targets: &[
            ("BG31_871", "Batty Terrorguard"),
            ("BG34_500", "Flaming Enforcer"),
        ],
    },
    Engine {
        id: "BG37_876",
        name: "Shackled Shade",
        plan: || {
            tr!(
                "Нежить · собирай хрипы и перерождение",
                "Undead · collect Deathrattles and Reborn"
            )
        },
        targets: &[
            ("BG25_010", "Handless Forsaken"),
            ("BG25_022", "Scarlet Skull"),
            ("BG28_309", "Mummifier"),
        ],
    },
    Engine {
        id: "BG30_129",
        name: "Catacomb Crasher",
        plan: || {
            tr!(
                "Нежить · заполняй стол перед призывами",
                "Undead · fill your board before summoning"
            )
        },
        targets: &[
            ("BG25_010", "Handless Forsaken"),
            ("BG28_300", "Harmless Bonehead"),
            ("BG30_124", "Thundering Abomination"),
        ],
    },
    Engine {
        id: "BG31_999",
        name: "Stitched Salvager",
        plan: || {
            tr!(
                "Нежить · сильный хрип поставь слева от Утилизатора",
                "Undead · put a strong Deathrattle left of Salvager"
            )
        },
        targets: &[("BG31_835", "Deathly Striker"), ("BG28_309", "Mummifier")],
    },
    Engine {
        id: "BG33_885",
        name: "Sanguine Refiner",
        plan: || {
            tr!(
                "Свинобразы · раздавай усиленные самоцветы",
                "Quilboar · spread buffed Blood Gems"
            )
        },
        targets: &[("BG20_104", "Bonker"), ("BG26_867", "Three Lil' Quilboar")],
    },
    Engine {
        id: "BG33_884",
        name: "Bloodsnout Warlord",
        plan: || {
            tr!(
                "Свинобразы · ищи натиск и усиления самоцветов",
                "Quilboar · look for Rally and Gem buffs"
            )
        },
        targets: &[
            ("BG20_104", "Bonker"),
            ("BG33_885", "Sanguine Refiner"),
            ("BG33_883", "Razorfen Vineweaver"),
        ],
    },
    Engine {
        id: "BG36_333",
        name: "Jailbird Juggernaut",
        plan: || {
            tr!(
                "Свинобразы · усиливай голема через Исполина",
                "Quilboar · grow your Golem with Juggernaut"
            )
        },
        targets: &[
            ("BG33_884", "Bloodsnout Warlord"),
            ("BG23_017", "Sanguine Champion"),
        ],
    },
    Engine {
        id: "BG28_707",
        name: "Living Azerite",
        plan: || {
            tr!(
                "Элементали · играй заклинания до обновления",
                "Elementals · cast spells before refreshing"
            )
        },
        targets: &[
            ("BG37_013", "Thunder Knight"),
            ("BG36_352", "Unbound Tempest"),
        ],
    },
    Engine {
        id: "BG37_883",
        name: "Wave Watcher",
        plan: || {
            tr!(
                "Элементали · повторяй эффекты конца хода",
                "Elementals · repeat end-of-turn effects"
            )
        },
        targets: &[
            ("BG26_ICC_901", "Drakkari Enchanter"),
            ("BG31_301", "Efficient Engineer"),
        ],
    },
    Engine {
        id: "BG37_014",
        name: "Land Upheaver",
        plan: || {
            tr!(
                "Элементали · повторяй хрипы и разыгрывай элементалей",
                "Elementals · repeat Deathrattles and play Elementals"
            )
        },
        targets: &[("BG25_354", "Titus Rivendare"), ("BGS_115", "Sellemental")],
    },
    Engine {
        id: "BG36_704",
        name: "Shamanic Tidecaller",
        plan: || {
            tr!(
                "Мурлоки · направляй заклинания на мурлоков",
                "Murlocs · target Murlocs with spells"
            )
        },
        targets: &[
            ("BG26_137", "Bream Counter"),
            ("BG27_556", "Diremuck Forager"),
        ],
    },
    Engine {
        id: "BG26_354",
        name: "Choral Mrrrglr",
        plan: || {
            tr!(
                "Мурлоки · держи крупных существ в руке",
                "Murlocs · keep large minions in hand"
            )
        },
        targets: &[
            ("BG26_137", "Bream Counter"),
            ("BG37_864", "Ambitious Recruit"),
            ("BG29_300", "Very Hungry Winterfinner"),
        ],
    },
    Engine {
        id: "BG34_145",
        name: "Futurefin",
        plan: || {
            tr!(
                "Мурлоки · усиливай крайнего слева в руке",
                "Murlocs · buff the leftmost card in hand"
            )
        },
        targets: &[
            ("BG27_556", "Diremuck Forager"),
            ("BG26_354", "Choral Mrrrglr"),
        ],
    },
    Engine {
        id: "BG37_049",
        name: "Tainted Tormentor",
        plan: || {
            tr!(
                "Аберрации · сбрасывай карты и призывай существ",
                "Aberrations · discard and summon"
            )
        },
        targets: &[
            ("BG36_311", "Abyssal Envoy"),
            ("BG36_116", "Underrot Spawn"),
        ],
    },
    Engine {
        id: "BG36_109",
        name: "The Shadow of Doubt",
        plan: || {
            tr!(
                "Аберрации · пополняй руку ради усиления божества",
                "Aberrations · refill hand to buff your deity"
            )
        },
        targets: &[
            ("BG36_311", "Abyssal Envoy"),
            ("BG36_100", "Wandering Willbreaker"),
        ],
    },
    Engine {
        id: "BG36_111",
        name: "Sha of Fear",
        plan: || {
            tr!(
                "Аберрации · разыгрывай заклинания таверны",
                "Aberrations · play Tavern spells"
            )
        },
        targets: &[
            ("BG36_311", "Abyssal Envoy"),
            ("BG36_100", "Wandering Willbreaker"),
        ],
    },
    Engine {
        id: "BG33_826",
        name: "Wizened Captain",
        plan: || {
            tr!(
                "Пираты · разыгрывай заклинания таверны",
                "Pirates · play Tavern spells"
            )
        },
        targets: &[
            ("BG33_822", "Bigwig Bandit"),
            ("BG33_823", "Sky Admiral Rogers"),
            ("BG26_817", "Blade Collector"),
        ],
    },
    Engine {
        id: "BG26_148",
        name: "Scrap Scraper",
        plan: || {
            tr!(
                "Механизмы · повторяй хрипы ради магнетизма",
                "Mechs · repeat Deathrattles for Magnetic"
            )
        },
        targets: &[
            ("BG25_354", "Titus Rivendare"),
            ("BGS_071", "Deflect-o-Bot"),
        ],
    },
    Engine {
        id: "BG37_178",
        name: "Light Generator",
        plan: || {
            tr!(
                "Механизмы · обновляй божественные щиты",
                "Mechs · refresh Divine Shields"
            )
        },
        targets: &[
            ("BGS_071", "Deflect-o-Bot"),
            ("BG29_611", "Cord Puller"),
            ("BG_BOT_911", "Annoy-o-Module"),
        ],
    },
    Engine {
        id: "BG37_318",
        name: "Eclectic Musician",
        plan: || {
            tr!(
                "Разные расы · повторяй эффект конца хода",
                "Menagerie · repeat end-of-turn effects"
            )
        },
        targets: &[
            ("BG26_ICC_901", "Drakkari Enchanter"),
            ("BG31_301", "Efficient Engineer"),
        ],
    },
    Engine {
        id: "BG34_320",
        name: "The Last One Standing",
        plan: || {
            tr!(
                "Разные расы · усиль каждого представителя",
                "Menagerie · buff each type"
            )
        },
        targets: &[
            ("BG37_318", "Eclectic Musician"),
            ("BG22_402", "Mantid Queen"),
        ],
    },
];

pub(super) fn base(c: &RecruitCard) -> &str {
    let id = c.card_id.as_deref().unwrap_or_default();
    match id {
        "TB_BaconUps_079" => "BGS_004",
        "TB_BaconUps_099" => "BG_BOT_911",
        "TB_BaconUps_156" => "BGS_115",
        "TB_BaconUps_123" => "BGS_071",
        "TB_BaconUps_135" => "BGS_078",
        "TB_BaconUps_045" => "BG_LOE_077",
        "TB_BaconUps_109" => "BGS_041",
        "TB_BaconUps_085" => "BGS_018",
        _ => id.strip_suffix("_G").unwrap_or(id),
    }
}

pub(crate) fn is_engine(c: &RecruitCard) -> bool {
    !c.spell && matches!(c.tavern_tier, Some(5..=7)) && ENGINES.iter().any(|e| e.id == base(c))
}

pub(super) fn suggest<'a>(
    s: &'a RecruitSnapshot,
    rows: &[&Build],
    locked: Option<&Build>,
    offers: &'a [RecruitCard],
    focus: &mut Focus,
    available: &impl Fn(&str) -> bool,
    name: &impl Fn(&'a RecruitCard) -> &'a str,
) -> Option<Pivot> {
    let mut best = None;
    let mut result = None;
    let mut boosts = Vec::new();
    for (source, cards) in [
        (2, s.board.as_slice()),
        (1, s.actions.playable.as_slice()),
        (0, offers),
    ] {
        for anchor in cards
            .iter()
            .filter(|c| !c.spell && matches!(c.tavern_tier, Some(5..=7)))
        {
            let tier = anchor.tavern_tier?;
            let golden = anchor
                .card_id
                .as_deref()
                .is_some_and(|id| id.ends_with("_G") || id.starts_with("TB_BaconUps_"));
            let engine = ENGINES.iter().find(|e| e.id == base(anchor));
            let allies = engine.map_or(0, |e| {
                e.targets
                    .iter()
                    .filter(|(id, _)| s.board.iter().any(|c| base(c) == *id))
                    .count()
            });
            let matches = |b: &Build, k: &str, c: &'a RecruitCard| {
                b.matches_card(k, c.card_id.as_deref(), name(c))
            };
            let mut meta = None;
            let mut support = 0;
            for &b in rows {
                if locked.is_some_and(|fixed| fixed.title != b.title) {
                    continue;
                }
                if locked.is_none() && !focus.board.fits(b, &s.board, name) {
                    continue;
                }
                let Some(key) = b
                    .commit
                    .iter()
                    .chain(&b.core)
                    .find(|k| matches(b, k, anchor))
                else {
                    continue;
                };
                let count = b
                    .core
                    .iter()
                    .chain(&b.commit)
                    .filter(|k| *k != key && s.board.iter().any(|c| matches(b, k, c)))
                    .collect::<std::collections::BTreeSet<_>>()
                    .len();
                // A shared utility card alone does not select a specific composition.
                if locked.is_none() && focus.board.invested && count == 0 {
                    continue;
                }
                if count == 0
                    && locked.is_none()
                    && b.race.is_some()
                    && b.race != anchor.race.as_deref()
                    && !b.commit.contains(key)
                {
                    continue;
                }
                if meta.is_none() || count > support {
                    meta = Some((b, key));
                    support = count;
                }
            }
            if meta.is_none() && (engine.is_none() || locked.is_some()) {
                continue;
            }
            if locked.is_none()
                && focus.board.invested
                && meta.is_none()
                && !anchor
                    .race
                    .as_deref()
                    .is_some_and(|r| focus.matches_race(r))
                && allies == 0
            {
                continue;
            }
            let same_race = anchor
                .race
                .as_ref()
                .filter(|r| r.as_str() != "ALL")
                .is_some_and(|race| {
                    s.board
                        .iter()
                        .any(|c| !std::ptr::eq(c, anchor) && c.race.as_ref() == Some(race))
                });
            if source == 0
                && locked.is_none()
                && support == 0
                && allies == 0
                && (!same_race
                    || (focus.established
                        && !anchor
                            .race
                            .as_deref()
                            .is_some_and(|r| focus.matches_race(r))))
            {
                continue;
            }
            let rank = (source, golden, support, allies, same_race, tier);
            if best.is_some_and(|prev| prev >= rank) {
                continue;
            }
            let mut hits = Vec::new();
            let mut missing = Vec::new();
            let mut target = |label: &str, test: &dyn Fn(&'a RecruitCard) -> bool| {
                if s.board.iter().chain(&s.actions.playable).any(test) {
                    return;
                }
                if let Some(c) = offers
                    .iter()
                    .find(|c| !c.spell && !std::ptr::eq(*c, anchor) && test(c))
                {
                    if !hits
                        .iter()
                        .any(|(card, _): &(&RecruitCard, String)| card.slot == c.slot)
                    {
                        hits.push((c, label.to_owned()));
                    }
                } else {
                    missing.push(label.to_owned());
                }
            };
            if let Some((b, key)) = meta {
                for k in b.core.iter().filter(|k| *k != key) {
                    if b.id(k).is_none_or(available) {
                        target(k, &|c| matches(b, k, c));
                    }
                }
            }
            if let Some(e) = engine
                && locked.is_none()
            {
                for &(id, label) in e.targets {
                    if available(id) {
                        target(label, &|c| base(c) == id);
                    }
                }
            }
            let (label, plan) = if let Some(e) = engine {
                (e.name, (e.plan)())
            } else if let Some((b, k)) = meta {
                (k.as_str(), b.title.as_str())
            } else {
                continue;
            };
            let label = crate::i18n::name(label);
            let plan = crate::i18n::build(plan);
            let location = match source {
                2 => "".to_owned(),
                1 => tr!("В руке · ", "In hand · ").to_owned(),
                _ => format!("№{} · ", anchor.slot),
            };
            let title = tf!(
                "{location}Т{tier} {}{label}",
                "{location}T{tier} {}{label}",
                if golden { "★ " } else { "" }
            );
            let targets = if !hits.is_empty() {
                hits.iter()
                    .take(2)
                    .map(|(c, key)| format!("№{} {}", c.slot, crate::i18n::name(key)))
                    .collect::<Vec<_>>()
                    .join(" · ")
            } else {
                missing.first().map_or(String::new(), |k| {
                    tf!("Ищи {}", "Look for {}", crate::i18n::name(k))
                })
            };
            let reason = if targets.is_empty() {
                plan.to_owned()
            } else {
                format!("{plan}\n{targets}")
            };
            best = Some(rank);
            result = Some(Pivot { title, reason });
            boosts.clear();
            // A suggestion does not replace a pin or an established composition.
            if locked.is_none()
                && (support > 0 || allies > 0 || same_race || golden || !focus.established)
            {
                if source == 0 {
                    boosts.extend(anchor.card_id.clone());
                } else {
                    boosts.extend(hits.iter().filter_map(|(c, _)| c.card_id.clone()));
                }
            }
        }
    }
    if !boosts.is_empty() {
        focus.direction_title = result.as_ref().map(|p| p.title.clone());
    }
    for id in boosts {
        focus.roles.entry(id).or_insert(Role::Support);
    }
    result
}
