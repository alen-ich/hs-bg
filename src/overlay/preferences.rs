use super::*;
use crate::settings::Help;
use egui::{Align, Layout, RichText, Ui, vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Section {
    #[default]
    General,
    Overlay,
    Widgets,
    Guidance,
    Tavern,
    Combat,
    Controls,
    Diagnostics,
}

impl Section {
    const ALL: [Self; 8] = [
        Self::General,
        Self::Overlay,
        Self::Widgets,
        Self::Guidance,
        Self::Tavern,
        Self::Combat,
        Self::Controls,
        Self::Diagnostics,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::General => tr!("Общие", "General"),
            Self::Overlay => tr!("Оверлей", "Overlay"),
            Self::Widgets => tr!("Виджеты", "Widgets"),
            Self::Guidance => tr!("Подсказки", "Guidance"),
            Self::Tavern => tr!("Таверна", "Tavern"),
            Self::Combat => tr!("Бой", "Combat"),
            Self::Controls => tr!("Клавиши", "Shortcuts"),
            Self::Diagnostics => tr!("Диагностика", "Diagnostics"),
        }
    }

    fn header(&mut self, ui: &mut Ui, error: Option<&str>) {
        // Keep settings legible even when the game panel is set to its smallest font.
        let style = ui.style_mut();
        let size = egui::TextStyle::Body.resolve(style).size.max(16.);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(size));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(size));
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::new(size - 1., egui::FontFamily::Name("Regular".into())),
        );
        style
            .text_styles
            .insert(egui::TextStyle::Heading, hud::semibold(size + 4.));
        style.spacing.item_spacing = vec2(8., 12.);
        style.spacing.interact_size.y = 30.;
        style.spacing.button_padding = vec2(10., 5.);
        ui.horizontal(|ui| {
            ui.label(RichText::new(MainTab::Settings.title()).font(hud::semibold(27.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(error) = error {
                    ui.colored_label(WARN, tr!("Не сохранено", "Could not save"))
                        .on_hover_text(error);
                } else {
                    hud::small(ui, tr!("Автосохранение", "Autosave on"));
                }
            });
        });
        if ui.available_width() < 770. {
            ui.horizontal(|ui| {
                ui.label(tr!("Раздел", "Section"));
                egui::ComboBox::from_id_salt("settings-section")
                    .selected_text(self.title())
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for tab in Self::ALL {
                            ui.selectable_value(self, tab, tab.title());
                        }
                    });
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                for tab in Self::ALL {
                    let color = if *self == tab { GOLD } else { MUTED };
                    let text = RichText::new(tab.title())
                        .font(hud::semibold(15.))
                        .color(color);
                    ui.selectable_value(self, tab, text);
                }
            });
        }
    }
}

impl Overlay {
    pub(super) fn preferences(&mut self, ui: &mut Ui) {
        self.preference_section.header(ui, self.error.as_deref());
        let section = self.preference_section;
        egui::ScrollArea::vertical()
            .id_salt(("settings", section))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if section == Section::Diagnostics {
                    group(
                        ui,
                        tr!("Подключение к игре", "Game connection"),
                        |ui| self.diagnostics(ui),
                    );
                    logs(ui, &mut self.settings);
                } else {
                    content(
                        ui,
                        section,
                        &mut self.settings,
                        &self.art,
                        self.log.recording.as_ref(),
                    );
                }
            });
    }

    fn diagnostics(&self, ui: &mut egui::Ui) {
        let catalogue = self.art.catalogue.as_ref();
        let version = env!("CARGO_PKG_VERSION");
        let label = match self.log.game.pick.build {
            Some(build) if catalogue.is_some_and(|c| !c.pool.is_empty()) => {
                tf!(
                    "База карт · сборка {build}",
                    "Card database · build {build}"
                )
            }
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
        hud::small(ui, format!("{MAIN_TITLE} {version}   ·   {label}"));
        ui.label(if self.log.catching_up() {
            tr!("Обновляем матч…", "Updating match…")
        } else if self.log.game.capped {
            tr!(
                "Лог неполный, советы приостановлены",
                "Incomplete log, advice paused"
            )
        } else if self.waiting_for_match() {
            self.waiting_message()
        } else {
            tr!("Power.log подключён", "Power.log connected")
        });
        if let Some(e) = &self.widget_error {
            ui.colored_label(
                WARN,
                tf!(
                    "Не удалось показать виджеты · {e}",
                    "Could not display widgets · {e}"
                ),
            );
        }
        if let Some(e) = &self.marker_error {
            ui.colored_label(WARN, tf!("Метки отключены · {e}", "Markers disabled · {e}"));
        }
        if let Some(e) = &self.error {
            ui.colored_label(WARN, e);
        }
    }
}

