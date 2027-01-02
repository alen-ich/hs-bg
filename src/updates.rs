//! GitHub Releases for the public Windows distribution. Metadata chooses a
//! version and digest, never a host, executable name or command line.
use crate::stats_http::{self, Failure};
use eframe::egui;
use serde::Deserialize;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

const REPO: &str = "imdemur/rollbert";
const ASSET: &str = "rollbert-setup.exe";
const MAX: u64 = 96 * 1024 * 1024;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 3600);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

struct Package {
    tag: String,
    size: u64,
    sha256: String,
}

fn version(number: &str) -> Option<[u32; 3]> {
    if !number.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    let mut parts = number.split('.');
    let mut result = [0; 3];
    for part in &mut result {
        *part = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

fn select(release: Release, current: &str) -> Result<Option<Package>, Failure> {
    let tag = release.tag_name;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let number = tag
        .strip_prefix('v')
        .and_then(version)
        .ok_or("Unexpected release tag")?;
    if number <= version(current).ok_or("Invalid client version")? {
        return Ok(None);
    }
    let mut assets = release.assets.into_iter().filter(|a| a.name == ASSET);
    let asset = assets.next().ok_or("No Windows installer")?;
    if assets.next().is_some() || !(1..=MAX).contains(&asset.size) {
        return Err("Invalid installer metadata".into());
    }
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Missing GitHub SHA-256 digest")?
        .to_ascii_lowercase();
    Ok(Some(Package {
        tag,
        size: asset.size,
        sha256,
    }))
}

fn check() -> Result<State, Failure> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let release: Release = stats_http::agent()
        .get(url)
        .header("User-Agent", "hs-bg-overlay")
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_json()?;
    Ok(match select(release, VERSION)? {
        Some(pkg) => State::Available(pkg),
        None => State::Current,
    })
}

fn verify(pkg: &Package, bytes: &[u8]) -> Result<(), Failure> {
    if bytes.len() as u64 != pkg.size || pkg.size > MAX || !bytes.starts_with(b"MZ") {
        return Err("Unexpected installer size or format".into());
    }
    let mut hash = [0u8; 32];
    // SAFETY: CNG reads exactly the bounded slice and writes one SHA-256 digest.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            bytes.len() as u32,
            hash.as_mut_ptr(),
            32,
        )
    };
    if status != 0 || hash.iter().map(|b| format!("{b:02x}")).collect::<String>() != pkg.sha256 {
        return Err("Installer checksum mismatch".into());
    }
    Ok(())
}

struct Staged {
    path: PathBuf,
    tag: String,
    // Deny modification and deletion between verification and CreateProcess.
    _lock: File,
}

fn fetch(pkg: &Package) -> Result<Vec<u8>, Failure> {
    let url = format!(
        "https://github.com/{REPO}/releases/download/{}/{ASSET}",
        pkg.tag
    );
    Ok(stats_http::agent_with_timeout(Duration::from_secs(180))
        .get(url)
        .header("User-Agent", "hs-bg-overlay")
        .call()?
        .body_mut()
        .with_config()
        .limit(pkg.size)
        .read_to_vec()?)
}

fn download(pkg: Package) -> Result<State, Failure> {
    let folder = crate::settings::Settings::path()
        .ok_or("LOCALAPPDATA missing")?
        .with_file_name("updates");
    fs::create_dir_all(&folder)?;
    stage(&pkg, folder.join(ASSET), fetch)
}

fn stage(
    pkg: &Package,
    path: PathBuf,
    fetch: impl FnOnce(&Package) -> Result<Vec<u8>, Failure>,
) -> Result<State, Failure> {
    let verified = || -> Result<State, Failure> {
        let mut lock = OpenOptions::new().read(true).share_mode(1).open(&path)?;
        let mut disk = Vec::new();
        (&mut lock).take(pkg.size + 1).read_to_end(&mut disk)?;
        verify(pkg, &disk)?;
        Ok(State::Ready(Staged {
            path: path.clone(),
            tag: pkg.tag.clone(),
            _lock: lock,
        }))
    };
    // A deferred restart may leave a complete download from the previous session.
    if let Ok(ready) = verified() {
        return Ok(ready);
    }
    let bytes = fetch(pkg)?;
    verify(pkg, &bytes)?;
    // A previous installer may still be running. Never overwrite a running file.
    if path.exists() {
        fs::remove_file(&path)?;
    }
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)?;
    file.write_all(&bytes)?;
    drop(bytes);
    file.sync_all()?;
    drop(file);
    verified()
}

