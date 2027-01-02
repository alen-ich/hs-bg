//! Translate only public guide prose. Shared slots let both the initial and
//! rated snapshots pick up results without changing pin or history keys.
use crate::{
    compositions::Build,
    hero_stats::{Aliases, persist_cache, read_cache},
    stats_http::{Failure, agent},
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, OnceLock, Weak},
    thread,
};
use ureq::Agent;

#[derive(Default)]
struct Localized {
    title: OnceLock<String>,
    advice: OnceLock<Advice>,
}

struct Advice {
    timing: String,
    tips: String,
    full: String,
}

pub(crate) struct Prose {
    id: String,
    title: String,
    timing: String,
    tips: String,
    ru: Localized,
    en: Localized,
}

impl Prose {
    pub(super) fn new(id: &str, title: String, timing: String, tips: String) -> Self {
        Self {
            id: id.into(),
            title,
            timing,
            tips,
            ru: Localized::default(),
            en: Localized::default(),
        }
    }

    fn locale(&self, english: bool) -> &Localized {
        if english { &self.en } else { &self.ru }
    }

    pub(crate) fn title(&self, english: bool) -> Option<&str> {
        self.locale(english).title.get().map(String::as_str)
    }

    pub(crate) fn steps(&self, english: bool) -> Option<(&str, &str)> {
        let advice = self.locale(english).advice.get()?;
        Some((&advice.timing, &advice.tips))
    }

    pub(crate) fn advice(&self, english: bool) -> Option<&str> {
        if self.timing.is_empty() && self.tips.is_empty() {
            return None;
        }
        Some(
            self.locale(english)
                .advice
                .get()
                .map(|a| a.full.as_str())
                .unwrap_or(if english {
                    "Strategy translation unavailable."
                } else {
                    "Перевод тактики пока недоступен."
                }),
        )
    }

    pub(crate) fn machine(&self, english: bool) -> bool {
        let result = self.locale(english);
        let needs = |s: &str| {
            if english {
                s.contains(han)
            } else {
                s.contains(|c: char| c.is_ascii_alphabetic() || han(c))
            }
        };
        (result.title.get().is_some() && needs(&self.title))
            || (result.advice.get().is_some() && (needs(&self.tips) || needs(&self.timing)))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    response_status: u16,
    #[serde(default)]
    quota_finished: bool,
    response_data: Translated,
}
#[derive(Deserialize)]
struct Translated {
    #[serde(rename = "translatedText")]
    text: String,
}

fn request(http: &Agent, pair: &str, text: &str) -> Result<String, Failure> {
    let reply: Response = http
        .get("https://api.mymemory.translated.net/get")
        .query("langpair", pair)
        .query("q", text)
        .call()?
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_json()?;
    if reply.quota_finished || reply.response_status != 200 {
        return Err("MyMemory unavailable".into());
    }
    Ok(reply
        .response_data
        .text
        .trim()
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&"))
}

fn han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}')
}

// MyMemory accepts at most 500 UTF-8 bytes. Prefer a sentence boundary,
// falling back to a character boundary outside a card placeholder.
fn chunks(mut text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    while text.len() > 500 {
        let prefix = &text[..text.floor_char_boundary(500)];
        let mut end = prefix
            .rfind(['。', '！', '？', '；', '\n', ' ', '，'])
            .map(|i| i + prefix[i..].chars().next().unwrap().len_utf8())
            .unwrap_or(prefix.len());
        if let Some(i) = prefix[..end].rfind("TC")
            && end - i < 6
            && i > 0
        {
            end = i;
        } else if prefix[..end].ends_with('T') && text[end..].starts_with('C') {
            end -= 1;
        }
        out.push(text[..end].trim());
        text = text[end..].trim_start();
    }
    out.push(text);
    out
}

struct Dictionary<'a> {
    aliases: &'a Aliases,
    names: Vec<(&'a str, &'a str)>,
}