fn content(
    ui: &mut Ui,
    section: Section,
    cfg: &mut Settings,
    art: &crate::art::Art,
    rec: Option<&crate::recruit::recording::Recorder>,
) {
    match section {
        Section::General => general(ui, cfg),
        Section::Overlay | Section::Guidance => {
            let controls = if section == Section::Guidance {
                guidance
            } else {
                layout
            };
            if ui.available_width() >= 760. {
                ui.columns(2, |cols| {
                    controls(&mut cols[0], cfg);
                    preview(&mut cols[1], cfg, art);
                });
            } else {
                controls(ui, cfg);
                preview(ui, cfg, art);
            }
        }
        Section::Widgets => group(
            ui,
            tr!("Виджеты в игре", "In-game widgets"),
            |ui| {
                cfg.profiles(ui);
                ui.separator();
                cfg.widgets.editor(ui, false);
            },
        ),
        Section::Tavern => tavern(ui, cfg),
        Section::Combat => combat(ui, cfg, rec),
        Section::Controls => controls(ui),
        Section::Diagnostics => unreachable!(),
    }
}

fn group(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    companion::surface().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 9.;
        ui.heading(title);
        body(ui);
    });
}

fn toggle(ui: &mut Ui, value: &mut bool, title: &str, hint: &str) {
    let width = ui.available_width();
    let labels = ui.vertical(|ui| {
        ui.set_width(width - 58.);
        ui.spacing_mut().item_spacing.y = 2.;
        ui.label(title);
        if !hint.is_empty() {
            hud::small(ui, hint);
        }
    });
    let row = labels
        .response
        .rect
        .with_max_x(labels.response.rect.left() + width);
    let mut response = ui
        .interact(row, labels.response.id.with("toggle"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, title)
    });
    let track = Rect::from_center_size(row.right_center() - vec2(21., 0.), vec2(42., 23.));
    let p = ui.painter();
    p.rect_filled(track, 12, if *value { GOLD } else { hud::BORDER });
    if response.hovered() || response.has_focus() {
        p.rect_stroke(
            track.expand(2.),
            14,
            egui::Stroke::new(1_f32, TEXT),
            egui::StrokeKind::Outside,
        );
    }
    let center = track.center() + vec2(if *value { 9.5 } else { -9.5 }, 0.);
    p.circle_filled(center, 8., if *value { hud::BACKGROUND } else { TEXT });
}

fn logs(ui: &mut Ui, cfg: &mut Settings) {
    group(ui, tr!("Журналы", "Logs"), |ui| {
        toggle(
            ui,
            &mut cfg.cleanup_power_logs,
            tr!(
                "Удалять старые Power.log через 3 суток",
                "Delete old Power.log files after 3 days"
            ),
            tr!(
                "Только после импорта и сохранения истории. Журнал текущего сеанса сохраняется. Файлы могут использоваться другими трекерами.",
                "Only after history is imported and saved. Keeps the active session. Other trackers may also use these files."
            ),
        );
        if let Some(folder) = crate::error_log::folder() {
            ui.separator();
            if ui
                .button(tr!("Открыть папку с логом ошибок", "Open error log folder"))
                .clicked()
                && let Err(error) = std::process::Command::new("explorer.exe")
                    .arg(folder)
                    .spawn()
            {
                log_error!("Could not open the error log folder: {error}");
            }
            hud::small(
                ui,
                tr!(
                    "Файл rollbert.log хранится только на этом ПК. Приложите его к сообщению об ошибке.",
                    "rollbert.log stays on this PC. Attach it when you report a bug."
                ),
            );
        }
    });
}

