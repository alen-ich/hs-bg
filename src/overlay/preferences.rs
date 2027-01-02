//! Desktop preferences. Navigation and confirmation state never enter settings.json.
use super::{
    BLUE, GOLD, GREEN, MUTED, RowLayout, Settings, TEXT, WARN, companion, hud, hud_help,
    layout_sliders,
};
use crate::{i18n::Language, settings::Help};
use eframe::egui::{self, RichText, Ui, vec2};

mod preview;
#[cfg(test)]
mod tests;

#[derive(Default, Copy, Clone, PartialEq, Eq, Hash, Debug)]
enum Section {
    #[default]
    General,
    Appearance,
    Heroes,
    Shop,
    Discover,
    Position,
    Combat,
    Opponents,
    Widgets,
    Advanced,
}

impl Section {
    const ALL: [Self; 10] = [
        Self::General,
        Self::Appearance,
        Self::Heroes,
        Self::Shop,
        Self::Discover,
        Self::Position,
        Self::Combat,
        Self::Opponents,
        Self::Widgets,
        Self::Advanced,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::General => tr!("Основные", "General"),
            Self::Appearance => tr!("Внешний вид", "Appearance"),
            Self::Heroes => tr!("Выбор героя", "Hero pick"),
            Self::Shop => tr!("Магазин", "Shop"),
            Self::Discover => tr!("Раскопка", "Discover"),
            Self::Position => tr!("Расстановка", "Positioning"),
            Self::Combat => tr!("Бой", "Combat"),
            Self::Opponents => tr!("Соперники", "Opponents"),
            Self::Widgets => tr!("Виджеты", "Widgets"),
            Self::Advanced => tr!("Дополнительно", "Advanced"),
        }
    }

    fn reset(self, s: &mut Settings) {
        let mut d = Settings::default();
        d.switch(s.profile);
        match self {
            Self::General => {
                s.enabled = d.enabled;
                s.language = d.language;
                s.close_to_tray = d.close_to_tray;
                s.contextual_hud = d.contextual_hud;
                s.practice = d.practice;
                s.help = d.help;
                s.hover_details = d.hover_details;
            }
            Self::Appearance => {
                s.dock_right = d.dock_right;
                s.panel_offset = d.panel_offset;
                s.opacity = d.opacity;
                s.hud_scale = d.hud_scale;
                s.font_size = d.font_size;
                s.counters = d.counters;
            }
            Self::Heroes => s.hero_labels = d.hero_labels,
            Self::Shop => {
                s.show_purchase = d.show_purchase;
                s.strategy = d.strategy;
                s.spatial_labels = d.spatial_labels;
                s.shop_layout = d.shop_layout;
                s.timewarp_markers = d.timewarp_markers;
                s.timewarp_layout = d.timewarp_layout;
            }
            Self::Discover => {
                s.discover_labels = d.discover_labels;
                s.discover_layout = d.discover_layout;
            }
            Self::Position => *s.widgets.position_toggle() = d.widgets.position_enabled(),
            Self::Combat => {
                s.show_odds = d.show_odds;
                s.show_shop_odds = d.show_shop_odds;
                s.detailed_combat = d.detailed_combat;
            }
            Self::Opponents => {
                s.show_opponents = d.show_opponents;
                s.portrait_labels = d.portrait_labels;
            }
            Self::Widgets => s.widgets = d.widgets,
            Self::Advanced => {
                s.auto_ocr = d.auto_ocr;
                s.auto_translate_guides = d.auto_translate_guides;
                s.record_combats = d.record_combats;
                s.cleanup_power_logs = d.cleanup_power_logs;
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Preferences {
    page: Section,
    confirm: Option<(Section, usize)>,
}

#[derive(Default)]
pub(super) struct Status {
    pub build: Option<u32>,
    pub ready: bool,
    pub recording: Option<(usize, bool)>,
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(hud::semibold(15.)).color(GOLD));
}

fn profile(ui: &mut Ui, s: &Settings) {
    let name = Settings::profile_names()[s.profile];
    heading(ui, &tf!("Профиль «{name}»", "{name} profile"));
}

fn toggle(ui: &mut Ui, value: &mut bool, label: &str, note: &str) {
    ui.checkbox(value, label);
    if !note.is_empty() {
        ui.indent(ui.next_auto_id(), |ui| hud::small(ui, note));
    }
}

impl Preferences {
    pub(super) fn show(&mut self, ui: &mut Ui, s: &mut Settings, status: Status) {
        let wide = ui.available_width() >= 650. && ui.available_height() >= 420.;
        let before = (self.page, s.profile);
        ui.horizontal_wrapped(|ui| {
            if !wide {
                egui::ComboBox::from_id_salt("settings-section")
                    .selected_text(self.page.title())
                    .width(166.)
                    .show_ui(ui, |ui| {
                        for page in Section::ALL {
                            ui.selectable_value(&mut self.page, page, page.title());
                        }
                    });
            }
            if wide {
                heading(ui, tr!("Профиль панели", "Panel profile"));
                s.profiles(ui);
            } else {
                egui::ComboBox::from_id_salt("settings-profile")
                    .selected_text(Settings::profile_names()[s.profile])
                    .width(123.)
                    .show_ui(ui, |ui| {
                        for (i, name) in Settings::profile_names().into_iter().enumerate() {
                            if ui.selectable_label(i == s.profile, name).clicked() {
                                s.switch(i);
                            }
                        }
                    });
            }
        });
        ui.horizontal_top(|ui| {
            if wide {
                let w = 182.;
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.y = 4.;
                    for page in Section::ALL {
                        let active = page == self.page;
                        let label = RichText::new(page.title())
                            .font(hud::semibold(15.))
                            .color(if active { GOLD } else { MUTED });
                        let button = egui::Button::new(label)
                            .fill(if active {
                                hud::tint(hud::SURFACE, GOLD, 12)
                            } else {
                                hud::SURFACE
                            })
                            .corner_radius(6)
                            .min_size(vec2(w, 33.));
                        if ui.add(button).clicked() {
                            self.page = page;
                        }
                    }
                });
            }
            if before != (self.page, s.profile) {
                self.confirm = None;
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt(("settings-page", self.page))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.;
                        ui.spacing_mut().slider_width =
                            (ui.available_width() - 325.).clamp(92., 230.);
                        companion::surface().inner_margin(14).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.heading(self.page.title());
                            ui.separator();
                            match self.page {
                                Section::General => general(ui, s),
                                Section::Appearance => appearance(ui, s),
                                Section::Heroes => heroes(ui, s),
                                Section::Shop => shop(ui, s),
                                Section::Discover => discover(ui, s),
                                Section::Position => position(ui, s),
                                Section::Combat => combat(ui, s),
                                Section::Opponents => opponents(ui, s),
                                Section::Widgets => {
                                    profile(ui, s);
                                    s.widgets.editor(ui, false);
                                }
                                Section::Advanced => advanced(ui, s, status),
                            }
                        });
                        self.reset_control(ui, s);
                    });
            });
        });
    }

    fn reset_control(&mut self, ui: &mut Ui, s: &mut Settings) {
        let opening = self.confirm != Some((self.page, s.profile));
        if opening {
            if !ui
                .small_button(tr!("Сбросить настройки раздела…", "Reset this section…"))
                .clicked()
            {
                return;
            }
            self.confirm = Some((self.page, s.profile));
        }
        let label = self.page.title();
        ui.colored_label(
            GOLD,
            tf!(
                "Вернуть исходные настройки раздела «{label}»?",
                "Restore defaults for {label}?"
            ),
        );
        hud::small(
            ui,
            match self.page {
                Section::Advanced => tr!(
                    "Включатся OCR, перевод гайдов и запись боёв. Очистка журналов отключится.",
                    "Enables OCR, guide translation and combat recording. Turns off log cleanup."
                ),
                Section::General => tr!(
                    "Изменения затронут все профили. Язык будет выбран по настройкам Windows.",
                    "Affects all profiles. The language will follow Windows."
                ),
                Section::Widgets => tr!(
                    "Сбросятся размеры, позиции и видимость всех виджетов этого профиля.",
                    "Restores the sizes, positions and visibility of all widgets in this profile."
                ),
                Section::Appearance | Section::Position => tr!(
                    "Только для текущего профиля.",
                    "Only the current profile will change."
                ),
                Section::Heroes => tr!("Для всех профилей.", "Applies to all profiles."),
                _ => tr!(
                    "Сбросятся общие параметры раздела и его настройки в текущем профиле.",
                    "Resets shared options in this section and its current profile settings."
                ),
            },
        );
        let buttons = ui.horizontal_wrapped(|ui| {
            if ui.button(tr!("Отмена", "Cancel")).clicked() {
                self.confirm = None;
            }
            if ui.button(tr!("Сбросить раздел", "Reset section")).clicked() {
                self.page.reset(s);
                self.confirm = None;
            }
        });
        if opening && buttons.response.rect.bottom() > ui.clip_rect().bottom() {
            buttons.response.scroll_to_me(Some(egui::Align::Max));
        }
    }
}