impl<'a> Dictionary<'a> {
    fn new(aliases: &'a Aliases, zh: &'a HashMap<String, String>) -> Self {
        let mut names = Vec::new();
        for (name, id) in zh {
            if aliases.names.contains_key(id) && name.chars().count() >= 2 {
                names.push((name.as_str(), id.as_str()));
            }
        }
        for card in &aliases.pool {
            if let Some(name) = aliases.names.get(&card.id)
                && name.len() >= 3
            {
                names.push((name.as_str(), card.id.as_str()));
            }
        }
        names.sort_unstable_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        Self { aliases, names }
    }

    fn mask(&self, text: &str, english: bool) -> (String, Vec<&str>) {
        let mut masked = String::new();
        let mut cards = Vec::new();
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            if let Some(&(name, id)) = self.names.iter().find(|(n, _)| {
                rest.starts_with(n)
                    && (!n.is_ascii()
                        || (!masked.ends_with(|c: char| c.is_ascii_alphabetic())
                            && !rest[n.len()..].starts_with(|c: char| c.is_ascii_alphabetic())))
            }) {
                let en = &self.aliases.names[id];
                let localized = if english {
                    en
                } else {
                    self.aliases
                        .ru
                        .get(id)
                        .map(|f| &f.name)
                        .or_else(|| self.aliases.ru_names.get(id))
                        .unwrap_or(en)
                };
                masked.push_str(&format!("TC{:04}", cards.len()));
                cards.push(localized.as_str());
                rest = &rest[name.len()..];
            } else {
                masked.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        (masked, cards)
    }
}

fn restore(mut result: String, cards: &[&str]) -> Option<String> {
    for (i, name) in cards.iter().enumerate() {
        let token = format!("TC{i:04}");
        if result.matches(&token).count() != 1 {
            return None;
        }
        result = result.replace(&token, name);
    }
    Some(result)
}

type Cache = HashMap<String, String>;

fn translate(
    text: &str,
    english: bool,
    dict: &Dictionary<'_>,
    cache: &mut Cache,
    fetch: &mut impl FnMut(&str, &str) -> Option<String>,
) -> Option<String> {
    let (masked, cards) = dict.mask(text.trim(), english);
    let mut output = Vec::new();
    for chunk in chunks(&masked) {
        let pair = if chunk.contains(han) {
            if english { "zh-CN|en" } else { "zh-CN|ru" }
        } else if !english
            && chunk
                .replace("TC", "")
                .contains(|c: char| c.is_ascii_alphabetic())
        {
            "en|ru"
        } else {
            output.push(chunk.to_owned());
            continue;
        };
        let key = format!("{pair}:{chunk}");
        if let Some(saved) = cache.get(&key) {
            output.push(saved.clone());
            continue;
        }
        let result = fetch(pair, chunk)?;
        if result.is_empty()
            || (pair == "en|ru" && result.eq_ignore_ascii_case(chunk))
            || result.len() > 4096
            || result.contains(han)
            || result.starts_with("MYMEMORY WARNING")
            || result.starts_with("NO TRANSLATION")
            || result.contains(|c: char| c.is_control() && c != '\n' && c != '\r' && c != '\t')
        {
            return None;
        }
        for i in 0..cards.len() {
            let token = format!("TC{i:04}");
            if result.matches(&token).count() != chunk.matches(&token).count() {
                return None;
            }
        }
        cache.insert(key, result.clone());
        output.push(result);
    }
    restore(output.join(" "), &cards)
}

fn fill(
    prose: &Prose,
    dict: &Dictionary<'_>,
    cache: &mut Cache,
    mut fetch: impl FnMut(&str, &str) -> Option<String>,
) {
    for english in [false, true] {
        let result = prose.locale(english);
        let mut convert = |s: &str| translate(s, english, dict, cache, &mut fetch);
        if result.title.get().is_none()
            && let Some(title) = convert(&prose.title)
        {
            let _ = result.title.set(title);
        }
        if result.advice.get().is_none()
            && let Some(timing) = convert(&prose.timing)
            && let Some(tips) = convert(&prose.tips)
        {
            let mut lines = Vec::new();
            if !timing.is_empty() {
                let label = if english {
                    "Timing"
                } else {
                    "Когда собирать"
                };
                lines.push(format!("{label} · {timing}"));
            }
            if !tips.is_empty() {
                lines.push(tips.clone());
            }
            let _ = result.advice.set(Advice {
                timing,
                tips,
                full: lines.join("\n"),
            });
        }
    }
}

pub(super) fn start(
    rows: &[Build],
    aliases: Arc<Aliases>,
    zh: HashMap<String, String>,
    cache: Option<PathBuf>,
    permission: Weak<()>,
) {
    let jobs: Vec<_> = rows
        .iter()
        .filter_map(|b| b.guide.as_ref()?.prose.clone())
        .collect();
    if jobs.is_empty() {
        return;
    }
    let _ = thread::Builder::new()
        .name("guide-translations".into())
        .spawn(move || {
            let dict = Dictionary::new(&aliases, &zh);
            let mut pending = Vec::new();
            for prose in jobs {
                let path = cache
                    .as_ref()
                    .map(|dir| dir.join(format!("tc-text-v1-{}.json", prose.id)));
                let mut saved = read_cache::<Cache>(path.as_deref()).unwrap_or_default();
                fill(&prose, &dict, &mut saved, |_, _| None);
                pending.push((prose, path, saved));
            }
            let http = agent();
            let mut remaining = 32;
            for (prose, path, mut saved) in pending {
                if permission.upgrade().is_none() || remaining == 0 {
                    break;
                }
                let before = saved.len();
                fill(&prose, &dict, &mut saved, |pair, chunk| {
                    permission.upgrade()?;
                    if remaining == 0 {
                        return None;
                    }
                    remaining -= 1;
                    request(&http, pair, chunk).map_err(|_| remaining = 0).ok()
                });
                if saved.len() > before
                    && let Some(path) = path
                    && persist_cache(&path, &saved).is_err()
                {
                    log_error!("Could not save guide translations");
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aliases() -> Aliases {
        serde_json::from_value(serde_json::json!({
            "skins":{}, "names":{"a":"Bronze Dragon","b":"Dragon"},
            "ru_names":{"a":"Бронзовый дракон","b":"Дракон"},
            "pool":[{"id":"a","races":[]},{"id":"b","races":[]}]
        }))
        .unwrap()
    }

    #[test]
    fn cached_translations_restore_catalogue_names_and_preserve_english() {
        let db = aliases();
        let zh = HashMap::from([("青铜龙".into(), "a".into()), ("铜龙".into(), "b".into())]);
        let dict = Dictionary::new(&db, &zh);
        let sample = || {
            Prose::new(
                "sample",
                "Dragons".into(),
                "第6回合".into(),
                "保留青铜龙。".into(),
            )
        };
        let post = sample();
        let mut cache = Cache::new();
        fill(&post, &dict, &mut cache, |pair, q| {
            Some(
                match (pair, q) {
                    ("en|ru", "Dragons") => "Драконы",
                    ("zh-CN|ru", "第6回合") => "Ход 6",
                    ("zh-CN|en", "第6回合") => "Turn 6",
                    ("zh-CN|ru", "保留TC0000。") => "Оставьте TC0000.",
                    ("zh-CN|en", "保留TC0000。") => "Keep TC0000.",
                    _ => panic!("{pair} {q}"),
                }
                .into(),
            )
        });
        assert_eq!(cache.len(), 5);
        let reopened = sample();
        fill(&reopened, &dict, &mut cache, |_, _| {
            panic!("unexpected network call")
        });
        for p in [&post, &reopened] {
            assert_eq!(p.title(true), Some("Dragons"));
            assert_eq!(p.title(false), Some("Драконы"));
            assert_eq!(
                p.advice(false),
                Some("Когда собирать · Ход 6\nОставьте Бронзовый дракон.")
            );
            assert_eq!(p.advice(true), Some("Timing · Turn 6\nKeep Bronze Dragon."));
            assert_eq!(p.steps(true), Some(("Turn 6", "Keep Bronze Dragon.")));
            assert_eq!(
                p.steps(false),
                Some(("Ход 6", "Оставьте Бронзовый дракон."))
            );
        }
    }

    #[test]
    fn broken_answers_are_retried_and_languages_are_independent() {
        let db = aliases();
        let zh = HashMap::new();
        let dict = Dictionary::new(&db, &zh);
        let post = Prose::new(
            "sample",
            "Dragon".into(),
            String::new(),
            "Keep Bronze Dragon.".into(),
        );
        let mut cache = Cache::new();
        for bad in [
            "",
            "MYMEMORY WARNING: limit",
            "保留TC0000",
            "Оставьте.",
            "TC0000 TC0000",
        ] {
            fill(&post, &dict, &mut cache, |_, _| Some(bad.into()));
            assert!(cache.is_empty());
            assert!(!post.machine(true));
            assert_eq!(post.advice(true), Some("Keep Bronze Dragon."));
            assert!(post.ru.advice.get().is_none());
        }
        fill(&post, &dict, &mut cache, |_, _| {
            Some("Оставьте TC0000.".into())
        });
        assert_eq!(post.advice(false), Some("Оставьте Бронзовый дракон."));
    }

    #[test]
    fn byte_limits_keep_multibyte_characters_and_card_tokens_intact() {
        for n in 490..510 {
            let text = format!("{}TC0000{}", "a".repeat(n), "龙".repeat(600));
            let pieces = chunks(&text);
            assert!(pieces.iter().all(|p| p.len() <= 500 && !p.is_empty()));
            assert!(pieces.iter().any(|p| p.contains("TC0000")));
            assert_eq!(pieces.concat(), text);
        }
    }

    #[test]
    fn new_post_reaches_both_ui_languages_without_changing_pin_or_sending_metadata() {
        use crate::{
            compositions::BuildsFeed,
            i18n::{self, Language},
            meta_ui,
            tavern_compass::guides,
        };
        let db = aliases();
        let zh = HashMap::new();
        let post: guides::Post = serde_json::from_value(serde_json::json!({
            "kind":"guide", "author":"public-key",
            "body":"Comp: 强化\nCore: Dragon, Bronze Dragon\nTiming: 第6回合\nTips: 升级\n  注意：保留Bronze Dragon\n# comment\nAuthor: Test\nLicense: CC0 1.0\nRating: A"
        })).unwrap();
        let rows = guides::catalogue(Some(&[post]), &db, "37.2", &zh);
        let pin = rows[0].title.clone();
        let snapshot = BuildsFeed::sample(rows.clone());
        i18n::guides(snapshot.snapshot.as_ref());
        let prose = rows[0].guide.as_ref().unwrap().prose.as_ref().unwrap();
        fill(
            prose,
            &Dictionary::new(&db, &zh),
            &mut Cache::new(),
            |pair, q| {
                let (ru, en) = match q {
                    "强化" => ("Усиление", "Buffs"),
                    "第6回合" => ("Ход 6", "Turn 6"),
                    "升级\n注意：保留TC0000" => {
                        ("Улучшите таверну. Оставьте TC0000.", "Level. Keep TC0000.")
                    }
                    _ => panic!("Unexpected field {q}"),
                };
                Some(if pair == "zh-CN|en" { en } else { ru }.into())
            },
        );
        let build = &snapshot.snapshot().unwrap().rows[0];
        for (lang, title, advice) in [
            (
                Language::English,
                "Buffs",
                "Timing · Turn 6\nLevel. Keep Bronze Dragon.",
            ),
            (
                Language::Russian,
                "Усиление",
                "Когда собирать · Ход 6\nУлучшите таверну. Оставьте Бронзовый дракон.",
            ),
        ] {
            i18n::set(lang);
            assert_eq!(build.title, pin);
            assert_eq!(i18n::build(&pin), title);
            assert_eq!(meta_ui::strategy(build, "37.2"), Some(advice));
        }
        i18n::guides(None);
    }

    #[test]
    #[ignore = "requires public MyMemory API"]
    fn live_translation() -> Result<(), Failure> {
        let http = agent();
        for pair in ["zh-CN|ru", "zh-CN|en"] {
            let result = request(&http, pair, "第六回合升级酒馆。保留TC0000和TC0001。")?;
            log_error!("{pair} {result}");
            assert!(!result.contains(han));
            assert!(restore(result, &["A", "B"]).is_some());
        }
        Ok(())
    }
}