fn general(ui: &mut Ui, cfg: &mut Settings) {
    group(
        ui,
        tr!("Язык и перевод", "Language and translation"),
        |ui| {
            ui.label(tr!("Язык интерфейса", "Interface language"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut cfg.language, crate::i18n::Language::Russian, "Русский");
                ui.selectable_value(&mut cfg.language, crate::i18n::Language::English, "English");
            });
            ui.separator();
            toggle(
                ui,
                &mut cfg.auto_translate_guides,
                tr!("Переводить новые гайды", "Translate new guides"),
                tr!(
                    "MyMemory получает только названия и советы из открытых гайдов TavernCompass. Если отключить перевод, старые переводы останутся.",
                    "Only public guide titles and tips from TavernCompass go to MyMemory. Turning this off keeps saved translations."
                ),
            );
        },
    );
    group(
        ui,
        tr!("При закрытии окна", "When closing the window"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut cfg.close_to_tray,
                    true,
                    tr!("Свернуть в трей", "Minimize to tray"),
                );
                ui.selectable_value(
                    &mut cfg.close_to_tray,
                    false,
                    tr!("Выйти из Rollbert", "Quit Rollbert"),
                );
            });
            hud::small(
                ui,
                if cfg.close_to_tray {
                    tr!(
                        "Оверлей продолжит работать. Чтобы вернуть окно, нажмите Ctrl + Shift + M.",
                        "The overlay stays active. Press Ctrl + Shift + M to reopen the window."
                    )
                } else {
                    tr!(
                        "При закрытии окна оверлей тоже выключится.",
                        "Closing the window will also turn off the overlay."
                    )
                },
            );
        },
    );
    group(ui, tr!("Начало матча", "Match start"), |ui| {
        toggle(
            ui,
            &mut cfg.auto_ocr,
            tr!(
                "Распознавать доступные расы",
                "Detect available minion types"
            ),
            tr!(
                "Rollbert читает названия рас с экрана игры (OCR). Исправить их можно на вкладке «Матч».",
                "Rollbert reads minion types from the game screen using OCR. You can correct them on the Match tab."
            ),
        );
    });
}

fn sample_tavern(ui: &mut egui::Ui, cfg: &Settings, art: &crate::art::Art) {
    let scale = cfg.hud_scale as f32 / 100.;
    let width = (WIDTH * scale).min((ui.available_width() - 22.).max(100.));
    hud::panel(ui, cfg.opacity, |ui| {
        ui.set_width(width);
        hud::style(ui, cfg, scale);
        hud::tabs(ui, Tab::ALL.map(Tab::key), 1, false, scale);
        hud::tavern_turn(ui, 11);
        if cfg.practice {
            hud::line(
                ui,
                tr!("Какой ход ты выберешь?", "What would you do?"),
                GOLD,
            );
            hud::phase_keys(ui, &[("3", tr!("Показать совет", "Reveal advice"))]);
        } else if cfg.show_purchase && cfg.help != Help::Minimal {
            hud::Action {
                label: tr!("Купить №3", "Buy #3").into(),
                title: crate::i18n::card("BGS_071", tr!("Блокобот", "Deflect-o-Bot")),
                budget: Some((3, 5)),
                card_id: Some("BGS_071".into()),
                reasons: vec![],
                color: hud::GREEN,
            }
            .show_brief(ui, art);
        }
    });
    if cfg.counters && !cfg.practice {
        hud::bonus_panel(
            ui,
            cfg,
            width,
            scale,
            &[
                tr!("Бесплатных роллов 2", "Free refreshes 2").into(),
                tr!("Спеллы +2/+2", "Spells +2/+2").into(),
            ],
        );
    }
}