fn general(ui: &mut Ui, s: &mut Settings) {
    heading(ui, tr!("Для всех профилей", "All profiles"));
    toggle(
        ui,
        &mut s.enabled,
        tr!("Показывать панель в игре", "Show in-game panel"),
        tr!(
            "Ctrl+Shift+O скрывает и возвращает панель.",
            "Ctrl+Shift+O hides or shows the panel."
        ),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!("Язык", "Language"));
        ui.selectable_value(&mut s.language, Language::Russian, "Русский");
        ui.selectable_value(&mut s.language, Language::English, "English");
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!("При закрытии окна", "When closing the window"));
        ui.selectable_value(
            &mut s.close_to_tray,
            true,
            tr!("Свернуть в трей", "Minimize to tray"),
        );
        ui.selectable_value(
            &mut s.close_to_tray,
            false,
            tr!("Выйти из Rollbert", "Quit Rollbert"),
        );
    });
    ui.separator();
    heading(ui, tr!("Уровень помощи", "Guidance"));
    ui.horizontal_wrapped(|ui| {
        for (level, label) in [
            (Help::Beginner, tr!("Новичок", "Beginner")),
            (Help::Experienced, tr!("Опытный", "Experienced")),
            (Help::Minimal, tr!("Минималист", "Minimal")),
        ] {
            ui.selectable_value(&mut s.help, level, label);
        }
    });
    hud::small(
        ui,
        match s.help {
            Help::Beginner => tr!(
                "Подробные советы и метки подходящих карт в магазине.",
                "Full tips and markers for useful shop cards."
            ),
            Help::Experienced => tr!(
                "Меньше меток в магазине. В приоритете ключевые карты и триплеты.",
                "Fewer shop markers, focused on core cards and triples."
            ),
            Help::Minimal => tr!(
                "Скрыты подсказки расстановки и перехода. В магазине остаются выделенные карты.",
                "Hides positioning and pivot tips. Only highlighted cards are marked in the shop."
            ),
        },
    );
    toggle(
        ui,
        &mut s.practice,
        tr!("Самопроверка", "Practice"),
        tr!(
            "Скрывать совет до нажатия 3.",
            "Hide the recommendation until you press 3."
        ),
    );
    toggle(
        ui,
        &mut s.contextual_hud,
        tr!("Возвращаться на «Матч»", "Return to Match"),
        tr!(
            "При смене этапа, начале хода или новой раскопке.",
            "On phase changes, new turns or a new Discover choice."
        ),
    );
    toggle(
        ui,
        &mut s.hover_details,
        tr!("Подробности при наведении", "Details on hover"),
        tr!(
            "Показывать сведения о карте и объяснения расстановки.",
            "Show card information and positioning details."
        ),
    );
    ui.collapsing(tr!("Горячие клавиши","Shortcuts"),|ui|{
        hud::small(ui,tr!("Ctrl+Shift+E — перемещение и настройка, O — скрыть, R — сброс, M — окно, Q — выход","Ctrl+Shift+E — move and edit, O — hide, R — reset, M — window, Q — quit"));
        hud::small(ui,hud_help());
    });
}

