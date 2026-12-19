//! Thin native view over the shared account and wardrobe APIs.
use super::{
    login::Login,
    pages::{Action, button},
};
use crate::{
    account::{Accounts, Provider},
    skins::{
        self, Model, cloud,
        library::{Kind, Library},
        preview,
    },
};
use horizon_client::{
    hud::rgba,
    skin_head::{self, HeadSkin},
    ui_theme::{Face, Ui},
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

pub(super) enum CloudAction {
    Upload,
    Cape(usize),
}
const FRONT_YAW: f32 = 335.0;
const FRONT_PITCH: f32 = -8.0;

pub(super) struct Wardrobe {
    pub root: PathBuf,
    default_skin: PathBuf,
    library: Library,
    key: String,
    provider: Option<Provider>,
    pub capes: bool,
    pub camera: preview::Camera,
    cache: cloud::Cache,
    pub view: [f32; 3],
    worker: Option<mpsc::Receiver<(String, Result<(cloud::Cache, bool), String>)>>,
    bitmap: Vec<([f32; 4], u32)>,
    assets: Option<(image::RgbaImage, Option<image::RgbaImage>, Model)>,
    pose: preview::Pose,
    walk_yaw: Option<f32>,
    walk_start: Option<std::time::Instant>,
    walk_t: f32,
    born: std::time::Instant,
    last_tick: std::time::Instant,
    last_touch: std::time::Instant,
    last_move: std::time::Instant,
    last_render: std::time::Instant,
    yaw_vel: f32,
    action: Option<(u32, f32)>,
    next_action: f32,
    rect: [f32; 4],
    fingers: std::collections::BTreeMap<u64, [f32; 2]>,
    note: String,
    damaged: bool,
    /// The account whose appearance is shown, used to key the head cache.
    name: String,
    /// Decoded head of the selected appearance, drawn by the launcher header.
    head: Option<HeadSkin>,
    pub tab_changed_at: Option<std::time::Instant>,
    pub selection_changed_at: Option<std::time::Instant>,
}
impl Wardrobe {
    pub fn new(home: &Path) -> Self {
        let root = home.join("wardrobe");
        let loaded = Library::load(&root);
        let damaged = loaded.is_err();
        let note = loaded.as_ref().err().cloned().unwrap_or_default();
        let mut value = Self {
            root,
            default_skin: home
                .join(".local/horizon-client")
                .join(horizon_core::VANILLA_VERSION)
                .join("assets/minecraft/textures/entity/player/wide/steve.png"),
            library: loaded.unwrap_or_default(),
            key: String::new(),
            provider: None,
            capes: false,
            camera: Default::default(),
            cache: Default::default(),
            worker: None,
            bitmap: vec![],
            assets: None,
            pose: Default::default(),
            walk_yaw: None,
            walk_start: None,
            walk_t: 0.0,
            born: std::time::Instant::now(),
            last_tick: std::time::Instant::now(),
            last_touch: std::time::Instant::now(),
            last_move: std::time::Instant::now(),
            last_render: std::time::Instant::now(),
            yaw_vel: 0.0,
            action: None,
            next_action: 6.0,
            rect: [0.0; 4],
            view: [0.0; 3],
            fingers: Default::default(),
            note,
            damaged,
            name: String::new(),
            head: None,
            tab_changed_at: None,
            selection_changed_at: None,
        };
        value.preview();
        value
    }
    pub fn open(&mut self, offline: &str, client_id: &str) {
        let account = Accounts::load().selected().cloned();
        let name = account
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| offline.to_owned());
        let key = account
            .as_ref()
            .map(|a| a.key())
            .unwrap_or_else(|| format!("offline:{}", offline.to_ascii_lowercase()));
        if self.key != key {
            // A previous provider's in-flight result must not delay this profile's cloud load.
            self.worker = None;
            self.fingers.clear();
            self.key = key.clone();
            self.provider = account.map(|a| a.provider);
            self.cache = Default::default();
            // The last head is on disk: show it on the first frame, then let
            // the local selection or cloud sync replace it.
            self.head = self.read_head(&key);
        }
        self.name = name;
        if let Some(head) = self.head {
            skin_head::remember(&self.name, head);
        }
        self.reload();
        if self.provider.is_some() && self.worker.is_none() {
            self.cloud(client_id, None);
        }
        self.preview();
    }
    pub fn reload(&mut self) {
        match Library::load(&self.root) {
            Ok(value) => {
                self.library = value;
                self.damaged = false;
                self.preview();
            }
            Err(error) => {
                self.damaged = true;
                self.note = error;
            }
        }
    }
    pub fn poll(&mut self) {
        if let Some((key, result)) = self.worker.as_ref().and_then(|r| r.try_recv().ok()) {
            self.worker = None;
            if key != self.key {
                return;
            }
            match result {
                Ok((cache, activated_cape)) => {
                    let selection = self.library.selections.entry(self.key.clone()).or_default();
                    if selection.skin.is_none() && !selection.model_manual {
                        selection.model = if cache.slim {
                            Model::Slim
                        } else {
                            Model::Classic
                        };
                    }
                    if activated_cape {
                        selection.cape = None;
                        selection.hide_cape = false;
                        if let Err(error) = self.library.save(&self.root) {
                            self.note = error;
                            self.preview();
                            return;
                        }
                    }
                    self.cache = cache;
                    self.note =
                        "Cloud profile synchronized. Local overrides are kept separate.".into();
                    self.preview();
                }
                Err(error) => self.note = error,
            }
        }
    }
    fn kind(&self) -> Kind {
        if self.capes { Kind::Cape } else { Kind::Skin }
    }
    fn save(&mut self) {
        if let Err(error) = self.library.save(&self.root) {
            self.note = error;
        }
        self.preview();
    }
    pub fn select(&mut self, index: usize) {
        if self.damaged || crate::documents::busy() {
            return;
        }
        if let Some(entry) = self.library.entries.get(index).cloned() {
            self.note = match self
                .library
                .select(&self.root, &self.key, &entry.id, entry.kind)
            {
                Ok(()) => "Applied locally. The account's cloud profile is unchanged.".into(),
                Err(error) => error,
            };
            self.selection_changed_at = Some(std::time::Instant::now());
            self.preview();
        }
    }
    pub fn import(&mut self) {
        if self.damaged {
            return;
        }
        self.note = match crate::documents::begin_appearance(self.root.clone(), self.kind()) {
            Ok(()) => "Choose a PNG image in Android Files.".into(),
            Err(error) => error,
        };
    }
    pub fn use_cloud(&mut self) {
        if self.damaged || crate::documents::busy() {
            return;
        }
        let selection = self.library.selections.entry(self.key.clone()).or_default();
        if self.capes {
            selection.cape = None;
            selection.hide_cape = false;
        } else {
            selection.skin = None;
        }
        self.note = if self.provider.is_some() {
            "Using the account's cloud appearance. No cloud changes were made."
        } else {
            "Local override cleared. Using the default appearance."
        }
        .into();
        self.save();
    }
    /// Picks the arm model by hand ("Steve" classic or "Alex" slim).
    pub fn set_model(&mut self, slim: bool) {
        if self.damaged || crate::documents::busy() {
            self.note = "Tunggu sebentar, masih sibuk.".into();
            return;
        }
        let selection = self.library.selections.entry(self.key.clone()).or_default();
        selection.model = if slim { Model::Slim } else { Model::Classic };
        selection.model_manual = true;
        self.selection_changed_at = Some(std::time::Instant::now());
        self.save();
    }
    pub fn model(&mut self) {
        let slim = self
            .library
            .selections
            .get(&self.key)
            .is_some_and(|s| s.model == Model::Classic);
        self.set_model(slim);
    }
    pub fn hide_cape(&mut self) {
        if self.damaged || crate::documents::busy() {
            return;
        }
        let selection = self.library.selections.entry(self.key.clone()).or_default();
        selection.hide_cape = !selection.hide_cape;
        self.save();
    }
    pub fn cloud(&mut self, client_id: &str, action: Option<CloudAction>) {
        if self.worker.is_some() {
            return;
        }
        let Some(provider) = self.provider else {
            self.note = "Offline appearance is local to this installation.".into();
            return;
        };
        if provider == Provider::Ely && action.is_some() {
            self.note =
                "Ely.by cloud skins are managed at ely.by. Custom capes can be applied locally."
                    .into();
            if let Err(error) = crate::platform::open_login_url("https://ely.by/skins") {
                self.note = error;
            }
            return;
        }
        let key = self.key.clone();
        let root = self.root.clone();
        let id = client_id.to_owned();
        let selection = self
            .library
            .selections
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let cape = match &action {
            Some(CloudAction::Cape(index)) => {
                self.cache.snapshot.capes.get(*index).map(|c| c.id.clone())
            }
            _ => None,
        };
        if matches!(action, Some(CloudAction::Upload)) && selection.skin.is_none() {
            self.note = "Select a local skin before uploading to your Microsoft profile.".into();
            return;
        }
        if matches!(action, Some(CloudAction::Cape(_))) && cape.is_none() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.worker = Some(receiver);
        self.note = "Contacting account service...".into();
        std::thread::spawn(move || {
            let result = (|| {
                let (account, secrets) = Login::session(&id)?
                    .ok_or("Sign in before synchronizing your cloud appearance.")?;
                if account.key() != key {
                    return Err("The selected account changed. Open the gallery again.".into());
                }
                match action {
                    Some(CloudAction::Upload) => {
                        let path = Library::image(
                            &root,
                            selection.skin.as_deref().ok_or("Select a skin first.")?,
                        )?;
                        cloud::upload_skin(
                            &account,
                            &secrets,
                            &skins::read_file(&path)?,
                            selection.model,
                        )?;
                    }
                    Some(CloudAction::Cape(_)) => {
                        cloud::activate_cape(&account, &secrets, cape.as_deref())?
                    }
                    None => {}
                }
                cloud::fetch(&account, &secrets, &root)
                    .map(|cache| (cache, matches!(action, Some(CloudAction::Cape(_)))))
            })();
            let _ = sender.send((key, result));
        });
    }
    pub fn prepare_game(&mut self, offline: &str, game: &Path) -> Result<(), String> {
        let key = Accounts::load()
            .selected()
            .map(|a| a.key())
            .unwrap_or_else(|| format!("offline:{}", offline.to_ascii_lowercase()));
        let cloud = if key == self.key {
            self.cache
                .skin
                .as_deref()
                .map(|p| (p, self.cache.slim, self.cache.cape.as_deref()))
        } else {
            None
        };
        Library::load(&self.root)?.prepare_game(&self.root, &key, game, cloud)
    }
    fn head_path(&self, key: &str) -> PathBuf {
        let safe: String = key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(96)
            .collect();
        self.root.join("heads").join(format!("{safe}.json"))
    }

    fn read_head(&self, key: &str) -> Option<HeadSkin> {
        let bytes = std::fs::read(self.head_path(key)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Keep the header head in memory and on disk, so the next launch paints
    /// the real face on its first frame without opening Skins first.
    fn set_head(&mut self, head: Option<HeadSkin>) {
        if self.head == head {
            return;
        }
        self.head = head;
        let Some(head) = head else {
            return;
        };
        if !self.name.is_empty() {
            skin_head::remember(&self.name, head);
        }
        if self.key.is_empty() {
            return;
        }
        let path = self.head_path(&self.key);
        if let Some(dir) = path.parent()
            && std::fs::create_dir_all(dir).is_err()
        {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(&head) {
            let _ = std::fs::write(path, bytes);
        }
    }

    pub fn preview(&mut self) {
        let selection = self
            .library
            .selections
            .get(&self.key)
            .cloned()
            .unwrap_or_default();
        let root = self.root.clone();
        let path =
            |id: &Option<String>| id.as_deref().and_then(|id| Library::image(&root, id).ok());
        let chosen = path(&selection.skin)
            .or_else(|| self.cache.skin.clone())
            .and_then(|p| skins::read_file(&p).ok())
            .and_then(|b| skins::read_skin(&b).ok());
        let skin = chosen
            .clone()
            .or_else(|| {
                let bytes = skins::read_file(&self.default_skin).ok()?;
                skins::read_skin(&bytes).ok()
            })
            .unwrap_or_else(preview::mannequin);
        // A real selection owns the head; with none, keep the cached cloud
        // head until the cloud fetch answers, rather than flashing Steve.
        if let Some(image) = &chosen {
            self.set_head(skin_head::from_rgba(
                image.width(),
                image.height(),
                image.as_raw(),
            ));
        } else if self.head.is_none() {
            self.set_head(skin_head::from_rgba(
                skin.width(),
                skin.height(),
                skin.as_raw(),
            ));
        }
        let cape = if selection.hide_cape {
            None
        } else {
            path(&selection.cape)
                .or_else(|| self.cache.cape.clone())
                .and_then(|p| skins::read_file(&p).ok())
                .and_then(|b| skins::read_cape(&b).ok())
        };
        let model = selection.model;
        self.assets = Some((skin, cape, model));
        self.rerender();
    }
    fn rerender(&mut self) {
        let mut cam = self.camera;
        if let Some(yaw) = self.walk_yaw {
            cam.yaw = yaw;
        }
        let image = {
            let Some((skin, cape, model)) = self.assets.as_ref() else {
                return;
            };
            preview::render_posed(skin, cape.as_ref(), model.clone(), cam, [160, 200], self.pose)
        };
        self.bitmap.clear();
        for y in 0..image.height() {
            let mut x = 0;
            while x < image.width() {
                let color = image.get_pixel(x, y).0;
                let start = x;
                x += 1;
                while x < image.width() && image.get_pixel(x, y).0 == color {
                    x += 1;
                }
                if color[3] > 0 {
                    self.bitmap.push((
                        [start as f32, y as f32, (x - start) as f32, 1.0],
                        rgba(color[0], color[1], color[2], color[3]),
                    ));
                }
            }
        }
    }
    pub fn note(&self) -> &str {
        &self.note
    }
    /// 1.0 while the character is still off-screen, 0.0 once it has walked in.
    pub fn walk_offset(&self) -> f32 {
        1.0 - Self::walk_pos(self.walk_t)
    }
    /// How far along the path the character is: fast at first, easing to a stop.
    fn walk_pos(p: f32) -> f32 {
        let p = p.clamp(0.0, 1.0);
        1.0 - (1.0 - p) * (1.0 - p)
    }
    /// Advances walk-in, idle and random actions; re-rasterises only when something moved.
    pub fn tick(&mut self, home: bool) {
        use horizon_client::ui_theme::motion;
        if motion::reduced_motion() {
            if self.walk_t < 1.0 || self.pose != preview::Pose::default() || self.walk_yaw.is_some()
            {
                self.walk_t = 1.0;
                self.walk_yaw = None;
                self.pose = preview::Pose::default();
                self.rerender();
            }
            return;
        }
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.1);
        self.last_tick = now;
        let touching = !self.fingers.is_empty();
        let ease = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        // Spin with inertia, then swing back to face the front after a short rest.
        let mut cam_changed = false;
        if !touching && !self.capes {
            if self.yaw_vel.abs() > 4.0 {
                self.camera.rotate(self.yaw_vel * dt, 0.0);
                self.yaw_vel *= (-3.0 * dt).exp();
                cam_changed = true;
            } else {
                self.yaw_vel = 0.0;
                if now.duration_since(self.last_touch).as_secs_f32() > 2.0 {
                    let k = 1.0 - (-5.0 * dt).exp();
                    let d = (FRONT_YAW - self.camera.yaw + 540.0).rem_euclid(360.0) - 180.0;
                    let dp = FRONT_PITCH - self.camera.pitch;
                    if d.abs() > 0.3 || dp.abs() > 0.3 {
                        self.camera.rotate(d * k, dp * k);
                        cam_changed = true;
                    }
                }
            }
        }
        let front_off = ((FRONT_YAW - self.camera.yaw + 540.0).rem_euclid(360.0) - 180.0).abs();
        if home && self.walk_start.is_none() && self.walk_t < 1.0 {
            self.walk_start = Some(now);
        }
        let t = now.duration_since(self.born).as_secs_f32();
        let mut pose = preview::Pose::default();
        let mut yaw = None;
        let walking = if self.walk_t < 1.0 { self.walk_start } else { None };
        if let Some(start) = walking {
            let p = (now.duration_since(start).as_secs_f32() / 3.0).clamp(0.0, 1.0);
            self.walk_t = p;
            // The feet follow the distance covered, so they never slide over the floor.
            let pos = Self::walk_pos(p);
            let phase = pos * 3.2 * std::f32::consts::TAU;
            let speed = (1.0 - p).clamp(0.0, 1.0);
            let amp = (0.4 + 0.6 * speed) * ease(p * 10.0) * ease((1.0 - p) / 0.16);
            let (sn, cs) = phase.sin_cos();
            let s = sn * amp;
            pose.leg_r = 32.0 * s;
            pose.leg_l = -32.0 * s;
            pose.arm_r = -34.0 * s;
            pose.arm_l = 34.0 * s;
            pose.knee_r = 42.0 * cs.max(0.0) * amp;
            pose.knee_l = 42.0 * (-cs).max(0.0) * amp;
            pose.elbow_r = (14.0 + 20.0 * (-cs).max(0.0)) * amp;
            pose.elbow_l = (14.0 + 20.0 * cs.max(0.0)) * amp;
            pose.lift_r = 4.0 * amp;
            pose.lift_l = 4.0 * amp;
            pose.bob = -0.7 * sn.abs() * amp;
            pose.body_yaw = 6.0 * s;
            pose.lean = 5.0 * speed * ease(p * 6.0);
            pose.head_yaw = -5.0 * s;
            pose.head_pitch = 2.0 * cs * amp;
            // Side view while walking in, then a smooth turn to face the front at the end.
            yaw = Some(-85.0 + 60.0 * ease((p - 0.55) / 0.45));
        } else {
            let breath = (t * 1.7).sin();
            let sway = (t * 1.3).sin();
            pose.bob = 0.18 * breath;
            pose.lift_r = 3.0 + 1.5 * breath;
            pose.lift_l = 3.0 + 1.5 * breath;
            pose.arm_r = 2.5 * sway;
            pose.arm_l = -2.5 * sway;
            pose.elbow_r = 7.0 + 2.0 * breath;
            pose.elbow_l = 7.0 + 2.0 * breath;
            pose.body_yaw = 3.0 * (t * 0.5).sin();
            pose.head_yaw = 12.0 * (t * 0.7).sin() - pose.body_yaw * 0.5;
            pose.head_pitch = 3.0 * (t * 0.9).sin();
            // Random action every 8-14 s, only while the character faces the front.
            if self.action.is_none() && t >= self.next_action && !touching && front_off < 20.0 {
                self.action = Some((((t * 1000.0) as u32) % 3, t));
            }
            if let Some((kind, start)) = self.action {
                let dur = 2.6_f32;
                let u = t - start;
                if touching || front_off > 35.0 || u >= dur {
                    self.action = None;
                    self.next_action = t + 8.0 + (t * 37.0) % 6.0;
                } else {
                    let e = ease(u / 0.4) * ease((dur - u) / 0.4);
                    match kind {
                        0 => {
                            pose.lift_r += 150.0 * e + 14.0 * (t * 9.0).sin() * e;
                            pose.head_yaw -= 8.0 * e;
                        }
                        1 => {
                            pose.lift_r += 170.0 * e;
                            pose.lift_l += 170.0 * e;
                            pose.head_pitch -= 12.0 * e;
                            pose.bob += 0.7 * e;
                        }
                        _ => {
                            pose.head_yaw += 65.0 * e;
                            pose.body_yaw += 22.0 * e;
                        }
                    }
                }
            }
        }
        let old = &self.pose;
        let diff = [
            pose.head_yaw - old.head_yaw,
            pose.head_pitch - old.head_pitch,
            pose.body_yaw - old.body_yaw,
            pose.lean - old.lean,
            (pose.bob - old.bob) * 5.0,
            pose.arm_r - old.arm_r,
            pose.arm_l - old.arm_l,
            pose.lift_r - old.lift_r,
            pose.lift_l - old.lift_l,
            pose.leg_r - old.leg_r,
            pose.leg_l - old.leg_l,
            pose.elbow_r - old.elbow_r,
            pose.elbow_l - old.elbow_l,
            pose.knee_r - old.knee_r,
            pose.knee_l - old.knee_l,
        ]
        .iter()
        .fold(0.0_f32, |m, v| m.max(v.abs()));
        let yaw_moved = match (yaw, self.walk_yaw) {
            (Some(a), Some(b)) => (a - b).abs() > 0.3,
            (None, None) => false,
            _ => true,
        };
        if (diff > 0.4 || yaw_moved || cam_changed)
            && now.duration_since(self.last_render).as_millis() >= 14
        {
            self.pose = pose;
            self.walk_yaw = yaw;
            self.last_render = now;
            self.rerender();
        }
    }
    /// Draws the current skin (already rasterised for the preview) inside `[x, y, w, h]`.
    pub fn draw_character(&self, ui: &mut Ui, x: f32, y: f32, w: f32, h: f32) {
        let scale = (w / 160.0).min(h / 200.0);
        let ox = x + (w - 160.0 * scale) * 0.5;
        let oy = y + (h - 200.0 * scale) * 0.5;
        for ([bx, by, bw, bh], col) in &self.bitmap {
            ui.rounded(
                ox + bx * scale,
                oy + by * scale,
                bw * scale,
                bh * scale,
                0.0,
                *col,
            );
        }
    }
    pub fn is_animating(&self) -> bool {
        let now = std::time::Instant::now();
        self.worker.is_some()
            || crate::documents::busy()
            || self
                .tab_changed_at
                .is_some_and(|t| now.duration_since(t).as_secs_f32() < 0.22)
            || self
                .selection_changed_at
                .is_some_and(|t| now.duration_since(t).as_secs_f32() < 0.22)
    }

    pub fn set_tab(&mut self, capes: bool) {
        if self.capes != capes {
            self.capes = capes;
            self.tab_changed_at = Some(std::time::Instant::now());
            // Orient camera to showcase the back when switching to Capes, or front when switching to Skins
            if capes && (self.camera.yaw < 70.0 || self.camera.yaw > 290.0) {
                self.camera.yaw = 155.0;
                self.camera.pitch = -6.0;
            } else if !capes && (self.camera.yaw >= 90.0 && self.camera.yaw <= 270.0) {
                self.camera.yaw = 335.0;
                self.camera.pitch = -8.0;
            }
            self.preview();
        }
    }

    /// Where the Home screen shows the character, so a finger there can turn it
    /// (all zeros when it is not shown).
    pub fn set_rect(&mut self, rect: [f32; 4]) {
        self.rect = rect;
    }

    pub fn gesture(&mut self, touch: &winit::event::Touch, density: f32) -> bool {
        use winit::event::TouchPhase;
        let point = [
            touch.location.x as f32 / density,
            touch.location.y as f32 / density,
        ];
        if touch.phase == TouchPhase::Started {
            let [x, y, w, h] = self.rect;
            if point[0] >= x && point[0] < x + w && point[1] >= y && point[1] < y + h {
                self.fingers.insert(touch.id, point);
                self.last_touch = std::time::Instant::now();
                self.last_move = self.last_touch;
                self.yaw_vel = 0.0;
                return true;
            }
            return false;
        }
        let Some(old) = self.fingers.get(&touch.id).copied() else {
            return false;
        };
        if matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.fingers.remove(&touch.id);
            let now = std::time::Instant::now();
            if now.duration_since(self.last_move).as_millis() > 90 {
                self.yaw_vel = 0.0;
            }
            self.last_touch = now;
            return true;
        }
        if let Some(other) = self
            .fingers
            .iter()
            .find_map(|(id, p)| (*id != touch.id).then_some(*p))
        {
            let distance =
                |p: [f32; 2]| ((p[0] - other[0]).powi(2) + (p[1] - other[1]).powi(2)).sqrt();
            let before = distance(old);
            if before > 1.0 {
                self.camera.zoom(distance(point) / before);
            }
        } else {
            // Horizontal & vertical drag matches user finger direction in both front and back views
            let before = self.camera.yaw;
            self.camera.drag(point[0] - old[0], point[1] - old[1]);
            let now = std::time::Instant::now();
            let moved = (self.camera.yaw - before + 540.0).rem_euclid(360.0) - 180.0;
            let dt = now.duration_since(self.last_move).as_secs_f32().max(0.008);
            self.yaw_vel = (0.5 * self.yaw_vel + 0.5 * moved / dt).clamp(-900.0, 900.0);
            self.last_move = now;
            self.last_touch = now;
        }
        self.fingers.insert(touch.id, point);
        self.rerender();
        true
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        targets: &mut Vec<([f32; 4], Action)>,
        scroll: f32,
        x: f32,
        w: f32,
        top: f32,
    ) {
        use horizon_client::ui_theme::{Icon, active_theme, motion};
        let theme = active_theme();
        self.tick(false);
        let now = std::time::Instant::now();
        let tab_t =
            motion::spring_expressive_default(motion::progress(self.tab_changed_at, now, 0.24));
        let sel_t =
            motion::spring_expressive_spatial(motion::progress(self.selection_changed_at, now, 0.26));
        let slide_y = (1.0 - tab_t) * 8.0;
        let h = ui.h;
        let bottom = h - 2.0;

        let skin_count = self
            .library
            .entries
            .iter()
            .filter(|e| e.kind == Kind::Skin)
            .count();
        let cape_count = self
            .library
            .entries
            .iter()
            .filter(|e| e.kind == Kind::Cape)
            .count()
            + if self.provider.is_some() {
                self.cache.snapshot.capes.len()
            } else {
                0
            };
        let selection = self
            .library
            .selections
            .get(&self.key)
            .cloned()
            .unwrap_or_default();
        let selected_id = if self.capes {
            selection.cape.clone()
        } else {
            selection.skin.clone()
        };
        let model = selection.model;

        // Left: character stage with rotate / model buttons.
        let pw = 232.0_f32.min(w * 0.34);
        let ph = (bottom - top).max(150.0);
        self.rect = [x, top, pw, ph];
        ui.rounded(x, top, pw, ph, 18.0, theme.surface);
        ui.stroke_rounded(x, top, pw, ph, 18.0, 1.0, theme.border);
        let ctrl_y = top + ph - 36.0;
        let avail_h = (ph - 48.0).max(100.0);
        let scale = ((pw - 16.0) / 160.0).min(avail_h / 200.0) * (0.97 + 0.03 * sel_t);
        let ox = x + (pw - 160.0 * scale) * 0.5;
        let oy = top + 6.0 + (avail_h - 200.0 * scale) * 0.5;
        for ([bx, by, bw, bh], col) in &self.bitmap {
            ui.rounded(
                ox + bx * scale,
                oy + by * scale,
                bw * scale,
                bh * scale,
                0.0,
                *col,
            );
        }
        button(
            ui,
            targets,
            [x + 8.0, ctrl_y, 30.0, 28.0],
            "<",
            Action::WardrobeRotate(-1),
            false,
        );
        button(
            ui,
            targets,
            [x + pw - 38.0, ctrl_y, 30.0, 28.0],
            ">",
            Action::WardrobeRotate(1),
            false,
        );
        let mid = [x + 46.0, ctrl_y, (pw - 92.0).max(40.0), 28.0];
        if self.capes {
            button(
                ui,
                targets,
                mid,
                if selection.hide_cape {
                    "Cape: Hidden"
                } else {
                    "Cape: Shown"
                },
                Action::WardrobeHideCape,
                !selection.hide_cape,
            );
        } else {
            let half = mid[2] / 2.0;
            button(
                ui,
                targets,
                [mid[0], mid[1], half - 2.0, mid[3]],
                "Steve",
                Action::WardrobeModelSet(false),
                model == Model::Classic,
            );
            button(
                ui,
                targets,
                [mid[0] + half + 2.0, mid[1], half - 2.0, mid[3]],
                "Alex",
                Action::WardrobeModelSet(true),
                model == Model::Slim,
            );
        }

        // Right: tabs + actions row, then the grid of skins / capes.
        let rx = x + pw + 12.0;
        let rw = (w - pw - 12.0).max(120.0);
        let ty = top + slide_y;
        ui.rounded(rx, ty, 150.0, 30.0, 15.0, theme.surface);
        ui.stroke_rounded(rx, ty, 150.0, 30.0, 15.0, 1.0, theme.border);
        for (i, (lbl, is_cape, active)) in [
            (format!("Skin {skin_count}"), false, !self.capes),
            (format!("Cape {cape_count}"), true, self.capes),
        ]
        .into_iter()
        .enumerate()
        {
            let tr = [rx + 3.0 + i as f32 * 72.0, ty + 3.0, 72.0, 24.0];
            if active {
                ui.rounded(tr[0], tr[1], tr[2], tr[3], 12.0, theme.accent);
                ui.centered_fit(Face::SemiBold, 11.0, tr, theme.on_accent, &lbl);
            } else {
                ui.centered_fit(Face::Medium, 11.0, tr, theme.text_muted, &lbl);
            }
            targets.push((tr, Action::WardrobeKind(is_cape)));
        }
        let mut actions: Vec<(&str, Action, bool)> =
            vec![("+ Import", Action::WardrobeImport, true)];
        if self.provider.is_some() {
            if !self.capes {
                actions.push(("Upload", Action::WardrobeUpload, false));
            }
            actions.push((
                if self.worker.is_some() {
                    "Sync..."
                } else {
                    "Refresh"
                },
                Action::WardrobeCloud,
                false,
            ));
        }
        actions.push((
            if self.provider.is_some() {
                "Pakai cloud"
            } else {
                "Reset"
            },
            Action::WardrobeUseCloud,
            false,
        ));
        let mut bx = rx + rw;
        for (lbl, act, accent) in actions {
            let bw = (ui.measure(Face::Medium, 11.0, lbl) + 26.0).max(60.0);
            bx -= bw;
            button(ui, targets, [bx, ty, bw, 30.0], lbl, act, accent);
            bx -= 6.0;
        }

        let mut items: Vec<(String, bool, Action)> = Vec::new();
        if self.capes && self.provider.is_some() {
            for (index, cape) in self.cache.snapshot.capes.iter().enumerate() {
                let active = cape.active && selected_id.is_none() && !selection.hide_cape;
                items.push((cape.title.clone(), active, Action::WardrobeActivateCape(index)));
            }
        }
        let wanted = self.kind();
        for (index, entry) in self.library.entries.iter().enumerate() {
            if entry.kind != wanted {
                continue;
            }
            items.push((
                entry.title.clone(),
                selected_id.as_deref() == Some(entry.id.as_str()),
                Action::WardrobeSelect(index),
            ));
        }

        let gy = top + 40.0;
        let cols: usize = if rw >= 420.0 { 4 } else { 3 };
        let gap = 8.0;
        let cw = (rw - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = 92.0;
        let step = ch + gap;
        let total = items.len() + 1;
        let rows = total.div_ceil(cols);
        for i in 0..total {
            let cx = rx + (i % cols) as f32 * (cw + gap);
            let cy = gy + (i / cols) as f32 * step - scroll;
            if cy < gy - 4.0 || cy + ch > bottom + 4.0 {
                continue;
            }
            let rect = [cx, cy, cw, ch];
            if i == items.len() {
                ui.stroke_rounded(cx, cy, cw, ch, 14.0, 1.5, theme.accent);
                ui.centered_fit(
                    Face::SemiBold,
                    22.0,
                    [cx, cy + 14.0, cw, 30.0],
                    theme.accent,
                    "+",
                );
                ui.centered_fit(
                    Face::Medium,
                    11.0,
                    [cx, cy + 52.0, cw, 20.0],
                    theme.accent,
                    if self.capes {
                        "Import cape"
                    } else {
                        "Import skin"
                    },
                );
                targets.push((rect, Action::WardrobeImport));
                continue;
            }
            let (title, selected, action) = &items[i];
            ui.rounded(
                cx,
                cy,
                cw,
                ch,
                14.0,
                if *selected {
                    theme.surface_selected
                } else {
                    theme.surface
                },
            );
            ui.stroke_rounded(
                cx,
                cy,
                cw,
                ch,
                14.0,
                if *selected { 1.5 } else { 1.0 },
                if *selected { theme.accent } else { theme.border },
            );
            ui.icon(
                Icon::Skins,
                cx + (cw - 26.0) * 0.5,
                cy + 12.0,
                26.0,
                if *selected {
                    theme.accent
                } else {
                    theme.text_muted
                },
            );
            ui.centered_fit(
                Face::SemiBold,
                11.0,
                [cx + 4.0, cy + 46.0, cw - 8.0, 18.0],
                theme.text_primary,
                title,
            );
            ui.centered_fit(
                Face::Regular,
                10.0,
                [cx + 4.0, cy + 66.0, cw - 8.0, 16.0],
                if *selected {
                    theme.accent
                } else {
                    theme.text_muted
                },
                if *selected { "Dipakai" } else { "Pakai" },
            );
            targets.push((rect, *action));
        }
        let max_scroll = (rows as f32 * step - (bottom - gy)).max(0.0);
        self.view = [gy, bottom, max_scroll];
    }
}