fn preview(ui: &mut Ui, cfg: &Settings, art: &crate::art::Art) {
    group(
        ui,
        tr!("Пример в таверне", "Tavern preview"),
        |ui| {
            if !cfg.enabled {
                hud::small(
                    ui,
                    tr!(
                        "Оверлей выключен. Показан пример.",
                        "Overlay off. Sample only."
                    ),
                );
            }
            ui.spacing_mut().item_spacing.y = 4.;
            sample_tavern(ui, cfg, art);
        },
    );
}

fn layout(ui: &mut Ui, cfg: &mut Settings) {
    group(ui, tr!("Панель в игре", "In-game panel"), |ui| {
        toggle(
            ui,
            &mut cfg.enabled,
            tr!("Показывать оверлей", "Show overlay"),
            "Ctrl + Shift + O",
        );
        ui.separator();
        toggle(
            ui,
            &mut cfg.dock_right,
            tr!("Привязать к правому краю", "Dock to the right edge"),
            "",
        );
        toggle(
            ui,
            &mut cfg.counters,
            tr!(
                "Бонусы и бесплатные обновления",
                "Bonuses and free refreshes"
            ),
            tr!(
                "Под основной панелью в таверне.",
                "Below the main panel in the tavern."
            ),
        );
    });
    group(
        ui,
        tr!("Профиль панели", "Panel profile"),
        |ui| {
            cfg.profiles(ui);
            hud::small(
                ui,
                tr!(
                    "У каждого профиля свои размеры, расположение и набор виджетов.",
                    "Each profile has its own sizing, positions and widgets."
                ),
            );
            ui.separator();
            for (v, range, label, suffix) in [
                (
                    &mut cfg.opacity,
                    20..=95,
                    tr!("Непрозрачность", "Opacity"),
                    "%",
                ),
                (
                    &mut cfg.hud_scale,
                    85..=130,
                    tr!("Масштаб панели", "Panel scale"),
                    "%",
                ),
                (
                    &mut cfg.font_size,
                    13..=19,
                    tr!("Размер текста", "Text size"),
                    "",
                ),
            ] {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.label(label);
                    ui.spacing_mut().slider_width = ui.available_width() - 85.;
                    ui.add(egui::Slider::new(v, range).suffix(suffix));
                });
            }
        },
    );
}

fn guidance(ui: &mut Ui, cfg: &mut Settings) {
    group(
        ui,
        tr!("Количество подсказок", "Level of guidance"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                for (p, label) in [
                    (Help::Beginner, tr!("Новичок", "Beginner")),
                    (Help::Experienced, tr!("Опытный", "Experienced")),
                    (Help::Minimal, tr!("Минимум", "Minimal")),
                ] {
                    ui.selectable_value(&mut cfg.help, p, label);
                }
            });
            hud::small(
                ui,
                match cfg.help {
                    Help::Beginner => tr!(
                        "Показывать все метки магазина и пояснения к выбору в Timewarp.",
                        "Show all shop markers and explain Timewarp picks."
                    ),
                    Help::Experienced => tr!(
                        "Скрывать второстепенные метки магазина и пояснения в Timewarp.",
                        "Hide secondary shop markers and Timewarp explanations."
                    ),
                    Help::Minimal => tr!(
                        "Скрывать советы о покупке на вкладке «Матч» и виджеты «Переход» и «Позиция».",
                        "Hide purchase tips on Match and the Pivot and Position widgets."
                    ),
                },
            );
            ui.separator();
            toggle(
                ui,
                &mut cfg.practice,
                tr!("Самопроверка", "Practice mode"),
                tr!(
                    "Сначала решите сами. Нажмите 3, чтобы открыть совет. При смене карт он снова скроется.",
                    "Decide first, then press 3 to reveal advice. New cards hide it again."
                ),
            );
        },
    );
    group(ui, tr!("План хода", "Turn plan"), |ui| {
        toggle(
            ui,
            &mut cfg.show_purchase,
            tr!("Советы по покупке и продаже", "Buying and selling advice"),
            tr!(
                "План хода, альтернативы и оценка продажи.",
                "Turn plan, alternatives and sale review."
            ),
        );
        ui.separator();
        toggle(
            ui,
            &mut cfg.strategy,
            tr!("Стратегия на вкладке «План»", "Strategy on the Plan tab"),
            "",
        );
        ui.separator();
        toggle(
            ui,
            &mut cfg.contextual_hud,
            tr!("Возвращаться на вкладку «Матч»", "Return to the Match tab"),
            tr!(
                "При смене этапа игры, например в начале боя.",
                "When the phase changes, for example at the start of combat."
            ),
        );
    });
}

