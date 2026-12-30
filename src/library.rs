//! Local templates. The exchange format intentionally excludes match and player data.
use crate::{
    art::{self, Art},
    hud, meta_ui, tavern,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use eframe::egui::{self, Ui};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
const LIMIT: usize = 16_384;
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Role {
    #[default]
    Core,
    Temporary,
    Alternative,
    Spell,
}
impl Role {
    fn label(self) -> &'static str {
        match self {
            Self::Core => tr!("Основа", "Core"),
            Self::Temporary => tr!("Временная", "Temporary"),
            Self::Alternative => tr!("Замена", "Substitute"),
            Self::Spell => tr!("Заклинание", "Spell"),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    role: Role,
}
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Template {
    #[serde(default)]
    order: Vec<String>,
    title: String,
    items: Vec<Item>,
    when: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    note: String,
}
impl Template {
    pub fn valid(&self) -> bool {
        let mut seen = BTreeSet::new();
        self.order.len() <= 7
            && self.order.iter().enumerate().all(|(i, id)| {
                !self.order[..i].contains(id)
                    && self
                        .items
                        .iter()
                        .any(|c| &c.id == id && c.role != Role::Spell)
            })
            && !self.title.trim().is_empty()
            && self.title.chars().count() <= 60
            && self.when.chars().count() <= 256
            && self.note.chars().count() <= 512
            && [&self.title, &self.when, &self.note]
                .iter()
                .all(|t| !t.chars().any(char::is_control))
            && (1..=32).contains(&self.items.len())
            && self
                .items
                .iter()
                .all(|i| art::valid(&i.id) && seen.insert(&i.id))
    }
    fn encode(&self, notes: bool) -> Option<String> {
        if !self.valid() {
            return None;
        }
        let mut t = self.clone();
        if !notes {
            t.note.clear()
        }
        let code = format!(
            "BG1.{}",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&t).ok()?)
        );
        (code.len() <= LIMIT).then_some(code)
    }
    fn decode(code: &str) -> Option<Self> {
        if code.len() > LIMIT {
            return None;
        }
        let t: Self = serde_json::from_slice(
            &URL_SAFE_NO_PAD
                .decode(code.trim().strip_prefix("BG1.")?)
                .ok()?,
        )
        .ok()?;
        t.valid().then_some(t)
    }
}
#[derive(Default)]
pub(crate) struct Editor {
    pub open: bool,
    pub marks: BTreeSet<String>,
    pub assigned: Option<u64>,
    draft: Template,
    code: String,
    notes: bool,
    message: String,
    query: String,
    editing: Option<usize>,
}
impl Editor {
    pub fn sync(&mut self, id: u64, active: bool) {
        if self.assigned.is_some_and(|prior| prior != id) {
            self.marks.clear();
            self.assigned = None;
        }
        if active && !self.marks.is_empty() {
            self.assigned = Some(id);
        }
    }
    pub fn marked(
        &self,
        c: &crate::recruit::RecruitCard,
        art: &Art,
        races: &std::collections::BTreeMap<String, bool>,
    ) -> bool {
        let Some(id) = &c.card_id else { return false };
        self.marks.contains(id)
            && art.catalogue.as_ref().is_some_and(|d| {
                if c.spell {
                    d.faces.get(id).is_some_and(|f| f.tribe == "Tavern Spell")
                } else {
                    d.pool
                        .iter()
                        .any(|item| &item.id == id && tavern::available(item, Some(races)))
                }
            })
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        art: &Art,
        saved: &mut Vec<Template>,
        pins: &BTreeSet<String>,
        races: Option<&std::collections::BTreeMap<String, bool>>,
    ) -> Option<BTreeSet<String>> {
        egui::ScrollArea::vertical()
            .id_salt("personal")
            .show(ui, |ui| self.content(ui, art, saved, pins, races))
            .inner
    }
    fn content(
        &mut self,
        ui: &mut Ui,
        art: &Art,
        saved: &mut Vec<Template>,
        pins: &BTreeSet<String>,
        races: Option<&std::collections::BTreeMap<String, bool>>,
    ) -> Option<BTreeSet<String>> {
        let mut apply = None;
        let spell = |id: &str| {
            art.face(Some(id))
                .is_some_and(|f| f.tribe == "Tavern Spell")
        };
        let available = |i: &Item| {
            art.catalogue.as_ref().is_some_and(|d| {
                if i.role == Role::Spell {
                    spell(&i.id)
                } else {
                    d.pool
                        .iter()
                        .any(|c| c.id == i.id && tavern::available(c, races))
                }
            })
        };
        if !self.marks.is_empty()
            && ui
                .small_button(tf!(
                    "Снять метки шаблона · {}",
                    "Clear template marks · {}",
                    self.marks.len()
                ))
                .clicked()
        {
            self.marks.clear();
            self.assigned = None;
        }
        ui.heading(tr!("Мои сборки", "My builds"));
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr!("Новая из отмеченных", "New from marked cards"))
                .clicked()
            {
                self.draft = Template {
                    items: pins
                        .iter()
                        .map(|id| Item {
                            id: id.clone(),
                            role: if spell(id) { Role::Spell } else { Role::Core },
                        })
                        .collect(),
                    ..Default::default()
                };
                self.editing = None;
                self.message.clear();
            }
            for (idx, t) in saved.iter().enumerate() {
                if ui
                    .selectable_label(self.editing == Some(idx), &t.title)
                    .clicked()
                {
                    self.draft = t.clone();
                    self.editing = Some(idx);
                    self.message.clear();
                }
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui|{
                ui.label(tr!("Код BG1", "BG1 code"));
                ui.add(egui::TextEdit::singleline(&mut self.code).desired_width(190.).char_limit(LIMIT+1));
                if ui.button(tr!("Проверить импорт", "Check import")).clicked(){
                    if let Some(t)=Template::decode(&self.code){self.draft=t;self.editing=None;self.message=tr!("Предпросмотр импорта · проверь порядок и доступность. Для импорта сохрани сборку.", "Import preview · check order and availability. Save the build to import it.").into();}
                    else{self.message=tr!("Код повреждён, слишком длинный или версия не поддерживается.", "Invalid, oversized or unsupported code.").into();}
                }
                ui.checkbox(&mut self.notes,tr!("Включить заметку", "Include note"));
                if ui.button(tr!("Копировать код", "Copy code")).clicked(){
                   if let Some(code)=self.draft.encode(self.notes){ui.ctx().copy_text(code);self.message=tr!("Код скопирован", "Code copied").into();}
                   else{self.message=tr!("Проверь название и список карт", "Check the name and card list").into();}
                }
            });
        if !self.message.is_empty() {
            hud::small(ui, &self.message);
        }
        for (field, title, limit) in [
            (&mut self.draft.title, tr!("Название", "Name"), 60),
            (
                &mut self.draft.when,
                tr!("Когда переходить", "When to commit"),
                256,
            ),
            (&mut self.draft.note, tr!("Заметка", "Note"), 512),
        ] {
            ui.add(
                egui::TextEdit::singleline(field)
                    .desired_width(ui.available_width())
                    .hint_text(title)
                    .char_limit(limit),
            );
        }
        let conflict = saved.iter().enumerate().any(|(i, t)| {
            Some(i) != self.editing
                && t.title.trim().to_lowercase() == self.draft.title.trim().to_lowercase()
        });
        if conflict {
            ui.colored_label(
                hud::GOLD,
                tr!(
                    "Название уже занято. Измени его перед сохранением.",
                    "Name in use. Change it before saving."
                ),
            );
        }
        ui.label(tr!("Состав и роли", "Cards and roles"));
        let mut toggle = None;
        let mut op = None;
        let count = self.draft.items.len();
        for (n, item) in self.draft.items.iter_mut().enumerate() {
            ui.push_id(n, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let id = &item.id;
                    let name = art
                        .display(Some(id))
                        .map_or(id.as_str(), |f| f.name.as_str());
                    if art.face(Some(id)).is_some() {
                        meta_ui::small_portrait(ui, art, Some(id), name, 30.);
                    }
                    ui.label(format!("{} · {name}", n + 1));
                    egui::ComboBox::from_id_salt("role")
                        .selected_text(item.role.label())
                        .show_ui(ui, |ui| {
                            for r in [Role::Core, Role::Temporary, Role::Alternative, Role::Spell] {
                                ui.selectable_value(&mut item.role, r, r.label());
                            }
                        });
                    if !available(item) {
                        ui.colored_label(
                            hud::GOLD,
                            if art.face(Some(id)).is_none() {
                                tr!("Нет в текущем каталоге", "Not in the current catalogue")
                            } else if spell(id) != (item.role == Role::Spell) {
                                tr!("Проверь роль", "Check role")
                            } else {
                                tr!("Нет в пуле лобби", "Not in the lobby pool")
                            },
                        );
                    } else if item.role == Role::Spell {
                        hud::small(
                            ui,
                            tr!(
                                "Только при подтверждении в магазине",
                                "Only when seen in the shop"
                            ),
                        );
                    }
                    if item.role != Role::Spell
                        && ui
                            .selectable_label(
                                self.draft.order.contains(id),
                                tr!("В финале", "Final board"),
                            )
                            .clicked()
                    {
                        toggle = Some(id.clone());
                    }
                    if n > 0 && ui.small_button("↑").clicked() {
                        op = Some((n, n - 1));
                    }
                    if n + 1 < count && ui.small_button("↓").clicked() {
                        op = Some((n, n + 1));
                    }
                    if ui.small_button(tr!("Убрать", "Remove")).clicked() {
                        op = Some((n, n));
                    }
                })
            });
        }
        if let Some((a, b)) = op {
            if a == b {
                self.draft.items.remove(a);
            } else {
                self.draft.items.swap(a, b);
            }
        }
        self.draft.order.retain(|id| {
            self.draft
                .items
                .iter()
                .any(|c| &c.id == id && c.role != Role::Spell)
        });
        if let Some(id) = toggle {
            if self.draft.order.contains(&id) {
                self.draft.order.retain(|s| s != &id);
            } else if self.draft.order.len() < 7 {
                self.draft.order.push(id);
            } else {
                self.message = tr!(
                    "На итоговом столе максимум семь карт",
                    "Up to seven cards on the final board"
                )
                .into();
            }
        }
        if !self.draft.order.is_empty() {
            ui.label(tr!(
                "Итоговый стол слева направо · нажми, чтобы сдвинуть влево",
                "Final board from left to right · click to move left"
            ));
            let mut shift = None;
            ui.horizontal_wrapped(|ui| {
                for (i, id) in self.draft.order.iter().enumerate() {
                    let name = art
                        .display(Some(id))
                        .map_or(id.as_str(), |f| f.name.as_str());
                    if ui.small_button(format!("{} · {name}", i + 1)).clicked() && i > 0 {
                        shift = Some(i);
                    }
                }
            });
            if let Some(i) = shift {
                self.draft.order.swap(i, i - 1);
            }
        }
        ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(tr!(
            "Добавить карту · название, ID или задача",
            "Add card · name, ID or goal"
        )));
        if !self.query.trim().is_empty()
            && self.draft.items.len() < 32
            && let Some(d) = art.catalogue.as_ref()
        {
            let q = self.query.trim().to_lowercase();
            let mut hits = d
                .faces
                .iter()
                .filter(|(id, _)| !self.draft.items.iter().any(|c| &c.id == *id))
                .filter(|(id, f)| {
                    crate::knowledge::Goal::parse(&q)
                        .is_some_and(|g| crate::knowledge::rule(id, f).is_some_and(|r| r.goal == g))
                        || id.to_lowercase().contains(&q)
                        || f.name.to_lowercase().contains(&q)
                        || d.ru
                            .get(*id)
                            .is_some_and(|r| r.name.to_lowercase().contains(&q))
                })
                .filter(|(id, _)| spell(id) || d.pool.iter().any(|c| c.id == **id))
                .collect::<Vec<_>>();
            hits.sort_by_key(|(id, f)| (&f.name, *id));
            for (id, f) in hits.into_iter().take(8) {
                if !self.draft.items.iter().any(|c| &c.id == id)
                    && ui
                        .small_button(format!(
                            "+ {} · {id}",
                            art.display(Some(id)).unwrap_or(f).name
                        ))
                        .clicked()
                {
                    self.draft.items.push(Item {
                        id: id.clone(),
                        role: if spell(id) { Role::Spell } else { Role::Core },
                    });
                    self.query.clear();
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !conflict && self.draft.valid(),
                    egui::Button::new(if self.editing.is_some() {
                        tr!("Сохранить изменения", "Save changes")
                    } else {
                        tr!("Сохранить сборку", "Save build")
                    }),
                )
                .clicked()
            {
                if let Some(i) = self.editing {
                    saved[i] = self.draft.clone();
                } else {
                    self.editing = Some(saved.len());
                    saved.push(self.draft.clone());
                }
                self.message.clear();
            }
            let usable = self
                .draft
                .items
                .iter()
                .filter(|i| available(i))
                .map(|i| i.id.clone())
                .collect::<BTreeSet<_>>();
            if ui
                .add_enabled(
                    !usable.is_empty() && self.draft.valid(),
                    egui::Button::new(tf!(
                        "Метки шаблона · {}",
                        "Template marks · {}",
                        usable.len()
                    )),
                )
                .clicked()
            {
                apply = Some(usable);
            }
        });
        hud::small(
            ui,
            tr!(
                "От 1 до 32 разных карт. Метки не меняют звезду сборки. В код входят название и условие перехода.",
                "Use 1 to 32 unique cards. Marks keep your starred build. The code includes the name and commitment rule."
            ),
        );
        apply
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn template_marks_are_scoped_to_the_next_active_match() {
        let mut editor = Editor::default();
        editor.marks.insert("BG_1".into());
        editor.sync(1, false);
        editor.sync(2, true);
        assert!(!editor.marks.is_empty());
        editor.sync(3, true);
        assert!(editor.marks.is_empty());
    }
    #[test]
    fn exchange_rejects_bad_ids_versions_duplicates_and_limits() {
        let mut t = Template {
            order: vec!["BG_1".into()],
            title: "A".into(),
            note: "private".into(),
            when: "условие".into(),
            items: vec![Item {
                id: "BG_1".into(),
                role: Role::Alternative,
            }],
        };
        let cfg = crate::settings::Settings {
            templates: vec![t.clone()],
            ..Default::default()
        };
        let restored: crate::settings::Settings =
            serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
        assert_eq!(restored.templates, cfg.templates);
        let code = t.encode(true).unwrap();
        assert_eq!(Template::decode(&code), Some(t.clone()));
        assert!(
            Template::decode(&t.encode(false).unwrap())
                .unwrap()
                .note
                .is_empty()
        );
        assert!(Template::decode(&code.replace("BG1.", "BG2.")).is_none());
        assert!(Template::decode(&"x".repeat(LIMIT + 1)).is_none());
        t.items.push(t.items[0].clone());
        assert!(t.encode(false).is_none());
        t.items[1].id = "../bad".into();
        assert!(!t.valid());
    }
}