enum State {
    Checking,
    Current,
    Available(Package),
    Downloading,
    Ready(Staged),
    Failed,
    DownloadFailed,
}

pub(crate) struct Updates {
    state: State,
    worker: Option<Receiver<Result<State, Failure>>>,
    next: Instant,
    deferred: bool,
    pub(crate) restart: bool,
}

fn spawn(
    job: impl FnOnce() -> Result<State, Failure> + Send + 'static,
) -> Receiver<Result<State, Failure>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
    });
    rx
}

impl Updates {
    pub(crate) fn start() -> Self {
        Self::start_with(check)
    }

    fn start_with(job: impl FnOnce() -> Result<State, Failure> + Send + 'static) -> Self {
        Self {
            state: State::Checking,
            worker: Some(spawn(job)),
            next: Instant::now() + CHECK_INTERVAL,
            deferred: false,
            restart: false,
        }
    }

    pub(crate) fn poll(&mut self) {
        self.poll_with(download);
    }

    fn poll_with(
        &mut self,
        prepare: impl FnOnce(Package) -> Result<State, Failure> + Send + 'static,
    ) {
        if let Some(rx) = &self.worker {
            let failed = if matches!(self.state, State::Downloading) {
                State::DownloadFailed
            } else {
                State::Failed
            };
            self.state = match rx.try_recv() {
                Ok(Ok(State::Available(pkg))) => {
                    self.state = State::Downloading;
                    self.worker = Some(spawn(move || prepare(pkg)));
                    return;
                }
                Ok(Ok(state)) => state,
                Err(TryRecvError::Empty) => return,
                Ok(Err(e)) => {
                    log_error!("Update: {e}");
                    failed
                }
                Err(TryRecvError::Disconnected) => failed,
            };
            self.worker = None;
        }
        if self.next <= Instant::now() && !matches!(self.state, State::Ready(_)) {
            *self = Self::start();
        }
    }