fn calibration(ui: &mut Ui, title: &str, layout: &mut RowLayout, default: RowLayout) {
    egui::CollapsingHeader::new(title)
        .id_salt(title)
        .show(ui, |ui| {
            layout_sliders(ui, layout);
            if ui
                .button(tr!("Вернуть исходное положение", "Reset position"))
                .clicked()
            {
                *layout = default;
            }
        });
}

fn tavern(ui: &mut Ui, cfg: &mut Settings) {
    group(
        ui,
        tr!("Герои и карты", "Heroes and cards"),
        |ui| {
            toggle(
                ui,
                &mut cfg.hero_labels,
                tr!("Статистика при выборе героя", "Hero selection stats"),
                "",
            );
            ui.separator();
            toggle(
                ui,
                &mut cfg.hover_details,
                tr!(
                    "Подробности при наведении на карту",
                    "Card details on hover"
                ),
                tr!(
                    "В панели появится информация о карте из магазина.",
                    "The panel shows details for the hovered shop card."
                ),
            );
        },
    );
    group(
        ui,
        tr!("Метки под картами", "Markers below cards"),
        |ui| {
            toggle(
                ui,
                &mut cfg.spatial_labels,
                tr!("Метки магазина", "Shop markers"),
                "",
            );
            ui.separator();
            toggle(
                ui,
                &mut cfg.discover_labels,
                tr!("Советы под картами раскопки", "Discover tips under cards"),
                "",
            );
            ui.separator();
            toggle(
                ui,
                &mut cfg.timewarp_markers,
                tr!("Метки Timewarp", "Timewarp markers"),
                if cfg.spatial_labels {
                    tr!(
                        "Перед включением настройте расположение меток Timewarp.",
                        "Adjust Timewarp positions before turning this on."
                    )
                } else {
                    tr!(
                        "Для показа включите «Метки магазина».",
                        "Turn on Shop markers to show these."
                    )
                },
            );
        },
    );
    group(
        ui,
        tr!("Расположение меток", "Marker positions"),
        |ui| {
            hud::small(
                ui,
                tr!(
                    "Если метки смещены, выберите нужный ряд. В игре нажмите Ctrl + Shift + E для точной настройки.",
                    "If the markers are misaligned, select a row. Press Ctrl + Shift + E in game to fine-tune it."
                ),
            );
            calibration(
                ui,
                tr!("Магазин", "Shop"),
                &mut cfg.shop_layout,
                RowLayout::default(),
            );
            calibration(
                ui,
                tr!("Раскопка", "Discover"),
                &mut cfg.discover_layout,
                RowLayout::discover_default(),
            );
            calibration(
                ui,
                "Timewarp",
                &mut cfg.timewarp_layout,
                RowLayout::timewarp_default(),
            );
        },
    );
}