fn appearance(ui: &mut Ui, s: &mut Settings) {
    profile(ui, s);
    for (value, range, label) in [
        (
            &mut s.hud_scale,
            85..=130,
            tr!("Масштаб панели, %", "Panel scale, %"),
        ),
        (&mut s.font_size, 13..=19, tr!("Размер текста", "Text size")),
        (
            &mut s.opacity,
            20..=95,
            tr!("Непрозрачность, %", "Opacity, %"),
        ),
    ] {
        if ui.available_width() < 410. {
            ui.label(label);
            ui.spacing_mut().slider_width = (ui.available_width() - 90.).max(90.);
            ui.add(egui::Slider::new(value, range));
        } else {
            ui.add(egui::Slider::new(value, range).text(label));
        }
    }
    ui.checkbox(
        &mut s.dock_right,
        tr!("Привязать к правому краю", "Dock to right edge"),
    );
    ui.checkbox(
        &mut s.counters,
        tr!("Бонусы и бесплатные роллы", "Bonuses and free refreshes"),
    );
    hud::small(
        ui,
        tr!(
            "Ctrl+Shift+E позволяет перемещать панель в игре.",
            "Press Ctrl+Shift+E to move the in-game panel."
        ),
    );
    preview::panel(ui, s);
}

fn heroes(ui: &mut Ui, s: &mut Settings) {
    heading(ui, tr!("Для всех профилей", "All profiles"));
    toggle(
        ui,
        &mut s.hero_labels,
        tr!("Статистика у портретов героев", "Stats by hero portraits"),
        tr!(
            "Метки появляются при выборе героя, когда проверена версия статистики.",
            "Labels appear during hero selection once the statistics patch is verified."
        ),
    );
    if s.hero_labels {
        preview::labels(
            ui,
            tr!(
                "Среднее место героев · чем ниже, тем лучше",
                "Average placement · lower is better"
            ),
            &[tr!("4,6", "4.6"), tr!("3,8", "3.8"), tr!("4,2", "4.2")],
            1,
        );
    }
}

