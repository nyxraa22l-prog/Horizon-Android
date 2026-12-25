//! The virtual mouse picture: an image or GIF the player picked, kept in
//! `<launcher home>/mouse_cursor/` and handed to the game as a small square sprite.
use horizon_client::touch_ui::{PointerSprite, set_custom_pointer};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

const SIDE: u32 = 24;
const MAX_FRAMES: usize = 48;

pub struct CursorImage {
    dir: PathBuf,
    shown: Option<(PathBuf, SystemTime)>,
    last_scan: Instant,
}

impl CursorImage {
    pub fn load(home: &Path) -> Self {
        let dir = home.join("mouse_cursor");
        let _ = std::fs::create_dir_all(&dir);
        let mut cursor = Self {
            dir,
            shown: None,
            last_scan: Instant::now()
                .checked_sub(Duration::from_secs(5))
                .unwrap_or_else(Instant::now),
        };
        cursor.sync();
        cursor
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    /// Empties the folder before a new picture is chosen.
    pub fn clear_folder(&mut self) {
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        self.sync();
    }
    /// Picks up a newly added picture (or removal) in the folder, at most once a second.
    pub fn sync_if_due(&mut self) {
        if self.last_scan.elapsed() >= Duration::from_secs(1) {
            self.sync();
        }
    }
    fn sync(&mut self) {
        self.last_scan = Instant::now();
        let newest = std::fs::read_dir(&self.dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| {
                let modified = e.metadata().ok()?.modified().ok()?;
                Some((e.path(), modified))
            })
            .max_by_key(|(_, modified)| *modified);
        if newest == self.shown {
            return;
        }
        match &newest {
            Some((path, _)) => match decode(path) {
                Ok(sprite) => set_custom_pointer(Some(sprite)),
                Err(error) => {
                    log::warn!("Mouse picture: {error}");
                    set_custom_pointer(None);
                }
            },
            None => set_custom_pointer(None),
        }
        self.shown = newest;
    }
}

/// Shrinks a picture (or every frame of a GIF) to a `SIDE` x `SIDE` sprite.
fn decode(path: &Path) -> Result<PointerSprite, String> {
    use image::{AnimationDecoder, imageops};
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > 20 * 1024 * 1024 {
        return Err("picture is larger than 20 MB".into());
    }
    let is_gif = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let mut frames = Vec::new();
    let mut delays_ms = Vec::new();
    if is_gif {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
            .map_err(|e| e.to_string())?;
        for frame in decoder.into_frames().take(MAX_FRAMES) {
            let frame = frame.map_err(|e| e.to_string())?;
            let (numer, denom) = frame.delay().numer_denom_ms();
            delays_ms.push((numer / denom.max(1)).clamp(20, 1000));
            let small = imageops::resize(
                &frame.into_buffer(),
                SIDE,
                SIDE,
                imageops::FilterType::Triangle,
            );
            frames.push(small.into_raw());
        }
    } else {
        let picture = image::ImageReader::open(path)
            .map_err(|e| e.to_string())?
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .decode()
            .map_err(|e| e.to_string())?
            .to_rgba8();
        let small = imageops::resize(&picture, SIDE, SIDE, imageops::FilterType::Triangle);
        frames.push(small.into_raw());
        delays_ms.push(1000);
    }
    if frames.is_empty() {
        return Err("no frames".into());
    }
    Ok(PointerSprite {
        size: SIDE,
        frames,
        delays_ms,
    })
}