fn combat(ui: &mut Ui, cfg: &mut Settings, rec: Option<&crate::recruit::recording::Recorder>) {
    group(ui, tr!("Прогноз боя", "Combat forecast"), |ui| {
        toggle(
            ui,
            &mut cfg.show_odds,
            tr!(
                "Показывать прогноз вверху экрана",
                "Show forecast at the top"
            ),
            tr!(
                "Шансы на победу, ничью и поражение, средний урон и риск вылета.",
                "Win, draw and loss chances, average damage and elimination risk."
            ),
        );
        ui.add_enabled_ui(cfg.show_odds, |ui| {
            toggle(
                ui,
                &mut cfg.show_shop_odds,
                tr!(
                    "Показывать проценты прошлого боя во время покупок",
                    "Keep the last fight’s percentages during recruitment"
                ),
                "",
            );
        });
        ui.separator();
        toggle(
            ui,
            &mut cfg.detailed_combat,
            tr!("Подробности эффектов в бою", "Combat effect details"),
            "",
        );
        ui.collapsing(tr!("Как читать прогноз", "How to read the forecast"), |ui| {
            hud::small(ui, tr!("Под победой — средний урон врагу и шанс выбить его при победе. Под поражением — средний урон вам и риск вылететь при поражении. Ничьи не учитываются.",
                "Win shows average damage dealt and the chance of eliminating your opponent if you win. Loss shows average damage taken and your chance of elimination if you lose. Both exclude ties."));
        });
    });
    group(ui, tr!("Соперники", "Opponents"), |ui| {
        toggle(
            ui,
            &mut cfg.show_opponents,
            tr!("Показывать столы соперников", "Show opponent boards"),
            tr!(
                "В бою, при наведении на портрет и в истории встреч.",
                "In combat, on portrait hover and in encounter history."
            ),
        );
        ui.separator();
        toggle(
            ui,
            &mut cfg.portrait_labels,
            tr!("Метки у портретов", "Portrait labels"),
            tr!(
                "Уровень таверны, триплеты и последняя встреча.",
                "Tavern tier, triples and last encounter."
            ),
        );
        if !cfg.show_opponents || !cfg.widgets.opponent_enabled() {
            hud::small(
                ui,
                tr!(
                    "Для меток нужны столы соперников и включённый виджет «Соперник».",
                    "Portrait labels require both opponent boards and the Opponent widget."
                ),
            );
        }
        ui.collapsing(tr!("Что значат символы", "Symbol guide"), |ui| {
            hud::small(ui, tr!("! — при встрече за последние два хода соперник был сильнее вашего текущего стола более чем на 40%.",
                "! — at your last encounter within two turns, the opponent was over 40% stronger than your current board."));
            hud::small(ui, tr!("Щ — щит, П — провокация, В — возрождение, Я — яд.", "S — Shield, T — Taunt, R — Reborn, V — Venomous."));
        });
    });
    group(ui, tr!("Запись боёв", "Combat recording"), |ui| {
        toggle(
            ui,
            &mut cfg.record_combats,
            tr!(
                "Сохранять обезличенные бои на этом ПК",
                "Save anonymized combats on this PC"
            ),
            tr!(
                "Столы, эффекты, атаки, прогноз и исход боёв Solo. Без имён и отправки в сеть. Отключение не удаляет записи.",
                "Solo boards, effects, attacks, forecast and result. No names or uploads. Disabling keeps existing files."
            ),
        );
        if let Some(rec) = rec {
            let n = rec.saved();
            hud::small(
                ui,
                tf!(
                    "Новых боёв за сеанс · {n}",
                    "New combats this session · {n}"
                ),
            );
            if rec.failed() {
                ui.colored_label(
                    WARN,
                    tr!(
                        "Часть боёв не сохранена. Проверьте доступ и место на диске.",
                        "Some combats could not be saved. Check disk space and permissions."
                    ),
                );
            }
        }
    });
}

