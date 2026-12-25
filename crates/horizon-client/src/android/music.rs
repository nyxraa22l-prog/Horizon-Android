//! Menu music: songs the player adds, played with Android's own MediaPlayer.
//! The songs live in `<launcher home>/menu_music/`; they play one after another and stop
//! while the app is in the background.
use jni::objects::{GlobalRef, JObject, JValue};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const EXTENSIONS: [&str; 8] = ["mp3", "ogg", "wav", "m4a", "aac", "flac", "opus", "mid"];

pub struct Music {
    dir: PathBuf,
    tracks: Vec<PathBuf>,
    index: usize,
    player: Option<GlobalRef>,
    playing: bool,
    held: bool,
    last_scan: Instant,
    last_poll: Instant,
}

fn make_player(path: &Path) -> Option<GlobalRef> {
    crate::platform::with_context(|env, _activity| {
        let player = env.new_object("android/media/MediaPlayer", "()V", &[])?;
        let text = JObject::from(env.new_string(path.to_string_lossy().into_owned())?);
        env.call_method(
            &player,
            "setDataSource",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&text)],
        )?;
        env.call_method(&player, "prepare", "()V", &[])?;
        env.call_method(&player, "start", "()V", &[])?;
        env.new_global_ref(&player)
    })
}

fn call_void(player: &GlobalRef, name: &str) {
    let _ = crate::platform::with_context(|env, _activity| {
        env.call_method(player.as_obj(), name, "()V", &[])?;
        Ok(())
    });
}

fn call_bool(player: &GlobalRef, name: &str) -> Option<bool> {
    crate::platform::with_context(|env, _activity| {
        env.call_method(player.as_obj(), name, "()Z", &[])?.z()
    })
}

impl Music {
    pub fn load(home: &Path) -> Self {
        let dir = home.join("menu_music");
        let _ = std::fs::create_dir_all(&dir);
        let mut music = Self {
            dir,
            tracks: Vec::new(),
            index: 0,
            player: None,
            playing: false,
            held: false,
            last_scan: Instant::now(),
            last_poll: Instant::now(),
        };
        music.rescan();
        music
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn count(&self) -> usize {
        self.tracks.len()
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    /// The current song's name without its extension; empty when there are no songs.
    pub fn title(&self) -> String {
        self.tracks
            .get(self.index)
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned()
    }
    pub fn rescan_if_due(&mut self) {
        if self.last_scan.elapsed() > Duration::from_secs(1) {
            self.rescan();
        }
    }
    fn rescan(&mut self) {
        self.last_scan = Instant::now();
        let current = self.tracks.get(self.index).cloned();
        let mut found: Vec<PathBuf> = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    path.is_file() && EXTENSIONS.contains(&ext.as_str())
                })
                .collect(),
            Err(_) => Vec::new(),
        };
        found.sort();
        self.index = current
            .and_then(|c| found.iter().position(|p| *p == c))
            .unwrap_or(0);
        self.tracks = found;
        if self.tracks.is_empty() {
            self.stop_player();
        }
    }
    fn stop_player(&mut self) {
        if let Some(player) = self.player.take() {
            call_void(&player, "stop");
            call_void(&player, "release");
        }
        self.playing = false;
    }
    fn start(&mut self) {
        self.stop_player();
        let Some(path) = self.tracks.get(self.index).cloned() else {
            return;
        };
        self.player = make_player(&path);
        self.playing = self.player.is_some();
        self.held = false;
    }
    pub fn toggle(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        if self.playing {
            if let Some(player) = &self.player {
                call_void(player, "pause");
            }
            self.playing = false;
        } else if let Some(player) = &self.player {
            call_void(player, "start");
            self.playing = true;
            self.held = false;
        } else {
            self.start();
        }
    }
    pub fn next(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        self.index = (self.index + 1) % self.tracks.len();
        self.start();
    }
    /// Deletes the current song's file and moves on.
    pub fn delete_current(&mut self) {
        let Some(path) = self.tracks.get(self.index).cloned() else {
            return;
        };
        self.stop_player();
        let _ = std::fs::remove_file(&path);
        self.rescan();
        if self.index >= self.tracks.len() {
            self.index = 0;
        }
    }
    /// Starts the next song when the current one has finished.
    pub fn tick(&mut self) {
        if !self.playing || self.held || self.last_poll.elapsed() < Duration::from_millis(600) {
            return;
        }
        self.last_poll = Instant::now();
        let finished = match &self.player {
            Some(player) => call_bool(player, "isPlaying") == Some(false),
            None => false,
        };
        if finished {
            self.next();
        }
    }
    /// Pauses while the app is in the background and picks up again when it returns.
    pub fn background(&mut self, away: bool) {
        if away {
            if self.playing && !self.held {
                if let Some(player) = &self.player {
                    call_void(player, "pause");
                }
                self.held = true;
            }
        } else if self.held {
            self.held = false;
            if self.playing {
                if let Some(player) = &self.player {
                    call_void(player, "start");
                }
            }
        }
    }
}