fn calibrate(ui: &mut Ui, layout: &mut RowLayout, default: RowLayout, n: usize) {
    ui.push_id(("calibrate", n), |ui| {
        ui.collapsing(
            tr!("Настроить расположение", "Adjust positions"),
            |ui| {
                layout_sliders(ui, layout);
                if ui
                    .small_button(tr!("Сбросить расположение меток", "Reset marker positions"))
                    .clicked()
                {
                    *layout = default;
                }
                preview::row(ui, *layout, default, n);
            },
        );
    });
}

fn shop(ui: &mut Ui, s: &mut Settings) {
    heading(ui, tr!("Для всех профилей", "All profiles"));
    toggle(
        ui,
        &mut s.show_purchase,
        tr!("План хода и оценка продажи", "Turn plan and sale advice"),
        tr!(
            "Сравнивать покупки и подсказывать, кого продать.",
            "Compare purchases and suggest who to sell."
        ),
    );
    ui.separator();
    profile(ui, s);
    ui.checkbox(
        &mut s.strategy,
        tr!("Стратегия на вкладке «План»", "Strategy on the Plan tab"),
    );
    toggle(
        ui,
        &mut s.spatial_labels,
        tr!("Метки магазина", "Shop markers"),
        tr!(
            "Также включают метки перемещения на столе, если активна расстановка.",
            "Also permits move labels on the board when positioning is enabled."
        ),
    );
    if s.spatial_labels {
        if s.show_purchase && s.help != Help::Minimal {
            preview::labels(
                ui,
                tr!("Метки магазина", "Shop markers"),
                &[
                    tr!("Пара", "Pair"),
                    tr!("Купить", "Buy"),
                    tr!("В план", "Fits plan"),
                ],
                1,
            );
        }
        calibrate(ui, &mut s.shop_layout, RowLayout::default(), 5);
        toggle(
            ui,
            &mut s.timewarp_markers,
            tr!("Метки Timewarp", "Timewarp markers"),
            tr!(
                "Сначала проверь расположение на схеме.",
                "Check the positions on the diagram first."
            ),
        );
        if s.timewarp_markers {
            calibrate(ui, &mut s.timewarp_layout, RowLayout::timewarp_default(), 4);
        }
    }
}