    #[cfg(test)]
    pub(crate) fn current() -> Self {
        Self {
            state: State::Current,
            worker: None,
            next: Instant::now() + CHECK_INTERVAL,
            deferred: false,
            restart: false,
        }
    }

    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui, rail: bool) {
        use crate::hud::{GOLD, GREEN, MUTED, TEXT};
        use egui::{Align, Layout, RichText, vec2};
        let width = ui.available_width();
        let size = vec2(width, if rail { 54. } else { 82. });
        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(4., 3.);
            ui.spacing_mut().button_padding = vec2(6., 4.);
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(13.));
            let version = |ui: &mut egui::Ui| {
                let label = format!("v{VERSION}");
                let mut font = egui::FontId::proportional(if rail { 12. } else { 13. });
                let measured = ui
                    .painter()
                    .layout_no_wrap(label.clone(), font.clone(), TEXT)
                    .size()
                    .x;
                font.size *= ((ui.available_width() - 2.) / measured).min(1.);
                ui.hyperlink_to(
                    RichText::new(label).font(font),
                    format!("https://github.com/{REPO}/releases"),
                )
                .on_hover_text("GitHub Releases");
            };
            if rail {
                version(ui);
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr!("Обновления", "Updates"))
                            .font(crate::hud::semibold(14.))
                            .color(TEXT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), version);
                });
            }
            let (status, color) = match &self.state {
                State::Checking => (tr!("Проверяем…", "Checking…"), MUTED),
                State::Downloading | State::Available(_) => {
                    (tr!("Загружаем…", "Downloading…"), MUTED)
                }
                State::Current => (tr!("Новых версий нет", "Up to date"), MUTED),
                State::Failed => (tr!("Ошибка проверки", "Check failed"), GOLD),
                State::DownloadFailed => (tr!("Ошибка загрузки", "Download failed"), GOLD),
                State::Ready(stage) => {
                    let text = tf!("Готово · {}", "Ready · {}", stage.tag);
                    if rail {
                        ui.spacing_mut().button_padding.x = 15.;
                        ui.menu_button(RichText::new("↑").size(17.).color(GREEN), |ui| {
                            ui.spacing_mut().button_padding.x = 6.;
                            ui.set_width(172.);
                            ui.label(&text);
                            self.restart_controls(ui);
                        })
                        .response
                        .on_hover_text(text);
                    } else {
                        ui.label(RichText::new(text).size(13.).color(GREEN));
                        self.restart_controls(ui);
                    }
                    return;
                }
            };
            if !rail {
                ui.label(RichText::new(status).size(13.).color(color));
            }
            if matches!(
                self.state,
                State::Checking | State::Downloading | State::Available(_)
            ) {
                ui.spinner().on_hover_text(status);
            } else {
                let check = tr!("Проверить", "Check now");
                let label = if rail {
                    RichText::new("⟳").size(16.).color(color)
                } else {
                    RichText::new(check).color(TEXT)
                };
                if ui
                    .add_sized([width, 28.], egui::Button::new(label))
                    .on_hover_text(format!("{status} · {check}"))
                    .clicked()
                {
                    *self = Self::start();
                }
            }
        });
    }

    fn restart_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let State::Ready(stage) = &self.state else {
                return;
            };
            let later = 62.;
            let width = ui.available_width()
                - if self.deferred {
                    0.
                } else {
                    later + ui.spacing().item_spacing.x
                };
            if ui
                .add_sized(
                    [width, 28.],
                    egui::Button::new(tr!("Перезапуск", "Restart")),
                )
                .on_hover_text(tr!("Перезапустить Rollbert", "Restart Rollbert"))
                .clicked()
            {
                match std::env::current_exe().and_then(|exe| {
                    Command::new(&stage.path)
                        .arg("--restart-update")
                        .arg(std::process::id().to_string())
                        .arg(exe)
                        .current_dir(stage.path.parent().unwrap())
                        .spawn()
                }) {
                    Ok(_) => self.restart = true,
                    Err(e) => {
                        log_error!("Installer: {e}");
                        self.state = State::DownloadFailed;
                    }
                }
            } else if !self.deferred
                && ui
                    .add_sized([later, 28.], egui::Button::new(tr!("Позже", "Later")))
                    .clicked()
            {
                self.deferred = true;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release() -> Release {
        serde_json::from_str(
            r#"{
            "tag_name":"v0.4.10","draft":false,"prerelease":false,
            "assets":[{"name":"rollbert-setup.exe","size":6,
            "digest":"sha256:d20ddd75a42c4db549cd1fa807dd9fbaaa30d2c02391587a2ea6d27d2950795d"}]
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn only_newer_stable_versions() {
        assert!(select(release(), "0.4.9").unwrap().is_some());
        for current in ["0.4.10", "0.4.11", "0.5.0", "1.0.0"] {
            assert!(select(release(), current).unwrap().is_none());
        }
        let mut draft = release();
        draft.draft = true;
        assert!(select(draft, "0.4.9").unwrap().is_none());
        let mut preview = release();
        preview.prerelease = true;
        assert!(select(preview, "0.4.9").unwrap().is_none());
    }

    #[test]
    fn reject_bad_release_paths_and_assets() {
        for tag in [
            "0.4.10",
            "v0.4",
            "v0.4.10/../x",
            "v0.4.+10",
            "v0.4.10?",
            "v0.4.10.1",
            "v0.4.4294967296",
            "v0.4.0-build.20",
        ] {
            let mut r = release();
            r.tag_name = tag.into();
            assert!(select(r, "0.4.9").is_err());
        }
        for bad in [0, MAX + 1] {
            let mut r = release();
            r.assets[0].size = bad;
            assert!(select(r, "0.4.9").is_err());
        }
        let mut r = release();
        r.assets.extend(release().assets);
        assert!(select(r, "0.4.9").is_err());
        let mut r = release();
        r.assets[0].name = "other.exe".into();
        assert!(select(r, "0.4.9").is_err());
        for digest in [
            None,
            Some("sha256:bad".into()),
            Some(format!("sha256:{}", "x".repeat(64))),
        ] {
            let mut r = release();
            r.assets[0].digest = digest;
            assert!(select(r, "0.4.9").is_err());
        }
    }

    fn finish_check(
        updates: &mut Updates,
        prepare: impl FnOnce(Package) -> Result<State, Failure> + Clone + Send + 'static,
    ) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while matches!(updates.state, State::Checking) {
            assert!(Instant::now() < deadline, "update check timed out");
            updates.poll_with(prepare.clone());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn sidebar_keeps_version_and_restart_controls_above_connection_status() {
        use crate::{
            companion,
            i18n::{self, Language},
        };
        for language in [Language::Russian, Language::English] {
            i18n::set(language);
            for mut collapsed in [false, true] {
                let ctx = egui::Context::default();
                crate::hud::install(&ctx);
                let mut updates = Updates::current();
                updates.state = State::Ready(Staged {
                    tag: "v0.4.123".into(),
                    path: PathBuf::new(),
                    _lock: File::open("Cargo.toml").unwrap(),
                });
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(820., 420.));
                let mut tab = companion::MainTab::Settings;
                let out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(rect),
                        ..Default::default()
                    },
                    |ctx| {
                        companion::sidebar(ctx, &mut tab, &mut collapsed, true, true, &mut updates);
                    },
                );
                let mut labels = std::collections::HashMap::new();
                for shape in out.shapes {
                    if let egui::Shape::Text(t) = shape.shape {
                        let bounds = t.visual_bounding_rect();
                        assert!(
                            rect.contains_rect(bounds) && shape.clip_rect.contains_rect(bounds)
                        );
                        assert!(!t.galley.elided);
                        labels.insert(t.galley.text().to_owned(), bounds);
                    }
                }
                let version = labels[&format!("v{VERSION}")];
                if collapsed {
                    assert!(version.bottom() < labels["↑"].top());
                } else {
                    let restart = labels[tr!("Перезапуск", "Restart")];
                    let later = labels[tr!("Позже", "Later")];
                    assert!(
                        restart.left() >= 10.
                            && restart.right() < later.left()
                            && later.right() <= 182.
                    );
                    assert!(version.bottom() < restart.top());
                    assert!(
                        restart.bottom() < labels[tr!("Игра подключена", "Game connected")].top()
                    );
                }
                assert!(!updates.restart);
            }
        }
        i18n::set(Language::Russian);
    }

    #[test]
    fn startup_checks_before_first_poll_and_schedules_the_next_check() {
        let (tx, rx) = mpsc::channel();
        let started = Instant::now();
        let mut updates = Updates::start_with(move || {
            tx.send(std::thread::current().id()).unwrap();
            Ok(State::Current)
        });
        assert!(matches!(updates.state, State::Checking));
        let worker = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(worker, std::thread::current().id());
        assert!(updates.next >= started + Duration::from_secs(6 * 3600));
        finish_check(&mut updates, |_| panic!("unexpected download"));
        updates.poll();
        assert!(matches!(updates.state, State::Current));
        assert!(updates.worker.is_none());
    }

    #[test]
    fn new_release_downloads_without_a_click_and_waits_for_restart() {
        let path = std::env::temp_dir().join(format!("rollbert-stage-{}.exe", std::process::id()));
        let pkg = select(release(), "0.4.9").unwrap().unwrap();
        fs::write(&path, b"MZbad!").unwrap();
        let mut updates = Updates::start_with(move || Ok(State::Available(pkg)));
        let destination = path.clone();
        finish_check(&mut updates, move |pkg| {
            stage(&pkg, destination, |_| Ok(b"MZtest".to_vec()))
        });
        assert!(matches!(updates.state, State::Downloading));
        let result = updates
            .worker
            .take()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        let State::Ready(ready) = result else {
            panic!("download not staged")
        };
        assert_eq!(ready.tag, "v0.4.10");
        assert!(fs::write(&path, b"MZbad!").is_err());
        updates.state = State::Ready(ready);
        updates.deferred = true;
        updates.next = Instant::now();
        updates.poll();
        assert!(!updates.restart && updates.worker.is_none());
        drop(updates);
        let pkg = select(release(), "0.4.9").unwrap().unwrap();
        assert!(matches!(
            stage(&pkg, path.clone(), |_| panic!("downloaded twice")),
            Ok(State::Ready(_))
        ));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn installer_is_verified_before_execution() {
        let pkg = select(release(), "0.4.9").unwrap().unwrap();
        assert!(verify(&pkg, b"MZtest").is_ok());
        assert!(verify(&pkg, b"MZtesT").is_err());
        assert!(verify(&pkg, b"MZtes").is_err());
        assert!(verify(&pkg, b"<html>").is_err());
    }
}
