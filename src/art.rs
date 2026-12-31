//! Shared portrait loading for the companion and compact native HUD. Network, disk and JPEG work stay off the UI thread.
use crate::stats_http::{Failure, agent};
use eframe::egui::{self, ColorImage, TextureHandle, TextureId};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
const MAX_IMAGE: u64 = 512 * 1024;
const RESIDENT: usize = 128;
pub(crate) const ART_SIDE: usize = 224;

pub(crate) fn valid(id: &str) -> bool {
    (2..=80).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn persist(path: &Path, data: &[u8]) {
    if let Some(dir) = path.parent()
        && fs::create_dir_all(dir).is_ok()
    {
        let tmp = path.with_extension(format!("{}.part", std::process::id()));
        if fs::write(&tmp, data).is_ok() && fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(tmp);
        }
    }
}
// The JPEG canvas is square, but the illustration may be off-center.
fn portrait_crop(img: &image::RgbImage) -> (u32, u32, u32) {
    let padding = |vertical: bool, reverse: bool| {
        let width = (0..64)
            .take_while(|&i| {
                let k = if reverse { 255 - i } else { i };
                // Sample away from the corners. JPEG ringing can darken
                // isolated pixels several columns before the actual seam.
                (48..208)
                    .step_by(4)
                    .filter(|&j| {
                        let (x, y) = if vertical { (k, j) } else { (j, k) };
                        img.get_pixel(x, y).0.iter().all(|&v| v >= 230)
                    })
                    .count()
                    >= 36
            })
            .count() as u32;
        // Leave the antialiased seam out of the resize filter.
        if width > 0 { (width + 2).min(64) } else { 0 }
    };
    let left = padding(true, false);
    let top = padding(false, false);
    let w = 256 - left - padding(true, true);
    let h = 256 - top - padding(false, true);
    let side = w.min(h);
    (left + (w - side) / 2, top + (h - side) / 2, side)
}