fn discover(ui: &mut Ui, s: &mut Settings) {
    heading(ui, tr!("Для всех профилей", "All profiles"));
    toggle(
        ui,
        &mut s.discover_labels,
        tr!("Советы под картами раскопки", "Discover tips under cards"),
        tr!(
            "В самопроверке подсказки откроются по клавише 3.",
            "In Practice, press 3 to reveal tips."
        ),
    );
    if s.discover_labels {
        preview::labels(
            ui,
            tr!("Раскопка", "Discover"),
            &[
                tr!("Запас", "Backup"),
                tr!("Взять", "Pick"),
                tr!("Замена", "Swap"),
            ],
            1,
        );
    }
    if s.discover_labels || s.hover_details {
        profile(ui, s);
        if !s.discover_labels {
            hud::small(
                ui,
                tr!(
                    "Расположение также определяет, какая карта под курсором.",
                    "Positions also determine which card is under the cursor."
                ),
            );
        }
        calibrate(ui, &mut s.discover_layout, RowLayout::discover_default(), 3);
    }
}

fn position(ui: &mut Ui, s: &mut Settings) {
    profile(ui, s);
    toggle(
        ui,
        s.widgets.position_toggle(),
        tr!("Подсказывать, кого передвинуть", "Suggest moves"),
        tr!(
            "Тот же переключатель, что у виджета «Позиция».",
            "Also controls the Position widget."
        ),
    );
    if !s.widgets.position_enabled() {
        return;
    }
    if s.help == Help::Minimal {
        hud::small(
            ui,
            tr!(
                "Сейчас советы скрыты. Смени уровень помощи в разделе «Основные».",
                "Tips are hidden. Change guidance in General."
            ),
        );
        return;
    }
    if !s.spatial_labels {
        hud::small(
            ui,
            tr!(
                "Для стрелки на столе включи метки в разделе «Магазин».",
                "Enable Shop markers for move labels on the board."
            ),
        );
    } else {
        preview::labels(
            ui,
            tr!(
                "Передвинуть №4 на второе место",
                "Move #4 into second place"
            ),
            &["1", "4", "2", "3", "5"],
            1,
        );
    }
    hud::small(
        ui,
        tr!(
            "На вкладке «План» можно сравнить текущий и предложенный порядок.",
            "Compare the current and proposed order on the Plan tab."
        ),
    );
}

fn combat(ui: &mut Ui, s: &mut Settings) {
    heading(ui, tr!("Для всех профилей", "All profiles"));
    ui.checkbox(
        &mut s.show_odds,
        tr!(
            "Прогноз боя в верхней панели",
            "Combat forecast in the top bar"
        ),
    );
    if s.show_odds {
        hud::small(
            ui,
            tr!(
                "Урон усредняется отдельно по победам и поражениям. Шансы вылета считаются по всем боям, включая ничьи.",
                "Damage is averaged separately over wins and losses. Elimination odds include all fights, even ties."
            ),
        );
        ui.checkbox(
            &mut s.show_shop_odds,
            tr!(
                "Проценты прошлого боя в таверне",
                "Previous fight percentages in the Tavern"
            ),
        );
        preview::forecast(ui, s.show_shop_odds);
    }
    profile(ui, s);
    ui.checkbox(
        &mut s.detailed_combat,
        tr!("Подробности эффектов в бою", "Combat effect details"),
    );
}