fn controls(ui: &mut Ui) {
    group(
        ui,
        tr!("Когда игра в фокусе", "While the game is focused"),
        |ui| {
            for (key, label) in [
                ("1", tr!("Вернуться на вкладку «Матч»", "Return to Match")),
                (
                    "2",
                    tr!(
                        "Открыть или пролистать сборки",
                        "Open or cycle through builds"
                    ),
                ),
                (
                    "3",
                    tr!(
                        "План, подробности или совет в самопроверке",
                        "Plan, details or practice hint"
                    ),
                ),
                (
                    "4",
                    tr!("Оценить продажу в таверне", "Review sales in the tavern"),
                ),
            ] {
                shortcut(ui, key, label, 34.);
            }
            hud::small(
                ui,
                tr!(
                    "Цифры в игровом чате тоже могут переключать вкладки.",
                    "Typing digits in game chat may also switch tabs."
                ),
            );
        },
    );
    group(
        ui,
        tr!("Управление Rollbert", "Rollbert shortcuts"),
        |ui| {
            for (key, label) in [
                ("O", tr!("Показать или скрыть оверлей", "Toggle overlay")),
                (
                    "M",
                    tr!(
                        "Показать или скрыть окно Rollbert",
                        "Toggle Rollbert window"
                    ),
                ),
                ("E", tr!("Настроить панель в игре", "Edit overlay in game")),
                (
                    "R",
                    tr!(
                        "Сбросить расположение, размеры и прозрачность",
                        "Reset layout, sizes and opacity"
                    ),
                ),
                ("Q", tr!("Выйти из Rollbert", "Quit Rollbert")),
            ] {
                shortcut(ui, &format!("Ctrl + Shift + {key}"), label, 154.);
            }
        },
    );
}

fn shortcut(ui: &mut Ui, key: &str, label: &str, width: f32) {
    ui.horizontal(|ui| {
        egui::Frame::new()
            .fill(hud::RAISED)
            .corner_radius(5)
            .inner_margin(4)
            .show(ui, |ui| {
                ui.set_width(width);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(key).font(hud::semibold(15.)).color(GOLD))
                });
            });
        ui.add(egui::Label::new(label).wrap());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_fit_narrow_and_wide_windows_in_both_languages() {
        use crate::i18n::{self, Language};
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let art = crate::art::Art::new(None);
        for language in [Language::Russian, Language::English] {
            i18n::set(language);
            for (width, font_size) in [(390., 19), (760., 19), (824., 13)] {
                let mut cfg = Settings {
                    language,
                    font_size,
                    hud_scale: 130,
                    practice: true,
                    ..Default::default()
                };
                for mut section in Section::ALL {
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 1500.))),
                        ..Default::default()
                    };
                    let _ = ctx.run(input, |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| {
                                hud::style(ui, &cfg, 1.);
                                section.header(ui, None);
                                if section != Section::Diagnostics {
                                    content(ui, section, &mut cfg, &art, None);
                                }
                                assert!(
                                    ui.min_rect().width() <= width + 1.,
                                    "{language:?} {section:?} at {width}: {:?}",
                                    ui.min_rect()
                                );
                            });
                    });
                }
            }
        }
    }

    #[test]
    fn both_label_and_switch_toggle_the_setting_unless_disabled() {
        let ctx = egui::Context::default();
        let mut value = false;
        for (x, enabled, expected) in [(24., true, true), (295., true, false), (295., false, false)]
        {
            let pos = egui::pos2(x, 24.);
            for pressed in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput::default();
                input.events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = pressed {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_width(310.);
                        ui.add_enabled_ui(enabled, |ui| {
                            toggle(ui, &mut value, "Title", "Description");
                        });
                    });
                });
            }
            assert_eq!(value, expected, "click at {x} with enabled={enabled}");
        }
    }
}