fn decode(bytes: &[u8]) -> Result<ColorImage, Failure> {
    if bytes.len() as u64 > MAX_IMAGE {
        return Err("Portrait too large".into());
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(256);
    limits.max_image_height = Some(256);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode()?;
    if img.width() != 256 || img.height() != 256 {
        return Err("Unexpected portrait size".into());
    }
    let img = img.to_rgb8();
    let (x, y, side) = portrait_crop(&img);
    let rgb = image::DynamicImage::ImageRgb8(img)
        .crop_imm(x, y, side, side)
        .resize_exact(
            ART_SIDE as u32,
            ART_SIDE as u32,
            image::imageops::FilterType::Triangle,
        )
        .to_rgb8();
    Ok(ColorImage::from_rgb([ART_SIDE, ART_SIDE], rgb.as_raw()))
}
fn portrait(http: &ureq::Agent, root: Option<&Path>, id: &str) -> Result<ColorImage, Failure> {
    if !valid(id) {
        return Err("Invalid card id".into());
    }
    let file = root.map(|r| r.join(format!("card-{id}.jpg")));
    if let Some(ref p) = file
        && fs::metadata(p).is_ok_and(|m| m.len() <= MAX_IMAGE)
        && let Ok(b) = fs::read(p)
        && let Ok(img) = decode(&b)
    {
        return Ok(img);
    }
    let bytes = http
        .get(format!("https://art.hearthstonejson.com/v1/256x/{id}.jpg"))
        .call()?
        .body_mut()
        .with_config()
        .limit(MAX_IMAGE)
        .read_to_vec()?;
    let img = decode(&bytes)?;
    if let Some(p) = file {
        persist(&p, &bytes);
    }
    Ok(img)
}
struct Cached {
    texture: TextureHandle,
    seen: std::cell::Cell<u64>,
    bitmap: Arc<[u8]>,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Preview {
    // Two independently placed panels packed vertically into one cached texture.
    pub(crate) pixels: Vec<u8>,
    pub(crate) card_h: i32,
    pub(crate) effect_h: i32,
}
struct LastPreview {
    language: crate::i18n::Language,
    card: crate::hero_stats::CardFace,
    portrait: Option<Arc<[u8]>>,
    preview: Arc<Preview>,
    texture: Option<TextureHandle>,
}
pub(crate) struct Art {
    pub russian: bool,
    preview: RefCell<Option<LastPreview>>,
    pub(crate) catalogue: Option<Arc<crate::hero_stats::Aliases>>,
    jobs: SyncSender<String>,
    inbox: Receiver<(String, Option<ColorImage>)>,
    pending: RefCell<HashSet<String>>,
    failed: HashMap<String, Instant>,
    textures: HashMap<String, Cached>,
    tick: u64,
}
impl Art {
    pub(crate) fn new(root: Option<PathBuf>) -> Self {
        let (jobs, requests) = mpsc::sync_channel::<String>(32);
        let requests = Arc::new(Mutex::new(requests));
        let (sender, inbox) = mpsc::sync_channel(16);
        for n in 0..3 {
            let (requests, sender, root) = (requests.clone(), sender.clone(), root.clone());
            let _ = thread::Builder::new()
                .name(format!("portraits-{n}"))
                .spawn(move || {
                    let http = agent();
                    loop {
                        let job = {
                            let Ok(rx) = requests.lock() else { break };
                            rx.recv()
                        };
                        let Ok(job) = job else { break };
                        let img = portrait(&http, root.as_deref(), &job).ok();
                        let ready = (job, img);
                        if sender.send(ready).is_err() {
                            break;
                        }
                    }
                });
        }
        Self {
            russian: false,
            catalogue: None,
            preview: RefCell::default(),
            jobs,
            inbox,
            pending: RefCell::default(),
            failed: HashMap::new(),
            textures: HashMap::new(),
            tick: 0,
        }
    }
    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        self.tick += 1;
        for (id, img) in self.inbox.try_iter().take(8) {
            self.pending.get_mut().remove(&id);
            if let Some(img) = img {
                if self.textures.len() >= RESIDENT
                    && let Some(key) = self
                        .textures
                        .iter()
                        .min_by_key(|(_, cached)| cached.seen.get())
                        .map(|(k, _)| k.clone())
                {
                    self.textures.remove(&key);
                }
                // A top-down 32 bpp DIB can be reused by every native widget.
                let bitmap = img
                    .pixels
                    .iter()
                    .flat_map(|p| [p.b(), p.g(), p.r(), 0])
                    .collect::<Vec<u8>>()
                    .into();
                let handle =
                    ctx.load_texture(format!("card-{id}"), img, egui::TextureOptions::LINEAR);
                self.textures.insert(
                    id,
                    Cached {
                        texture: handle,
                        seen: self.tick.into(),
                        bitmap,
                    },
                );
            } else {
                self.failed.insert(id, Instant::now());
            }
        }
        self.failed
            .retain(|_, t| t.elapsed() < Duration::from_secs(300));
    }
    pub(crate) fn face(&self, id: Option<&str>) -> Option<&crate::hero_stats::CardFace> {
        self.catalogue.as_ref()?.faces.get(id?)
    }
    pub(crate) fn display(&self, id: Option<&str>) -> Option<&crate::hero_stats::CardFace> {
        if self.russian
            && let Some(ru) = self.catalogue.as_ref()?.ru.get(id?)
        {
            return Some(ru);
        }
        self.face(id)
    }
    pub(crate) fn preview(&self, id: Option<&str>) -> Option<Arc<Preview>> {
        let card = self.display(id)?;
        let portrait = self.bitmap(id?);
        let mut cache = self.preview.borrow_mut();
        if let Some(last) = cache.as_ref()
            && last.language == crate::i18n::current()
            && &last.card == card
            && last.portrait == portrait
        {
            return Some(last.preview.clone());
        }
        let preview = Arc::new(crate::native_markers::render_face(card, portrait.as_deref()).ok()?);
        *cache = Some(LastPreview {
            language: crate::i18n::current(),
            card: card.clone(),
            portrait,
            preview: preview.clone(),
            texture: None,
        });
        Some(preview)
    }
    pub(crate) fn preview_texture(
        &self,
        ctx: &egui::Context,
        id: Option<&str>,
    ) -> Option<(TextureId, Arc<Preview>)> {
        let raster = self.preview(id)?;
        let mut cache = self.preview.borrow_mut();
        let last = cache.as_mut()?;
        let texture = last.texture.get_or_insert_with(|| {
            let size = [
                crate::native_markers::FACE_W as usize,
                (raster.card_h + raster.effect_h) as usize,
            ];
            let mut image = ColorImage::new(size, egui::Color32::BLACK);
            for (out, p) in image
                .pixels
                .iter_mut()
                .zip(raster.pixels.as_chunks::<4>().0)
            {
                *out = egui::Color32::from_rgba_premultiplied(p[2], p[1], p[0], p[3]);
            }
            ctx.load_texture("build-preview", image, egui::TextureOptions::LINEAR)
        });
        Some((texture.id(), raster))
    }
    pub(crate) fn texture(&self, id: &str) -> Option<TextureId> {
        self.get(id).map(|cached| cached.texture.id())
    }
    pub(crate) fn bitmap(&self, id: &str) -> Option<Arc<[u8]>> {
        self.get(id).map(|cached| cached.bitmap.clone())
    }
    fn get(&self, id: &str) -> Option<&Cached> {
        if let Some(cached) = self.textures.get(id) {
            cached.seen.set(self.tick);
            return Some(cached);
        }
        let mut pending = self.pending.borrow_mut();
        if valid(id)
            && !self.failed.contains_key(id)
            && !pending.contains(id)
            && self.jobs.try_send(id.into()).is_ok()
        {
            pending.insert(id.into());
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_card_ids_before_accessing_disk_or_network() {
        assert!(valid("BG35_883"));
        for id in ["../Card", "C:abc", "x/yy", "a?#", ""] {
            assert!(!valid(id));
        }
    }
    #[test]
    fn asymmetric_padding_centers_the_illustration_on_both_axes() {
        // A narrow left margin and a much wider right one, as on BG25_354.
        let image = image::RgbImage::from_fn(256, 256, |x, y| {
            if (4..222).contains(&x) {
                image::Rgb([40, 60, 80])
            } else if y == 112 {
                image::Rgb([220; 3])
            } else if y % 16 == 0 {
                image::Rgb([235, 250, 255])
            } else {
                image::Rgb([255; 3])
            }
        });
        assert_eq!(portrait_crop(&image), (6, 21, 214));
        assert_eq!(
            portrait_crop(&image::imageops::rotate90(&image)),
            (21, 6, 214)
        );
        assert_eq!(
            portrait_crop(&image::imageops::flip_horizontal(&image)),
            (36, 21, 214)
        );
    }

    #[test]
    fn narrow_padding_is_removed_without_zooming_unpadded_art() {
        let mut image = image::RgbImage::from_pixel(256, 256, image::Rgb([45; 3]));
        assert_eq!(portrait_crop(&image), (0, 0, 256));
        for x in 0..256 {
            for y in 0..3 {
                image.put_pixel(x, y, image::Rgb([255; 3]));
            }
        }
        assert_eq!(portrait_crop(&image), (2, 5, 251));
    }

    #[test]
    fn portraits_trim_white_side_padding() {
        let image = image::RgbImage::from_fn(256, 256, |x, _| {
            image::Rgb([if (32..224).contains(&x) { 50u8 } else { 255 }; 3])
        });
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode_image(&image)
            .unwrap();
        let art = decode(&bytes).unwrap();
        assert!(art.pixels.iter().all(|p| p.r() < 100));
        bytes.clear();
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode_image(&image::imageops::rotate90(&image))
            .unwrap();
        assert!(decode(&bytes).unwrap().pixels.iter().all(|p| p.r() < 100));
    }
    #[test]
    fn decodes_only_bounded_square_jpegs() {
        let mut b = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut b)
            .encode(
                &vec![75; 256 * 256 * 3],
                256,
                256,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        assert_eq!(decode(&b).unwrap().size, [ART_SIDE, ART_SIDE]);
        let root = std::env::temp_dir().join(format!("bg-cache-{}", std::process::id()));
        let file = root.join("card-BG_TEST.jpg");
        persist(&file, &b);
        assert_eq!(fs::read(&file).unwrap(), b);
        assert_eq!(
            portrait(&agent(), Some(&root), "BG_TEST").unwrap().size,
            [ART_SIDE, ART_SIDE]
        );
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
        assert!(decode(b"html").is_err());
        assert!(decode(&b[..30]).is_err());
    }
}
