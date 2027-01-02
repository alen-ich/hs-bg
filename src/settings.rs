use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use crate::spatial::RowLayout;
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(crate) enum Help {
    #[default]
    Beginner,
    Experienced,
    Minimal,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub help: Help,
    pub show_odds: bool,
    pub show_shop_odds: bool,
    pub record_combats: bool,
    // Versions up to 0.4.48 saved "cleanup_power_logs": true without asking.
    // A new key makes deletion an explicit choice after the update.
    #[serde(rename = "delete_old_power_logs")]
    pub cleanup_power_logs: bool,
    pub close_to_tray: bool,
    pub practice: bool,
    pub contextual_hud: bool,
    pub templates: Vec<crate::library::Template>,
    pub(crate) profile: usize,
    pub(crate) layouts: [Option<Profile>; 3],
    pub(crate) strategy: bool,
    pub(crate) detailed_combat: bool,
    pub(crate) widgets: crate::widgets::Layout,
    pub(crate) meta_grid: bool,
    pub(crate) nav_collapsed: bool,
    pub(crate) dock_right: bool,
    pub(crate) font_size: u8,
    pub(crate) hud_scale: u8,
    pub(crate) hero_labels: bool,
    pub(crate) discover_labels: bool,
    pub(crate) discover_layout: RowLayout,
    pub(crate) auto_translate_guides: bool,
    // Settings saved before the language option existed belong to the Russian-only UI.
    // Only a first run without a settings file follows Windows.
    #[serde(default)]
    pub(crate) language: crate::i18n::Language,
    pub(crate) hover_details: bool,
    pub(crate) opacity: u8,
    pub(crate) panel_offset: [f32; 2],
    pub(crate) enabled: bool,
    pub(crate) counters: bool,
    pub(crate) portrait_labels: bool,
    pub(crate) show_opponents: bool,
    pub(crate) show_tribes: bool,
    pub(crate) show_purchase: bool,
    pub(crate) auto_ocr: bool,
    pub(crate) spatial_labels: bool,
    pub(crate) shop_layout: RowLayout,
    pub(crate) timewarp_markers: bool,
    pub(crate) timewarp_layout: RowLayout,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            help: Help::default(),
            show_odds: true,
            show_shop_odds: false,
            record_combats: true,
            cleanup_power_logs: false,
            close_to_tray: true,
            practice: false,
            contextual_hud: true,
            templates: vec![],
            strategy: true,
            detailed_combat: true,
            profile: 0,
            layouts: Default::default(),
            widgets: Default::default(),
            meta_grid: false,
            nav_collapsed: false,
            dock_right: true,
            font_size: 15,
            hud_scale: 100,
            hero_labels: true,
            discover_labels: true,
            discover_layout: RowLayout::discover_default(),
            auto_translate_guides: true,
            language: crate::i18n::Language::system(),
            hover_details: true,
            opacity: 90,
            panel_offset: [16.0; 2],
            enabled: true,
            counters: true,
            portrait_labels: true,
            show_opponents: true,
            show_tribes: true,
            show_purchase: true,
            auto_ocr: true,
            spatial_labels: true,
            shop_layout: RowLayout::default(),
            timewarp_markers: false,
            timewarp_layout: RowLayout::timewarp_default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct Profile {
    widgets: crate::widgets::Layout,
    dock_right: bool,
    panel_offset: [f32; 2],
    font_size: u8,
    hud_scale: u8,
    opacity: u8,
    counters: bool,
    portrait_labels: bool,
    spatial_labels: bool,
    show_tribes: bool,
    strategy: bool,
    detailed_combat: bool,
    shop_layout: RowLayout,
    #[serde(default = "RowLayout::discover_default")]
    discover_layout: RowLayout,
    timewarp_layout: RowLayout,
    timewarp_markers: bool,
}
impl Profile {
    fn current(s: &Settings) -> Self {
        Self {
            widgets: s.widgets.clone(),
            dock_right: s.dock_right,
            panel_offset: s.panel_offset,
            font_size: s.font_size,
            hud_scale: s.hud_scale,
            opacity: s.opacity,
            counters: s.counters,
            portrait_labels: s.portrait_labels,
            spatial_labels: s.spatial_labels,
            show_tribes: s.show_tribes,
            strategy: s.strategy,
            detailed_combat: s.detailed_combat,
            shop_layout: s.shop_layout,
            discover_layout: s.discover_layout,
            timewarp_layout: s.timewarp_layout,
            timewarp_markers: s.timewarp_markers,
        }
    }
    fn apply(self, s: &mut Settings) {
        s.widgets = self.widgets;
        s.dock_right = self.dock_right;
        s.panel_offset = self.panel_offset;
        s.font_size = self.font_size;
        s.hud_scale = self.hud_scale;
        s.opacity = self.opacity;
        s.counters = self.counters;
        s.portrait_labels = self.portrait_labels;
        s.spatial_labels = self.spatial_labels;
        s.show_tribes = self.show_tribes;
        s.strategy = self.strategy;
        s.detailed_combat = self.detailed_combat;
        s.shop_layout = self.shop_layout;
        s.discover_layout = self.discover_layout;
        s.timewarp_layout = self.timewarp_layout;
        s.timewarp_markers = self.timewarp_markers;
    }
}
impl Settings {
    pub(crate) fn switch(&mut self, index: usize) {
        if index >= 3 || index == self.profile {
            return;
        }
        self.layouts[self.profile] = Some(Profile::current(self));
        let layout = self.layouts[index].take().unwrap_or_else(|| {
            let mut layout = Profile::current(self);
            if index == 1 {
                layout.hud_scale = 90;
                layout.portrait_labels = false;
                layout.counters = false;
                layout.show_tribes = false;
                layout.detailed_combat = false;
                layout.widgets = crate::widgets::Layout::minimal();
            } else if index == 2 {
                layout.hud_scale = 110;
                layout.font_size = 17;
                layout.portrait_labels = true;
                layout.counters = true;
                layout.strategy = true;
                layout.show_tribes = true;
                layout.detailed_combat = true;
                layout.widgets = Default::default();
            }
            layout
        });
        self.profile = index;
        layout.apply(self);
        self.normalize();
    }

    pub(crate) fn profile_names() -> [&'static str; 3] {
        [
            tr!("Основной", "Default"),
            tr!("Компакт", "Compact"),
            tr!("Крупный", "Large"),
        ]
    }
    pub fn profiles(&mut self, ui: &mut eframe::egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (i, name) in Self::profile_names().into_iter().enumerate() {
                if ui.selectable_label(i == self.profile, name).clicked() {
                    self.switch(i);
                }
            }
        });
    }

    pub(crate) fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(env::var_os("LOCALAPPDATA")?)
                .join("hs-bg-overlay")
                .join("settings.json"),
        )
    }

    pub(crate) fn load(path: Option<&Path>) -> Self {
        let Some(path) = path else {
            return Self::default();
        };
        fs::read(path)
            .ok()
            .and_then(|data| {
                let mut raw = serde_json::from_slice::<serde_json::Value>(&data).ok()?;
                if let Some(items) = raw.get_mut("templates") {
                    if let Some(list) = items.as_array_mut() {
                        list.retain(|v| {
                            serde_json::from_value::<crate::library::Template>(v.clone())
                                .is_ok_and(|t| t.valid())
                        });
                    } else {
                        *items = serde_json::json!([]);
                    }
                }
                let legacy = raw.get("dock_right").is_none();
                let mut value = serde_json::from_value::<Self>(raw).ok()?;
                if legacy && value.panel_offset != [16.0; 2] {
                    value.dock_right = false;
                }
                if legacy && value.opacity == 72 {
                    value.opacity = 90;
                }
                Some(value)
            })
            .map(Self::normalized)
            .unwrap_or_default()
    }

    fn normalized(mut self) -> Self {
        self.normalize();
        self
    }
    fn normalize(&mut self) {
        if self.profile >= 3 {
            self.profile = 0;
        }
        self.widgets.normalize();
        self.font_size = self.font_size.clamp(13, 19);
        self.hud_scale = self.hud_scale.clamp(85, 130);
        self.opacity = self.opacity.clamp(20, 95);
        // Migrate the previous uncalibrated default only. Keep custom profiles.
        if self.discover_layout
            == (RowLayout {
                center_x: 0.5,
                label_y: 0.705,
                step_h: 0.245,
            })
        {
            self.discover_layout = RowLayout::discover_default();
        }
        self.discover_layout = self
            .discover_layout
            .normalized(RowLayout::discover_default());
        if self.shop_layout
            == (RowLayout {
                label_y: 0.263,
                ..RowLayout::default()
            })
        {
            self.shop_layout = RowLayout::default();
        }
        self.shop_layout = self.shop_layout.normalized(RowLayout::default());
        self.timewarp_layout = self
            .timewarp_layout
            .normalized(RowLayout::timewarp_default());
        for offset in &mut self.panel_offset {
            *offset = if offset.is_finite() {
                offset.clamp(0.0, 20_000.0)
            } else {
                16.0
            };
        }
    }

    pub(crate) fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension("json.tmp");
        fs::write(
            &temporary,
            serde_json::to_vec_pretty(&self.clone().normalized())?,
        )?;
        fs::rename(temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_default_positions_are_migrated_without_overwriting_calibration() {
        let mut settings = Settings::default();
        settings.discover_layout.label_y = 0.705;
        settings.discover_layout.step_h = 0.245;
        settings.shop_layout.label_y = 0.263;
        settings.normalize();
        assert_eq!(settings.discover_layout, RowLayout::discover_default());
        assert_eq!(settings.shop_layout, RowLayout::default());
        settings.discover_layout.label_y = 0.777;
        settings.normalize();
        assert_eq!(settings.discover_layout.label_y, 0.777);
    }
    #[test]
    fn close_behavior_defaults_to_tray_and_is_shared_across_profiles() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.close_to_tray);
        settings.close_to_tray = false;
        settings.switch(1);
        let mut loaded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        loaded.switch(0);
        assert!(!loaded.close_to_tray);
    }

    #[test]
    fn settings_defaults_and_clamps_invalid_values() {
        let settings: Settings =
            serde_json::from_str(r#"{"opacity":0,"panel_offset":[-20,50000]}"#).unwrap();
        let settings = settings.normalized();
        assert_eq!(settings.opacity, 20);
        assert_eq!(settings.panel_offset, [0.0, 20_000.0]);
        assert!(settings.enabled && settings.show_tribes);
        assert!(!settings.show_shop_odds);
        assert_eq!(settings.language, crate::i18n::Language::Russian);
        assert_eq!(
            Settings::load(None).language,
            crate::i18n::Language::system()
        );
    }

    #[test]
    fn old_log_deletion_needs_an_explicit_choice_after_updating() {
        assert!(!Settings::default().cleanup_power_logs);
        let mut settings: Settings =
            serde_json::from_str(r#"{"cleanup_power_logs":true}"#).unwrap();
        assert!(!settings.cleanup_power_logs);
        settings.cleanup_power_logs = true;
        settings.switch(1);
        let saved = serde_json::to_string(&settings).unwrap();
        assert!(
            serde_json::from_str::<Settings>(&saved)
                .unwrap()
                .cleanup_power_logs
        );
    }

    #[test]
    fn compact_shop_forecast_defaults_off_and_remembers_opt_in() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"keep_shop_odds":false,"show_odds":false}"#).unwrap();
        assert!(!settings.show_shop_odds && !settings.show_odds);
        settings.show_shop_odds = true;
        settings.switch(1);
        let saved = serde_json::to_string(&settings).unwrap();
        assert!(
            serde_json::from_str::<Settings>(&saved)
                .unwrap()
                .show_shop_odds
        );
    }

    #[test]
    fn legacy_anchor_preserves_a_dragged_panel_but_moves_the_default() {
        let path = std::env::temp_dir().join(format!("hs-bg-legacy-{}.json", std::process::id()));
        fs::write(&path, r#"{"opacity":72,"panel_offset":[16,16]}"#).unwrap();
        let migrated = Settings::load(Some(&path));
        assert!(migrated.dock_right);
        assert_eq!(migrated.opacity, 90);
        fs::write(&path, r#"{"opacity":72,"panel_offset":[48,30]}"#).unwrap();
        let mut moved = Settings::load(Some(&path));
        assert!(!moved.dock_right);
        assert_eq!(moved.panel_offset, [48., 30.]);
        moved.opacity = 72;
        moved.save(&path).unwrap();
        assert_eq!(Settings::load(Some(&path)), moved);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn writes_and_reloads_preferences() {
        let path = std::env::temp_dir().join(format!("hs-bg-settings-{}.json", std::process::id()));
        let original = Settings {
            opacity: 30,
            enabled: false,
            ..Settings::default()
        };
        original.save(&path).unwrap();
        assert_eq!(Settings::load(Some(&path)), original);
        let updated = Settings {
            opacity: 85,
            enabled: true,
            ..original
        };
        updated.save(&path).unwrap();
        assert_eq!(Settings::load(Some(&path)), updated);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn legacy_layout_survives_switches_and_each_profile_retains_its_own_edits() {
        let mut s = serde_json::from_str::<Settings>(
            r#"{"panel_offset":[43.0,72.0],"opacity":65,"auto_ocr":false}"#,
        )
        .unwrap()
        .normalized();
        s.switch(1);
        assert!(!s.detailed_combat);
        assert!(s.discover_labels);
        assert!(s.contextual_hud);
        s.discover_layout.label_y = 0.73;
        s.panel_offset = [6., 5.];
        s.switch(2);
        assert!(s.detailed_combat);
        s.switch(0);
        assert_eq!(s.panel_offset, [43., 72.]);
        assert_eq!(s.discover_layout, RowLayout::discover_default());
        assert_eq!(s.opacity, 65);
        assert!(!s.auto_ocr);
        let mut restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        restored.switch(1);
        assert_eq!(restored.panel_offset, [6., 5.]);
        assert_eq!(restored.discover_layout.label_y, 0.73);
        assert_eq!(restored.hud_scale, 90);
    }
}