fn opponents(ui: &mut Ui, s: &mut Settings) {
    heading(ui, tr!("Для всех профилей", "All profiles"));
    toggle(
        ui,
        &mut s.show_opponents,
        tr!("Показывать соперников", "Show opponents"),
        tr!(
            "В «Матче», в бою, при наведении и в истории встреч.",
            "On Match, in combat, on hover and in encounter history."
        ),
    );
    if !s.show_opponents {
        return;
    }
    profile(ui, s);
    if !s.widgets.opponent_enabled() {
        hud::small(
            ui,
            tr!(
                "Для подсказок у портретов включи виджет «Соперник».",
                "Enable the Opponent widget to see portrait hints."
            ),
        );
        return;
    }
    toggle(
        ui,
        &mut s.portrait_labels,
        tr!("Подписи у портретов", "Portrait labels"),
        tr!(
            "Уровень таверны, раса и давность встречи.",
            "Tavern tier, minion type and last sighting."
        ),
    );
    if s.portrait_labels {
        preview::labels(
            ui,
            tr!("Последняя встреча", "Last encounter"),
            &[
                tr!("Ур. 4", "Tier 4"),
                tr!("Мехи", "Mechs"),
                tr!("2 хода", "2 turns"),
            ],
            1,
        );
    }
    hud::small(
        ui,
        tr!(
            "«!» означает, что стол за последние два хода был по оценке сильнее вашего более чем на 40%. «Архив» — прошло больше трёх ходов. «Новое» — карта появилась после предыдущей встречи.",
            "! means the board seen up to two turns ago was estimated over 40% stronger than yours now. Old means more than three turns ago. New marks cards added since the previous meeting."
        ),
    );
}

fn advanced(ui: &mut Ui, s: &mut Settings, status: Status) {
    heading(ui, tr!("Для всех профилей", "All profiles"));
    toggle(
        ui,
        &mut s.auto_ocr,
        tr!(
            "Распознавать расы автоматически",
            "Detect minion types automatically"
        ),
        tr!(
            "Использовать распознавание текста Windows (OCR).",
            "Use Windows text recognition (OCR)."
        ),
    );
    toggle(
        ui,
        &mut s.auto_translate_guides,
        tr!("Автоперевод новых гайдов", "Auto-translate new guides"),
        tr!(
            "В MyMemory отправляются только названия и советы из опубликованных гайдов TavernCompass. Сохранённые переводы остаются доступны.",
            "Only public TavernCompass guide titles and advice go to MyMemory. Saved translations remain available."
        ),
    );
    ui.separator();
    heading(ui, tr!("Записи и журналы", "Recordings and logs"));
    toggle(
        ui,
        &mut s.record_combats,
        tr!(
            "Сохранять обезличенные бои на этом ПК",
            "Save anonymized combats on this PC"
        ),
        tr!(
            "Столы, эффекты, атаки, прогноз и исход Solo. Без имён и отправки в сеть. Отключение не удаляет записи.",
            "Solo boards, effects, attacks, forecast and result. No names or uploads. Disabling keeps existing files."
        ),
    );
    if let Some((n, failed)) = status.recording {
        hud::small(
            ui,
            tf!(
                "Новых боёв за сеанс · {n}",
                "New combats this session · {n}"
            ),
        );
        if failed {
            ui.colored_label(
                WARN,
                tr!(
                    "Часть боёв не сохранена. Проверь доступ и место на диске.",
                    "Some combats could not be saved. Check disk space and permissions."
                ),
            );
        }
    }
    toggle(
        ui,
        &mut s.cleanup_power_logs,
        tr!(
            "Удалять старые Power.log через 3 суток",
            "Delete old Power.log files after 3 days"
        ),
        tr!(
            "Только после сохранения истории. Текущий журнал сохраняется. Файлы могут использоваться другими трекерами.",
            "Only after history is saved. Keeps the current session. Other trackers may use these files."
        ),
    );
    if let Some(folder) = crate::error_log::folder()
        && ui
            .button(tr!("Открыть папку с логом ошибок", "Open error log folder"))
            .clicked()
        && let Err(error) = std::process::Command::new("explorer.exe")
            .arg(folder)
            .spawn()
    {
        log_error!("Could not open the error log folder: {error}");
    }
    let database = match status.build {
        Some(build) if status.ready => tf!(
            "База карт · сборка {build}",
            "Card database · build {build}"
        ),
        Some(build) => tf!(
            "Ожидаем базу карт для сборки {build}",
            "Waiting for card database for build {build}"
        ),
        None => tr!(
            "Версия игры появится при подключении к матчу",
            "Game version appears when connected to a match"
        )
        .into(),
    };
    hud::small(
        ui,
        format!("Rollbert {} · {database}", env!("CARGO_PKG_VERSION")),
    );
}
