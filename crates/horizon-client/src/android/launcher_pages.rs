use super::*;
use crate::catalog::SettingsCategory;
use horizon_client::{
    gfx::Renderer,
    osk::Output,
    ui_theme::{Icon, color},
};
use std::sync::atomic::Ordering;
use winit::{
    event::{KeyEvent, Touch},
    keyboard::{KeyCode, PhysicalKey},
};

thread_local! {
    static ACTIVE_SLIDER_DRAG: std::cell::Cell<Option<(Action, f32, f32)>> = const { std::cell::Cell::new(None) };
    static PREPARING_MODS: std::cell::RefCell<Vec<(&'static str, std::time::Instant)>> = const { std::cell::RefCell::new(Vec::new()) };
    static OPEN_SETTING_INFO: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static SLIDER_TRACK_TARGETS: std::cell::RefCell<Vec<([f32; 4], Action, f32, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Centralized dynamic theme accessors backed by `horizon_client::ui_theme::active_theme()`.
#[inline]
fn my3_bg() -> u32 {
    horizon_client::ui_theme::active_theme().bg_solid
}
#[inline]
fn my3_surface() -> u32 {
    horizon_client::ui_theme::active_theme().surface
}
#[inline]
fn my3_card_bg() -> u32 {
    horizon_client::ui_theme::active_theme().surface_dim
}
#[inline]
fn my3_card_border() -> u32 {
    color::with_alpha(horizon_client::ui_theme::active_theme().border, 0.78)
}
#[inline]
fn my3_surface_high() -> u32 {
    horizon_client::ui_theme::active_theme().surface_bright
}
#[inline]
fn my3_border() -> u32 {
    color::with_alpha(horizon_client::ui_theme::active_theme().border, 0.88)
}
#[inline]
fn mc_diamond_accent() -> u32 {
    color::hex(0x38BDF8, 255)
}
#[inline]
fn mc_diamond_soft() -> u32 {
    color::hex(0x0E2C3E, 242)
}
#[inline]
fn my3_nav_active() -> u32 {
    horizon_client::ui_theme::active_theme().surface_selected
}
#[inline]
fn my3_accent() -> u32 {
    horizon_client::ui_theme::active_theme().accent
}
#[inline]
fn my3_accent_soft() -> u32 {
    horizon_client::ui_theme::active_theme().accent_soft
}
#[inline]
fn my3_on_accent() -> u32 {
    horizon_client::ui_theme::active_theme().on_accent
}
#[inline]
fn my3_pause_bg() -> u32 {
    horizon_client::ui_theme::active_theme().surface_bright
}
#[inline]
fn my3_cancel_bg() -> u32 {
    color::with_alpha(horizon_client::ui_theme::active_theme().danger, 0.28)
}
#[inline]
fn my3_text() -> u32 {
    horizon_client::ui_theme::active_theme().text_primary
}
#[inline]
fn my3_muted() -> u32 {
    horizon_client::ui_theme::active_theme().text_muted
}

/// Smooth 60fps UI animation state across navigation, pages, accordions, theme previews, progress bars, and modals.
/// Automatically respects `motion::reduced_motion()` on low-end Android hardware.
pub(crate) struct AnimState {
    pub last_tick: std::time::Instant,
    pub last_page: Page,
    pub last_category: SettingsCategory,
    pub last_has_modal: bool,
    pub nav_pill_y: f32,
    pub nav_pill_vel: f32,
    pub target_nav_y: f32,
    pub page_fade: f32,
    pub page_slide: f32,
    pub sub_tab_t: f32,
    pub toast_anim: f32,
    pub toast_key: String,
    pub account_card: bool,
    pub bg_menu: bool,
    pub bg_menu_at: std::time::Instant,
    pub account_card_at: std::time::Instant,
    pub toast_at: std::time::Instant,
    pub progress_smooth: f32,
    pub modal_anim: f32,
    pub shimmer_phase: f32,
    pub section_expand: [f32; 3],
    pub theme_pulse: f32,
    pub intro_start: Option<std::time::Instant>,
    pub intro_elapsed: f32,
    pub intro_done: bool,
    /// The catalog search text last seen, and when it last changed (for search-as-you-type).
    pub live_query: String,
    pub live_query_at: Option<std::time::Instant>,
    /// How many worlds the profile has, re-counted every few seconds for the Home line.
    pub worlds: usize,
    pub worlds_at: Option<std::time::Instant>,
    pub switches: std::collections::HashMap<String, f32>,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            last_tick: std::time::Instant::now(),
            last_page: Page::Play,
            last_category: SettingsCategory::Overview,
            last_has_modal: false,
            nav_pill_y: 62.0,
            nav_pill_vel: 0.0,
            target_nav_y: 62.0,
            page_fade: 1.0,
            page_slide: 0.0,
            sub_tab_t: 1.0,
            toast_anim: 1.0,
            toast_key: String::new(),
            account_card: false,
            bg_menu: false,
            bg_menu_at: std::time::Instant::now(),
            account_card_at: std::time::Instant::now(),
            toast_at: std::time::Instant::now(),
            progress_smooth: 0.0,
            modal_anim: 0.0,
            shimmer_phase: 0.0,
            section_expand: [0.0; 3],
            theme_pulse: 1.0,
            intro_start: Some(std::time::Instant::now()),
            intro_elapsed: 0.0,
            intro_done: false,
            live_query: String::new(),
            live_query_at: None,
            worlds: 0,
            worlds_at: None,
            switches: std::collections::HashMap::new(),
        }
    }
}

impl AnimState {
    pub fn step(
        &mut self,
        page: Page,
        category: SettingsCategory,
        target_nav_y: f32,
        has_modal: bool,
        sections: [bool; 3],
    ) {
        let now = std::time::Instant::now();
        let intro_t0 = *self.intro_start.get_or_insert(now);
        self.intro_elapsed = now.duration_since(intro_t0).as_secs_f32();
        let raw_dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.08);
        self.last_tick = now;
        self.target_nav_y = target_nav_y;

        if horizon_client::ui_theme::motion::reduced_motion() {
            self.intro_done = true;
            self.last_page = page;
            self.last_category = category;
            self.last_has_modal = has_modal;
            self.nav_pill_y = target_nav_y;
            self.page_fade = 1.0;
            self.page_slide = 0.0;
            self.modal_anim = if has_modal { 1.0 } else { 0.0 };
            self.theme_pulse = 1.0;
            for i in 0..3 {
                self.section_expand[i] = if sections[i] { 1.0 } else { 0.0 };
            }
            return;
        }

        let page_changed =
            page != self.last_page || (page == Page::Settings && category != self.last_category);
        let modal_changed = has_modal != self.last_has_modal;
        self.last_has_modal = has_modal;

        if page_changed {
            self.last_page = page;
            self.last_category = category;
            self.page_fade = 0.0;
            self.page_slide = 30.0;
        }
        if modal_changed && has_modal {
            self.modal_anim = 0.0;
        }

        // Clamp first transition frame dt to 16ms so an idle gap before a tap never
        // consumes most of the entrance animation before the first frame renders.
        let dt = if page_changed || modal_changed {
            raw_dt.min(0.016)
        } else {
            raw_dt
        };

        let speed = (dt * 14.0).min(1.0);
        horizon_client::ui_theme::motion::step_spring_damper(
            &mut self.nav_pill_y,
            &mut self.nav_pill_vel,
            target_nav_y,
            380.0,
            26.0,
            dt,
        );
        self.page_fade = (self.page_fade + dt * 7.5).min(1.0);
        self.page_slide *= (1.0 - speed).max(0.0);
        self.sub_tab_t = (self.sub_tab_t + dt * 7.0).min(1.0);
        self.toast_anim = (self.toast_anim + dt * 6.5).min(1.0);
        let modal_target = if has_modal { 1.0 } else { 0.0 };
        self.modal_anim += (modal_target - self.modal_anim) * (dt * 14.0).min(1.0);
        self.theme_pulse = (self.theme_pulse + dt * 6.5).min(1.0);
        for i in 0..3 {
            let target = if sections[i] { 1.0 } else { 0.0 };
            self.section_expand[i] += (target - self.section_expand[i]) * (dt * 14.0).min(1.0);
        }
        self.shimmer_phase = (self.shimmer_phase + dt * 0.95) % 1.0;
    }

    pub fn trigger_page_transition(&mut self) {
        if !horizon_client::ui_theme::motion::reduced_motion() {
            self.last_tick = std::time::Instant::now();
            self.page_fade = 0.0;
            self.page_slide = 30.0;
        }
    }

    pub fn trigger_theme_pulse(&mut self) {
        if !horizon_client::ui_theme::motion::reduced_motion() {
            self.last_tick = std::time::Instant::now();
            self.theme_pulse = 0.0;
        }
    }

    pub fn step_switch(&mut self, key: &str, on: bool, dt: f32) -> f32 {
        if horizon_client::ui_theme::motion::reduced_motion() {
            return if on { 1.0 } else { 0.0 };
        }
        let target = if on { 1.0 } else { 0.0 };
        let entry = self.switches.entry(key.to_string()).or_insert(target);
        if (*entry - target).abs() > 0.001 {
            *entry += (target - *entry) * (dt * 16.0).min(1.0);
            if (*entry - target).abs() < 0.005 {
                *entry = target;
            }
        }
        *entry
    }

    pub fn is_active(&self) -> bool {
        if !self.intro_done {
            return true;
        }
        if horizon_client::ui_theme::motion::reduced_motion() {
            return false;
        }
        self.page_fade < 0.99
            || self.page_slide.abs() > 0.35
            || (self.nav_pill_y - self.target_nav_y).abs() > 0.25
            || self.nav_pill_vel.abs() > 0.5
            || self.sub_tab_t < 0.99
            || self.toast_anim < 0.99
            || (self.modal_anim > 0.01 && self.modal_anim < 0.99)
            || self.theme_pulse < 0.99
            || self.section_expand.iter().any(|v| *v > 0.01 && *v < 0.99)
            || self.switches.values().any(|v| *v > 0.005 && *v < 0.995)
            || any_mod_preparing()
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Page(Page),
    SettingsCat(SettingsCategory),
    Play,
    PauseInstall,
    CancelInstall,
    PauseCatalogDownload,
    CancelCatalogDownload,
    Search,
    ShaderSource(crate::shader_catalog::Origin),
    ModSource(crate::shader_catalog::Origin),
    SetCompilerMode(crate::catalog::CompilerMode),
    CompilerRunQuery,
    CompilerPortLocal(usize),
    Field(&'static str),
    FinishNameEdit,
    Install(usize),
    OpenProject(usize),
    OpenBundledProject(&'static str),
    LumiTab(bool),
    CloseProjectModal,
    SelectModalVersion(usize),
    InstallModalProject,
    Import(horizon_client::content_files::Kind),
    OpenFolder(horizon_client::content_files::Kind),
    ToggleSection(usize),
    ToggleLocal(usize),
    DeleteLocal(usize),
    ConfirmDeleteLocal,
    ConfirmExit,
    Next,
    Previous,
    Profile,
    Logs,
    RecordPerformance,
    ExportPerformance,
    ExportDiagnostics,
    Account,
    AddAccount,
    SignIn,
    ElySignIn,
    MicrosoftAccount,
    OfflineAccount,
    SubmitEly,
    SavedAccounts,
    SavedPage(bool),
    SelectAccount(usize),
    DeleteAccount(usize),
    SelectOffline,
    WardrobeKind(bool),
    WardrobeIntroTab,
    WardrobeIntro(u8),
    WardrobeIntroPreview,
    WardrobeSelect(usize),
    WardrobeImport,
    WardrobeCloud,
    WardrobeUpload,
    WardrobeActivateCape(usize),
    WardrobeUseCloud,
    WardrobeModel,
    WardrobeModelSet(bool),
    WardrobeRotate(i8),
    WardrobeZoom(bool),
    WardrobeHideCape,
    DeviceSignIn,
    CopyLoginCode,
    CancelLogin,
    ReviewApp,
    Repository,
    Discord,
    SignOut,
    LoginLink,
    CloseLogin,
    Renderer,
    RenderScale,
    ChooseRenderScale(crate::display::RenderScale),
    UiScale,
    ChooseUiScale(u32),
    Orientation,
    InputHost,
    ChooseInputHost(crate::catalog::InputHost),
    ChooseOrientation(crate::catalog::Orientation),
    ChooseRenderer(crate::catalog::RendererMode),
    ChooseProfile(u32),
    Dismiss,
    Immersive,
    Cutout,
    Aspect,
    ChooseAspect(crate::display::Aspect),
    DisplayHz,
    ChooseDisplayHz(u16),
    CacheBudget,
    ChooseCacheBudget(u32),
    ToggleBundled(&'static str),
    WorldFiles,
    GameFiles,
    WorkerLimit,
    ChooseWorkerLimit(u32),
    PerformanceHints,
    GpuProfile,
    // Video settings actions (options.txt)
    RenderScaleDelta(i32),
    RenderDistDelta(i32),
    SimDistDelta(i32),
    CycleMaxFps,
    CycleGraphicsPreset,
    ToggleVsync,
    ToggleSmoothLighting,
    CycleClouds,
    ToggleMenuBlur,
    FovDelta(f32),
    // Animation & Diagnostics Modal actions
    ToggleLauncherAnimations,
    ToggleGameAnimations,
    CloseDiagnosticsSummary,
    CloseWhatsNew,
    OpenReportsFolder,
    // Experimental settings actions
    ToggleSuperPerf,
    ToggleLanguage,
    AccountCard,
    BgMenu,
    BgUpload,
    BgDefault,
    AccountCardClose,
    StreakCard,
    MusicAdd,
    MusicToggle,
    MusicNext,
    SettingInfo(u32),
    MusicDelete,
    MousePickImage,
    MouseResetImage,
    BackupSaves,
    StreakKeep,
    StreakRestore,
    AccountAdd,
    ToggleBatteryPerf,
    ToggleMaxFpsMode,
    ToggleZeroLatencyTouch,
    ToggleFastChunkUpload,
    // Controls & Control Editor actions
    OpenControlEditor,
    CloseControlEditor,
    ControlProfileChooser,
    ChooseControlProfile(u32),
    SaveControlProfileAsNew,
    ExportControlProfile,
    ImportControlProfile,
    MouseSensDelta(f32),
    TouchSensDelta(f32),
    VirtualMouseSpeedDelta(f32),
    ButtonScaleDelta(f32),
    ToggleControlScheme,
    SelectControlMode(horizon_client::touch::ControlStyle),
    CopyActivePreset,
    EditActivePresetMeta,
    ConfirmReplaceDuplicatePreset,
    CancelReplaceDuplicatePreset,
    ToggleSplitControls,
    ToggleSprintLatch,
    ToggleLeftHanded,
    ToggleInvertY,
    ToggleGyro,
    GyroSensDelta(f32),
    ToggleVirtualMouseEnabled,
    PointerSizeDelta(f32),
    CycleJoystickZone,
    ToggleTouchVibrate,
    ToggleAutoJump,
    ToggleInventoryControls,
    // Theme customization actions (Settings -> Launcher Settings -> Theme)
    SelectThemePreset(horizon_client::ui_theme::ThemePreset),
    SetThemeAppearance(horizon_client::ui_theme::ThemeAppearance),
    SetThemeBackgroundMode(horizon_client::ui_theme::BackgroundMode),
    SetGradientDirection(horizon_client::ui_theme::GradientDirection),
    ToggleGradientThreeStops,
    StepGradientMidPos(i8),
    SelectAccentSwatch(u32),
    SelectBgSwatch(u32),
    SelectGradStartSwatch(u32),
    SelectGradEndSwatch(u32),
    ResetTheme,
    StepBgBlur(i8),
    StepBgDim(i8),
    // Intro & Installed / File Manager actions
    SkipIntro,
    SetInstalledSubTab(crate::catalog::InstalledSubTab),
    SetInstalledFilter(crate::catalog::InstalledFilter),
    CycleInstalledSort,
    ExportLocal(usize),
    FmNavigateRoot(&'static str),
    FmBreadcrumb(usize),
    FmBack,
    FmForward,
    FmUp,
    FmOpenEntry(usize),
    FmToggleSelect(usize),
    FmSelectAll,
    FmClearSelection,
    FmCopy,
    FmCut,
    FmPaste,
    FmImportHere,
    FmImportFolderHere,
    FmOpenNewFolder,
    FmSubmitNewFolder,
    FmOpenRename(usize),
    FmOpenRenameSelected,
    FmSubmitRename,
    FmRequestDeleteSingle(usize),
    FmRequestDeleteSelected,
    FmConfirmDelete,
    FmOpenDetails(usize),
    FmExportSingle(usize),
    FmExportSelected,
    FmCloseModal,
    OpenUpdateScreen,
    CloseUpdateScreen,
    OpenNotes,
    NotesVersion(usize),
    TriggerUpdateInstall,
    CheckForUpdates,
}

/// A frosted-glass plate: a faint white fill, a bright hairline border and a highlight along
/// the top edge. With a `tint` the plate is that colour, still slightly see-through.
fn glass(ui: &mut Ui, x: f32, y: f32, w: f32, h: f32, radius: f32, tint: Option<u32>) {
    let white = color::hex(0xFFFFFF, 255);
    match tint {
        Some(c) => {
            ui.rounded(x, y, w, h, radius, color::with_alpha(c, 0.84));
            ui.stroke_rounded(x, y, w, h, radius, 1.0, color::with_alpha(white, 0.5));
        }
        None => {
            ui.rounded(x, y, w, h, radius, color::with_alpha(white, 0.10));
            ui.stroke_rounded(x, y, w, h, radius, 1.0, color::with_alpha(white, 0.24));
        }
    }
    if h >= 20.0 && w > radius * 2.0 + 4.0 {
        let alpha = if tint.is_some() { 0.55 } else { 0.32 };
        ui.rounded(
            x + radius * 0.7,
            y + 1.0,
            w - radius * 1.4,
            1.0,
            0.5,
            color::with_alpha(white, alpha),
        );
    }
}

/// The built-in mods that live under the Mods page's "LumiNyx Mod setting" tab (set up by Nyxraa).
const LUMI_MODS: [&str; 9] = ["voicechat", "punchy", "armorhud", "customhud", "freelook", "liteminer", "freecam", "litematica", "liveboard"];

pub(super) fn button(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    label: &str,
    action: Action,
    accent: bool,
) {
    let [x, y, w, h] = rect;
    let radius = (h * 0.22).clamp(6.0, 10.0);
    // Depth: a soft shadow under the button, a lit top edge and a darker bottom edge.
    let shade = color::hex(0x000000, 255);
    ui.rounded(x + 1.0, y + 3.0, w - 2.0, h, radius, color::with_alpha(shade, 0.20));
    glass(ui, x, y, w, h, radius, accent.then(my3_accent));
    if h >= 20.0 && w > radius * 2.0 + 4.0 {
        ui.rounded(x + radius * 0.7, y + h - 2.5, w - radius * 1.4, 1.5, 0.75, color::with_alpha(shade, 0.30));
    }
    let padding = (w * 0.055).clamp(4.0, 9.0);
    let avail_w = (w - 2.0 * padding).max(16.0);
    let mut font = if w < 90.0 {
        12.5
    } else if h <= 36.0 {
        13.5
    } else {
        14.5
    };
    while font > 9.5 && ui.measure(Face::Medium, font, label) > avail_w {
        font -= 0.5;
    }
    let fitted = ui.fit_text(Face::Medium, font, label, avail_w);
    let text_w = ui.measure(Face::Medium, font, &fitted);
    let left_align = matches!(action, Action::Field(_)) || label.ends_with(" v");
    let tx = if left_align {
        x + padding
    } else {
        x + ((w - text_w) * 0.5).max(padding)
    };
    let ty = y + ((h - font * 1.45) * 0.5).max(2.0);
    ui.text(
        Face::Medium,
        font,
        tx,
        ty,
        if accent { my3_on_accent() } else { my3_text() },
        &fitted,
    );
    if let Some(c) = ui.clip_rect(rect) {
        targets.push((c, action));
    }
}

fn toggle(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    on: bool,
    action: Action,
    switch_t: f32,
) {
    let [x, y, w, h] = rect;
    ui.text(
        Face::Medium,
        13.5,
        x,
        y + (h - 20.0) * 0.5,
        if on { my3_accent() } else { my3_muted() },
        if on { "Enabled" } else { "Off" },
    );
    let track_x = x + w - 52.0;
    let track_y = y + (h - 28.0) * 0.5;
    ui.m3_switch_animated(track_x, track_y, switch_t);
    if let Some(c) = ui.clip_rect([x, y, w, h]) {
        targets.push((c, action));
    }
}

/// How long a LumiNyx mod shows "Menyiapkan" before it turns on.
const PREPARE_SECS: f32 = 2.4;

/// Progress 0..1 of a mod being prepared, if it is.
fn prepare_progress(id: &str) -> Option<f32> {
    PREPARING_MODS.with(|p| {
        p.borrow()
            .iter()
            .find(|(m, _)| *m == id)
            .map(|(_, t)| (t.elapsed().as_secs_f32() / PREPARE_SECS).min(1.0))
    })
}

fn any_mod_preparing() -> bool {
    PREPARING_MODS.with(|p| !p.borrow().is_empty())
}

/// A stable id for a setting row, taken from its title.
fn setting_key(title: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for b in title.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16_777_619);
    }
    h | 1
}

/// Draws a list of setting cards. Section headers and narrow screens use one full-width column;
/// otherwise the cards sit in two columns without their subtitles. Returns the content height.
#[allow(clippy::too_many_arguments)]
fn draw_setting_grid<'a>(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    list_targets: &mut Vec<([f32; 4], Action)>,
    anim: &mut AnimState,
    rows: impl IntoIterator<Item = (&'a str, &'a str, SettingControl<'a>)>,
    content_x: f32,
    content_w: f32,
    top: f32,
    list_top: f32,
    list_bottom: f32,
    scroll: f32,
    step_y: f32,
    card_h: f32,
    allow_two: bool,
) -> f32 {
    // Simpler settings: one column unless the screen is really wide, with more empty space.
    let two = allow_two && content_w >= 760.0;
    let gap = 10.0;
    let half_w = (content_w - gap) * 0.5;
    let cell_h = 54.0;
    let cell_step = 68.0;
    let mut cy = 0.0f32;
    let mut col = 0usize;
    for (title, sub, ctrl) in rows {
        let open_row = !sub.is_empty() && OPEN_SETTING_INFO.with(|c| c.get()) == setting_key(title);
        let full = !two || open_row || matches!(ctrl, SettingControl::SectionHeader(..));
        if full {
            if col == 1 {
                cy += cell_step;
                col = 0;
            }
            let y = top + cy - scroll;
            if y + card_h >= list_top && y <= list_bottom {
                draw_setting_card(
                    ui, targets, list_targets, anim, content_x, y, content_w, card_h, title, sub,
                    ctrl, false,
                );
            }
            cy += step_y + 6.0;
        } else {
            let x = content_x + col as f32 * (half_w + gap);
            let y = top + cy - scroll;
            if y + cell_h >= list_top && y <= list_bottom {
                draw_setting_card(
                    ui, targets, list_targets, anim, x, y, half_w, cell_h, title, sub, ctrl, true,
                );
            }
            col += 1;
            if col == 2 {
                col = 0;
                cy += cell_step;
            }
        }
    }
    if col == 1 {
        cy += cell_step;
    }
    cy
}

#[allow(clippy::too_many_arguments)]
fn draw_setting_card(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    list_targets: &mut Vec<([f32; 4], Action)>,
    anim: &mut AnimState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    subtitle: &str,
    right_control: SettingControl<'_>,
    compact: bool,
) {
    if let SettingControl::SectionHeader(badge, icon) = right_control {
        ui.rounded(x, y + 5.0, w, h - 8.0, 8.0, my3_surface());
        ui.stroke_rounded(x, y + 5.0, w, h - 8.0, 8.0, 2.0, my3_border());
        ui.rounded(x + 12.0, y + (h - 34.0) * 0.5 + 1.0, 34.0, 34.0, 6.0, my3_accent_soft());
        ui.icon(icon, x + 20.0, y + (h - 18.0) * 0.5 + 1.0, 18.0, my3_accent());
        let text_max = (w - 174.0).max(90.0);
        let fitted_title = ui.fit_text(Face::SemiBold, 14.0, title, text_max);
        ui.text(
            Face::SemiBold,
            14.0,
            x + 56.0,
            y + 12.0,
            my3_accent(),
            &fitted_title,
        );
        let fitted_sub = ui.fit_text(Face::Regular, 12.0, subtitle, text_max);
        ui.text(
            Face::Regular,
            12.0,
            x + 56.0,
            y + 33.0,
            my3_muted(),
            &fitted_sub,
        );
        let chip_w = (ui.measure(Face::SemiBold, 11.2, badge) + 22.0).clamp(68.0, 134.0);
        let chip_x = x + w - chip_w - 14.0;
        let chip_y = y + (h - 26.0) * 0.5 + 1.0;
        ui.rounded(chip_x, chip_y, chip_w, 26.0, 6.0, my3_accent_soft());
        ui.stroke_rounded(chip_x, chip_y, chip_w, 26.0, 6.0, 2.0, my3_accent());
        ui.centered_fit(
            Face::SemiBold,
            11.0,
            [chip_x + 4.0, chip_y, chip_w - 8.0, 26.0],
            my3_accent(),
            badge,
        );
        return;
    }

    let is_active_card = matches!(
        right_control,
        SettingControl::Toggle(true, _)
            | SettingControl::Button(_, _, true)
            | SettingControl::TextField { active: true, .. }
    );
    // Floating card: a soft shadow under it and a bright thin edge on top.
    ui.rounded(x + 2.0, y + 4.0, w - 4.0, (h - 2.0).max(24.0), 8.0, color::with_alpha(color::hex(0x000000, 255), 0.16));
    ui.rounded(
        x,
        y + 1.0,
        w,
        (h - 2.0).max(24.0),
        8.0,
        if is_active_card {
            my3_surface_high()
        } else {
            my3_card_bg()
        },
    );
    ui.stroke_rounded(
        x,
        y + 1.0,
        w,
        (h - 2.0).max(24.0),
        8.0,
        2.0,
        my3_card_border(),
    );
    if h >= 30.0 {
        ui.rounded(x + 8.0, y + 2.0, w - 16.0, 1.0, 0.5, color::with_alpha(color::hex(0xFFFFFF, 255), 0.22));
    }
    if is_active_card {
        ui.rounded(
            x + 4.0,
            y + 12.0,
            3.5,
            (h - 24.0).max(12.0),
            1.8,
            my3_accent(),
        );
    }

    if compact {
        // Half-width card: the title only, vertically centered, next to its control.
        let reserve = match &right_control {
            SettingControl::Toggle(..) => 140.0,
            SettingControl::Button(..) => 182.0f32.min(w * 0.44) + 24.0,
            SettingControl::TextField { .. } => 186.0f32.min(w * 0.46) + 24.0,
            SettingControl::Stepper(..) => 210.0,
            SettingControl::Slider { .. } => 230.0,
            SettingControl::SectionHeader(..) => 0.0,
        };
        let title_max = (w - reserve - 16.0).max(50.0);
        if !subtitle.is_empty() {
            let rect = [x, y, title_max + 16.0, h];
            list_targets.push((rect, Action::SettingInfo(setting_key(title))));
            if let Some(c) = ui.clip_rect(rect) {
                targets.push((c, Action::SettingInfo(setting_key(title))));
            }
        }
        let fitted_title = ui.fit_text(Face::SemiBold, 13.5, title, title_max);
        ui.text(
            Face::SemiBold,
            13.5,
            x + 14.0,
            y + (h - 18.0) * 0.5,
            my3_text(),
            &fitted_title,
        );
    } else {
        let text_max = (w - 236.0).max(90.0);
        let key = setting_key(title);
        let has_info = !subtitle.is_empty();
        let open = has_info && OPEN_SETTING_INFO.with(|c| c.get()) == key;
        let fitted_title = ui.fit_text(Face::SemiBold, 15.0, title, text_max - 22.0);
        let title_y = if open { y + 10.0 } else { y + (h - 20.0) * 0.5 };
        ui.text(
            Face::SemiBold,
            15.0,
            x + 16.0,
            title_y,
            my3_text(),
            &fitted_title,
        );
        if has_info {
            let tw = ui.measure(Face::SemiBold, 15.0, &fitted_title);
            ui.icon(
                Icon::ChevronDown,
                x + 16.0 + tw + 8.0,
                title_y + 3.0,
                13.0,
                my3_muted(),
            );
            let rect = [x, y, text_max + 16.0, h];
            list_targets.push((rect, Action::SettingInfo(key)));
            if let Some(c) = ui.clip_rect(rect) {
                targets.push((c, Action::SettingInfo(key)));
            }
        }
        if open {
            let fitted_sub = ui.fit_text(Face::Regular, 13.0, subtitle, text_max);
            ui.text(
                Face::Regular,
                13.0,
                x + 16.0,
                y + 34.0,
                my3_muted(),
                &fitted_sub,
            );
        }
    }

    match right_control {
        SettingControl::SectionHeader(..) => {}
        SettingControl::Toggle(on, action) => {
            let rect = [x + w - 126.0, y + (h - 42.0) * 0.5, 112.0, 42.0];
            list_targets.push((rect, action));
            let switch_t = anim.step_switch(title, on, 0.016);
            toggle(ui, targets, rect, on, action, switch_t);
        }
        SettingControl::Button(label, action, accent) => {
            let bw = 182.0f32.min(w * 0.44);
            let rect = [x + w - bw - 14.0, y + (h - 42.0) * 0.5, bw, 42.0];
            list_targets.push((rect, action));
            button(ui, targets, rect, label, action, accent);
        }
        SettingControl::TextField {
            label,
            value,
            hint,
            active,
            action,
        } => {
            let bw = 186.0f32.min(w * 0.46);
            let fh = if label.is_empty() { 36.0 } else { 42.0 };
            let rect = ui.text_field(
                x + w - bw - 14.0,
                y + (h - fh) * 0.5,
                bw,
                fh,
                label,
                value,
                hint,
                active,
            );
            list_targets.push((rect, action));
            if let Some(c) = ui.clip_rect(rect) {
                targets.push((c, action));
            }
        }
        SettingControl::Stepper(value_label, minus_action, plus_action) => {
            let right_x = x + w - 14.0;
            let plus_rect = [right_x - 42.0, y + (h - 42.0) * 0.5, 42.0, 42.0];
            let val_w = 92.0;
            let val_x = plus_rect[0] - val_w - 6.0;
            let minus_rect = [val_x - 42.0 - 6.0, y + (h - 42.0) * 0.5, 42.0, 42.0];

            ui.rounded(
                val_x,
                y + (h - 42.0) * 0.5,
                val_w,
                42.0,
                8.0,
                my3_surface(),
            );
            ui.stroke_rounded(val_x, y + (h - 42.0) * 0.5, val_w, 42.0, 8.0, 2.0, my3_border());
            let fitted_v = ui.fit_text(Face::SemiBold, 13.5, value_label, val_w - 10.0);
            let tw = ui.measure(Face::SemiBold, 13.5, &fitted_v);
            ui.text(
                Face::SemiBold,
                13.5,
                val_x + (val_w - tw) * 0.5,
                y + (h - 20.0) * 0.5,
                my3_accent(),
                &fitted_v,
            );
            list_targets.push((minus_rect, minus_action));
            list_targets.push((plus_rect, plus_action));
            button(ui, targets, minus_rect, "-", minus_action, false);
            button(ui, targets, plus_rect, "+", plus_action, true);
        }
        SettingControl::Slider {
            value_label,
            fraction,
            minus_action,
            plus_action,
        } => {
            let right_x = x + w - 14.0;
            let plus_rect = [right_x - 40.0, y + (h - 40.0) * 0.5, 40.0, 40.0];
            let track_w = 116.0f32.min((w * 0.26).max(78.0));
            let track_x = plus_rect[0] - track_w - 6.0;
            let minus_rect = [track_x - 40.0 - 6.0, y + (h - 40.0) * 0.5, 40.0, 40.0];

            let pill_y = y + (h - 40.0) * 0.5;
            ui.rounded(track_x, pill_y, track_w, 40.0, 8.0, my3_surface());
            ui.stroke_rounded(track_x, pill_y, track_w, 40.0, 8.0, 2.0, my3_border());

            // M3 Expressive Value Label + Linear Track Bar with Active Thumb
            let fitted_v = ui.fit_text(Face::SemiBold, 12.0, value_label, track_w - 12.0);
            let tw = ui.measure(Face::SemiBold, 12.0, &fitted_v);
            ui.text(
                Face::SemiBold,
                12.0,
                track_x + (track_w - tw) * 0.5,
                pill_y + 4.0,
                my3_accent(),
                &fitted_v,
            );

            let bar_x = track_x + 10.0;
            let bar_w = (track_w - 20.0).max(24.0);
            let bar_y = pill_y + 23.0;
            let t = fraction.clamp(0.0, 1.0);
            let is_dragging = ACTIVE_SLIDER_DRAG.with(|c| {
                c.get().is_some_and(|(_, bx, _)| (bx - bar_x).abs() < 1.0)
            });
            ui.m3_expressive_slider(bar_x, bar_y, bar_w, 6.0, t, is_dragging);

            let left_half = [track_x, pill_y, track_w * 0.5, 36.0];
            let right_half = [track_x + track_w * 0.5, pill_y, track_w * 0.5, 36.0];
            if let Some(c) = ui.clip_rect([track_x, pill_y, track_w, 36.0]) {
                SLIDER_TRACK_TARGETS.with(|t| t.borrow_mut().push((c, minus_action, bar_x, bar_w)));
            }
            if let Some(c) = ui.clip_rect(left_half) {
                targets.push((c, minus_action));
            }
            if let Some(c) = ui.clip_rect(right_half) {
                targets.push((c, plus_action));
            }
            list_targets.push((left_half, minus_action));
            list_targets.push((right_half, plus_action));
            list_targets.push((minus_rect, minus_action));
            list_targets.push((plus_rect, plus_action));
            button(ui, targets, minus_rect, "-", minus_action, false);
            button(ui, targets, plus_rect, "+", plus_action, true);
        }
    }
}

enum SettingControl<'a> {
    SectionHeader(&'a str, Icon),
    Toggle(bool, Action),
    Button(&'a str, Action, bool),
    TextField {
        label: &'a str,
        value: &'a str,
        hint: &'a str,
        active: bool,
        action: Action,
    },
    #[allow(dead_code)]
    Stepper(&'a str, Action, Action),
    Slider {
        value_label: &'a str,
        fraction: f32,
        minus_action: Action,
        plus_action: Action,
    },
}

/// Small floating pill button with a centred label.
fn floating_pill(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    label: &str,
    action: Action,
) {
    let [x, y, w, h] = rect;
    glass(ui, x, y, w, h, h * 0.5, None);
    let fitted = ui.fit_text(Face::Medium, 11.0, label, w - 8.0);
    let text_w = ui.measure(Face::Medium, 11.0, &fitted);
    ui.text(
        Face::Medium,
        11.0,
        x + (w - text_w) * 0.5,
        y + (h - 16.0) * 0.5,
        my3_text(),
        &fitted,
    );
    targets.push((rect, action));
}

/// A small flame built from rounded shapes.
fn draw_flame(ui: &mut Ui, x: f32, y: f32, size: f32, tone: u32) {
    let w = size * 0.62;
    let left = x + (size - w) * 0.5;
    ui.rounded(left, y + size * 0.14, w, size * 0.86, w * 0.5, tone);
    ui.rounded(left + w * 0.28, y, w * 0.44, size * 0.5, w * 0.22, tone);
    ui.rounded(
        left + w * 0.25,
        y + size * 0.5,
        w * 0.5,
        size * 0.46,
        w * 0.25,
        color::hex(0xFFE08A, 255),
    );
}

/// Small round floating button with one icon.
fn floating_icon(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    icon: Icon,
    action: Action,
) {
    let [x, y, w, h] = rect;
    glass(ui, x, y, w, h, h * 0.5, None);
    ui.icon(icon, x + (w - 14.0) * 0.5, y + (h - 14.0) * 0.5, 14.0, my3_text());
    targets.push((rect, action));
}

fn page_icon(page: Page) -> Icon {
    match page {
        Page::Play => Icon::Play,
        Page::Mods => Icon::Mods,
        Page::Packs => Icon::Packs,
        Page::Shaders => Icon::Shaders,
        Page::Compiler => Icon::Terminal,
        Page::Installed => Icon::Installed,
        Page::Settings => Icon::Settings,
        Page::Skins => Icon::Skins,
    }
}

fn icon_action_button(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    bg: u32,
    icon: Icon,
    action: Action,
) {
    let [x, y, w, h] = rect;
    ui.rounded(x, y, w, h, 8.0, bg);
    ui.stroke_rounded(x, y, w, h, 8.0, 2.0, my3_border());
    let icon_size = 18.0;
    ui.icon(
        icon,
        x + (w - icon_size) * 0.5,
        y + (h - icon_size) * 0.5,
        icon_size,
        my3_text(),
    );
    targets.push((rect, action));
}

#[allow(clippy::too_many_arguments)]
fn draw_my3_progress_view(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    content_x: f32,
    content_w: f32,
    h: f32,
    title: &str,
    subtitle_left: &str,
    subtitle_right: &str,
    speed_label: &str,
    eta_label: &str,
    step_index: usize,
    steps: &[&str],
    fraction: f32,
    shimmer_phase: f32,
    stage_text: &str,
    paused: bool,
    pause_action: Action,
    cancel_action: Action,
) {
    use horizon_client::ui_theme::i18n;
    let clamped = fraction.clamp(0.0, 1.0);
    let pulse = (shimmer_phase * std::f32::consts::TAU).sin() * 0.5 + 0.5;

    let card_y = (h * 0.14).clamp(58.0, 88.0);
    let card_h = (h - card_y - 20.0).clamp(218.0, 326.0);
    ui.rounded(content_x, card_y, content_w, card_h, 14.0, my3_surface());
    ui.stroke_rounded(content_x, card_y, content_w, card_h, 14.0, 2.0, my3_border());

    let inner_x = content_x + 18.0;
    let inner_w = (content_w - 36.0).max(120.0);
    let cx = content_x + content_w * 0.5;

    // Top, centered: title and one quiet info line.
    let top_y = card_y + 14.0;
    let title_fit = ui.fit_text(Face::SemiBold, 17.0, title, inner_w * 0.8);
    let title_w = ui.measure(Face::SemiBold, 17.0, &title_fit);
    ui.text(Face::SemiBold, 17.0, cx - title_w * 0.5, top_y, my3_text(), &title_fit);
    let info_fit = ui.fit_text(Face::Regular, 11.5, subtitle_left, inner_w * 0.8);
    let info_w = ui.measure(Face::Regular, 11.5, &info_fit);
    ui.text(Face::Regular, 11.5, cx - info_w * 0.5, top_y + 24.0, my3_muted(), &info_fit);

    // Bottom row: Pause on the left, Cancel on the right, stage and step dots between them.
    let btn_h = 44.0;
    let cancel_w = 106.0;
    let pause_w = 114.0;
    let btn_y = card_y + card_h - 14.0 - btn_h;
    let cancel_x = inner_x + inner_w - cancel_w;
    let pause_x = inner_x;

    // Middle: ring around the LN mark, percent on the left, speed and time on the right.
    let ring_top = top_y + 46.0;
    let ring_area = (btn_y - 6.0 - ring_top).max(60.0);
    let ring_d = ring_area.clamp(84.0, 140.0);
    let cy = ring_top + ring_area * 0.5;
    let thick = 6.0;
    let radius = ring_d * 0.5 - thick * 0.5;
    let dots = 72;
    let track = color::with_alpha(my3_muted(), 0.22);
    let lit = my3_accent();
    for i in 0..dots {
        let t = i as f32 / dots as f32;
        let angle = -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::TAU;
        let px = cx + radius * angle.cos() - thick * 0.5;
        let py = cy + radius * angle.sin() - thick * 0.5;
        let on = (t + 0.5 / dots as f32) <= clamped;
        ui.rounded(px, py, thick, thick, thick * 0.5, if on { lit } else { track });
    }
    if !paused && clamped > 0.0 && clamped < 1.0 {
        let angle = -std::f32::consts::FRAC_PI_2 + clamped * std::f32::consts::TAU;
        let head = thick + 2.0 + pulse * 3.0;
        ui.rounded(
            cx + radius * angle.cos() - head * 0.5,
            cy + radius * angle.sin() - head * 0.5,
            head,
            head,
            head * 0.5,
            color::with_alpha(lit, 0.55),
        );
    }
    let mark_w = (ring_d * 0.56).clamp(40.0, 76.0);
    if !luminyx_mark(ui, cx - mark_w * 0.5, cy - mark_w * 0.448, mark_w) {
        ui.icon(
            if paused { Icon::Pause } else { Icon::Packs },
            cx - 14.0,
            cy - 14.0,
            28.0,
            my3_accent(),
        );
    }

    let pct_str = format!("{:.0}%", clamped * 100.0);
    let pct_w = ui.measure(Face::SemiBold, 32.0, &pct_str);
    let side_gap = 26.0;
    let left_edge = cx - ring_d * 0.5 - side_gap;
    ui.text(Face::SemiBold, 32.0, left_edge - pct_w, cy - 26.0, my3_text(), &pct_str);
    let amount = ui.fit_text(Face::Regular, 11.5, subtitle_right, (left_edge - inner_x).max(60.0));
    let amount_w = ui.measure(Face::Regular, 11.5, &amount);
    ui.text(Face::Regular, 11.5, left_edge - amount_w, cy + 14.0, my3_muted(), &amount);

    let right_edge = cx + ring_d * 0.5 + side_gap;
    let right_max = (inner_x + inner_w - right_edge).max(60.0);
    let speed_fit = ui.fit_text(Face::SemiBold, 18.0, speed_label, right_max);
    ui.text(Face::SemiBold, 18.0, right_edge, cy - 16.0, my3_accent(), &speed_fit);
    let eta_fit = ui.fit_text(Face::Regular, 12.0, eta_label, right_max);
    ui.text(Face::Regular, 12.0, right_edge, cy + 10.0, my3_muted(), &eta_fit);

    // Bottom center: stage text, step label, step dots.
    let mid_x = pause_x + pause_w + 12.0;
    let mid_w = (cancel_x - 12.0 - mid_x).max(40.0);
    let mid_cx = mid_x + mid_w * 0.5;
    let stage_line = if paused {
        format!("{} • {stage_text}", if i18n::indonesian() { "Dijeda" } else { "Paused" })
    } else {
        stage_text.to_owned()
    };
    let stage_fit = ui.fit_text(Face::Regular, 12.0, &stage_line, mid_w);
    let stage_w = ui.measure(Face::Regular, 12.0, &stage_fit);
    ui.text(Face::Regular, 12.0, mid_cx - stage_w * 0.5, btn_y + 1.0, my3_text(), &stage_fit);
    let count = steps.len().max(1);
    let shown = (step_index + 1).min(count);
    let step_name = steps
        .get(step_index.min(count - 1))
        .map(|name| i18n::tr(name).into_owned())
        .unwrap_or_default();
    let step_line = if i18n::indonesian() {
        format!("Langkah {shown} dari {count} • {step_name}")
    } else {
        format!("Step {shown} of {count} • {step_name}")
    };
    let step_fit = ui.fit_text(Face::Medium, 10.5, &step_line, mid_w);
    let step_w = ui.measure(Face::Medium, 10.5, &step_fit);
    ui.text(Face::Medium, 10.5, mid_cx - step_w * 0.5, btn_y + 18.0, my3_muted(), &step_fit);
    let spacing = 16.0;
    let dots_w = spacing * (count as f32 - 1.0);
    let dot_y = btn_y + 37.0;
    for idx in 0..count {
        let dx = mid_cx - dots_w * 0.5 + idx as f32 * spacing;
        let active = idx == step_index;
        let done = idx < step_index;
        let size = if active && !paused { 7.0 + pulse * 2.0 } else { 7.0 };
        let col = if done || active { my3_accent() } else { track };
        ui.rounded(dx - size * 0.5, dot_y - size * 0.5, size, size, size * 0.5, col);
    }

    let pause_rect = [pause_x, btn_y, pause_w, btn_h];
    ui.rounded(pause_rect[0], pause_rect[1], pause_rect[2], pause_rect[3], 22.0, my3_pause_bg());
    ui.stroke_rounded(pause_rect[0], pause_rect[1], pause_rect[2], pause_rect[3], 22.0, 2.0, my3_accent());
    ui.icon(
        if paused { Icon::Play } else { Icon::Pause },
        pause_rect[0] + 16.0,
        pause_rect[1] + 14.0,
        16.0,
        my3_accent(),
    );
    ui.text(
        Face::SemiBold,
        13.0,
        pause_rect[0] + 40.0,
        pause_rect[1] + 13.0,
        my3_text(),
        if paused { "Resume" } else { "Pause" },
    );
    targets.push((pause_rect, pause_action));

    let cancel_rect = [cancel_x, btn_y, cancel_w, btn_h];
    ui.rounded(cancel_rect[0], cancel_rect[1], cancel_rect[2], cancel_rect[3], 22.0, my3_cancel_bg());
    ui.stroke_rounded(
        cancel_rect[0],
        cancel_rect[1],
        cancel_rect[2],
        cancel_rect[3],
        22.0,
        2.0,
        horizon_client::ui_theme::active_theme().danger,
    );
    ui.icon(
        Icon::Close,
        cancel_rect[0] + 14.0,
        cancel_rect[1] + 14.0,
        16.0,
        my3_text(),
    );
    ui.text(
        Face::SemiBold,
        12.5,
        cancel_rect[0] + 38.0,
        cancel_rect[1] + 13.0,
        my3_text(),
        "Cancel",
    );
    targets.push((cancel_rect, cancel_action));
}

impl Launcher {
    /// The same spatial focus algorithm as the game's controller menus.
    pub(super) fn navigate(&mut self, key: &KeyEvent) -> bool {
        self.navigate_key(&key.logical_key)
    }
    pub(super) fn navigate_key(&mut self, key: &winit::keyboard::Key) -> bool {
        use horizon_client::gamepad::{self, Button};
        use winit::keyboard::{Key, NamedKey};
        if self.pending_focus.is_some() {
            return true;
        }
        if self.catalog.editing.is_some() || self.targets.is_empty() {
            return false;
        }
        let button = match key {
            Key::Named(NamedKey::ArrowUp) => Button::DPadUp,
            Key::Named(NamedKey::ArrowDown) => Button::DPadDown,
            Key::Named(NamedKey::ArrowLeft) => Button::DPadLeft,
            Key::Named(NamedKey::ArrowRight) => Button::DPadRight,
            Key::Named(NamedKey::Tab) => {
                self.focus = Some(self.focus.map_or(0, |i| (i + 1) % self.targets.len()));
                return true;
            }
            _ => return false,
        };
        if matches!(button, Button::DPadUp | Button::DPadDown)
            && let Some((_, action)) = self.focus.and_then(|i| self.targets.get(i))
            && let Some(index) = self.list_targets.iter().position(|(_, a)| a == action)
        {
            let rects: Vec<_> = self.list_targets.iter().map(|(r, _)| *r).collect();
            if let Some(next) = gamepad::focus_step_strict(rects[index], button, &rects)
                && let Some(view) = self.list_view
            {
                let (rect, action) = self.list_targets[next];
                let scroll = if let Some(chooser) = &mut self.chooser {
                    &mut chooser.scroll
                } else if let Some(modal) = &mut self.catalog.project_modal {
                    &mut modal.scroll
                } else {
                    &mut self.catalog.scroll
                };
                *scroll = super::gesture::reveal(*scroll, rect, view);
                self.pending_focus = Some(action);
                self.focus = None;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
                return true;
            }
        }
        self.focus = Some(
            if let Some(index) = self.focus.filter(|i| *i < self.targets.len()) {
                let rects: Vec<_> = self.targets.iter().map(|(rect, _)| *rect).collect();
                gamepad::focus_step_rect(rects[index], button, &rects).unwrap_or(index)
            } else {
                0
            },
        );
        true
    }

    pub(super) fn draw_pages(&mut self) -> Result<()> {
        // Page drawing borrows `self` mutably (settings and the project modal do), so lend the
        // renderer and its resources out as plain locals while the frame is built, and put them
        // back whatever the result is.
        let Some(mut r) = self.renderer.take() else {
            return Ok(());
        };
        let Some(gui) = self.gui.take() else {
            self.renderer = Some(r);
            return Ok(());
        };
        let result = self.draw_pages_with(&mut r, &gui);
        if result.is_ok() {
            crate::android::first_frame_shown();
        }
        self.renderer = Some(r);
        self.gui = Some(gui);
        result
    }

    /// Draws one launcher frame with the renderer lent out (see `draw_pages`).
    fn draw_pages_with(&mut self, r: &mut Renderer, gui: &game::UiResources) -> Result<()> {
        if r.suspended {
            return Ok(());
        }
        custom_background_poll(&self.home, self.catalog.config.theme.custom_blur);
        if let Some(error) = take_background_error() {
            self.catalog.status = error;
        }
        horizon_client::ui_theme::set_custom_background_dim(self.catalog.config.theme.custom_dim);
        self.targets.clear();
        SLIDER_TRACK_TARGETS.with(|t| t.borrow_mut().clear());
        self.list_targets.clear();
        self.list_view = None;

        // Fullscreen MCPE + GoyControl Editor with Draggable Floating Menu Pod
        if let Some(tc) = &mut self.control_editor {
            let game_home = self.catalog.config.game_home(&self.home);
            let prev_cwd = std::env::current_dir().ok();
            let _ = std::env::set_current_dir(&game_home);
            let mut b = HudBatch::new([r.config.width, r.config.height]);
            tc.viewport(r.config.width, r.config.height);
            let profile_name = tc.settings.active_profile.clone();
            horizon_client::touch_ui::draw_hud_editor(tc, &mut b, &gui.atlas, &profile_name, None);
            if let Some(prev) = prev_cwd {
                let _ = std::env::set_current_dir(prev);
            }
            if !r.render(&game::loading_frame(&b))? && !b.patches.is_empty() {
                horizon_client::ui_theme::reset_atlas();
            }
            return Ok(());
        }

        let mut b = HudBatch::new([r.config.width, r.config.height]);
        let mut ui = Ui::mobile(&gui.atlas, &mut b, (0.0, 0.0));
        // Keep ui.w and ui.h synchronized with Launcher::ui_density(). When the soft keyboard is
        // active, compute ime_top_dp and bias scroll offsets / modal Y positions instead of shrinking ui.h.
        let ime_top_dp = if self.catalog.editing.is_some() {
            crate::native_ime::viewport_bottom()
                .map(|bottom_px| (bottom_px as f32 / ui.density).clamp(110.0, ui.h))
        } else {
            None
        };
        let (w, h) = (ui.w, ui.h);
        let active_th = horizon_client::ui_theme::active_theme();
        ui.draw_theme_background(0.0, 0.0, w, h, &active_th);

        // ---- Floating navigation pills at the top ----
        let account_name = self
            .login
            .profile
            .clone()
            .unwrap_or_else(|| self.catalog.config.name.clone());
        let nav_y = 8.0;
        let nav_h = 30.0;
        let nav_gap = 5.0;
        let mut nav_widths: Vec<f32> = Page::ALL
            .iter()
            .map(|p| ui.measure(Face::SemiBold, 11.0, p.name()) + 24.0)
            .collect();
        let gaps = nav_gap * (Page::ALL.len() as f32 - 1.0);
        let natural: f32 = nav_widths.iter().sum();
        let room = (w - 16.0 - gaps).max(160.0);
        if natural > room {
            for width in &mut nav_widths {
                *width *= room / natural;
            }
        }
        let mut nav_x = (w - nav_widths.iter().sum::<f32>() - gaps) * 0.5;
        let nav_rects: Vec<[f32; 4]> = nav_widths
            .iter()
            .map(|width| {
                let rect = [nav_x, nav_y, *width, nav_h];
                nav_x += *width + nav_gap;
                rect
            })
            .collect();
        let selected_idx = Page::ALL
            .iter()
            .position(|p| *p == self.catalog.page)
            .unwrap_or(0);
        let has_any_modal = self.catalog.project_modal.is_some()
            || self.catalog.fm_modal.is_some()
            || self.chooser.is_some()
            || self.login.visible
            || self.exit_confirmation;
        self.anim.step(
            self.catalog.page,
            self.catalog.settings_category,
            nav_rects[selected_idx][0],
            has_any_modal,
            self.catalog.sections,
        );
        for rect in &nav_rects {
            glass(&mut ui, rect[0], rect[1], rect[2], rect[3], 15.0, None);
        }
        // `nav_pill_y` holds the indicator's position along the bar.
        glass(
            &mut ui,
            self.anim.nav_pill_y,
            nav_y,
            nav_widths[selected_idx],
            nav_h,
            15.0,
            Some(my3_accent()),
        );
        if nav_rects[0][0] >= 58.0 {
            luminyx_mark(&mut ui, 14.0, nav_y - 3.0, 38.0);
        }
        for (i, page) in Page::ALL.iter().enumerate() {
            let rect = nav_rects[i];
            let selected = *page == self.catalog.page;
            let face = if selected { Face::SemiBold } else { Face::Medium };
            let fg = if selected { my3_on_accent() } else { my3_text() };
            let label = ui.fit_text(face, 11.0, page.name(), rect[2] - 6.0);
            let label_w = ui.measure(face, 11.0, &label);
            ui.text(
                face,
                11.0,
                rect[0] + (rect[2] - label_w) * 0.5,
                rect[1] + 7.0,
                fg,
                &label,
            );
            self.targets.push((rect, Action::Page(*page)));
        }

        // ---- Main Content Area above the navigation bar ----
        let content_gap = if w < 440.0 { 12.0 } else { 24.0 };
        let content_x = content_gap;
        let content_w = (w - content_gap * 2.0).max(160.0);
        let compact = content_w < 430.0;
        let page = self.catalog.page;
        // Pages lay themselves out above the account row; modals use the whole screen.
        let full_h = h;
        let h = full_h - 46.0;
        ui.h = h;
        let slide_y = self.anim.page_slide * 0.35;
        ui.set_stagger_transition(self.anim.page_fade, content_x, 52.0);

        // When any catalog item (Mod, Pack, Shader) is downloading/installing, take the entire
        // middle screen to show the MY3 downloading view with Speed, ETA, and Steps.
        if let Some((source_id, _)) = self
            .catalog
            .downloading
            .as_ref()
            .filter(|_| self.catalog.busy())
        {
            let frac = self.catalog.progress_fraction().clamp(0.0, 1.0);
            self.anim.progress_smooth += (frac - self.anim.progress_smooth) * 0.25;
            let smooth_frac = self.anim.progress_smooth.clamp(0.04, 1.0);
            let total_mib = f64::from(self.catalog.downloading_size_mib.max(1.0));
            let done_mib = (total_mib * f64::from(frac)).clamp(0.0, total_mib);
            let title = if self.catalog.downloading_title.is_empty() {
                loc("Downloading add-on...", "Mengunduh add-on...")
            } else {
                format!("{} {}", loc("Installing", "Memasang"), self.catalog.downloading_title)
            };
            let sub_left = format!(
                "Minecraft 26.3 • {} • {} {}",
                source_id.label(),
                loc("Profile", "Profil"),
                self.catalog.config.profile + 1
            );
            let sub_right = format!("{done_mib:.1} / {total_mib:.1} MiB ({:.0}%)", frac * 100.0);
            let stage = self.catalog.progress_stage();
            let step_idx = if frac < 0.15 {
                0
            } else if frac < 0.72 {
                1
            } else if frac < 0.92 {
                2
            } else {
                3
            };
            draw_my3_progress_view(
                &mut ui,
                &mut self.targets,
                content_x,
                content_w,
                h,
                &title,
                &sub_left,
                &sub_right,
                &self.catalog.transfer.speed_label(),
                &self.catalog.transfer.eta_label(done_mib, total_mib),
                step_idx,
                &["Resolve", "Download", "Verify", "Install"],
                smooth_frac,
                self.anim.shimmer_phase,
                &stage,
                self.catalog.is_paused(),
                Action::PauseCatalogDownload,
                Action::CancelCatalogDownload,
            );
        } else if page == Page::Play {
            use horizon_client::official_install::InstallStage;
            let installed = horizon_client::official_install::ready(&self.home);
            let installing = self.worker.is_some();
            let progress = *self
                .install
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if installing {
                let current = InstallStage::ALL
                    .iter()
                    .position(|s| *s == progress.stage)
                    .unwrap_or(0);
                let fraction = if progress.total > 0 {
                    progress.done as f32 / progress.total as f32
                } else {
                    0.0
                };
                let overall = ((current as f32 + fraction.clamp(0.0, 1.0)) / 6.0).clamp(0.02, 1.0);
                self.anim.progress_smooth += (overall - self.anim.progress_smooth) * 0.25;
                let smooth_overall = self.anim.progress_smooth.clamp(0.02, 1.0);
                let (done_mib, total_mib) =
                    if progress.stage == InstallStage::Download && progress.total > 0 {
                        (
                            progress.done as f64 / 1_048_576.0,
                            progress.total as f64 / 1_048_576.0,
                        )
                    } else {
                        (55.3 * f64::from(overall), 55.3)
                    };
                let paused = self.install_paused.load(Ordering::Relaxed);
                self.install_transfer.observe(done_mib, paused);
                let sub_left = format!(
                    "Minecraft 26.3 • {} {}",
                    loc("Profile", "Profil"),
                    self.catalog.config.profile + 1
                );
                let sub_right = format!(
                    "{done_mib:.1} / {total_mib:.1} MiB ({:.0}%)",
                    overall * 100.0
                );
                let stage_text = match progress.stage {
                    InstallStage::Download => {
                        if horizon_client::ui_theme::i18n::indonesian() {
                            "Mengunduh client.jar Java Edition 26.3"
                        } else {
                            "Downloading Java Edition 26.3 client.jar"
                        }
                    }
                    other => other.label(),
                };
                draw_my3_progress_view(
                    &mut ui,
                    &mut self.targets,
                    content_x,
                    content_w,
                    h,
                    "Getting your game ready",
                    &sub_left,
                    &sub_right,
                    &self.install_transfer.speed_label(),
                    &self.install_transfer.eta_label(done_mib, total_mib),
                    current,
                    &[
                        "Manifest",
                        "Metadata",
                        "Client JAR",
                        "Verify",
                        "Extract",
                        "Ready",
                    ],
                    smooth_overall,
                    self.anim.shimmer_phase,
                    stage_text,
                    paused,
                    Action::PauseInstall,
                    Action::CancelInstall,
                );
            } else {
                // Home: title in the middle, skin on the left, Play floating at the bottom.
                let center_x = w * 0.5;

                // "LumiNyx" in a blue-to-violet gradient with a soft glow, "LAUNCHER" spaced below.
                let word_size = if compact { 38.0 } else { 52.0 };
                let breath = (self.anim.shimmer_phase * std::f32::consts::TAU).sin();
                let word_y = (full_h * 0.40 + slide_y - 16.0).max(74.0) + breath * 1.5;
                let glyphs: Vec<(String, f32)> = "LumiNyx"
                    .chars()
                    .map(|c| {
                        let text = c.to_string();
                        let width = ui.measure(Face::SemiBold, word_size, &text);
                        (text, width)
                    })
                    .collect();
                let word_w: f32 = glyphs.iter().map(|g| g.1).sum();
                let word_x = center_x - word_w * 0.5;
                let glow = color::with_alpha(color::hex(0xB48CFF, 255), 0.14 + 0.06 * breath);
                for (dx, dy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
                    let mut gx = word_x + dx;
                    for (text, width) in &glyphs {
                        ui.text(Face::SemiBold, word_size, gx, word_y + dy, glow, text);
                        gx += width;
                    }
                }
                let (from, to) = (color::hex(0x9BE7FF, 255), color::hex(0xF0A8FF, 255));
                let steps = (glyphs.len().max(2) - 1) as f32;
                let mut gx = word_x;
                for (i, (text, width)) in glyphs.iter().enumerate() {
                    let base = mix_color(from, to, i as f32 / steps);
                    // A soft highlight sweeps across the letters, one pass per cycle.
                    let sweep = self.anim.shimmer_phase * (glyphs.len() as f32 + 4.0) - 2.0;
                    let near = (1.0 - (i as f32 - sweep).abs() / 2.0).clamp(0.0, 1.0);
                    let tint = mix_color(base, color::hex(0xFFFFFF, 255), near * 0.55);
                    ui.text(Face::SemiBold, word_size, gx, word_y, tint, text);
                    gx += width;
                }
                let sub_size = if compact { 10.0 } else { 11.5 };
                let sub_gap = sub_size * 0.62;
                let sub: Vec<(String, f32)> = "LAUNCHER"
                    .chars()
                    .map(|c| {
                        let text = c.to_string();
                        let width = ui.measure(Face::Medium, sub_size, &text);
                        (text, width)
                    })
                    .collect();
                let sub_w: f32 =
                    sub.iter().map(|g| g.1).sum::<f32>() + sub_gap * (sub.len() as f32 - 1.0);
                let sub_y = word_y + word_size * 1.28;
                let mut sx = center_x - sub_w * 0.5;
                let sub_color = color::hex(0xC3CCFF, 255);
                for (text, width) in &sub {
                    ui.text(Face::Medium, sub_size, sx, sub_y, color::with_alpha(sub_color, 0.9), text);
                    sx += width + sub_gap;
                }
                let line_y = sub_y + sub_size * 0.75;
                let line_w = if compact { 26.0 } else { 40.0 };
                ui.rounded(
                    center_x - sub_w * 0.5 - 14.0 - line_w,
                    line_y,
                    line_w,
                    1.0,
                    0.5,
                    color::with_alpha(sub_color, 0.55),
                );
                ui.rounded(
                    center_x + sub_w * 0.5 + 14.0,
                    line_y,
                    line_w,
                    1.0,
                    0.5,
                    color::with_alpha(sub_color, 0.55),
                );

                if w >= 620.0 {
                    let skin_h = (full_h * 0.42).clamp(120.0, 180.0);
                    let skin_w = skin_h * 0.8;
                    let skin_x = 36.0;
                    let skin_y = full_h - 56.0 - skin_h;
                    self.wardrobe.tick(true);
                    let walk = self.wardrobe.walk_offset();
                    // A finger dragging on the character turns it; a tap still opens Skins.
                    self.wardrobe.set_rect(if walk < 0.02 {
                        [skin_x, skin_y, skin_w, skin_h]
                    } else {
                        [0.0; 4]
                    });
                    let dx = -(skin_x + skin_w + 24.0) * walk;
                    self.wardrobe
                        .draw_character(&mut ui, skin_x + dx, skin_y, skin_w, skin_h);
                    if walk < 0.02 {
                        self.targets
                            .push(([skin_x, skin_y, skin_w, skin_h], Action::Page(Page::Skins)));
                    }
                } else {
                    self.wardrobe.set_rect([0.0; 4]);
                }

                let is_launching = self.launching || self.session_worker.is_some();
                let play_w = if installed {
                    168.0
                } else if compact {
                    200.0
                } else {
                    240.0
                };
                let play_h = 40.0;
                let play_x = center_x - play_w * 0.5;
                let play_y = full_h - 66.0;
                let play_label = if is_launching && installed {
                    "Launching..."
                } else if installed {
                    "PLAY"
                } else if self.error.is_some() {
                    "Retry installation"
                } else {
                    "Download Minecraft 26.3"
                };
                // Soft breathing glow behind the Play button.
                let glow = (horizon_client::ui_theme::motion::ambient_time() * 2.2).sin() * 0.5 + 0.5;
                for ring in 1..=3 {
                    let spread = ring as f32 * 2.5;
                    ui.rounded(
                        play_x - spread,
                        play_y - spread,
                        play_w + spread * 2.0,
                        play_h + spread * 2.0,
                        20.0 + spread,
                        color::with_alpha(my3_accent(), 0.03 + 0.04 * glow),
                    );
                }
                ui.rounded(play_x, play_y, play_w, play_h, 20.0, my3_accent());
                let text_w = ui.measure(Face::SemiBold, 14.0, play_label);
                let icon_w = if installed && !is_launching { 18.0 } else { 0.0 };
                let text_x = center_x - (text_w + icon_w) * 0.5;
                if icon_w > 0.0 {
                    ui.icon(Icon::Play, text_x, play_y + 13.0, 13.0, my3_on_accent());
                }
                ui.text(
                    Face::SemiBold,
                    14.0,
                    text_x + icon_w,
                    play_y + 11.0,
                    my3_on_accent(),
                    play_label,
                );
                if !(is_launching && installed) {
                    self.targets
                        .push(([play_x, play_y, play_w, play_h], Action::Play));
                    let chev = [play_x + play_w + 8.0, play_y, play_h, play_h];
                    ui.rounded(chev[0], chev[1], chev[2], chev[3], 20.0, my3_surface());
                    ui.stroke_rounded(chev[0], chev[1], chev[2], chev[3], 20.0, 1.0, my3_border());
                    ui.icon(Icon::ChevronDown, chev[0] + 13.0, chev[1] + 13.0, 14.0, my3_text());
                    self.targets.push((chev, Action::Profile));
                }
                if self
                    .anim
                    .worlds_at
                    .is_none_or(|t| t.elapsed().as_secs() >= 15)
                {
                    let saves = self.catalog.config.game_home(&self.home).join("saves");
                    self.anim.worlds = std::fs::read_dir(saves).map_or(0, |entries| {
                        entries
                            .filter_map(|e| e.ok())
                            .filter(|e| e.path().is_dir())
                            .count()
                    });
                    self.anim.worlds_at = Some(std::time::Instant::now());
                }
                let sub = format!(
                    "Minecraft 26.3 • {} {} • {} {} • {}",
                    loc("Profile", "Profil"),
                    self.catalog.config.profile + 1,
                    self.anim.worlds,
                    loc("worlds", "dunia"),
                    self.catalog.config.renderer.label()
                );
                let sub_w = ui.measure(Face::Regular, 10.0, &sub);
                ui.text(
                    Face::Regular,
                    10.0,
                    center_x - sub_w * 0.5,
                    full_h - 20.0,
                    my3_muted(),
                    &sub,
                );

                // Quick chips in the bottom-right corner.
                let renderer_tag = self.catalog.config.renderer.label().to_owned();
                let fps_tag = if self.catalog.config.battery_perf_mode {
                    "60 Hz"
                } else if self.catalog.config.max_fps_mode {
                    "Max FPS"
                } else {
                    "120 Hz"
                };
                let chips_y = full_h - 42.0;
                let room_right = w - (play_x + play_w + play_h + 16.0) - 12.0;
                let mut right = w - 12.0;
                let quick = [right - 32.0, chips_y, 32.0, 30.0];
                floating_icon(&mut ui, &mut self.targets, quick, Icon::MenuEquals, Action::OpenControlEditor);
                right -= 38.0;
                if room_right >= 108.0 {
                    let pad = [right - 32.0, chips_y, 32.0, 30.0];
                    floating_icon(
                        &mut ui,
                        &mut self.targets,
                        pad,
                        Icon::Gamepad,
                        Action::SettingsCat(SettingsCategory::Controls),
                    );
                    right -= 38.0;
                }
                for (label, action) in [
                    (fps_tag, Action::ToggleMaxFpsMode),
                    (renderer_tag.as_str(), Action::Renderer),
                ] {
                    let chip_w = ui.measure(Face::Medium, 11.0, label) + 22.0;
                    if right - chip_w < play_x + play_w + play_h + 16.0 {
                        break;
                    }
                    floating_pill(
                        &mut ui,
                        &mut self.targets,
                        [right - chip_w, chips_y, chip_w, 30.0],
                        label,
                        action,
                    );
                    right -= chip_w + 6.0;
                }
            }
        } else if page == Page::Skins {
            self.wardrobe.draw(
                &mut ui,
                &mut self.targets,
                self.catalog.scroll,
                12.0,
                w - 24.0,
                46.0 + slide_y,
            );
            self.list_view = Some(self.wardrobe.view);
            self.catalog.scroll = self.catalog.scroll.min(self.wardrobe.view[2]);
        } else if page.is_catalog() {
            // Search as you type: once the text has rested for a moment, search without the button.
            if self.catalog.query != self.anim.live_query {
                self.anim.live_query = self.catalog.query.clone();
                self.anim.live_query_at = Some(std::time::Instant::now());
            } else if self
                .anim
                .live_query_at
                .is_some_and(|t| t.elapsed().as_millis() >= 650)
            {
                self.anim.live_query_at = None;
                self.catalog.offset = 0;
                self.catalog.scroll = 0.0;
                self.catalog.browse(&self.home);
            }
            // One toolbar row: source (shaders), search, search button, folder, import.
            let tool_y = 48.0 + slide_y;
            let tool_h = 30.0;
            let gap = 6.0;
            let mut tool_x = content_x;
            if page == Page::Shaders {
                use crate::shader_catalog::Origin;
                let seg_w = if compact { 66.0 } else { 80.0 };
                for (i, origin) in [Origin::Horizon, Origin::Modrinth].into_iter().enumerate() {
                    let rect = [tool_x, tool_y, seg_w, tool_h];
                    let active = self.catalog.config.shader_source == origin;
                    ui.m3_connected_segment(rect, i, 2, origin.source().label(), active, None);
                    self.targets.push((rect, Action::ShaderSource(origin)));
                    tool_x += seg_w + 2.0;
                }
                tool_x += gap - 2.0;
            }
            let kind = match page {
                Page::Mods => horizon_client::content_files::Kind::Mods,
                Page::Shaders => horizon_client::content_files::Kind::Shaders,
                _ => horizon_client::content_files::Kind::Packs,
            };
            let search_btn_w = if page == Page::Mods
                && self.catalog.query.trim().starts_with("https://")
            {
                96.0
            } else {
                58.0
            };
            let folder_w = if compact { 54.0 } else { 84.0 };
            let import_w = if compact { 54.0 } else { 80.0 };
            let field_w = (content_x + content_w
                - tool_x
                - search_btn_w
                - folder_w
                - import_w
                - gap * 3.0)
                .max(80.0);
            let search_hint = if page == Page::Mods {
                "Cari mod atau tempel link .hmod..."
            } else {
                "Cari..."
            };
            let search_rect = ui.text_field(
                tool_x,
                tool_y,
                field_w,
                tool_h,
                "",
                &self.catalog.query,
                search_hint,
                self.catalog.editing == Some("search"),
            );
            self.targets.push((search_rect, Action::Field("search")));
            let mut bx = tool_x + field_w + gap;
            let search_label = if page == Page::Mods
                && self.catalog.query.trim().starts_with("https://")
            {
                "Import .hmod"
            } else {
                "Cari"
            };
            button(
                &mut ui,
                &mut self.targets,
                [bx, tool_y, search_btn_w, tool_h],
                search_label,
                Action::Search,
                true,
            );
            bx += search_btn_w + gap;
            button(
                &mut ui,
                &mut self.targets,
                [bx, tool_y, folder_w, tool_h],
                if compact { "Folder" } else { "Buka folder" },
                Action::OpenFolder(kind),
                false,
            );
            bx += folder_w + gap;
            button(
                &mut ui,
                &mut self.targets,
                [bx, tool_y, import_w, tool_h],
                if self.catalog.lumi_tab && page == Page::Mods {
                    if compact { "Impor" } else { "Impor .hmod" }
                } else if compact {
                    "Import"
                } else {
                    "Import file"
                },
                Action::Import(kind),
                false,
            );
            let status_line = self.error.as_deref().unwrap_or(&self.catalog.status);
            let has_status = false;
            if has_status {
                let fitted_status = ui.fit_text(Face::Regular, 10.0, status_line, content_w);
                ui.text(
                    Face::Regular,
                    10.0,
                    content_x,
                    tool_y + tool_h + 3.0,
                    my3_muted(),
                    &fitted_status,
                );
            }

            let finished: Vec<&'static str> = PREPARING_MODS.with(|p| {
                let mut p = p.borrow_mut();
                let done: Vec<&'static str> = p
                    .iter()
                    .filter(|(_, t)| t.elapsed().as_secs_f32() >= PREPARE_SECS)
                    .map(|(m, _)| *m)
                    .collect();
                p.retain(|(_, t)| t.elapsed().as_secs_f32() < PREPARE_SECS);
                done
            });
            for id in finished {
                let _ = self.toggle_bundled_mod(id);
            }

            let lumi_tab = page == Page::Mods && self.catalog.lumi_tab;
            let bundled: Vec<_> = if page == Page::Mods {
                let query = self.catalog.query.trim().to_lowercase();
                horizon_client::mod_list::ANDROID_BUNDLED
                    .into_iter()
                    .filter(|(id, title, _)| {
                        // The "LumiNyx Mod setting" tab has only its own mods; the other tab has the rest.
                        LUMI_MODS.contains(id) == lumi_tab
                            && (query.is_empty()
                                || id.contains(&query)
                                || title.to_lowercase().contains(&query))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let catalog_rows: Vec<_> = self
                .catalog
                .results
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    !lumi_tab
                        && !(page == Page::Mods
                        && p.source == crate::browser::SourceId::Horizon
                        && horizon_client::mod_list::ANDROID_BUNDLED
                            .iter()
                            .any(|(id, _, _)| *id == p.id))
                })
                .collect();
            let is_horizon_paged = page == Page::Mods
                || (page == Page::Shaders
                    && self.catalog.config.shader_source == crate::shader_catalog::Origin::Horizon);
            let total_horizon_items = bundled.len() + catalog_rows.len();
            let total_pages = if is_horizon_paged {
                total_horizon_items
                    .div_ceil(crate::catalog::CATALOG_PAGE_SIZE)
                    .max(1)
            } else {
                1
            };
            if is_horizon_paged {
                let max_offset = (total_pages - 1) * crate::catalog::CATALOG_PAGE_SIZE;
                if self.catalog.offset > max_offset {
                    self.catalog.offset = max_offset;
                }
            }
            let page_start = if is_horizon_paged {
                self.catalog.offset.min(total_horizon_items)
            } else {
                0
            };
            let page_end = if is_horizon_paged {
                (page_start + crate::catalog::CATALOG_PAGE_SIZE).min(total_horizon_items)
            } else {
                catalog_rows.len().min(crate::catalog::CATALOG_PAGE_SIZE)
            };
            let bundled_start = page_start.min(bundled.len());
            let bundled_end = page_end.min(bundled.len());
            let page_bundled = &bundled[bundled_start..bundled_end];
            let cat_start = page_start.saturating_sub(bundled.len()).min(catalog_rows.len());
            let cat_end = page_end.saturating_sub(bundled.len()).min(catalog_rows.len());
            let page_catalog_rows = &catalog_rows[cat_start..cat_end];

            // Glass cards in a grid: three across on wide screens, two on medium, one when narrow.
            let cols: usize = if content_w >= 620.0 {
                3
            } else if content_w >= 400.0 {
                2
            } else {
                1
            };
            let card_gap = 10.0;
            let card_w = (content_w - card_gap * (cols as f32 - 1.0)) / cols as f32;
            let card_h = 114.0;
            let row_h = card_h + card_gap;
            let row_count = (page_bundled.len() + page_catalog_rows.len()).div_ceil(cols);
            // The Mods page has two tabs under the search row.
            let tabs_h = if page == Page::Mods { 42.0 } else { 0.0 };
            let top = tool_y + tool_h + tabs_h + if has_status { 18.0 } else { 8.0 };
            let bottom = h - 2.0;
            let max_scroll = (row_count as f32 * row_h - (bottom - top)).max(0.0);
            self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
            self.list_view = Some([top, bottom, max_scroll]);

            if page == Page::Mods {
                let tab_y = tool_y + tool_h + 6.0;
                let tab_w = ((content_w - gap) * 0.5).clamp(90.0, 220.0);
                button(
                    &mut ui,
                    &mut self.targets,
                    [content_x, tab_y, tab_w, 34.0],
                    &loc("All mods", "Semua mod"),
                    Action::LumiTab(false),
                    !lumi_tab,
                );
                button(
                    &mut ui,
                    &mut self.targets,
                    [content_x + tab_w + gap, tab_y, tab_w, 34.0],
                    "LumiNyx Mod setting",
                    Action::LumiTab(true),
                    lumi_tab,
                );
            }

            let fallback_icon = page_icon(page);
            ui.set_clip(Some([
                content_x - 2.0,
                top,
                content_w + 4.0,
                (bottom - top).max(1.0),
            ]));

            for (slot, (id, title, description)) in page_bundled.iter().enumerate() {
                let x = content_x + (slot % cols) as f32 * (card_w + card_gap);
                let y = top + (slot / cols) as f32 * row_h - self.catalog.scroll;
                let enabled = self.catalog.bundled_enabled.contains(*id);
                let card_rect = [x, y, card_w, card_h - 40.0];
                let btn_rect = [x + 8.0, y + card_h - 36.0, card_w - 16.0, 28.0];
                self.list_targets
                    .push((card_rect, Action::OpenBundledProject(id)));
                self.list_targets
                    .push((btn_rect, Action::ToggleBundled(id)));
                if y + card_h < top || y > bottom {
                    continue;
                }
                glass(&mut ui, x, y, card_w, card_h, 14.0, None);
                if enabled {
                    ui.stroke_rounded(x, y, card_w, card_h, 14.0, 1.5, my3_accent());
                }

                // Project icon: fetched Modrinth PFP if available, else a vector icon badge.
                let drawn_icon = if let Some((iw, ih, rgba)) = self.catalog.icons.get(*id) {
                    ui.image(id, *iw, *ih, rgba, x + 10.0, y + 10.0, 36.0, 36.0)
                } else {
                    false
                };
                if !drawn_icon {
                    ui.rounded(x + 10.0, y + 10.0, 36.0, 36.0, 10.0, my3_accent_soft());
                    ui.icon(fallback_icon, x + 19.0, y + 19.0, 18.0, my3_accent());
                }
                if *id == "voicechat" {
                    // The setup's author logo on the icon's corner, like in the detail dialog.
                    let (bx, by, bs) = (x + 10.0 + 36.0 - 14.0, y + 10.0 + 36.0 - 14.0, 18.0);
                    ui.rounded(bx - 1.5, by - 1.5, bs + 3.0, bs + 3.0, (bs + 3.0) * 0.5, my3_surface());
                    nyxraa_badge(&mut ui, bx, by, bs);
                }

                let text_max = (card_w - 66.0).max(60.0);
                let fitted_title = ui.fit_text(Face::SemiBold, 12.0, title, text_max);
                // The voice chat card always uses the launcher's own text, in its language; the
                // saved online summary (from an older install) must not replace it.
                let voice_desc;
                let rich_desc: &str = if *id == "voicechat" {
                    voice_desc = loc(
                        "Proximity voice chat with groups; press V in game. Settings by Nyxraa",
                        "Voice chat jarak dekat dengan grup; tekan V di game. Setelan oleh Nyxraa",
                    );
                    &voice_desc
                } else {
                    self.catalog
                        .enriched_summaries
                        .get(*id)
                        .map_or(*description, String::as_str)
                };
                let summary = ui.fit_text(Face::Regular, 10.0, rich_desc, card_w - 20.0);
                ui.text(
                    Face::SemiBold,
                    12.5,
                    x + 54.0,
                    y + 18.0,
                    my3_text(),
                    &fitted_title,
                );
                ui.text(
                    Face::Regular,
                    10.0,
                    x + 10.0,
                    y + 54.0,
                    my3_muted(),
                    &summary,
                );
                if let Some(c) = ui.clip_rect(card_rect) {
                    self.targets.push((c, Action::OpenBundledProject(id)));
                }
                let prep = prepare_progress(id);
                let prep_label = format!("Menyiapkan {}%", (prep.unwrap_or(0.0) * 100.0) as u32);
                button(
                    &mut ui,
                    &mut self.targets,
                    btn_rect,
                    if prep.is_some() {
                        prep_label.as_str()
                    } else if lumi_tab {
                        if enabled { "Terunduh" } else { "Unduh" }
                    } else if enabled {
                        "Installed"
                    } else {
                        "Install"
                    },
                    Action::ToggleBundled(id),
                    !enabled,
                );
                if let Some(frac) = prep {
                    ui.rounded(
                        btn_rect[0] + 6.0,
                        btn_rect[1] + btn_rect[3] - 5.0,
                        ((btn_rect[2] - 12.0) * frac).max(2.0),
                        3.0,
                        1.5,
                        my3_accent(),
                    );
                }
            }

            for (index, &(i, p)) in page_catalog_rows.iter().enumerate() {
                let slot = index + page_bundled.len();
                let x = content_x + (slot % cols) as f32 * (card_w + card_gap);
                let y = top + (slot / cols) as f32 * row_h - self.catalog.scroll;
                let download = self.catalog.download_label(p);
                let card_rect = [x, y, card_w, card_h - 40.0];
                let btn_rect = [x + 8.0, y + card_h - 36.0, card_w - 16.0, 28.0];
                self.list_targets.push((card_rect, Action::OpenProject(i)));
                if download.is_none() {
                    self.list_targets.push((btn_rect, Action::Install(i)));
                }
                if y + card_h < top || y > bottom {
                    continue;
                }
                glass(&mut ui, x, y, card_w, card_h, 14.0, None);

                // Project icon: fetched RGBA icon if ready, else a vector icon badge.
                let drawn_icon = if let Some((iw, ih, rgba)) = self.catalog.icons.get(&p.id) {
                    ui.image(&p.id, *iw, *ih, rgba, x + 10.0, y + 10.0, 36.0, 36.0)
                } else {
                    false
                };
                if !drawn_icon {
                    ui.rounded(x + 10.0, y + 10.0, 36.0, 36.0, 10.0, my3_accent_soft());
                    ui.icon(fallback_icon, x + 19.0, y + 19.0, 18.0, my3_accent());
                }

                let text_max = (card_w - 66.0).max(60.0);
                let title = ui.fit_text(Face::SemiBold, 12.0, &p.title, text_max);
                let meta = if p.downloads > 0 {
                    format!("{} • {}", format_downloads(p.downloads), p.summary)
                } else {
                    let rich_summary = self
                        .catalog
                        .enriched_summaries
                        .get(&p.id)
                        .map_or(p.summary.as_str(), String::as_str);
                    rich_summary.to_owned()
                };
                let summary = ui.fit_text(Face::Regular, 10.0, &meta, card_w - 20.0);
                ui.text(Face::SemiBold, 12.5, x + 54.0, y + 18.0, my3_text(), &title);
                ui.text(Face::Regular, 10.0, x + 10.0, y + 54.0, my3_muted(), &summary);
                if let Some(c) = ui.clip_rect(card_rect) {
                    self.targets.push((c, Action::OpenProject(i)));
                }

                if let Some(state) = download {
                    ui.rounded(
                        btn_rect[0],
                        btn_rect[1],
                        btn_rect[2],
                        btn_rect[3],
                        14.0,
                        my3_surface_high(),
                    );
                    let fitted_state = ui.fit_text(Face::Medium, 10.5, &state, btn_rect[2] - 10.0);
                    ui.text(
                        Face::Medium,
                        10.5,
                        btn_rect[0] + 6.0,
                        btn_rect[1] + 7.0,
                        my3_text(),
                        &fitted_state,
                    );
                    if let Some(c) = ui.clip_rect(btn_rect) {
                        self.targets.push((c, Action::OpenProject(i)));
                    }
                } else {
                    button(
                        &mut ui,
                        &mut self.targets,
                        btn_rect,
                        self.catalog.install_button(p),
                        Action::Install(i),
                        true,
                    );
                }
            }

            ui.set_clip(None);
            // Pager sits in the bottom row, between the account button and the corner.
            let pager_y = full_h - 40.0;
            let has_prev = self.catalog.offset >= crate::catalog::CATALOG_PAGE_SIZE;
            let has_next = if is_horizon_paged {
                self.catalog.offset + crate::catalog::CATALOG_PAGE_SIZE < total_horizon_items
            } else {
                self.catalog.results.len() >= crate::catalog::CATALOG_PAGE_SIZE
            };
            let page_num = (self.catalog.offset / crate::catalog::CATALOG_PAGE_SIZE) + 1;
            let page_info = if is_horizon_paged {
                format!("Halaman {page_num}/{total_pages}")
            } else {
                format!("Halaman {page_num}")
            };
            let info_w = ui.measure(Face::Medium, 10.5, &page_info);
            let prev_w = if compact { 52.0 } else { 90.0 };
            let pager_w = prev_w * 2.0 + info_w + 20.0;
            let pager_x = ((w - pager_w) * 0.5).max(170.0);
            button(
                &mut ui,
                &mut self.targets,
                [pager_x, pager_y, prev_w, 30.0],
                if compact { "<" } else { "Sebelumnya" },
                Action::Previous,
                has_prev,
            );
            ui.text(
                Face::Medium,
                10.5,
                pager_x + prev_w + 10.0,
                pager_y + 8.0,
                my3_muted(),
                &page_info,
            );
            button(
                &mut ui,
                &mut self.targets,
                [pager_x + prev_w + info_w + 20.0, pager_y, prev_w, 30.0],
                if compact { ">" } else { "Berikutnya" },
                Action::Next,
                has_next,
            );
        } else if page == Page::Compiler {
            self.draw_compiler_page(&mut ui, content_x, content_w, h, compact, slide_y);
        } else if page == Page::Installed {
            self.draw_installed(&mut ui, content_x, content_w, h, compact, slide_y);
        } else {
            self.draw_settings_page(
                &mut ui, content_x, content_w, h, compact, slide_y, ime_top_dp,
            );
        }

        // Bottom status strip when not in a full-screen progress dialog.
        let in_progress_dialog = (page == Page::Play && self.worker.is_some())
            || (self.catalog.downloading.is_some() && self.catalog.busy());
        if !in_progress_dialog {
            // Every notice is a small bar at the top right that fades away on its own.
            let mut status: String = self
                .error
                .clone()
                .unwrap_or_else(|| self.catalog.status.clone());
            if status.is_empty() && page == Page::Skins {
                status = self.wardrobe.note().to_owned();
            }
            if status != self.anim.toast_key {
                self.anim.toast_key = status.clone();
                self.anim.toast_at = std::time::Instant::now();
            }
            let shown = self.anim.toast_at.elapsed().as_secs_f32();
            if !status.is_empty() && shown < 4.5 {
                let kind = if self.error.is_some() {
                    2
                } else if status.ends_with("...") || status.contains("...") {
                    1
                } else {
                    0
                };
                let fade_in = (shown / 0.25).min(1.0);
                let fade_out = ((4.5 - shown) / 0.4).clamp(0.0, 1.0);
                ui.notice_card(
                    w - 12.0,
                    44.0,
                    (w * 0.6).clamp(200.0, 360.0),
                    &status,
                    kind,
                    fade_in.min(fade_out),
                    1.0 - shown / 4.5,
                );
            }
        }

        ui.set_stagger_transition(1.0, 0.0, 0.0);
        let h = full_h;
        ui.h = full_h;

        // ---- Account: a small pill (under the character on Home); tap for the full card ----
        let pill_h = 26.0;
        let name = ui.fit_text(Face::Medium, 11.0, &account_name, 84.0);
        let pill_w = ui.measure(Face::Medium, 11.0, &name) + 38.0;
        let home_character = page == Page::Play && w >= 620.0 && !self.login.visible;
        let (pill_x, pill_y) = if home_character {
            let skin_h = (h * 0.42).clamp(120.0, 180.0);
            let skin_w = skin_h * 0.8;
            let walk = self.wardrobe.walk_offset();
            let dx = -(36.0 + skin_w + 24.0) * walk;
            (
                36.0 + (skin_w - pill_w) * 0.5 + dx,
                h - 56.0 - skin_h + skin_h + 10.0,
            )
        } else {
            (12.0, h - 40.0)
        };
        if self.anim.account_card && !self.login.visible {
            // Tapping anywhere else closes the card; the card's own buttons sit on top.
            self.targets.push(([0.0, 0.0, w, h], Action::AccountCardClose));
            let t = (self.anim.account_card_at.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            let card_w = 156.0;
            let signed = self.login.signed_in;
            let card_h = 146.0;
            let cx = (pill_x + pill_w * 0.5 - card_w * 0.5).clamp(8.0, (w - card_w - 8.0).max(8.0));
            let cy = pill_y - card_h - 6.0 + (1.0 - t) * 8.0;
            ui.rounded(cx, cy, card_w, card_h, 14.0, color::with_alpha(my3_surface(), 0.98 * t));
            ui.stroke_rounded(cx, cy, card_w, card_h, 14.0, 1.0, color::with_alpha(my3_border(), t));
            ui.avatar_head_2d(cx + (card_w - 34.0) * 0.5, cy + 10.0, 34.0, &account_name);
            let big_name = ui.fit_text(Face::SemiBold, 12.5, &account_name, card_w - 20.0);
            ui.centered_fit(
                Face::SemiBold,
                12.5,
                [cx + 10.0, cy + 46.0, card_w - 20.0, 18.0],
                color::with_alpha(my3_text(), t),
                &big_name,
            );
            let provider = if self.login.profile.is_some() {
                self.login.provider_name()
            } else {
                "Offline"
            };
            let status = if signed {
                "Sudah masuk"
            } else if self.login.profile.is_some() {
                "Perlu masuk lagi"
            } else {
                "Mode offline"
            };
            ui.centered_fit(
                Face::Regular,
                10.5,
                [cx + 10.0, cy + 63.0, card_w - 20.0, 16.0],
                color::with_alpha(my3_muted(), t),
                &format!("{provider} · {status}"),
            );
            button(
                &mut ui,
                &mut self.targets,
                [cx + 10.0, cy + 84.0, card_w - 20.0, 26.0],
                "Ganti akun",
                Action::Account,
                true,
            );
            if signed {
                let half = (card_w - 26.0) * 0.5;
                button(
                    &mut ui,
                    &mut self.targets,
                    [cx + 10.0, cy + 114.0, half, 24.0],
                    "Tambah",
                    Action::AccountAdd,
                    false,
                );
                button(
                    &mut ui,
                    &mut self.targets,
                    [cx + 16.0 + half, cy + 114.0, half, 24.0],
                    "Keluar",
                    Action::SignOut,
                    false,
                );
            } else {
                button(
                    &mut ui,
                    &mut self.targets,
                    [cx + 10.0, cy + 114.0, card_w - 20.0, 24.0],
                    "Tambah akun",
                    Action::AccountAdd,
                    false,
                );
            }
        }
        let account_rect = [pill_x, pill_y, pill_w, pill_h];
        ui.rounded(pill_x, pill_y, pill_w, pill_h, 13.0, my3_surface());
        ui.stroke_rounded(pill_x, pill_y, pill_w, pill_h, 13.0, 1.0, my3_border());
        ui.avatar_head_2d(pill_x + 4.0, pill_y + 4.0, 18.0, &account_name);
        ui.rounded(
            pill_x + 17.0,
            pill_y + 16.0,
            7.0,
            7.0,
            3.5,
            if self.login.signed_in {
                color::hex(0x59D98E, 255)
            } else {
                color::hex(0x8A8A99, 255)
            },
        );
        ui.text(Face::Medium, 11.0, pill_x + 28.0, pill_y + 6.0, my3_text(), &name);
        self.targets.push((account_rect, Action::AccountCard));
        if page == Page::Play && !self.login.visible {
            // Background: round photo button at the bottom left, tap for the small menu.
            let narrow = !home_character;
            let (bx, by) = (12.0, if narrow { h - 74.0 } else { h - 40.0 });
            if self.anim.bg_menu {
                self.targets.push(([0.0, 0.0, w, h], Action::AccountCardClose));
                let t = (self.anim.bg_menu_at.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
                let t = t * t * (3.0 - 2.0 * t);
                let (cw, ch) = (176.0, 100.0);
                let cy = by - ch - 6.0 + (1.0 - t) * 8.0;
                ui.rounded(bx, cy, cw, ch, 14.0, color::with_alpha(my3_surface(), 0.98 * t));
                ui.stroke_rounded(bx, cy, cw, ch, 14.0, 1.0, color::with_alpha(my3_border(), t));
                ui.text(
                    Face::SemiBold,
                    12.0,
                    bx + 12.0,
                    cy + 9.0,
                    color::with_alpha(my3_text(), t),
                    "Ganti background",
                );
                button(
                    &mut ui,
                    &mut self.targets,
                    [bx + 10.0, cy + 32.0, cw - 20.0, 26.0],
                    "Unggah foto, GIF, atau video",
                    Action::BgUpload,
                    true,
                );
                button(
                    &mut ui,
                    &mut self.targets,
                    [bx + 10.0, cy + 64.0, cw - 20.0, 26.0],
                    "Pakai bawaan LumiNyx",
                    Action::BgDefault,
                    false,
                );
            }
            floating_icon(
                &mut ui,
                &mut self.targets,
                [bx, by, 30.0, 30.0],
                Icon::Monitor,
                Action::BgMenu,
            );
            // Wide: Discord and the flame sit top-left under the logo; narrow: beside the bg button.
            let (dx, dy) = if narrow { (bx + 38.0, by) } else { (12.0, 92.0) };
            floating_pill(
                &mut ui,
                &mut self.targets,
                [dx, dy, 74.0, 30.0],
                "Discord",
                Action::Discord,
            );
            // The daily flame: a chip at the bottom right; tap for the week and the restores.
            if self.streak.refresh() {
                self.streak.save();
            }
            let lost = self.streak.lost();
            let chip = if narrow { [bx + 120.0, by, 88.0, 30.0] } else { [12.0, 54.0, 88.0, 30.0] };
            glass(&mut ui, chip[0], chip[1], chip[2], chip[3], 15.0, None);
            draw_flame(&mut ui, chip[0] + 8.0, chip[1] + 5.0, 20.0, color::hex(0xFF8A3D, 255));
            let day_text = format!("{} hari", self.streak.count);
            ui.text(Face::Medium, 11.5, chip[0] + 32.0, chip[1] + 8.0, my3_text(), &day_text);
            if lost.is_some() && self.streak.can_restore() {
                ui.rounded(chip[0] + chip[2] - 10.0, chip[1] - 2.0, 10.0, 10.0, 5.0, color::hex(0xF05A5A, 255));
            }
            if self.streak.open {
                // Tapping anywhere else closes the card; the card itself swallows its own taps.
                self.targets.push(([0.0, 0.0, w, h], Action::StreakCard));
                let card_w = 236.0;
                let card_h = if lost.is_some() { 222.0 } else { 176.0 };
                let cx = chip[0].min(w - card_w - 8.0).max(8.0);
                let cy = if narrow {
                    (chip[1] - card_h - 6.0).max(8.0)
                } else {
                    chip[1] + chip[3] + 6.0
                };
                glass(&mut ui, cx, cy, card_w, card_h, 14.0, Some(my3_surface()));
                self.targets.push(([cx, cy, card_w, card_h], Action::StreakKeep));
                draw_flame(&mut ui, cx + 14.0, cy + 12.0, 34.0, color::hex(0xFF8A3D, 255));
                let big = self.streak.count.to_string();
                ui.text(Face::SemiBold, 26.0, cx + 56.0, cy + 8.0, my3_text(), &big);
                ui.text(Face::Regular, 11.0, cx + 56.0, cy + 40.0, my3_muted(), "hari berturut-turut");
                let best = format!("Terbaik {}", self.streak.best);
                let best_w = ui.measure(Face::Regular, 10.5, &best);
                ui.text(Face::Regular, 10.5, cx + card_w - 14.0 - best_w, cy + 14.0, my3_muted(), &best);
                let (lit, today) = self.streak.week();
                let col_w = (card_w - 28.0) / 7.0;
                for (i, name) in ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"].iter().enumerate() {
                    let colx = cx + 14.0 + i as f32 * col_w;
                    let name_w = ui.measure(Face::Regular, 10.0, name);
                    ui.text(
                        Face::Regular,
                        10.0,
                        colx + (col_w - name_w) * 0.5,
                        cy + 68.0,
                        if i == today { my3_text() } else { my3_muted() },
                        name,
                    );
                    if lit[i] {
                        draw_flame(&mut ui, colx + (col_w - 18.0) * 0.5, cy + 84.0, 18.0, color::hex(0xFF8A3D, 255));
                    } else {
                        ui.stroke_rounded(
                            colx + (col_w - 14.0) * 0.5,
                            cy + 87.0,
                            14.0,
                            14.0,
                            7.0,
                            1.5,
                            color::with_alpha(my3_muted(), 0.6),
                        );
                    }
                }
                ui.rounded(cx + 14.0, cy + 112.0, card_w - 28.0, 1.0, 0.5, color::with_alpha(my3_muted(), 0.35));
                let left = format!(
                    "Pemulihan {}/{} bulan ini",
                    self.streak.restores_left(),
                    super::streak::RESTORES_PER_MONTH
                );
                ui.text(Face::Regular, 11.5, cx + 14.0, cy + 120.0, my3_muted(), &left);
                if let Some((count, missed)) = lost {
                    let note = ui.fit_text(
                        Face::Regular,
                        11.5,
                        &format!("Api {count} hari padam ({missed} hari bolos)"),
                        card_w - 28.0,
                    );
                    ui.text(Face::Regular, 11.5, cx + 14.0, cy + 142.0, my3_text(), &note);
                    if self.streak.can_restore() {
                        button(
                            &mut ui,
                            &mut self.targets,
                            [cx + 14.0, cy + 168.0, card_w - 28.0, 36.0],
                            &format!("Pulihkan api (pakai {missed})"),
                            Action::StreakRestore,
                            true,
                        );
                    } else {
                        ui.text(
                            Face::Regular,
                            11.0,
                            cx + 14.0,
                            cy + 168.0,
                            my3_muted(),
                            "Jatah pemulihan bulan ini kurang.",
                        );
                    }
                } else {
                    ui.text(
                        Face::Regular,
                        11.5,
                        cx + 14.0,
                        cy + 142.0,
                        my3_muted(),
                        "Hadiah berikutnya: ???",
                    );
                }
            } else {
                self.targets.push((chip, Action::StreakCard));
            }
        }
        if page == Page::Settings {
            floating_pill(
                &mut ui,
                &mut self.targets,
                [w - 84.0, pill_y, 72.0, 30.0],
                "GitHub",
                Action::Repository,
            );
            let credit_text = format!(
                "LumiNyx v{}  ·  {}",
                crate::updater::CURRENT_VERSION,
                loc("Based on Horizon Android by GoyDevv", "Berbasis Horizon Android oleh GoyDevv")
            );
            let credit = ui.fit_text(
                Face::Regular,
                10.0,
                &credit_text,
                (w - 290.0).max(60.0),
            );
            let credit_w = ui.measure(Face::Regular, 10.0, &credit);
            ui.text(Face::Regular, 10.0, (w - credit_w) * 0.5, pill_y + 9.0, my3_muted(), &credit);
        } else if page != Page::Play {
            floating_icon(
                &mut ui,
                &mut self.targets,
                [w - 44.0, pill_y, 32.0, 30.0],
                Icon::MenuEquals,
                Action::OpenControlEditor,
            );
        }
        // Material You 3 Project Detail Modal (Versions, Modrinth Description, Gallery Screenshots)
        if self.catalog.project_modal.is_some() {
            self.draw_project_modal(&mut ui, w, h);
        }

        if self.login.visible {
            self.list_targets.clear();
            self.list_view = None;
            self.login.draw(
                &mut ui,
                &mut self.targets,
                &self.catalog.config.name,
                self.catalog.editing,
                self.anim.modal_anim,
            );
        }
        if let Some(chooser) = &mut self.chooser {
            chooser.draw(&mut ui, &mut self.targets, self.anim.modal_anim);
            self.list_targets = chooser.navigation(ui.w);
            self.list_view = Some(chooser.viewport(ui.h));
        }
        if let Some([top, bottom, maximum]) = self.list_view
            && maximum > 0.0
            && bottom > top
            && self.catalog.project_modal.is_none()
        {
            let scroll = self
                .chooser
                .as_ref()
                .map_or(self.catalog.scroll, |c| c.scroll);
            let height = bottom - top;
            let thumb = (height * height / (height + maximum)).max(20.0).min(height);
            let y = top + (height - thumb) * (scroll / maximum).clamp(0.0, 1.0);
            ui.rounded(w - 10.0, top, 4.0, height, 2.0, my3_border());
            ui.rounded(w - 10.0, y, 4.0, thumb, 2.0, my3_muted());
        }
        if self.catalog.fm_modal.is_some() {
            self.draw_fm_modal(&mut ui, w, h, ime_top_dp);
        }
        if let Some((_, ref dup_name, _)) = self.catalog.duplicate_preset_confirm.clone() {
            self.targets.clear();
            self.list_targets.clear();
            self.list_view = None;
            ui.rounded(
                0.0,
                0.0,
                w,
                h,
                0.0,
                horizon_client::hud::rgba(4, 5, 10, 210),
            );
            let mw = (w - 32.0).clamp(300.0, 440.0);
            let mh = 200.0;
            let mx = (w - mw) * 0.5;
            let my = (h - mh) * 0.5;
            ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
            ui.stroke_rounded(mx, my, mw, mh, 10.0, 2.0, my3_accent());
            ui.text(
                Face::SemiBold,
                16.5,
                mx + 20.0,
                my + 18.0,
                my3_text(),
                "Replace Existing Control Preset?",
            );
            let line1 = format!(
                "A control preset named '{}' already exists.",
                dup_name
            );
            let fitted1 = ui.fit_text(Face::Regular, 12.0, &line1, mw - 40.0);
            ui.text(
                Face::Regular,
                12.0,
                mx + 20.0,
                my + 52.0,
                my3_muted(),
                &fitted1,
            );
            let line2 = "Duplicate names are not allowed. Save to replace the current one?";
            let fitted2 = ui.fit_text(Face::Regular, 11.5, line2, mw - 40.0);
            ui.text(
                Face::Regular,
                11.5,
                mx + 20.0,
                my + 76.0,
                my3_muted(),
                &fitted2,
            );
            let bw = (mw - 52.0) * 0.5;
            button(
                &mut ui,
                &mut self.targets,
                [mx + 20.0, my + mh - 58.0, bw, 44.0],
                "Save",
                Action::ConfirmReplaceDuplicatePreset,
                true,
            );
            button(
                &mut ui,
                &mut self.targets,
                [mx + 32.0 + bw, my + mh - 58.0, bw, 44.0],
                "Cancel",
                Action::CancelReplaceDuplicatePreset,
                false,
            );
        }
        if self.diagnostics_modal_open {
            self.draw_diagnostics_summary_modal(&mut ui, w, h);
        }
        self.draw_update_fullscreen_ui(&mut ui, w, h);
        if self.notes_open || (self.whats_new_open && !self.catalog.update_ui_open) {
            self.draw_notes_modal(&mut ui, w, h);
        }
        if self.exit_confirmation {
            self.targets.clear();
            self.list_targets.clear();
            self.list_view = None;
            let modal_t = self.anim.modal_anim.clamp(0.2, 1.0);
            ui.rounded(
                0.0,
                0.0,
                w,
                h,
                0.0,
                horizon_client::hud::rgba(0, 0, 0, (180.0 * modal_t) as u8),
            );
            let scale_in = 0.94 + 0.06 * modal_t;
            let width = (w - 32.0).min(360.0) * scale_in;
            let x = (w - width) * 0.5;
            let y = (h - 160.0) * 0.5 + (1.0 - modal_t) * 8.0;
            ui.rounded(x, y, width, 168.0, 10.0, my3_surface());
            ui.stroke_rounded(x, y, width, 168.0, 10.0, 2.0, my3_accent());
            ui.text(
                Face::SemiBold,
                20.0,
                x + 22.0,
                y + 24.0,
                my3_text(),
                "Exit LumiNyx Launcher?",
            );
            let bw = (width - 52.0) * 0.5;
            button(
                &mut ui,
                &mut self.targets,
                [x + 20.0, y + 104.0, bw, 44.0],
                "Cancel",
                Action::Dismiss,
                false,
            );
            button(
                &mut ui,
                &mut self.targets,
                [x + 32.0 + bw, y + 104.0, bw, 44.0],
                "Exit",
                Action::ConfirmExit,
                true,
            );
        }
        if let Some(action) = self.pending_focus.take() {
            self.focus = self.targets.iter().position(|(_, a)| *a == action);
        }
        if let Some(index) = self.focus
            && let Some(([x, y, w, h], _)) = self.targets.get(index)
        {
            ui.stroke_rounded(*x - 2.0, *y - 2.0, *w + 4.0, *h + 4.0, 9.0, 2.0, my3_accent());
            self.cursor = (
                f64::from((x + w / 2.0) * ui.density),
                f64::from((y + h / 2.0) * ui.density),
            );
        }
        if self.mouse_down || self.drag.as_ref().is_some_and(|drag| !drag.moved) {
            let point = [
                self.cursor.0 as f32 / ui.density,
                self.cursor.1 as f32 / ui.density,
            ];
            if let Some(([x, y, w, h], _)) = self.targets.iter().rev().find(|(rect, _)| {
                point[0] >= rect[0]
                    && point[0] <= rect[0] + rect[2]
                    && point[1] >= rect[1]
                    && point[1] <= rect[1] + rect[3]
            }) && (*w < ui.w * 0.9 || *h < ui.h * 0.9)
            {
                let sc = horizon_client::ui_theme::motion::press_scale(true, 0.0);
                let sw = *w * sc;
                let sh = *h * sc;
                let sx = *x + (*w - sw) * 0.5;
                let sy = *y + (*h - sh) * 0.5;
                let rad = horizon_client::ui_theme::motion::morph_radius(
                    (*h * 0.22).clamp(6.0, 10.0),
                    6.0,
                    4.5,
                    0.0,
                    1.0,
                );
                ui.rounded(
                    sx,
                    sy,
                    sw,
                    sh,
                    rad,
                    horizon_client::hud::rgba(255, 255, 255, 38),
                );
                ui.stroke_rounded(sx, sy, sw, sh, rad, 2.0, my3_accent());
            }
        }
        if !self.mouse_down
            && self.drag.is_none()
            && let Some((action, time)) = self.feedback
            && time.elapsed() < std::time::Duration::from_millis(260)
            && let Some(([x, y, w, h], _)) = self.targets.iter().find(|(_, a)| *a == action)
            && (*w < ui.w * 0.9 || *h < ui.h * 0.9)
        {
            let p = (time.elapsed().as_secs_f32() / 0.26).clamp(0.0, 1.0);
            let spring = horizon_client::ui_theme::motion::spring_expressive_spatial(p);
            let fade = (1.0 - horizon_client::ui_theme::motion::spring_expressive_effects(p)).clamp(0.0, 1.0);
            let rad = horizon_client::ui_theme::motion::morph_radius(
                (*h * 0.22).clamp(6.0, 10.0),
                7.0,
                5.0,
                spring,
                1.0 - p,
            );
            let expand = spring * 3.2;
            ui.rounded(
                *x,
                *y,
                *w,
                *h,
                rad,
                horizon_client::hud::rgba(255, 255, 255, (42.0 * fade) as u8),
            );
            ui.stroke_rounded(
                *x - expand,
                *y - expand,
                *w + expand * 2.0,
                *h + expand * 2.0,
                rad + expand * 0.6,
                2.0,
                color::with_alpha(my3_accent(), 0.78 * fade),
            );
        }
        crate::documents::draw_ui(&mut ui);
        if !self.anim.intro_done {
            let session_prog = if self.session_worker.is_some() {
                0.30
            } else {
                0.55
            };
            let loading_progress = (0.45f32 + session_prog).clamp(0.0, 1.0);
            if loading_progress >= 0.999 && self.anim.intro_elapsed >= 2.9 {
                self.anim.intro_done = true;
            } else {
                let intro_status = if self.session_worker.is_some() {
                    "Syncing account session & skins..."
                } else if self.catalog.search_worker_active() {
                    "Loading content catalog..."
                } else {
                    ""
                };
                ui.draw_horizon_intro(self.anim.intro_elapsed, loading_progress, intro_status);
                if loading_progress >= 0.999 {
                    self.targets.clear();
                    self.list_targets.clear();
                    self.targets.push(([0.0, 0.0, w, h], Action::SkipIntro));
                }
            }
        }
        ui.finish();

        if !r.render(&game::loading_frame(&b))? && !b.patches.is_empty() {
            // A suspended/lost surface skips the frame, including its glyph
            // uploads. Rebuild them next time instead of caching invisible text.
            horizon_client::ui_theme::reset_atlas();
        }
        Ok(())
    }

    /// Material Design 3 Library & Content Manager with two top sub-views:
    /// View 1: `InstalledSubTab::Library` (Search, Category Filter Pills, Sort, Rich M3 Cards)
    /// View 2: `InstalledSubTab::FileManager` (Real filesystem manager with Back/Forward history,
    /// Breadcrumbs, Multi-select, Copy/Cut/Paste, Import, Export, Rename, New Folder, Delete, Details)
    /// Material 3 Expressive `horizon-port-pack` Native Porting & Compiler Workbench (`Page::Compiler`).
    fn draw_compiler_page(
        &mut self,
        ui: &mut Ui,
        content_x: f32,
        content_w: f32,
        h: f32,
        compact: bool,
        slide_y: f32,
    ) {
        use crate::catalog::CompilerMode;
        use horizon_client::content_files::Kind;

        let header_y = 60.0 + slide_y;
        ui.text(
            Face::SemiBold,
            18.5,
            content_x,
            header_y + 2.0,
            my3_text(),
            if compact {
                "Port Pack Compiler"
            } else {
                "horizon-port-pack & Native Compiler"
            },
        );

        // Top-right 4-segment Material 2026 Connected Button Group for CompilerMode
        let mode_count = CompilerMode::ALL.len();
        let seg_w = if compact { 76.0 } else { 98.0 };
        let group_x = content_x + content_w - seg_w * (mode_count as f32) - (mode_count as f32 - 1.0) * 3.0;
        for (i, mode) in CompilerMode::ALL.into_iter().enumerate() {
            let rx = group_x + i as f32 * (seg_w + 3.0);
            let rect = [rx, header_y - 1.0, seg_w, 30.0];
            let active = self.catalog.compiler_mode == mode;
            ui.m3_connected_segment(
                rect,
                i,
                mode_count,
                mode.label(),
                active,
                Some(Icon::Terminal),
            );
            self.targets.push((rect, Action::SetCompilerMode(mode)));
        }

        // Row 1: Modrinth Slug / URL / File Path Input + "Port & Compile" / "Build Native .so" CTA + "+ Pick .jar"
        let row1_y = 96.0 + slide_y;
        let pick_w = if compact { 88.0 } else { 108.0 };
        let run_w = if compact { 98.0 } else { 122.0 };
        let field_w = (content_w - pick_w - run_w - 14.0).max(100.0);
        let hint = match self.catalog.compiler_mode {
            CompilerMode::JarMod => "Modrinth mod slug/URL (e.g. appleskin) or .jar path...",
            CompilerMode::Modpack => "Modrinth modpack slug/URL or local .mrpack path...",
            CompilerMode::DataPackUpgrade => "Enter 1.21 / 26.2 data pack path to upgrade to 26.3...",
            CompilerMode::NativeSoBuild => "Tap 'Build Native .so' to bundle all active .hmod mods...",
        };
        let query_r = ui.text_field(
            content_x,
            row1_y,
            field_w,
            34.0,
            "",
            &self.catalog.compiler_query,
            hint,
            self.catalog.editing == Some("compiler_query"),
        );
        self.targets.push((query_r, Action::Field("compiler_query")));

        button(
            ui,
            &mut self.targets,
            [content_x + field_w + 7.0, row1_y, run_w, 34.0],
            if self.catalog.compiler_mode == CompilerMode::NativeSoBuild {
                "Build Native .so"
            } else {
                "Port & Compile"
            },
            Action::CompilerRunQuery,
            true,
        );
        button(
            ui,
            &mut self.targets,
            [content_x + field_w + run_w + 14.0, row1_y, pick_w, 34.0],
            "+ Pick .jar",
            Action::Import(Kind::Mods),
            false,
        );

        // Row 2: Live `horizon-port-pack` Diagnostic & Coverage Card
        let diag_y = 138.0 + slide_y;
        let diag_h = 104.0;
        ui.rounded(content_x, diag_y, content_w, diag_h, 8.0, my3_surface());
        ui.stroke_rounded(content_x, diag_y, content_w, diag_h, 8.0, 2.0, my3_accent());

        if let Some(ref res) = self.catalog.last_port_result {
            let verdict_str = format!("{} • {}", res.loader.to_uppercase(), res.verdict.label());
            let vw = (ui.measure(Face::SemiBold, 11.0, &verdict_str) + 18.0).clamp(76.0, 174.0);
            let vx = content_x + content_w - vw - 12.0;
            ui.rounded(vx, diag_y + 10.0, vw, 24.0, 6.0, my3_accent_soft());
            ui.stroke_rounded(vx, diag_y + 10.0, vw, 24.0, 6.0, 2.0, my3_accent());
            ui.centered_fit(
                Face::SemiBold,
                11.0,
                [vx + 4.0, diag_y + 10.0, vw - 8.0, 24.0],
                my3_accent(),
                &verdict_str,
            );

            let hdr = format!("{} ({} v{})", res.name, res.mod_id, res.version);
            let fit_hdr = ui.fit_text(Face::SemiBold, 14.5, &hdr, (content_w - vw - 36.0).max(80.0));
            ui.text(Face::SemiBold, 14.5, content_x + 14.0, diag_y + 8.0, my3_text(), &fit_hdr);

            let fit_sum = ui.fit_text(Face::Regular, 11.5, &res.summary, content_w - 28.0);
            ui.text(Face::Regular, 11.5, content_x + 14.0, diag_y + 30.0, my3_muted(), &fit_sum);

            // 4 Metric Chips (Blocks, Items, 26.3 Recipes, Hooks/Classes)
            let metrics = [
                format!("Blocks: {}", res.blocks_ported),
                format!("Items: {}", res.items_ported),
                format!("26.3 Recipes: {}", res.recipes_upgraded),
                format!(
                    "Hooks: {} • Classes: {}",
                    res.mapped_hooks.len(),
                    res.classes_scanned
                ),
            ];
            let chip_gap = 6.0;
            let chip_w = ((content_w - 28.0 - chip_gap * 3.0) / 4.0).max(54.0);
            let chip_y = diag_y + 52.0;
            for (idx, m_lbl) in metrics.iter().enumerate() {
                let cx = content_x + 14.0 + idx as f32 * (chip_w + chip_gap);
                ui.rounded(cx, chip_y, chip_w, 24.0, 6.0, my3_card_bg());
                ui.stroke_rounded(cx, chip_y, chip_w, 24.0, 6.0, 2.0, my3_card_border());
                ui.centered_fit(
                    Face::Medium,
                    11.0,
                    [cx + 3.0, chip_y, chip_w - 6.0, 24.0],
                    mc_diamond_accent(),
                    m_lbl,
                );
            }

            let log_line = self
                .catalog
                .compiler_logs
                .last()
                .map(String::as_str)
                .unwrap_or("Carried over into horizon-mods/ & horizon-native-mods/");
            let fit_log = ui.fit_text(Face::Mono, 11.2, log_line, content_w - 28.0);
            ui.text(Face::Mono, 11.2, content_x + 14.0, diag_y + 80.0, my3_text(), &fit_log);
        } else {
            ui.rounded(content_x + 14.0, diag_y + 12.0, 38.0, 38.0, 10.0, my3_accent_soft());
            ui.icon(Icon::Terminal, content_x + 23.0, diag_y + 21.0, 20.0, my3_accent());
            ui.text(
                Face::SemiBold,
                14.5,
                content_x + 62.0,
                diag_y + 10.0,
                my3_text(),
                "Native horizon-port-pack Pipeline (In-Process Android)",
            );
            let sub = "Carries over 1.21+ blocks, items, fluids, 26.3 recipes, loot tables & worldgen + synthesizes Hook API 415.";
            let fit_sub = ui.fit_text(Face::Regular, 11.5, sub, content_w - 76.0);
            ui.text(Face::Regular, 11.5, content_x + 62.0, diag_y + 31.0, my3_muted(), &fit_sub);

            for (i, line) in self.catalog.compiler_logs.iter().take(2).enumerate() {
                let fit_l = ui.fit_text(Face::Mono, 10.5, line, content_w - 28.0);
                ui.text(
                    Face::Mono,
                    10.5,
                    content_x + 14.0,
                    diag_y + 54.0 + i as f32 * 18.0,
                    my3_accent(),
                    &fit_l,
                );
            }
        }

        // Row 3: Scrollable Local Profile Mods & Port Queue
        let list_top = diag_y + diag_h + 8.0;
        let list_bottom = h - 42.0;
        let mod_items: Vec<(usize, crate::catalog::LocalItem)> = self
            .catalog
            .local
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, item)| item.kind == Kind::Mods)
            .collect();

        let row_h = 58.0;
        let total_h = mod_items.len() as f32 * row_h;
        let max_scroll = (total_h - (list_bottom - list_top)).max(0.0);
        self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
        self.list_view = Some([list_top, list_bottom, max_scroll]);

        ui.set_clip(Some([
            content_x - 2.0,
            list_top,
            content_w + 4.0,
            (list_bottom - list_top).max(1.0),
        ]));
        for (row_idx, (orig_idx, item)) in mod_items.into_iter().enumerate() {
            let y = list_top + row_idx as f32 * row_h - self.catalog.scroll;
            let card_h = 54.0;
            let port_btn_r = [content_x + content_w - 122.0, y + 6.0, 110.0, 42.0];
            self.list_targets
                .push((port_btn_r, Action::CompilerPortLocal(orig_idx)));
            if y + card_h < list_top || y > list_bottom {
                continue;
            }
            ui.rounded(content_x, y, content_w, card_h, 8.0, my3_card_bg());
            ui.stroke_rounded(content_x, y, content_w, card_h, 8.0, 2.0, my3_card_border());
            ui.rounded(content_x + 10.0, y + 8.0, 36.0, 36.0, 9.0, my3_accent_soft());
            ui.icon(Icon::Mods, content_x + 19.0, y + 17.0, 18.0, my3_accent());

            let max_tw = (content_w - 190.0).max(70.0);
            let fit_t = ui.fit_text(Face::SemiBold, 13.8, &item.title, max_tw);
            ui.text(Face::SemiBold, 13.8, content_x + 56.0, y + 7.0, my3_text(), &fit_t);
            let fit_s = ui.fit_text(Face::Regular, 11.0, &item.subtitle, max_tw);
            ui.text(Face::Regular, 11.0, content_x + 56.0, y + 27.0, my3_muted(), &fit_s);

            button(
                ui,
                &mut self.targets,
                port_btn_r,
                "Port / Inspect",
                Action::CompilerPortLocal(orig_idx),
                true,
            );
        }
        ui.set_clip(None);
    }

    fn draw_installed(
        &mut self,
        ui: &mut Ui,
        content_x: f32,
        content_w: f32,
        h: f32,
        compact: bool,
        slide_y: f32,
    ) {
        use crate::catalog::{InstalledFilter, InstalledSubTab};
        use horizon_client::content_files::Kind;

        let header_y = 60.0 + slide_y;
        ui.text(
            Face::SemiBold,
            19.0,
            content_x,
            header_y + 2.0,
            my3_text(),
            if self.catalog.installed_sub_tab == InstalledSubTab::Library {
                "Content Library"
            } else {
                "Profile File Manager"
            },
        );

        // Top right Material 2026 Connected Button Group (Library vs File Manager)
        let tab_w = if compact { 106.0 } else { 128.0 };
        let lib_rect = [
            content_x + content_w - tab_w * 2.0 - 3.0,
            header_y - 1.0,
            tab_w,
            32.0,
        ];
        let fm_rect = [content_x + content_w - tab_w, header_y - 1.0, tab_w, 32.0];
        ui.m3_connected_segment(
            lib_rect,
            0,
            2,
            "Library",
            self.catalog.installed_sub_tab == InstalledSubTab::Library,
            Some(Icon::Installed),
        );
        self.targets
            .push((lib_rect, Action::SetInstalledSubTab(InstalledSubTab::Library)));
        ui.m3_connected_segment(
            fm_rect,
            1,
            2,
            "File Manager",
            self.catalog.installed_sub_tab == InstalledSubTab::FileManager,
            Some(Icon::Folder),
        );
        self.targets
            .push((fm_rect, Action::SetInstalledSubTab(InstalledSubTab::FileManager)));

        if self.catalog.installed_sub_tab == InstalledSubTab::Library {
            // Row 1: Search filter input + Sort selector + Quick Import CTA
            let row1_y = 96.0 + slide_y;
            let sort_w = if compact { 96.0 } else { 114.0 };
            let imp_w = if compact { 78.0 } else { 94.0 };
            let search_w = (content_w - sort_w - imp_w - 14.0).max(100.0);
            let search_r = ui.text_field(
                content_x,
                row1_y,
                search_w,
                34.0,
                "",
                &self.catalog.installed_query,
                "Search installed mods, packs & shaders...",
                self.catalog.editing == Some("installed_search"),
            );
            self.targets
                .push((search_r, Action::Field("installed_search")));

            let sort_r = [content_x + search_w + 7.0, row1_y, sort_w, 34.0];
            button(
                ui,
                &mut self.targets,
                sort_r,
                self.catalog.installed_sort.label(),
                Action::CycleInstalledSort,
                false,
            );

            let import_kind = match self.catalog.installed_filter {
                InstalledFilter::Mods | InstalledFilter::All => Kind::Mods,
                InstalledFilter::Packs => Kind::Packs,
                InstalledFilter::Shaders => Kind::Shaders,
            };
            let imp_r = [content_x + search_w + sort_w + 14.0, row1_y, imp_w, 34.0];
            button(
                ui,
                &mut self.targets,
                imp_r,
                "+ Import",
                Action::Import(import_kind),
                true,
            );

            // Row 2: Category filter pills (All, Mods, Resource Packs, Shaders)
            let row2_y = 136.0 + slide_y;
            let pill_gap = 6.0;
            let pill_w = ((content_w - pill_gap * 3.0) / 4.0).max(64.0);
            for (i, filter) in InstalledFilter::ALL.into_iter().enumerate() {
                let count = self
                    .catalog
                    .local
                    .iter()
                    .filter(|item| filter.matches(item.kind))
                    .count();
                let lbl = if compact && filter == InstalledFilter::Packs {
                    format!("Packs ({count})")
                } else {
                    format!(
                        "{} ({count})",
                        horizon_client::ui_theme::i18n::tr(filter.label())
                    )
                };
                let pr = [
                    content_x + i as f32 * (pill_w + pill_gap),
                    row2_y,
                    pill_w,
                    28.0,
                ];
                let f_icon = match filter {
                    InstalledFilter::All => Some(Icon::Installed),
                    InstalledFilter::Mods => Some(Icon::Mods),
                    InstalledFilter::Packs => Some(Icon::Packs),
                    InstalledFilter::Shaders => Some(Icon::Shaders),
                };
                ui.m3_filter_chip(
                    pr,
                    &lbl,
                    self.catalog.installed_filter == filter,
                    f_icon,
                );
                self.targets.push((pr, Action::SetInstalledFilter(filter)));
            }

            // Filtered items list
            let q = self.catalog.installed_query.trim().to_lowercase();
            let filtered: Vec<(usize, crate::catalog::LocalItem)> = self
                .catalog
                .local
                .iter()
                .cloned()
                .enumerate()
                .filter(|(_, item)| {
                    self.catalog.installed_filter.matches(item.kind)
                        && (q.is_empty()
                            || item.title.to_lowercase().contains(&q)
                            || item.file.to_lowercase().contains(&q)
                            || item.subtitle.to_lowercase().contains(&q))
                })
                .collect();

            let top = 172.0 + slide_y;
            let bottom = h - 42.0;
            if filtered.is_empty() {
                self.list_view = None;
                let card_h = (bottom - top - 8.0).clamp(130.0, 190.0);
                glass(ui, content_x, top, content_w, card_h, 14.0, None);
                let cx = content_x + content_w * 0.5;
                ui.rounded(cx - 20.0, top + 12.0, 40.0, 40.0, 12.0, my3_accent_soft());
                ui.icon(Icon::Installed, cx - 11.0, top + 21.0, 22.0, my3_accent());
                let empty_title = if self.catalog.local.is_empty() {
                    "Nothing installed yet"
                } else {
                    "No installed add-ons match your filter"
                };
                let et = ui.fit_text(Face::SemiBold, 15.5, empty_title, content_w - 24.0);
                let etw = ui.measure(Face::SemiBold, 15.5, &et);
                ui.text(Face::SemiBold, 15.5, cx - etw * 0.5, top + 58.0, my3_text(), &et);
                let hint = "Import a file or browse the Mods page";
                let hint_fit = ui.fit_text(Face::Regular, 12.0, hint, content_w - 24.0);
                let hw = ui.measure(Face::Regular, 12.0, &hint_fit);
                ui.text(Face::Regular, 12.0, cx - hw * 0.5, top + 80.0, my3_muted(), &hint_fit);
                let cta_y = top + card_h - 46.0;
                let cta_w = ((content_w - 56.0) / 3.0).clamp(88.0, 150.0);
                let row_w = cta_w * 3.0 + 16.0;
                let bx = cx - row_w * 0.5;
                button(
                    ui,
                    &mut self.targets,
                    [bx, cta_y, cta_w, 34.0],
                    "Import",
                    Action::Import(import_kind),
                    true,
                );
                button(
                    ui,
                    &mut self.targets,
                    [bx + cta_w + 8.0, cta_y, cta_w, 34.0],
                    "File Manager",
                    Action::SetInstalledSubTab(InstalledSubTab::FileManager),
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    [bx + (cta_w + 8.0) * 2.0, cta_y, cta_w, 34.0],
                    "Open Mods",
                    Action::Page(Page::Mods),
                    false,
                );
                return;
            }

            let row_h = 76.0;
            let total_h = filtered.len() as f32 * row_h;
            let max_scroll = (total_h - (bottom - top)).max(0.0);
            self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
            self.list_view = Some([top, bottom, max_scroll]);

            ui.set_clip(Some([
                content_x - 2.0,
                top,
                content_w + 4.0,
                (bottom - top).max(1.0),
            ]));
            for (row_idx, (orig_idx, item)) in filtered.into_iter().enumerate() {
                let y = top + row_idx as f32 * row_h - self.catalog.scroll;
                let card_h = 68.0;
                let toggle_r = [content_x + content_w - 204.0, y + 14.0, 58.0, 40.0];
                let export_r = [content_x + content_w - 138.0, y + 14.0, 62.0, 40.0];
                let delete_r = [content_x + content_w - 70.0, y + 14.0, 62.0, 40.0];
                self.list_targets
                    .push((toggle_r, Action::ToggleLocal(orig_idx)));
                self.list_targets
                    .push((export_r, Action::ExportLocal(orig_idx)));
                self.list_targets
                    .push((delete_r, Action::DeleteLocal(orig_idx)));

                if y + card_h < top || y > bottom {
                    continue;
                }
                glass(ui, content_x, y, content_w, card_h, 14.0, None);
                if item.enabled {
                    ui.stroke_rounded(content_x, y, content_w, card_h, 14.0, 1.5, my3_accent());
                }

                // Left project/mod icon or centered vector icon inside 44x44dp box
                let kind_icon = match item.kind {
                    Kind::Mods => Icon::Mods,
                    Kind::Packs => Icon::Packs,
                    Kind::Shaders => Icon::Shaders,
                };
                let raw_stem = item
                    .file
                    .strip_prefix("horizon-native-mods/")
                    .or_else(|| item.file.strip_prefix("horizon-mods/"))
                    .or_else(|| item.file.strip_prefix("builtin:"))
                    .unwrap_or(&item.file);
                let raw_stem = raw_stem
                    .strip_suffix(".hmod")
                    .or_else(|| raw_stem.strip_suffix(".jar"))
                    .or_else(|| raw_stem.strip_suffix(".hshader"))
                    .or_else(|| raw_stem.strip_suffix(".zip"))
                    .unwrap_or(raw_stem);
                let canon_icon_id = horizon_client::jar_transpiler::sanitize_mod_id(raw_stem);
                let icon_entry = self
                    .catalog
                    .icons
                    .get(&item.file)
                    .map(|v| (item.file.as_str(), v))
                    .or_else(|| {
                        self.catalog
                            .icons
                            .get(raw_stem)
                            .map(|v| (raw_stem, v))
                    })
                    .or_else(|| {
                        self.catalog
                            .icons
                            .get(&canon_icon_id)
                            .map(|v| (canon_icon_id.as_str(), v))
                    });
                let drawn_img = if let Some((ik, (iw, ih, rgba))) = icon_entry {
                    ui.image(ik, *iw, *ih, rgba, content_x + 10.0, y + 9.0, 44.0, 44.0)
                } else {
                    false
                };
                if !drawn_img {
                    ui.rounded(
                        content_x + 10.0,
                        y + 9.0,
                        44.0,
                        44.0,
                        12.0,
                        if item.enabled {
                            my3_accent_soft()
                        } else {
                            my3_surface_high()
                        },
                    );
                    ui.icon(
                        kind_icon,
                        content_x + 21.0,
                        y + 20.0,
                        22.0,
                        if item.enabled {
                            my3_accent()
                        } else {
                            my3_muted()
                        },
                    );
                }

                // Status badge pill ("ACTIVE" vs "OFF")
                let status_str = if item.enabled { "ACTIVE" } else { "OFF" };
                let status_w = if item.enabled { 48.0 } else { 34.0 };
                let text_x = content_x + 64.0;
                let max_title_w = (content_w - 280.0 - status_w).max(60.0);
                let fitted_title = ui.fit_text(Face::SemiBold, 14.5, &item.title, max_title_w);
                let title_w = ui.text(
                    Face::SemiBold,
                    14.5,
                    text_x,
                    y + 9.0,
                    my3_text(),
                    &fitted_title,
                );
                let badge_x = text_x + title_w + 8.0;
                ui.rounded(
                    badge_x,
                    y + 11.0,
                    status_w,
                    18.0,
                    9.0,
                    if item.enabled {
                        my3_accent_soft()
                    } else {
                        my3_surface_high()
                    },
                );
                ui.centered_fit(
                    Face::SemiBold,
                    11.0,
                    [badge_x, y + 10.0, status_w + 6.0, 20.0],
                    if item.enabled {
                        my3_accent()
                    } else {
                        my3_muted()
                    },
                    status_str,
                );

                ui.text_clipped(
                    Face::Regular,
                    11.5,
                    text_x,
                    y + 34.0,
                    (content_w - 270.0).max(70.0),
                    my3_muted(),
                    &item.subtitle,
                );

                // Enable/Disable M3 switch + Export & Delete buttons
                let switch_t = self.anim.step_switch(&format!("local_{}", item.file), item.enabled, 0.016);
                ui.m3_switch_animated(toggle_r[0] + 2.0, y + 17.0, switch_t);
                if let Some(c) = ui.clip_rect(toggle_r) {
                    self.targets.push((c, Action::ToggleLocal(orig_idx)));
                }
                button(
                    ui,
                    &mut self.targets,
                    export_r,
                    "Export",
                    Action::ExportLocal(orig_idx),
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    delete_r,
                    "Delete",
                    Action::DeleteLocal(orig_idx),
                    false,
                );
            }
            ui.set_clip(None);
            return;
        }

        // ---- Sub-View 2: Integrated Mini File Manager (`InstalledSubTab::FileManager`) ----
        // Row 1: Back, Forward, Up + Clickable Breadcrumb Trail + Import & New Folder CTAs
        let nav_y = 92.0 + slide_y;
        let nav_h = 38.0;
        let nav_btn_w = 38.0;
        let has_back = !self.catalog.fm_back_stack.is_empty();
        let has_fwd = !self.catalog.fm_forward_stack.is_empty();
        let has_up = !self.catalog.fm_current_dir.is_empty();
        button(
            ui,
            &mut self.targets,
            [content_x, nav_y, nav_btn_w, nav_h],
            "←",
            Action::FmBack,
            has_back,
        );
        button(
            ui,
            &mut self.targets,
            [content_x + 42.0, nav_y, nav_btn_w, nav_h],
            "→",
            Action::FmForward,
            has_fwd,
        );
        button(
            ui,
            &mut self.targets,
            [content_x + 84.0, nav_y, nav_btn_w, nav_h],
            "↑",
            Action::FmUp,
            has_up,
        );

        let right_cta_w = if compact { 256.0 } else { 296.0 };
        let imp_btn_w = (right_cta_w - 8.0) * 0.26;
        let imp_fld_w = (right_cta_w - 8.0) * 0.46;
        let new_folder_w = right_cta_w - 8.0 - imp_btn_w - imp_fld_w;
        let btn1_x = content_x + content_w - right_cta_w;
        let btn2_x = btn1_x + imp_btn_w + 4.0;
        let btn3_x = btn2_x + imp_fld_w + 4.0;
        button(
            ui,
            &mut self.targets,
            [btn1_x, nav_y, imp_btn_w, nav_h],
            "Import",
            Action::FmImportHere,
            false,
        );
        button(
            ui,
            &mut self.targets,
            [btn2_x, nav_y, imp_fld_w, nav_h],
            "Import Folder",
            Action::FmImportFolderHere,
            true,
        );
        button(
            ui,
            &mut self.targets,
            [btn3_x, nav_y, new_folder_w, nav_h],
            "+ Folder",
            Action::FmOpenNewFolder,
            false,
        );

        // Clickable Breadcrumb Bar between Up button and Right CTAs
        let bc_x = content_x + 128.0;
        let bc_w = (content_x + content_w - right_cta_w - 8.0 - bc_x).max(60.0);
        ui.rounded(bc_x, nav_y, bc_w, nav_h, 8.0, my3_surface());
        ui.stroke_rounded(bc_x, nav_y, bc_w, nav_h, 8.0, 2.0, my3_border());
        let mut cur_bx = bc_x + 6.0;
        let root_lbl = format!("P{}", self.catalog.config.profile + 1);
        let root_bw = (ui.measure(Face::SemiBold, 12.0, &root_lbl) + 14.0).min(bc_w - 10.0);
        let root_br = [cur_bx, nav_y + 5.0, root_bw, nav_h - 10.0];
        ui.rounded(
            root_br[0],
            root_br[1],
            root_br[2],
            root_br[3],
            6.0,
            if self.catalog.fm_current_dir.is_empty() {
                my3_accent_soft()
            } else {
                my3_surface_high()
            },
        );
        ui.centered_fit(Face::SemiBold, 11.8, root_br, my3_accent(), &root_lbl);
        self.targets.push((root_br, Action::FmBreadcrumb(0)));
        cur_bx += root_bw + 4.0;

        if !self.catalog.fm_current_dir.is_empty() {
            let parts: Vec<&str> = self
                .catalog
                .fm_current_dir
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            for (idx, seg) in parts.iter().enumerate() {
                if cur_bx + 28.0 > bc_x + bc_w {
                    break;
                }
                ui.text(Face::Regular, 12.0, cur_bx, nav_y + 10.0, my3_muted(), "/");
                cur_bx += 9.0;
                let avail = (bc_x + bc_w - 6.0 - cur_bx).max(24.0);
                let fit_seg = ui.fit_text(Face::Medium, 11.8, seg, (avail - 12.0).max(16.0));
                let seg_w = (ui.measure(Face::Medium, 11.8, &fit_seg) + 12.0).min(avail);
                let seg_r = [cur_bx, nav_y + 5.0, seg_w, nav_h - 10.0];
                let is_last = idx + 1 == parts.len();
                ui.rounded(
                    seg_r[0],
                    seg_r[1],
                    seg_r[2],
                    seg_r[3],
                    6.0,
                    if is_last {
                        my3_accent_soft()
                    } else {
                        my3_surface_high()
                    },
                );
                ui.centered_fit(
                    Face::Medium,
                    11.8,
                    seg_r,
                    if is_last { my3_text() } else { my3_muted() },
                    &fit_seg,
                );
                self.targets.push((seg_r, Action::FmBreadcrumb(idx + 1)));
                cur_bx += seg_w + 4.0;
            }
        }

        // Row 2: Quick Root Folder Pills (Root, Worlds, Mods, Packs, Shaders, Controls, Shots, Reports)
        let root_y = 136.0 + slide_y;
        let root_dirs = crate::document_store::FM_ROOT_DIRS;
        let r_gap = 4.0;
        let r_w = ((content_w - r_gap * (root_dirs.len() as f32 - 1.0)) / root_dirs.len() as f32)
            .max(38.0);
        for (i, (rel, label)) in root_dirs.iter().enumerate() {
            let rx = content_x + i as f32 * (r_w + r_gap);
            let active = self.catalog.fm_current_dir == *rel
                || (!rel.is_empty()
                    && self
                        .catalog
                        .fm_current_dir
                        .strip_prefix(*rel)
                        .is_some_and(|rest| rest.starts_with('/')));
            button(
                ui,
                &mut self.targets,
                [rx, root_y, r_w, 34.0],
                label,
                Action::FmNavigateRoot(rel),
                active,
            );
        }

        // Row 3: Multi-Select & Clipboard Action Toolbar
        let tool_y = 176.0 + slide_y;
        let sel_count = self.catalog.fm_selected.len();
        let clip_count = self
            .catalog
            .fm_clipboard
            .as_ref()
            .map_or(0, |(v, _)| v.len());
        let paste_label = if clip_count > 0 {
            format!("Paste ({clip_count})")
        } else {
            "Paste".into()
        };
        let del_label = if sel_count > 0 {
            format!("Delete ({sel_count})")
        } else {
            "Delete".into()
        };
        let has_dir_sel = self.catalog.fm_selected.iter().any(|rel| {
            self.catalog
                .fm_entries
                .iter()
                .any(|e| e.is_dir && &e.rel_path == rel)
        });
        let export_lbl = if has_dir_sel {
            "Export Folder".to_string()
        } else {
            "Export".to_string()
        };
        let tools: [(&str, Action, bool); 8] = [
            ("All", Action::FmSelectAll, false),
            ("Clear", Action::FmClearSelection, false),
            ("Copy", Action::FmCopy, sel_count > 0),
            ("Cut", Action::FmCut, sel_count > 0),
            (&paste_label, Action::FmPaste, clip_count > 0),
            ("Rename", Action::FmOpenRenameSelected, sel_count == 1),
            (&export_lbl, Action::FmExportSelected, sel_count > 0),
            (&del_label, Action::FmRequestDeleteSelected, sel_count > 0),
        ];
        let t_gap = 4.0;
        let t_w = ((content_w - t_gap * (tools.len() as f32 - 1.0)) / tools.len() as f32).max(38.0);
        for (i, (lbl, act, hi)) in tools.into_iter().enumerate() {
            let tx = content_x + i as f32 * (t_w + t_gap);
            button(ui, &mut self.targets, [tx, tool_y, t_w, 34.0], lbl, act, hi);
        }

        // Scrollable File & Directory Rows
        let top = 216.0 + slide_y;
        let bottom = h - 42.0;
        if self.catalog.fm_entries.is_empty() {
            self.list_view = None;
            let empty_h = (bottom - top - 8.0).clamp(96.0, 152.0);
            ui.rounded(content_x, top, content_w, empty_h, 10.0, my3_surface());
            ui.stroke_rounded(content_x, top, content_w, empty_h, 10.0, 2.0, my3_border());
            ui.icon(
                Icon::Folder,
                content_x + 20.0,
                top + 20.0,
                24.0,
                my3_accent(),
            );
            ui.text(
                Face::SemiBold,
                15.0,
                content_x + 54.0,
                top + 18.0,
                my3_text(),
                "This folder is empty",
            );
            ui.hint_line(
                content_x + 54.0,
                top + 40.0,
                (content_w - 72.0).max(80.0),
                "Use Import to copy files from Android storage, + Folder to create a directory, or Paste from clipboard.",
                my3_muted(),
            );
            return;
        }

        let row_h = 64.0;
        let total_h = self.catalog.fm_entries.len() as f32 * row_h;
        let max_scroll = (total_h - (bottom - top)).max(0.0);
        self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
        self.list_view = Some([top, bottom, max_scroll]);

        ui.set_clip(Some([
            content_x - 2.0,
            top,
            content_w + 4.0,
            (bottom - top).max(1.0),
        ]));
        let entries_snapshot = self.catalog.fm_entries.clone();
        for (idx, entry) in entries_snapshot.iter().enumerate() {
            let y = top + idx as f32 * row_h - self.catalog.scroll;
            let card_h = 56.0;
            let selected = self.catalog.fm_selected.contains(&entry.rel_path);
            let check_r = [content_x + 4.0, y + 6.0, 44.0, 44.0];
            let actions_w = if compact { 256.0 } else { 304.0 };
            let open_r = [
                content_x + 48.0,
                y,
                (content_w - 52.0 - actions_w).max(60.0),
                card_h,
            ];
            let btn_w = (actions_w - 12.0) / 4.0;
            let exp_r = [content_x + content_w - actions_w, y + 6.0, btn_w, 44.0];
            let info_r = [exp_r[0] + btn_w + 4.0, y + 6.0, btn_w, 44.0];
            let ren_r = [info_r[0] + btn_w + 4.0, y + 6.0, btn_w, 44.0];
            let del_r = [ren_r[0] + btn_w + 4.0, y + 6.0, btn_w, 44.0];

            self.list_targets.push((open_r, Action::FmOpenEntry(idx)));
            self.list_targets
                .push((check_r, Action::FmToggleSelect(idx)));
            self.list_targets.push((exp_r, Action::FmExportSingle(idx)));
            self.list_targets.push((info_r, Action::FmOpenDetails(idx)));
            self.list_targets.push((ren_r, Action::FmOpenRename(idx)));
            self.list_targets
                .push((del_r, Action::FmRequestDeleteSingle(idx)));

            if y + card_h < top || y > bottom {
                continue;
            }
            ui.rounded(
                content_x,
                y,
                content_w,
                card_h,
                8.0,
                if selected {
                    my3_nav_active()
                } else {
                    my3_card_bg()
                },
            );
            ui.stroke_rounded(
                content_x,
                y,
                content_w,
                card_h,
                8.0,
                2.0,
                if selected {
                    my3_accent()
                } else {
                    my3_card_border()
                },
            );

            ui.m3_checkbox(content_x + 14.0, y + 18.0, 20.0, selected, "");
            if let Some(c) = ui.clip_rect(check_r) {
                self.targets.push((c, Action::FmToggleSelect(idx)));
            }

            let (entry_icon, type_tag, tag_col) = if entry.is_dir {
                (Icon::Folder, "DIR", my3_accent())
            } else if entry.name.ends_with(".hmod")
                || entry.name.ends_with(".jar")
                || entry.name.ends_with(".mod.json")
            {
                (Icon::Mods, "MOD", my3_accent())
            } else if entry.name.ends_with(".hshader") {
                (Icon::Shaders, "SHD", mc_diamond_accent())
            } else if entry.name.ends_with(".zip") {
                (Icon::Packs, "ZIP", mc_diamond_accent())
            } else {
                (Icon::FileText, "FILE", my3_muted())
            };
            ui.rounded(
                content_x + 44.0,
                y + 10.0,
                36.0,
                36.0,
                7.0,
                if entry.is_dir {
                    my3_accent_soft()
                } else {
                    my3_surface_high()
                },
            );
            ui.icon(
                entry_icon,
                content_x + 53.0,
                y + 19.0,
                18.0,
                tag_col,
            );

            let tx = content_x + 88.0;
            let badge_w = 40.0;
            let max_tw = (content_w - 96.0 - actions_w).max(50.0);
            let title_max = (max_tw - badge_w - 8.0).max(40.0);
            let fit_name = ui.fit_text(Face::SemiBold, 13.8, &entry.name, title_max);
            let name_w = ui.text(
                Face::SemiBold,
                13.8,
                tx,
                y + 7.0,
                my3_text(),
                &fit_name,
            );
            let bx = tx + name_w + 6.0;
            if bx + badge_w <= tx + max_tw {
                ui.rounded(bx, y + 8.0, badge_w, 18.0, 4.0, my3_surface_high());
                ui.stroke_rounded(bx, y + 8.0, badge_w, 18.0, 4.0, 1.5, tag_col);
                ui.centered_fit(Face::SemiBold, 9.5, [bx, y + 8.0, badge_w, 18.0], tag_col, type_tag);
            }
            let meta_line = if entry.is_dir {
                format!("Folder  •  {} item(s)  •  Tap to open", entry.size_bytes)
            } else {
                format!(
                    "{}  •  {}  •  {}",
                    entry.kind_label,
                    crate::catalog::format_file_size(entry.size_bytes),
                    crate::document_store::format_timestamp_utc(entry.modified_secs)
                )
            };
            ui.text_clipped(
                Face::Regular,
                11.5,
                tx,
                y + 30.0,
                max_tw,
                my3_muted(),
                &meta_line,
            );
            if let Some(c) = ui.clip_rect(open_r) {
                self.targets.push((c, Action::FmOpenEntry(idx)));
            }

            button(
                ui,
                &mut self.targets,
                exp_r,
                "Export",
                Action::FmExportSingle(idx),
                false,
            );
            button(
                ui,
                &mut self.targets,
                info_r,
                "Details",
                Action::FmOpenDetails(idx),
                false,
            );
            button(
                ui,
                &mut self.targets,
                ren_r,
                "Rename",
                Action::FmOpenRename(idx),
                false,
            );
            button(
                ui,
                &mut self.targets,
                del_r,
                "Delete",
                Action::FmRequestDeleteSingle(idx),
                false,
            );
        }
        ui.set_clip(None);
    }

    /// Modal dialogs for the Integrated Mini File Manager:
    /// - Mandatory Delete Confirmation (`FmModal::ConfirmDelete`)
    /// - Rename with `Ui::text_field` & path-traversal validation (`FmModal::Rename`)
    /// - Create New Folder with `Ui::text_field` (`FmModal::NewFolder`)
    /// - View File Details with metadata & read-only text preview (`FmModal::Details`)
    fn draw_fm_modal(&mut self, ui: &mut Ui, w: f32, h: f32, ime_top_dp: Option<f32>) {
        let Some(modal) = self.catalog.fm_modal.clone() else {
            return;
        };
        self.targets.clear();
        self.list_targets.clear();
        self.list_view = None;

        let modal_t = self.anim.modal_anim.clamp(0.2, 1.0);
        ui.rounded(
            0.0,
            0.0,
            w,
            h,
            0.0,
            horizon_client::hud::rgba(6, 5, 12, (185.0 * modal_t) as u8),
        );

        match modal {
            crate::catalog::FmModal::ConfirmDelete { paths } => {
                let mw = (w - 32.0).min(436.0);
                let mh = 204.0;
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
                ui.stroke_rounded(
                    mx,
                    my,
                    mw,
                    mh,
                    10.0,
                    2.0,
                    horizon_client::ui_theme::active_theme().danger,
                );
                ui.icon(
                    Icon::Trash,
                    mx + 20.0,
                    my + 20.0,
                    22.0,
                    horizon_client::ui_theme::active_theme().danger,
                );
                let title = if paths.len() == 1 {
                    "Delete selected item?".to_owned()
                } else {
                    format!("Delete {} selected items?", paths.len())
                };
                ui.text(
                    Face::SemiBold,
                    18.0,
                    mx + 50.0,
                    my + 18.0,
                    my3_text(),
                    &title,
                );
                let preview_names = paths.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                ui.text_clipped(
                    Face::Medium,
                    12.8,
                    mx + 20.0,
                    my + 54.0,
                    mw - 40.0,
                    my3_accent(),
                    &preview_names,
                );
                ui.hint_line(
                    mx + 20.0,
                    my + 82.0,
                    mw - 40.0,
                    "This permanently deletes the selected file(s) from this profile and cannot be undone.",
                    my3_muted(),
                );
                let bw = (mw - 52.0) * 0.5;
                button(
                    ui,
                    &mut self.targets,
                    [mx + 20.0, my + mh - 60.0, bw, 44.0],
                    "Cancel",
                    Action::FmCloseModal,
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    [mx + 32.0 + bw, my + mh - 60.0, bw, 44.0],
                    "Confirm Delete",
                    Action::FmConfirmDelete,
                    true,
                );
            }
            crate::catalog::FmModal::Rename { target_rel } => {
                let mw = (w - 32.0).min(440.0);
                let mh = 208.0;
                let mx = (w - mw) * 0.5;
                let mut my = (h - mh) * 0.5;
                if let Some(ime_y) = ime_top_dp {
                    my = my.min((ime_y - mh - 8.0).max(6.0));
                }
                ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
                ui.stroke_rounded(mx, my, mw, mh, 10.0, 2.0, my3_accent());
                ui.text(
                    Face::SemiBold,
                    18.0,
                    mx + 20.0,
                    my + 16.0,
                    my3_text(),
                    "Rename File or Folder",
                );
                ui.hint_line(
                    mx + 20.0,
                    my + 44.0,
                    mw - 40.0,
                    &format!("Target: /{target_rel} (Slashes and '..' are rejected)"),
                    my3_muted(),
                );
                let field_r = ui.text_field(
                    mx + 20.0,
                    my + 72.0,
                    mw - 40.0,
                    50.0,
                    "NEW NAME",
                    &self.catalog.fm_input_text,
                    "Enter new filename",
                    self.catalog.editing == Some("fm_rename"),
                );
                self.targets.push((field_r, Action::Field("fm_rename")));
                let bw = (mw - 52.0) * 0.5;
                button(
                    ui,
                    &mut self.targets,
                    [mx + 20.0, my + mh - 60.0, bw, 44.0],
                    "Cancel",
                    Action::FmCloseModal,
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    [mx + 32.0 + bw, my + mh - 60.0, bw, 44.0],
                    "Save Name",
                    Action::FmSubmitRename,
                    true,
                );
            }
            crate::catalog::FmModal::NewFolder => {
                let mw = (w - 32.0).min(440.0);
                let mh = 208.0;
                let mx = (w - mw) * 0.5;
                let mut my = (h - mh) * 0.5;
                if let Some(ime_y) = ime_top_dp {
                    my = my.min((ime_y - mh - 8.0).max(6.0));
                }
                ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
                ui.stroke_rounded(mx, my, mw, mh, 10.0, 2.0, my3_accent());
                ui.text(
                    Face::SemiBold,
                    18.0,
                    mx + 20.0,
                    my + 16.0,
                    my3_text(),
                    "Create New Folder",
                );
                let loc = if self.catalog.fm_current_dir.is_empty() {
                    "/".to_owned()
                } else {
                    format!("/{}", self.catalog.fm_current_dir)
                };
                ui.hint_line(
                    mx + 20.0,
                    my + 44.0,
                    mw - 40.0,
                    &format!("Location: {loc}"),
                    my3_muted(),
                );
                let field_r = ui.text_field(
                    mx + 20.0,
                    my + 72.0,
                    mw - 40.0,
                    50.0,
                    "FOLDER NAME",
                    &self.catalog.fm_input_text,
                    "Enter folder name",
                    self.catalog.editing == Some("fm_new_folder"),
                );
                self.targets.push((field_r, Action::Field("fm_new_folder")));
                let bw = (mw - 52.0) * 0.5;
                button(
                    ui,
                    &mut self.targets,
                    [mx + 20.0, my + mh - 60.0, bw, 44.0],
                    "Cancel",
                    Action::FmCloseModal,
                    false,
                );
                button(
                    ui,
                    &mut self.targets,
                    [mx + 32.0 + bw, my + mh - 60.0, bw, 44.0],
                    "Create Folder",
                    Action::FmSubmitNewFolder,
                    true,
                );
            }
            crate::catalog::FmModal::Details(details) => {
                let mw = (w - 32.0).min(580.0);
                let mh = (h - 28.0).min(368.0);
                let mx = (w - mw) * 0.5;
                let my = (h - mh) * 0.5;
                ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
                ui.stroke_rounded(mx, my, mw, mh, 10.0, 2.0, my3_accent());
                ui.text_clipped(
                    Face::SemiBold,
                    17.5,
                    mx + 20.0,
                    my + 16.0,
                    mw - 86.0,
                    my3_text(),
                    &details.name,
                );
                let close_r = [mx + mw - 58.0, my + 12.0, 44.0, 44.0];
                icon_action_button(
                    ui,
                    &mut self.targets,
                    close_r,
                    my3_surface_high(),
                    Icon::Close,
                    Action::FmCloseModal,
                );

                let meta_summary = format!(
                    "Path: /{}  •  Kind: {}  •  Size: {} ({} bytes)  •  Modified: {}",
                    details.rel_path,
                    details.kind_label,
                    crate::catalog::format_file_size(details.size_bytes),
                    details.size_bytes,
                    details.modified_label
                );
                ui.hint_line(mx + 20.0, my + 44.0, mw - 84.0, &meta_summary, mc_diamond_accent());
                ui.fill(mx + 18.0, my + 68.0, mw - 36.0, 2.0, my3_border());

                let box_y = my + 78.0;
                let box_h = (mh - 144.0).max(60.0);
                ui.rounded(mx + 18.0, box_y, mw - 36.0, box_h, 8.0, my3_card_bg());
                ui.stroke_rounded(mx + 18.0, box_y, mw - 36.0, box_h, 8.0, 2.0, my3_card_border());
                ui.set_clip(Some([mx + 22.0, box_y + 4.0, mw - 44.0, box_h - 8.0]));
                for (i, line) in details.preview_lines.iter().enumerate() {
                    let ly = box_y + 8.0 + i as f32 * 18.0;
                    if ly + 16.0 > box_y + box_h {
                        break;
                    }
                    ui.text_clipped(Face::Mono, 11.8, mx + 26.0, ly, mw - 52.0, my3_text(), line);
                }
                ui.set_clip(None);

                let btn_y = my + mh - 56.0;
                if let Some(entry_idx) = self
                    .catalog
                    .fm_entries
                    .iter()
                    .position(|e| e.rel_path == details.rel_path)
                {
                    let bw = (mw - 56.0) / 4.0;
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 18.0, btn_y, bw, 44.0],
                        "Rename",
                        Action::FmOpenRename(entry_idx),
                        false,
                    );
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 24.0 + bw, btn_y, bw, 44.0],
                        "Export",
                        Action::FmExportSingle(entry_idx),
                        false,
                    );
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 30.0 + bw * 2.0, btn_y, bw, 44.0],
                        "Delete",
                        Action::FmRequestDeleteSingle(entry_idx),
                        false,
                    );
                    button(
                        ui,
                        &mut self.targets,
                        [mx + 36.0 + bw * 3.0, btn_y, bw, 44.0],
                        "Done",
                        Action::FmCloseModal,
                        true,
                    );
                } else {
                    button(
                        ui,
                        &mut self.targets,
                        [mx + mw - 134.0, btn_y, 116.0, 44.0],
                        "Close",
                        Action::FmCloseModal,
                        true,
                    );
                }
            }
        }
    }

    /// Full screen Material 3 view for update detection and automated installation.
    fn draw_update_fullscreen_ui(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let status = crate::updater::get_status();
        let (info, _is_downloading, _is_downloaded) = match &status {
            crate::updater::UpdateStatus::Available(info) => (Some(info.clone()), false, false),
            crate::updater::UpdateStatus::Downloading { .. } => {
                let info = self.catalog.update_info.clone();
                (info, true, false)
            }
            crate::updater::UpdateStatus::Downloaded { .. } => {
                let info = self.catalog.update_info.clone();
                (info, false, true)
            }
            crate::updater::UpdateStatus::Error(_) => {
                let info = self.catalog.update_info.clone();
                (info, false, false)
            }
            _ => (None, false, false),
        };

        if let Some(ref i) = info {
            self.catalog.update_info = Some(i.clone());
            if !self.catalog.update_ui_open && status != crate::updater::UpdateStatus::Dismissed {
                self.catalog.update_ui_open = true;
            }
        }

        if !self.catalog.update_ui_open {
            return;
        }

        let Some(info) = self.catalog.update_info.clone() else {
            return;
        };

        // Material 3 Animation: smooth slide-up and fade-in
        self.catalog.update_anim_time = (self.catalog.update_anim_time + 0.06).min(1.0);
        let ease = 1.0 - (1.0 - self.catalog.update_anim_time).powi(3);
        let slide_y = (1.0 - ease) * 60.0;

        self.targets.clear();
        self.list_targets.clear();
        self.list_view = None;

        // Full screen background scrim
        ui.rounded(
            0.0,
            0.0,
            w,
            h,
            0.0,
            horizon_client::hud::rgba(8, 7, 16, (235.0 * ease) as u8),
        );

        // Center Material 3 Container Card
        let mw = (w - 32.0).clamp(320.0, 680.0);
        let mh = (h - 28.0).clamp(340.0, 520.0);
        let mx = (w - mw) * 0.5;
        let my = (h - mh) * 0.5 + slide_y;

        ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
        ui.stroke_rounded(mx, my, mw, mh, 10.0, 2.0, my3_accent());

        // Header with Obsidian & Emerald/Diamond Icon Badge
        let head_y = my + 18.0;
        let icon_box_r = [mx + 20.0, head_y, 46.0, 46.0];
        ui.rounded(
            icon_box_r[0],
            icon_box_r[1],
            icon_box_r[2],
            icon_box_r[3],
            8.0,
            my3_accent_soft(),
        );
        ui.stroke_rounded(
            icon_box_r[0],
            icon_box_r[1],
            icon_box_r[2],
            icon_box_r[3],
            8.0,
            2.0,
            my3_accent(),
        );
        ui.icon(
            Icon::HorizonLogo,
            mx + 32.0,
            head_y + 12.0,
            22.0,
            my3_accent(),
        );

        let title_x = mx + 76.0;
        ui.text(
            Face::SemiBold,
            19.0,
            title_x,
            head_y + 1.0,
            my3_text(),
            &loc("Update available", "Update tersedia"),
        );
        let badge_text = format!("v{}  →  v{}", crate::updater::CURRENT_VERSION, info.version);
        let badge_w = ui.measure(Face::SemiBold, 11.8, &badge_text) + 18.0;
        let badge_r = [title_x, head_y + 25.0, badge_w, 22.0];
        ui.rounded(
            badge_r[0],
            badge_r[1],
            badge_r[2],
            badge_r[3],
            6.0,
            mc_diamond_soft(),
        );
        ui.stroke_rounded(
            badge_r[0],
            badge_r[1],
            badge_r[2],
            badge_r[3],
            6.0,
            2.0,
            mc_diamond_accent(),
        );
        ui.centered_fit(Face::SemiBold, 11.5, badge_r, mc_diamond_accent(), &badge_text);

        // Changelog Content Box
        let box_y = head_y + 56.0;
        let box_h = (mh - 168.0).max(110.0);
        let box_w = mw - 40.0;
        ui.rounded(mx + 20.0, box_y, box_w, box_h, 8.0, my3_card_bg());
        ui.stroke_rounded(mx + 20.0, box_y, box_w, box_h, 8.0, 2.0, my3_border());

        ui.text(
            Face::SemiBold,
            13.5,
            mx + 32.0,
            box_y + 12.0,
            my3_accent(),
            &loc("What's new", "Apa yang baru"),
        );

        let mut rows = crate::release_notes::parse_body(&info.changelog);
        if rows.is_empty() {
            rows.push((None, loc("Details coming soon.", "Isi pembaruan segera hadir.")));
        }
        draw_note_rows(ui, mx + 32.0, box_y + 36.0, box_w - 24.0, box_y + box_h - 10.0, &rows);

        // Progress or Status Bar when downloading / installing (emerald/diamond 2px framed bar)
        let status_y = my + mh - 80.0;
        match &status {
            crate::updater::UpdateStatus::Downloading {
                progress,
                downloaded,
                total,
            } => {
                let track_w = mw - 40.0;
                let track_r = [mx + 20.0, status_y, track_w, 12.0];
                ui.rounded(
                    track_r[0],
                    track_r[1],
                    track_r[2],
                    track_r[3],
                    5.0,
                    my3_card_bg(),
                );
                ui.stroke_rounded(
                    track_r[0],
                    track_r[1],
                    track_r[2],
                    track_r[3],
                    5.0,
                    2.0,
                    my3_border(),
                );
                let fill_w = (track_w * progress).clamp(6.0, track_w);
                ui.rounded(
                    track_r[0],
                    track_r[1],
                    fill_w,
                    track_r[3],
                    5.0,
                    my3_accent(),
                );
                let prog_lbl = format!(
                    "Downloading: {:.1} / {:.1} MiB ({:.0}%)",
                    *downloaded as f32 / 1048576.0,
                    *total as f32 / 1048576.0,
                    progress * 100.0
                );
                ui.text(
                    Face::SemiBold,
                    12.0,
                    mx + 20.0,
                    status_y - 19.0,
                    mc_diamond_accent(),
                    &prog_lbl,
                );
            }
            crate::updater::UpdateStatus::Downloaded { .. } => {
                ui.text(
                    Face::SemiBold,
                    12.2,
                    mx + 20.0,
                    status_y - 16.0,
                    my3_accent(),
                    "Download complete. Ready to install.",
                );
            }
            crate::updater::UpdateStatus::Error(e) => {
                ui.text_clipped(
                    Face::Medium,
                    12.0,
                    mx + 20.0,
                    status_y - 16.0,
                    (mw - 40.0).max(80.0),
                    horizon_client::ui_theme::active_theme().danger,
                    e,
                );
            }
            _ => {}
        }

        // Source line
        ui.text(
            Face::Regular,
            11.5,
            mx + 20.0,
            my + mh - 80.0,
            my3_muted(),
            &loc(
                "Downloaded from luminyxx.netlify.app",
                "Diunduh dari luminyxx.netlify.app",
            ),
        );

        // Bottom buttons (>= 44dp): later, the update list, and the download page.
        let btn_y = my + mh - 56.0;
        let btn_h = 44.0;
        let room = mw - 40.0 - 16.0;
        let unit = room / 3.6;
        button(ui, &mut self.targets, [mx + 20.0, btn_y, unit, btn_h], &loc("Later", "Nanti"), Action::CloseUpdateScreen, false);
        button(
            ui,
            &mut self.targets,
            [mx + 28.0 + unit, btn_y, unit * 1.3, btn_h],
            &loc("Update list", "Daftar update"),
            Action::OpenNotes,
            false,
        );
        button(
            ui,
            &mut self.targets,
            [mx + 36.0 + unit * 2.3, btn_y, unit * 1.3, btn_h],
            &loc("Download on web", "Unduh di web"),
            Action::TriggerUpdateInstall,
            true,
        );
    }

    /// Material You 3 Project Detail Dialog showing Modrinth PFP, Description,
    /// Gallery Screenshots, and selectable Versions to Download.
    fn draw_project_modal(&mut self, ui: &mut Ui, w: f32, h: f32) {
        // The install label asks the catalog about the project the modal is showing, so work it out
        // before the modal is borrowed mutably for drawing.
        let Some(install_label) = self.catalog.project_modal.as_ref().map(|modal| {
            let version = modal
                .versions
                .get(modal.selected_version)
                .map_or_else(|| "Latest".to_owned(), |v| v.number.clone());
            if let Some(bundled) = modal.bundled_id {
                if self.catalog.bundled_enabled.contains(bundled) {
                    "Installed (Tap to Disable)".to_owned()
                } else {
                    loc(
                        &format!("Enable Built-in ({version})"),
                        &format!("Aktifkan bawaan ({version})"),
                    )
                }
            } else if let Some(state) = self.catalog.download_label(&modal.project) {
                state
            } else {
                loc(
                    &format!("Download {} ({version})", modal.project.kind.label()),
                    &format!("Unduh {} ({version})", horizon_client::ui_theme::i18n::tr(modal.project.kind.label())),
                )
            }
        }) else {
            return;
        };
        let Some(modal) = &mut self.catalog.project_modal else {
            return;
        };
        if modal.bundled_id == Some("voicechat") {
            // Credit for the setup, and the full description in the launcher's language.
            modal.author = loc(
                "LumiNyx Built-in  •  settings by Nyxraa",
                "LumiNyx Built-in  •  setelan oleh Nyxraa",
            );
            modal.description = loc(
                "Proximity voice chat for servers with Simple Voice Chat. Make and join groups (with a password if you like), pick your microphone and speakers, choose how you talk (hold a key or voice activation) and change how the menu and the on-screen status look. Press V to open the menu.",
                "Voice chat jarak dekat untuk server dengan Simple Voice Chat. Buat dan masuk grup (boleh pakai password), pilih mikrofon dan speaker, atur cara bicara (tahan tombol atau suara otomatis), dan ubah tampilan menu serta status di layar. Tekan V untuk membuka menu.",
            );
        }
        self.targets.clear();
        self.list_targets.clear();

        // Scrim backdrop
        let alpha = (185.0 * self.anim.modal_anim.clamp(0.2, 1.0)) as u8;
        ui.rounded(
            0.0,
            0.0,
            w,
            h,
            0.0,
            horizon_client::hud::rgba(6, 5, 12, alpha),
        );

        let pop = horizon_client::ui_theme::motion::spring_expressive_spatial(self.anim.modal_anim.clamp(0.0, 1.0));
        let scale_in = 0.88 + 0.12 * pop;
        let mw = ((w - 44.0).min(640.0) * scale_in).max(280.0);
        let mh = ((h - 36.0).min(385.0) * scale_in).max(230.0);
        let mx = (w - mw) * 0.5;
        let my = (h - mh) * 0.5;
        // A deep shadow behind the window, so it floats above the dimmed screen.
        for k in 1..=5 {
            let g = k as f32 * 3.0;
            ui.rounded(
                mx - g,
                my - g + 10.0,
                mw + g * 2.0,
                mh + g * 2.0,
                16.0 + g,
                horizon_client::hud::rgba(0, 0, 0, 14),
            );
        }

        ui.rounded(mx, my, mw, mh, 16.0, color::with_alpha(my3_surface(), 0.80));
        glass(ui, mx, my, mw, mh, 16.0, None);
        ui.stroke_rounded(mx, my, mw, mh, 16.0, 1.0, color::with_alpha(my3_accent(), 0.7));

        // Modal Top Header (PFP + Title + Author/Downloads + >=44dp Close Button)
        let icon_drawn = if let Some((iw, ih, rgba)) = self.catalog.icons.get(&modal.project.id) {
            ui.image(
                &modal.project.id,
                *iw,
                *ih,
                rgba,
                mx + 18.0,
                my + 14.0,
                52.0,
                52.0,
            )
        } else {
            false
        };
        if !icon_drawn {
            ui.rounded(mx + 18.0, my + 14.0, 52.0, 52.0, 8.0, my3_accent_soft());
            ui.stroke_rounded(mx + 18.0, my + 14.0, 52.0, 52.0, 8.0, 2.0, my3_accent());
            ui.icon(
                page_icon(self.catalog.page),
                mx + 32.0,
                my + 28.0,
                24.0,
                my3_accent(),
            );
        }

        if modal.bundled_id == Some("voicechat") {
            // A small round badge with the setup's author logo on the icon's corner.
            let (bx, by, bs) = (mx + 18.0 + 52.0 - 24.0, my + 14.0 + 52.0 - 24.0, 28.0);
            ui.rounded(bx - 2.0, by - 2.0, bs + 4.0, bs + 4.0, (bs + 4.0) * 0.5, my3_surface());
            nyxraa_badge(ui, bx, by, bs);
        }

        let close_rect = [mx + mw - 60.0, my + 14.0, 44.0, 44.0];
        icon_action_button(
            ui,
            &mut self.targets,
            close_rect,
            my3_surface_high(),
            Icon::Close,
            Action::CloseProjectModal,
        );

        let title_max = (mw - 156.0).max(100.0);
        let fitted_title = ui.fit_text(Face::SemiBold, 19.0, &modal.project.title, title_max);
        ui.text(
            Face::SemiBold,
            19.0,
            mx + 80.0,
            my + 14.0,
            my3_text(),
            &fitted_title,
        );

        let mut meta_parts = vec![loc(&format!("by {}", modal.author), &format!("oleh {}", modal.author))];
        if modal.downloads > 0 {
            meta_parts.push(loc(
                &format!("{} downloads", format_downloads(modal.downloads)),
                &format!("{} unduhan", format_downloads(modal.downloads)),
            ));
        }
        if !modal.license.is_empty() {
            meta_parts.push(modal.license.clone());
        }
        if modal.loading {
            meta_parts.push(loc(
                "Syncing Modrinth details...",
                "Menyinkronkan detail Modrinth...",
            ));
        }
        let meta_line = meta_parts.join("  •  ");
        let fitted_meta = ui.fit_text(Face::Medium, 12.2, &meta_line, title_max);
        ui.text(
            Face::Medium,
            12.2,
            mx + 80.0,
            my + 41.0,
            mc_diamond_accent(),
            &fitted_meta,
        );

        // Crisp 2px divider under modal header
        ui.fill(mx + 16.0, my + 74.0, mw - 32.0, 1.0, color::with_alpha(color::hex(0xFFFFFF, 255), 0.18));

        // Scrollable Body Area (Description + Gallery Screenshots + Versions List)
        let body_top = my + 84.0;
        let body_bottom = my + mh - 68.0;
        let inner_x = mx + 18.0;
        let inner_w = mw - 36.0;

        let two_col = mw >= 480.0;
        let col_gap = 14.0;
        let left_w = if two_col { (inner_w - col_gap) * 0.56 } else { inner_w };
        let right_w = if two_col { inner_w - col_gap - left_w } else { inner_w };
        let right_x = if two_col { inner_x + left_w + col_gap } else { inner_x };
        let desc_lines =
            wrap_text_lines(ui, Face::Regular, 13.2, &modal.description, left_w - 8.0);
        let desc_h = (desc_lines.len() as f32 * 19.5).max(24.0);
        let gallery_h = if modal.screenshots.is_empty() {
            0.0
        } else {
            120.0
        };
        let versions_h = 30.0 + (modal.versions.len().min(6) as f32) * 48.0;
        let total_content_h = if two_col {
            (24.0 + desc_h + gallery_h + 16.0).max(versions_h + 16.0)
        } else {
            24.0 + desc_h + gallery_h + versions_h + 16.0
        };
        let max_scroll = (total_content_h - (body_bottom - body_top)).max(0.0);
        modal.scroll = modal.scroll.clamp(0.0, max_scroll);
        self.list_view = Some([body_top, body_bottom, max_scroll]);

        ui.set_clip(Some([
            mx + 4.0,
            body_top,
            mw - 8.0,
            (body_bottom - body_top).max(1.0),
        ]));
        let mut cy = body_top - modal.scroll;
        let col_top = cy;

        // Section 1: About / Description
        if cy + 20.0 >= body_top && cy <= body_bottom {
            ui.text(
                Face::SemiBold,
                14.0,
                inner_x,
                cy,
                my3_accent(),
                "About Project",
            );
        }
        cy += 22.0;
        for line in &desc_lines {
            if cy + 19.0 >= body_top && cy <= body_bottom {
                ui.text(Face::Regular, 13.2, inner_x, cy, my3_text(), line);
            }
            cy += 19.5;
        }
        cy += 8.0;

        // Section 2: Screenshots (from Modrinth gallery)
        if !modal.screenshots.is_empty() {
            if cy + 20.0 >= body_top && cy <= body_bottom {
                ui.text(
                    Face::SemiBold,
                    14.5,
                    inner_x,
                    cy,
                    my3_accent(),
                    "Screenshots",
                );
            }
            cy += 24.0;
            let count = modal.screenshots.len().min(3) as f32;
            let gap = 10.0;
            let card_w = ((left_w - gap * (count - 1.0)) / count).clamp(80.0, 200.0);
            let card_h = 86.0;
            if cy + card_h >= body_top && cy <= body_bottom {
                for (idx, (caption, sw, sh, rgba)) in modal.screenshots.iter().take(3).enumerate() {
                    let sx = inner_x + idx as f32 * (card_w + gap);
                    glass(ui, sx, cy, card_w, card_h, 10.0, None);
                    let key = format!("shot:{}:{idx}", modal.project.id);
                    let _ = ui.image(
                        &key,
                        *sw,
                        *sh,
                        rgba,
                        sx + 3.0,
                        cy + 3.0,
                        card_w - 6.0,
                        card_h - 24.0,
                    );
                    let cap_fit = ui.fit_text(Face::Regular, 11.5, caption, card_w - 12.0);
                    ui.text(
                        Face::Regular,
                        11.5,
                        sx + 6.0,
                        cy + card_h - 18.0,
                        my3_muted(),
                        &cap_fit,
                    );
                }
            }
            cy += card_h + 12.0;
        }

        // Section 3: Selectable Versions to Download (right column when wide)
        if two_col {
            cy = col_top;
        }
        let (inner_x, inner_w) = (right_x, right_w);
        if cy + 20.0 >= body_top && cy <= body_bottom {
            ui.text(
                Face::SemiBold,
                14.5,
                inner_x,
                cy,
                my3_accent(),
                "Versions",
            );
        }
        cy += 24.0;
        for (v_idx, ver) in modal.versions.iter().take(6).enumerate() {
            let selected = modal.selected_version == v_idx;
            let row_rect = [inner_x, cy, inner_w, 44.0];
            self.list_targets
                .push((row_rect, Action::SelectModalVersion(v_idx)));
            if cy + 44.0 >= body_top && cy <= body_bottom {
                glass(ui, inner_x, cy, inner_w, 44.0, 10.0, None);
                if selected {
                    ui.rounded(inner_x, cy, inner_w, 44.0, 10.0, my3_accent_soft());
                    ui.stroke_rounded(inner_x, cy, inner_w, 44.0, 10.0, 1.5, my3_accent());
                }
                let ver_title = format!(
                    "{}v{}  •  MC {}  ({})",
                    if selected { "● " } else { "○ " },
                    ver.number,
                    ver.game_versions.first().map_or("26.3", String::as_str),
                    if ver.loaders.is_empty() {
                        modal.project.source.label().to_owned()
                    } else {
                        ver.loaders.join(", ")
                    }
                );
                let fitted_v = ui.fit_text(Face::Medium, 13.5, &ver_title, inner_w - 24.0);
                ui.text(
                    Face::Medium,
                    13.5,
                    inner_x + 14.0,
                    cy + 12.0,
                    if selected { my3_text() } else { my3_muted() },
                    &fitted_v,
                );
                if let Some(c) = ui.clip_rect(row_rect) {
                    self.targets.push((c, Action::SelectModalVersion(v_idx)));
                }
            }
            cy += 48.0;
        }

        ui.set_clip(None);
        // Modal Bottom Action Bar (>=44dp Close & Install buttons)
        ui.fill(mx + 16.0, my + mh - 62.0, mw - 32.0, 1.0, color::with_alpha(color::hex(0xFFFFFF, 255), 0.18));

        button(
            ui,
            &mut self.targets,
            [mx + 18.0, my + mh - 54.0, 114.0, 44.0],
            "Close",
            Action::CloseProjectModal,
            false,
        );
        button(
            ui,
            &mut self.targets,
            [mx + 142.0, my + mh - 54.0, mw - 160.0, 44.0],
            &install_label,
            Action::InstallModalProject,
            true,
        );
    }

    /// Remembers this version, so the note is not shown again.
    pub(super) fn close_whats_new(&mut self) {
        self.whats_new_open = false;
        self.notes_open = false;
        let _ = std::fs::write(self.home.join("whatsnew-seen.txt"), crate::updater::CURRENT_VERSION);
    }

    /// The update list: a chip for each version, and what that version changed.
    fn draw_notes_modal(&mut self, ui: &mut Ui, w: f32, h: f32) {
        self.targets.clear();
        self.list_targets.clear();
        self.list_view = None;
        let releases = crate::release_notes::releases();
        let sel = self.notes_sel.min(releases.len().saturating_sub(1));
        let modal_t = self.anim.modal_anim.clamp(0.25, 1.0);
        ui.rounded(0.0, 0.0, w, h, 0.0, horizon_client::hud::rgba(4, 6, 14, (210.0 * modal_t) as u8));
        let mw = (w - 28.0).clamp(320.0, 560.0);
        let mh = (h - 24.0).clamp(260.0, 440.0);
        let mx = (w - mw) * 0.5;
        let my = (h - mh) * 0.5 + (1.0 - modal_t) * 10.0;
        ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
        ui.stroke_rounded(mx, my, mw, mh, 10.0, 2.0, my3_accent());
        ui.text(Face::SemiBold, 17.5, mx + 18.0, my + 14.0, my3_text(), &loc("Update list", "Daftar update"));
        let mut chip_x = mx + 18.0;
        let chip_y = my + 46.0;
        for (i, release) in releases.iter().enumerate().take(8) {
            let label = format!("v{}", release.version);
            let chip_w = ui.measure(Face::SemiBold, 12.0, &label) + 22.0;
            if chip_x + chip_w > mx + mw - 18.0 {
                break;
            }
            let rect = [chip_x, chip_y, chip_w, 28.0];
            if i == sel {
                ui.rounded(rect[0], rect[1], rect[2], rect[3], 14.0, my3_accent());
                ui.centered_fit(Face::SemiBold, 12.0, rect, my3_on_accent(), &label);
            } else {
                ui.rounded(rect[0], rect[1], rect[2], rect[3], 14.0, my3_card_bg());
                ui.stroke_rounded(rect[0], rect[1], rect[2], rect[3], 14.0, 1.0, my3_border());
                ui.centered_fit(Face::SemiBold, 12.0, rect, my3_muted(), &label);
            }
            self.targets.push((rect, Action::NotesVersion(i)));
            chip_x += chip_w + 8.0;
        }
        if let Some(release) = releases.get(sel) {
            ui.text(Face::Regular, 12.0, mx + 18.0, my + 86.0, my3_muted(), &format!("v{} · {}", release.version, release.date));
            let rows: Vec<(Option<crate::release_notes::Kind>, String)> =
                release.notes.iter().map(|n| (Some(n.kind), loc(n.en, n.id))).collect();
            draw_note_rows(ui, mx + 18.0, my + 108.0, mw - 36.0, my + mh - 66.0, &rows);
        }
        button(ui, &mut self.targets, [mx + 18.0, my + mh - 56.0, mw - 36.0, 44.0], &loc("Close", "Tutup"), Action::CloseWhatsNew, true);
    }

    fn draw_diagnostics_summary_modal(&mut self, ui: &mut Ui, w: f32, h: f32) {
        self.targets.clear();
        self.list_targets.clear();
        self.list_view = None;

        let modal_t = self.anim.modal_anim.clamp(0.25, 1.0);
        ui.rounded(
            0.0,
            0.0,
            w,
            h,
            0.0,
            horizon_client::hud::rgba(4, 6, 14, (198.0 * modal_t) as u8),
        );

        let mw = (w - 28.0).clamp(320.0, 560.0);
        let mh = (h - 24.0).clamp(248.0, 356.0);
        let mx = (w - mw) * 0.5;
        let my = (h - mh) * 0.5 + (1.0 - modal_t) * 10.0;

        ui.rounded(
            mx + 2.0,
            my + 6.0,
            mw,
            mh,
            22.0,
            horizon_client::hud::rgba(0, 0, 0, 175),
        );
        ui.rounded(mx, my, mw, mh, 10.0, my3_surface());
        ui.stroke_rounded(mx, my, mw, mh, 10.0, 2.0, my3_accent());

        // Header icon & title
        ui.rounded(mx + 18.0, my + 14.0, 38.0, 38.0, 8.0, my3_accent_soft());
        ui.stroke_rounded(mx + 18.0, my + 14.0, 38.0, 38.0, 8.0, 2.0, my3_accent());
        ui.icon(Icon::Terminal, mx + 28.0, my + 24.0, 18.0, my3_accent());
        ui.text(
            Face::SemiBold,
            17.5,
            mx + 66.0,
            my + 13.0,
            my3_text(),
            "Diagnostics & Runtime Health Summary",
        );
        ui.text(
            Face::Regular,
            12.0,
            mx + 66.0,
            my + 34.0,
            my3_muted(),
            "Live renderer pipeline, profile state, error log & telemetry status",
        );

        ui.fill(mx + 16.0, my + 60.0, mw - 32.0, 2.0, my3_border());

        // 2x2 Metric Grid Cards
        let c = &self.catalog.config;
        let gx = mx + 18.0;
        let gw = mw - 36.0;
        let half_w = (gw - 10.0) * 0.5;
        let card1_y = my + 70.0;
        let card2_y = card1_y + 54.0;

        let gpu_txt = format!(
            "{}  •  {}% Scale  •  {}",
            c.renderer.label(),
            c.render_scale.percent(),
            c.device.display_label()
        );
        let prof_txt = format!(
            "Profile {}  •  UI {}  •  {}",
            c.profile + 1,
            c.ui_scale_label(),
            c.input_host.label()
        );
        let anim_txt = format!(
            "Launcher Anim: {}  •  Game Anim: {}",
            if c.disable_launcher_animations {
                "OFF"
            } else {
                "ON"
            },
            if c.disable_game_animations {
                "OFF"
            } else {
                "ON"
            }
        );
        let perf_txt = format!(
            "SuperPerf: {}  •  FastUpload: {}  •  ADPF: {}",
            if c.super_perf_mode { "ON" } else { "OFF" },
            if c.fast_chunk_upload { "ON" } else { "OFF" },
            if c.device.performance_hints {
                "ON"
            } else {
                "OFF"
            }
        );

        for (r_idx, (title, val, x_off, y_pos)) in [
            ("GRAPHICS & DISPLAY PIPELINE", gpu_txt.as_str(), gx, card1_y),
            (
                "ACTIVE PROFILE & INPUT HOST",
                prof_txt.as_str(),
                gx + half_w + 10.0,
                card1_y,
            ),
            ("ANIMATION & MOTION STATE", anim_txt.as_str(), gx, card2_y),
            (
                "PERFORMANCE & UPLOAD BOOST",
                perf_txt.as_str(),
                gx + half_w + 10.0,
                card2_y,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let _ = r_idx;
            ui.rounded(x_off, y_pos, half_w, 48.0, 8.0, my3_card_bg());
            ui.stroke_rounded(x_off, y_pos, half_w, 48.0, 8.0, 2.0, my3_card_border());
            ui.text_clipped(
                Face::SemiBold,
                10.8,
                x_off + 10.0,
                y_pos + 6.0,
                half_w - 20.0,
                mc_diamond_accent(),
                title,
            );
            let fit_v = ui.fit_text(Face::Medium, 12.0, val, half_w - 20.0);
            ui.text(
                Face::Medium,
                12.0,
                x_off + 10.0,
                y_pos + 24.0,
                my3_text(),
                &fit_v,
            );
        }

        // Summary & Error Log Box
        let log_y = card2_y + 56.0;
        let log_h = (mh - (log_y - my) - 66.0).max(58.0);
        ui.rounded(gx, log_y, gw, log_h, 8.0, my3_card_bg());
        ui.stroke_rounded(gx, log_y, gw, log_h, 8.0, 2.0, my3_card_border());

        let summary_str = crate::diagnostics::summary(&self.home);
        let err_str = std::fs::read_to_string(self.home.join("android-error.txt"))
            .ok()
            .map(|e| crate::diagnostics::redact(&e))
            .unwrap_or_else(|| {
                "None — last session exited cleanly with zero unhandled errors.".into()
            });

        ui.text(
            Face::SemiBold,
            11.2,
            gx + 12.0,
            log_y + 6.0,
            my3_accent(),
            "DIAGNOSTICS SUMMARY & LAST HANDLED ERROR",
        );
        let fit_sum = ui.fit_text(Face::Regular, 11.8, &summary_str, gw - 24.0);
        ui.text(
            Face::Regular,
            11.8,
            gx + 12.0,
            log_y + 24.0,
            my3_text(),
            &fit_sum,
        );
        let fit_err = ui.fit_text(
            Face::Mono,
            11.5,
            &format!("Last Error: {err_str}"),
            gw - 24.0,
        );
        ui.text(
            Face::Mono,
            11.5,
            gx + 12.0,
            log_y + 42.0,
            my3_muted(),
            &fit_err,
        );

        // Bottom Action Buttons (>=44dp): Close | Open Reports | Export ZIP
        let btn_y = my + mh - 56.0;
        let bw3 = (gw - 16.0) / 3.0;
        button(
            ui,
            &mut self.targets,
            [gx, btn_y, bw3, 44.0],
            "Close",
            Action::CloseDiagnosticsSummary,
            false,
        );
        button(
            ui,
            &mut self.targets,
            [gx + bw3 + 8.0, btn_y, bw3, 44.0],
            "Open Reports",
            Action::OpenReportsFolder,
            false,
        );
        button(
            ui,
            &mut self.targets,
            [gx + (bw3 + 8.0) * 2.0, btn_y, bw3, 44.0],
            "Export ZIP",
            Action::ExportDiagnostics,
            true,
        );
    }

    /// Revamped Settings tab matching `45062.jpg` with 2-column MY3 category cards
    /// and dedicated sub-pages for Video, Launcher, Controls, Experimental, and Diagnostics.
    #[allow(clippy::too_many_arguments)]
    fn draw_settings_page(
        &mut self,
        ui: &mut Ui,
        content_x: f32,
        content_w: f32,
        h: f32,
        compact: bool,
        slide_y: f32,
        ime_top_dp: Option<f32>,
    ) {
        // Video is what the Settings tab opens on; the icon rail switches sections.
        let cat = match self.catalog.settings_category {
            SettingsCategory::Overview => SettingsCategory::Video,
            other => other,
        };
        // Category pills across the top (LumiNyx look), card content below.
        let pills = [
            (loc("Video", "Video"), SettingsCategory::Video),
            (loc("Launcher", "Launcher"), SettingsCategory::Launcher),
            (loc("Controls", "Kontrol"), SettingsCategory::Controls),
            (loc("Experimental", "Eksperimen"), SettingsCategory::Experimental),
            (loc("Diagnostics", "Diagnosa"), SettingsCategory::Diagnostics),
            (loc("Account", "Akun"), SettingsCategory::Account),
        ];
        let pill_y = 44.0 + slide_y;
        let pill_gap = 6.0;
        let pill_w = ((ui.w - 24.0 - pill_gap * 5.0) / 6.0).max(40.0);
        for (i, (label, target)) in pills.into_iter().enumerate() {
            let active = cat == target
                || (cat == SettingsCategory::Theme && target == SettingsCategory::Launcher);
            button(
                ui,
                &mut self.targets,
                [12.0 + i as f32 * (pill_w + pill_gap), pill_y, pill_w, 30.0],
                &label,
                Action::SettingsCat(target),
                active,
            );
        }
        let content_x = 12.0;
        let content_w = (ui.w - content_x - 12.0).max(160.0);
        let compact = content_w < 430.0;

        // Sub-category Header Bar with hierarchical Back button
        let header_y = 82.0 + slide_y;
        // Only the theme editor is nested; it returns to Launcher settings.
        let title_x = if cat == SettingsCategory::Theme {
            button(
                ui,
                &mut self.targets,
                [content_x, header_y, 72.0, 28.0],
                "← Back",
                Action::SettingsCat(SettingsCategory::Launcher),
                false,
            );
            content_x + 80.0
        } else {
            content_x
        };
        let fitted_cat = ui.fit_text(
            Face::SemiBold,
            15.0,
            cat.title(),
            (content_w - 80.0).max(80.0),
        );
        ui.text(
            Face::SemiBold,
            15.0,
            title_x,
            header_y + 4.0,
            my3_text(),
            &fitted_cat,
        );

        let has_perf_strip = matches!(
            cat,
            SettingsCategory::Video | SettingsCategory::Experimental
        );
        if has_perf_strip {
            let strip_y = 110.0 + slide_y;
            let strip_h = 30.0;
            let gap = 8.0;
            let c_ref = &self.catalog.config;
            let cols = if cat == SettingsCategory::Video { 4 } else { 3 };
            let pw = (content_w - gap * (cols as f32 - 1.0)) / cols as f32;
            button(
                ui,
                &mut self.targets,
                [content_x, strip_y, pw, strip_h],
                "Max FPS (260)",
                Action::ToggleMaxFpsMode,
                c_ref.max_fps_mode,
            );
            button(
                ui,
                &mut self.targets,
                [content_x + pw + gap, strip_y, pw, strip_h],
                "Super Perf",
                Action::ToggleSuperPerf,
                c_ref.super_perf_mode,
            );
            button(
                ui,
                &mut self.targets,
                [content_x + (pw + gap) * 2.0, strip_y, pw, strip_h],
                "60 Hz Battery",
                Action::ToggleBatteryPerf,
                c_ref.battery_perf_mode,
            );
            if cat == SettingsCategory::Video {
                let ren_lbl = format!("GPU: {}", c_ref.renderer.label());
                button(
                    ui,
                    &mut self.targets,
                    [content_x + (pw + gap) * 3.0, strip_y, pw, strip_h],
                    &ren_lbl,
                    Action::Renderer,
                    true,
                );
            }
        }
        let list_top = (if has_perf_strip { 146.0 } else { 112.0 }) + slide_y;
        let list_bottom = h - 2.0;
        let card_h = 64.0;
        let step_y = 72.0;

        let game_home = self.catalog.config.game_home(&self.home);
        let opts = horizon_client::settings::Settings::load(&game_home.join("options.txt"));
        let touch_cfg =
            horizon_client::touch::Settings::load_from(&game_home.join("horizon-touch.json"));

        match cat {
            SettingsCategory::Video => {
                let c = &self.catalog.config;
                let count = 17;
                let extra_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let max_scroll =
                    (count as f32 * step_y + extra_ime - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let renderer_str = format!("{} v", c.renderer.label());
                let res_pct = c.render_scale.percent().clamp(25, 100);
                let res_frac = ((res_pct - 25) as f32 / 75.0).clamp(0.0, 1.0);
                let res_str = if self.catalog.editing == Some("render_scale") {
                    self.catalog.render_scale_text.clone()
                } else {
                    format!("{res_pct}%")
                };
                let hz_str = format!("{} v", c.device.display_label());
                let aspect_str = format!("{} v", c.screen.aspect.label());
                let orient_str = format!("{} v", c.orientation.label());
                let rd_str = format!("{} chunks", opts.render_distance);
                let rd_frac = ((opts.render_distance - 2) as f32 / 30.0).clamp(0.0, 1.0);
                let sd_str = format!("{} chunks", opts.simulation_distance);
                let sd_frac = ((opts.simulation_distance - 5) as f32 / 27.0).clamp(0.0, 1.0);
                let fov_str = format!("{:.0}°", opts.fov);
                let fov_frac = ((opts.fov - 30.0) / 80.0).clamp(0.0, 1.0);
                let preset_str = format!("{} ›", capitalize(&opts.graphics_preset));
                let fps_str = if opts.max_fps >= 260 {
                    "Unlimited ›".to_owned()
                } else {
                    format!("{} FPS ›", opts.max_fps)
                };
                let clouds_str = match opts.clouds.as_str() {
                    "false" => "Off ›",
                    "fast" => "Fast ›",
                    _ => "Fancy ›",
                };
                let game_anim_off = c.disable_game_animations || touch_cfg.disable_game_animations;

                let rows: [(&str, &str, SettingControl<'_>); 17] = [
                    (
                        "DISPLAY, RESOLUTION & RENDERER PIPELINE",
                        "Hardware GPU backend, 3D resolution scale, refresh rate & display geometry",
                        SettingControl::SectionHeader(c.renderer.label(), Icon::Monitor),
                    ),
                    (
                        "Rendering backend (Vulkan / GLES)",
                        "Hardware GPU driver pipeline used when launching Minecraft",
                        SettingControl::Button(&renderer_str, Action::Renderer, true),
                    ),
                    (
                        "Client resolution scale",
                        "3D framebuffer resolution percentage (also adjustable live in-game via Floating Menu)",
                        if self.catalog.editing == Some("render_scale") {
                            SettingControl::TextField {
                                label: "SCALE %",
                                value: &self.catalog.render_scale_text,
                                hint: "25 - 100%",
                                active: true,
                                action: Action::Field("render_scale"),
                            }
                        } else {
                            SettingControl::Slider {
                                value_label: &res_str,
                                fraction: res_frac,
                                minus_action: Action::RenderScaleDelta(-5),
                                plus_action: Action::RenderScaleDelta(5),
                            }
                        },
                    ),
                    (
                        "Display refresh rate",
                        "Preferred Android screen refresh rate (60Hz / 90Hz / 120Hz)",
                        SettingControl::Button(&hz_str, Action::DisplayHz, false),
                    ),
                    (
                        "Display aspect ratio",
                        "Native fullscreen, 16:9 widescreen, 4:3 classic or square",
                        SettingControl::Button(&aspect_str, Action::Aspect, false),
                    ),
                    (
                        "Screen orientation",
                        "Sensor landscape, locked landscape or portrait layout",
                        SettingControl::Button(&orient_str, Action::Orientation, false),
                    ),
                    (
                        "Immersive fullscreen",
                        "Hide Android system navigation bars during launcher and gameplay",
                        SettingControl::Toggle(c.screen.immersive, Action::Immersive),
                    ),
                    (
                        "Avoid camera cutout / notch",
                        "Inset HUD away from punch-hole cameras and curved display edges",
                        SettingControl::Toggle(c.screen.avoid_cutout, Action::Cutout),
                    ),
                    (
                        "IN-GAME GRAPHICS, DISTANCES & MOTION",
                        "Chunk visibility, simulation radius, FOV, framerate & animation controls",
                        SettingControl::SectionHeader("Minecraft Video", Icon::Shaders),
                    ),
                    (
                        "Render Distance",
                        "Visible chunk radius (6–8 chunks recommended on Mali-G52 with shaders)",
                        SettingControl::Slider {
                            value_label: &rd_str,
                            fraction: rd_frac,
                            minus_action: Action::RenderDistDelta(-2),
                            plus_action: Action::RenderDistDelta(2),
                        },
                    ),
                    (
                        "Simulation Distance",
                        "Active entity and block-tick radius around the player",
                        SettingControl::Slider {
                            value_label: &sd_str,
                            fraction: sd_frac,
                            minus_action: Action::SimDistDelta(-1),
                            plus_action: Action::SimDistDelta(1),
                        },
                    ),
                    (
                        "Field of View (FOV)",
                        "Horizontal camera view angle in degrees",
                        SettingControl::Slider {
                            value_label: &fov_str,
                            fraction: fov_frac,
                            minus_action: Action::FovDelta(-5.0),
                            plus_action: Action::FovDelta(5.0),
                        },
                    ),
                    (
                        "Graphics Quality Preset",
                        "Cycle between Fast, Fancy and Fabulous rendering modes",
                        SettingControl::Button(&preset_str, Action::CycleGraphicsPreset, false),
                    ),
                    (
                        "Max Framerate Ceiling",
                        "Cap gameplay FPS to save power or unlock for high-refresh displays",
                        SettingControl::Button(&fps_str, Action::CycleMaxFps, false),
                    ),
                    (
                        "Vertical Sync & Cloud Rendering",
                        "Tap switch to toggle VSync, or cycle Clouds in in-game video options",
                        SettingControl::Toggle(opts.vsync, Action::ToggleVsync),
                    ),
                    (
                        "Menu Background Blur",
                        "Cached zero-lag backdrop blur when opening inventory or pause menus",
                        SettingControl::Toggle(opts.menu_blur > 0, Action::ToggleMenuBlur),
                    ),
                    (
                        "Disable In-Game Animations",
                        "Turn off animated block textures, chunk fade, hand bobbing & UI transitions completely",
                        SettingControl::Toggle(game_anim_off, Action::ToggleGameAnimations),
                    ),
                ];
                let _ = clouds_str;

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                let grid_total = draw_setting_grid(
                    ui,
                    &mut self.targets,
                    &mut self.list_targets,
                    &mut self.anim,
                    rows,
                    content_x,
                    content_w,
                    list_top + 0.0,
                    list_top,
                    list_bottom,
                    self.catalog.scroll,
                    step_y,
                    card_h,
                    ime_top_dp.is_none(),
                );
                let grid_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let grid_max = (0.0 + grid_total + grid_ime - (list_bottom - list_top)).max(0.0);
                self.list_view = Some([list_top, list_bottom, grid_max]);
                self.catalog.scroll = self.catalog.scroll.min(grid_max);
                ui.set_clip(None);
            }
            SettingsCategory::Launcher => {
                let c = &self.catalog.config;
                let count = 20;
                let extra_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let max_scroll =
                    (count as f32 * step_y + extra_ime - (list_bottom - list_top)).max(0.0);
                if self.catalog.editing == Some("server")
                    && let Some(ime_y) = ime_top_dp
                {
                    let server_y = list_top + 9.0 * step_y - self.catalog.scroll;
                    if server_y + card_h > ime_y - 12.0 {
                        self.catalog.scroll = (list_top + 9.0 * step_y + card_h - (ime_y - 16.0))
                            .clamp(0.0, max_scroll);
                    }
                }
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let ui_scale_str = format!("{} v", c.ui_scale_label());
                let profile_str = format!("Profile {} v", c.profile + 1);
                let input_str = format!("{} v", c.input_host.label());
                let worker_str = if c.worker_limit == 0 {
                    "Auto (Big.LITTLE Safe) v".to_owned()
                } else {
                    format!("{} threads v", c.worker_limit)
                };
                let cache_str = if c.cache_budget_mib == 0 {
                    "Default (80 MiB) v".to_owned()
                } else {
                    format!("{} MiB v", c.cache_budget_mib)
                };
                let server_str = if c.server.is_empty() {
                    "Singleplayer / Tap to set".to_owned()
                } else {
                    c.server.clone()
                };
                let game_anim_off = c.disable_game_animations || touch_cfg.disable_game_animations;

                self.music.rescan_if_due();
                let music_now = if self.music.count() == 0 {
                    "Belum ada lagu: tambahkan dari file (mp3, ogg, wav, m4a, flac)".to_owned()
                } else {
                    format!("{} lagu  •  {}", self.music.count(), self.music.title())
                };
                let music_delete_sub = if self.music.count() == 0 {
                    "Tidak ada lagu".to_owned()
                } else {
                    format!("Hapus file '{}' dari daftar", self.music.title())
                };
                let music_state = if self.music.is_playing() { "Jeda" } else { "Putar" };
                let rows: [(&str, &str, SettingControl<'_>); 20] = [
                    (
                        "APPEARANCE, DPI SCALING & MOTION",
                        "Material 3 Expressive theme studio, adaptive phone DPI scaling & animation toggles",
                        SettingControl::SectionHeader(c.theme.preset.label(), Icon::Settings),
                    ),
                    (
                        "Launcher UI scale (Phone DPI)",
                        "Adapts launcher cards, text and buttons to your screen DPI",
                        SettingControl::Button(&ui_scale_str, Action::UiScale, false),
                    ),
                    (
                        "Disable Launcher Animations",
                        "Turn off page transitions, nav rail slides, shimmer & modal animations in launcher",
                        SettingControl::Toggle(
                            c.disable_launcher_animations,
                            Action::ToggleLauncherAnimations,
                        ),
                    ),
                    (
                        "Disable In-Game Animations",
                        "Turn off animated block textures, chunk fade, view bobbing & HUD animations in-game",
                        SettingControl::Toggle(game_anim_off, Action::ToggleGameAnimations),
                    ),
                    (
                        "PROFILES, WORKER THREADS & STORAGE",
                        "Isolated game profiles, CPU worker threads, RAM cache & direct server launch",
                        SettingControl::SectionHeader(&profile_str, Icon::Folder),
                    ),
                    (
                        "Active game profile",
                        "Each profile isolates its own worlds, mods and options",
                        SettingControl::Button(&profile_str, Action::Profile, false),
                    ),
                    (
                        "Input host mode",
                        "Switch between touchscreen HUD and physical mouse/keyboard",
                        SettingControl::Button(&input_str, Action::InputHost, false),
                    ),
                    (
                        "Chunk worker thread ceiling",
                        "Background worldgen and chunk meshing worker limit",
                        SettingControl::Button(&worker_str, Action::WorkerLimit, false),
                    ),
                    (
                        "Reusable RAM cache budget",
                        "Pooled audio & mesh buffer cache ceiling",
                        SettingControl::Button(&cache_str, Action::CacheBudget, false),
                    ),
                    (
                        "Quick-join server address",
                        "Optional server IP:port to connect immediately on Play",
                        SettingControl::TextField {
                            label: "SERVER IP",
                            value: &c.server,
                            hint: &server_str,
                            active: self.catalog.editing == Some("server"),
                            action: Action::Field("server"),
                        },
                    ),
                    (
                        "Open game & world folders",
                        "Manage saves, resource packs and mods in Android Files",
                        SettingControl::Button("Open Files", Action::GameFiles, false),
                    ),
                    (
                        "Language",
                        "Bahasa launcher: Indonesia atau English",
                        SettingControl::Button(
                            if c.language_id { "Indonesia" } else { "English" },
                            Action::ToggleLanguage,
                            false,
                        ),
                    ),
                    (
                        "MUSIK, KURSOR & CADANGAN",
                        "Lagu sendiri, mouse virtual kustom, dan cadangan dunia",
                        SettingControl::SectionHeader("LumiNyx", Icon::Folder),
                    ),
                    (
                        "Musik: tambah lagu",
                        &music_now,
                        SettingControl::Button("Tambah lagu", Action::MusicAdd, true),
                    ),
                    (
                        "Musik: putar / jeda",
                        "Berhenti sendiri saat app ditinggal, lanjut saat kembali",
                        SettingControl::Button(music_state, Action::MusicToggle, false),
                    ),
                    (
                        "Musik: lagu berikutnya",
                        "Pindah ke lagu selanjutnya di daftar",
                        SettingControl::Button("Berikutnya", Action::MusicNext, false),
                    ),
                    (
                        "Musik: hapus lagu ini",
                        &music_delete_sub,
                        SettingControl::Button("Hapus", Action::MusicDelete, false),
                    ),
                    (
                        "Mouse virtual: gambar atau GIF",
                        "Pilih gambar atau GIF untuk pointer mouse virtual di game",
                        SettingControl::Button("Pilih gambar", Action::MousePickImage, true),
                    ),
                    (
                        "Mouse virtual: kembali ke panah bawaan",
                        "Hapus gambar kustom dan pakai panah biasa",
                        SettingControl::Button("Reset", Action::MouseResetImage, false),
                    ),
                    (
                        "Cadangkan dunia ke folder pilihanmu",
                        "Simpan semua dunia (saves) sebagai zip di folder publik yang kamu pilih",
                        SettingControl::Button("Cadangkan", Action::BackupSaves, false),
                    ),
                ];

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                let grid_total = draw_setting_grid(
                    ui,
                    &mut self.targets,
                    &mut self.list_targets,
                    &mut self.anim,
                    rows,
                    content_x,
                    content_w,
                    list_top + 0.0,
                    list_top,
                    list_bottom,
                    self.catalog.scroll,
                    step_y,
                    card_h,
                    ime_top_dp.is_none(),
                );
                let grid_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let grid_max = (0.0 + grid_total + grid_ime - (list_bottom - list_top)).max(0.0);
                self.list_view = Some([list_top, list_bottom, grid_max]);
                self.catalog.scroll = self.catalog.scroll.min(grid_max);
                ui.set_clip(None);
            }
            SettingsCategory::Theme => {
                use horizon_client::ui_theme::{
                    BackgroundMode, GradientDirection, THEME_ACCENT_SWATCHES,
                    THEME_BG_SWATCHES_DARK, THEME_BG_SWATCHES_LIGHT, ThemeAppearance, ThemePreset,
                    color,
                };
                let theme_cfg = self.catalog.config.theme.clone();
                let resolved = theme_cfg.resolve();
                let total_h = if theme_cfg.background_mode == BackgroundMode::Gradient {
                    802.0
                } else if theme_cfg.background_mode == BackgroundMode::Custom {
                    742.0
                } else {
                    692.0
                };
                let extra_ime = if ime_top_dp.is_some() { 200.0 } else { 0.0 };
                let max_scroll = (total_h + extra_ime - (list_bottom - list_top)).max(0.0);
                if let Some(ime_y) = ime_top_dp {
                    let target_row_y = match self.catalog.editing {
                        Some("theme_accent") => Some(list_top + 370.0),
                        Some("theme_bg" | "theme_surface") => Some(list_top + 454.0),
                        Some("theme_grad_start" | "theme_grad_mid" | "theme_grad_end") => {
                            Some(list_top + 582.0)
                        }
                        _ => None,
                    };
                    if let Some(raw_y) = target_row_y {
                        let vis_y = raw_y - self.catalog.scroll;
                        if vis_y + 56.0 > ime_y - 12.0 {
                            self.catalog.scroll =
                                (raw_y + 56.0 - (ime_y - 16.0)).clamp(0.0, max_scroll);
                        }
                    }
                }
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                let mut cy = list_top - self.catalog.scroll;

                // 1. Live Interactive Theme Preview Card (with smooth pulse on change)
                let pulse = 0.985 + 0.015 * self.anim.theme_pulse;
                let prev_h = 96.0;
                let pw = content_w * pulse;
                let px = content_x + (content_w - pw) * 0.5;
                if cy + prev_h >= list_top && cy <= list_bottom {
                    ui.rounded(px, cy, pw, prev_h, 16.0, resolved.surface);
                    ui.clipped([px + 2.0, cy + 2.0, pw - 4.0, prev_h - 4.0], |ui| {
                        ui.draw_theme_background(
                            px + 2.0,
                            cy + 2.0,
                            pw - 4.0,
                            prev_h - 4.0,
                            &resolved,
                        );
                    });
                    ui.stroke_rounded(px, cy, pw, prev_h, 16.0, 1.5, resolved.accent);

                    // Mini surface card inside Live Preview
                    let inner_w = (pw - 28.0).max(160.0);
                    let inner_x = px + 14.0;
                    let inner_y = cy + 12.0;
                    ui.rounded(inner_x, inner_y, inner_w, 72.0, 8.0, resolved.surface);
                    ui.stroke_rounded(inner_x, inner_y, inner_w, 72.0, 8.0, 2.0, resolved.border);
                    ui.rounded(
                        inner_x + 12.0,
                        inner_y + 12.0,
                        48.0,
                        22.0,
                        6.0,
                        resolved.accent_soft,
                    );
                    ui.centered_fit(
                        Face::SemiBold,
                        11.0,
                        [inner_x + 12.0, inner_y + 12.0, 48.0, 22.0],
                        resolved.accent,
                        "LIVE",
                    );
                    let p_title = format!(
                        "{} • {} • {}",
                        theme_cfg.preset.label(),
                        if resolved.is_light { "Light" } else { "Dark" },
                        theme_cfg.background_mode.label()
                    );
                    let fit_pt =
                        ui.fit_text(Face::SemiBold, 13.5, &p_title, (inner_w - 190.0).max(80.0));
                    ui.text(
                        Face::SemiBold,
                        13.5,
                        inner_x + 62.0,
                        inner_y + 11.0,
                        resolved.text_primary,
                        &fit_pt,
                    );
                    let p_sub = format!(
                        "Accent {}  •  Background {}",
                        theme_cfg.custom_accent_hex,
                        if resolved.is_gradient {
                            format!(
                                "{} → {}",
                                theme_cfg.gradient_start_hex, theme_cfg.gradient_end_hex
                            )
                        } else {
                            theme_cfg.custom_bg_hex.clone()
                        }
                    );
                    let fit_ps =
                        ui.fit_text(Face::Regular, 11.0, &p_sub, (inner_w - 190.0).max(80.0));
                    ui.text(
                        Face::Regular,
                        11.0,
                        inner_x + 12.0,
                        inner_y + 42.0,
                        resolved.text_muted,
                        &fit_ps,
                    );

                    // Reset to Default button inside Live Preview card
                    let reset_r = [inner_x + inner_w - 118.0, inner_y + 18.0, 106.0, 36.0];
                    button(
                        ui,
                        &mut self.targets,
                        reset_r,
                        "Reset Default",
                        Action::ResetTheme,
                        false,
                    );
                    self.list_targets.push((reset_r, Action::ResetTheme));
                }
                cy += prev_h + 14.0;

                // 2. Appearance Mode (Dark vs Light) & Background Mode (Solid, Gradient, Horizon, Nightly, Custom GIF)
                if cy + 44.0 >= list_top && cy <= list_bottom {
                    let half = (content_w - 10.0) * 0.5;
                    let quarter = (half - 6.0) * 0.5;
                    for (i, (lbl, mode, active)) in [
                        ("Dark", ThemeAppearance::Dark, !resolved.is_light),
                        ("Light", ThemeAppearance::Light, resolved.is_light),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = [content_x + i as f32 * (quarter + 6.0), cy, quarter, 38.0];
                        button(
                            ui,
                            &mut self.targets,
                            r,
                            lbl,
                            Action::SetThemeAppearance(mode),
                            active,
                        );
                        self.list_targets
                            .push((r, Action::SetThemeAppearance(mode)));
                    }
                }
                cy += 50.0;
                if cy + 44.0 >= list_top && cy <= list_bottom {
                    let fifth = (content_w - 24.0) / 5.0;
                    for (i, (lbl, bmode, active)) in [
                        (
                            "Solid BG",
                            BackgroundMode::Solid,
                            theme_cfg.background_mode == BackgroundMode::Solid,
                        ),
                        (
                            "Gradient BG",
                            BackgroundMode::Gradient,
                            theme_cfg.background_mode == BackgroundMode::Gradient,
                        ),
                        (
                            "LumiNyx BG",
                            BackgroundMode::Horizon,
                            theme_cfg.background_mode == BackgroundMode::Horizon,
                        ),
                        (
                            "Nightly BG",
                            BackgroundMode::Nightly,
                            theme_cfg.background_mode == BackgroundMode::Nightly,
                        ),
                        (
                            "Foto / GIF",
                            BackgroundMode::Custom,
                            theme_cfg.background_mode == BackgroundMode::Custom,
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = [content_x + i as f32 * (fifth + 6.0), cy, fifth, 38.0];
                        button(
                            ui,
                            &mut self.targets,
                            r,
                            lbl,
                            Action::SetThemeBackgroundMode(bmode),
                            active,
                        );
                        self.list_targets
                            .push((r, Action::SetThemeBackgroundMode(bmode)));
                    }
                }
                cy += 50.0;
                if theme_cfg.background_mode == BackgroundMode::Custom {
                    if cy + 44.0 >= list_top && cy <= list_bottom {
                        let cell = (content_w - 18.0) / 4.0;
                        let blur_label = format!("Blur {} -", theme_cfg.custom_blur);
                        let blur_up = format!("Blur {} +", theme_cfg.custom_blur);
                        let dim_label = format!("Gelap {}% -", theme_cfg.custom_dim);
                        let dim_up = format!("Gelap {}% +", theme_cfg.custom_dim);
                        for (i, (lbl, act)) in [
                            (blur_label.as_str(), Action::StepBgBlur(-1)),
                            (blur_up.as_str(), Action::StepBgBlur(1)),
                            (dim_label.as_str(), Action::StepBgDim(-1)),
                            (dim_up.as_str(), Action::StepBgDim(1)),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let r = [content_x + i as f32 * (cell + 6.0), cy, cell, 38.0];
                            button(ui, &mut self.targets, r, lbl, act, false);
                            self.list_targets.push((r, act));
                        }
                    }
                    cy += 50.0;
                }

                // 3. Preset Themes Grid (8 Presets: 2 rows x 4 columns on wide, or 4 rows x 2 columns on compact)
                ui.text(
                    Face::SemiBold,
                    12.5,
                    content_x,
                    cy,
                    my3_accent(),
                    "PRESET THEMES",
                );
                cy += 22.0;
                let p_cols = if compact { 2 } else { 4 };
                let p_gap = 8.0;
                let p_w = (content_w - p_gap * (p_cols as f32 - 1.0)) / p_cols as f32;
                let p_h = 54.0;
                let p_rows = ThemePreset::ALL.len().div_ceil(p_cols);
                for (idx, preset) in ThemePreset::ALL.into_iter().enumerate() {
                    let col = idx % p_cols;
                    let row = idx / p_cols;
                    let rx = content_x + col as f32 * (p_w + p_gap);
                    let ry = cy + row as f32 * (p_h + p_gap);
                    let r = [rx, ry, p_w, p_h];
                    let active = theme_cfg.preset == preset;
                    self.list_targets
                        .push((r, Action::SelectThemePreset(preset)));
                    if ry + p_h >= list_top && ry <= list_bottom {
                        ui.rounded(
                            rx,
                            ry,
                            p_w,
                            p_h,
                            12.0,
                            if active {
                                my3_nav_active()
                            } else {
                                my3_card_bg()
                            },
                        );
                        ui.stroke_rounded(
                            rx,
                            ry,
                            p_w,
                            p_h,
                            12.0,
                            if active { 1.8 } else { 1.0 },
                            if active {
                                my3_accent()
                            } else {
                                my3_card_border()
                            },
                        );
                        let (p_bg, _, p_acc, _, _, _, _) = preset.palette_rgb();
                        ui.rounded(rx + 10.0, ry + 11.0, 16.0, 16.0, 8.0, color::hex(p_bg, 255));
                        ui.stroke_rounded(
                            rx + 10.0,
                            ry + 11.0,
                            16.0,
                            16.0,
                            8.0,
                            1.2,
                            color::hex(p_acc, 255),
                        );
                        ui.rounded(
                            rx + 20.0,
                            ry + 15.0,
                            12.0,
                            12.0,
                            6.0,
                            color::hex(p_acc, 255),
                        );
                        let fit_lbl = ui.fit_text(Face::SemiBold, 11.8, preset.label(), p_w - 42.0);
                        ui.text(
                            Face::SemiBold,
                            11.8,
                            rx + 36.0,
                            ry + 8.0,
                            my3_text(),
                            &fit_lbl,
                        );
                        let fit_sub =
                            ui.fit_text(Face::Regular, 9.5, preset.subtitle(), p_w - 20.0);
                        ui.text(
                            Face::Regular,
                            9.5,
                            rx + 10.0,
                            ry + 31.0,
                            my3_muted(),
                            &fit_sub,
                        );
                        if let Some(c) = ui.clip_rect(r) {
                            self.targets.push((c, Action::SelectThemePreset(preset)));
                        }
                    }
                }
                cy += p_rows as f32 * (p_h + p_gap) + 8.0;

                // 4. Custom Accent Color Swatches + Hex Input
                ui.text(
                    Face::SemiBold,
                    12.5,
                    content_x,
                    cy,
                    my3_accent(),
                    "CUSTOM ACCENT COLOR",
                );
                cy += 22.0;
                if cy + 52.0 >= list_top && cy <= list_bottom {
                    ui.rounded(content_x, cy, content_w, 50.0, 12.0, my3_card_bg());
                    ui.stroke_rounded(content_x, cy, content_w, 50.0, 8.0, 2.0, my3_card_border());
                    let sw_size = 30.0;
                    let sw_gap = 8.0;
                    for (i, (rgb, hex_str, _name)) in THEME_ACCENT_SWATCHES.into_iter().enumerate()
                    {
                        let sx = content_x + 12.0 + i as f32 * (sw_size + sw_gap);
                        if sx + sw_size > content_x + content_w - 134.0 {
                            break;
                        }
                        let sr = [sx, cy + 10.0, sw_size, sw_size];
                        let is_sel = theme_cfg.custom_accent_hex.eq_ignore_ascii_case(hex_str);
                        ui.rounded(sr[0], sr[1], sr[2], sr[3], 15.0, color::hex(rgb, 255));
                        if is_sel {
                            ui.stroke_rounded(
                                sr[0] - 2.0,
                                sr[1] - 2.0,
                                sr[2] + 4.0,
                                sr[3] + 4.0,
                                17.0,
                                2.0,
                                my3_text(),
                            );
                        }
                        if let Some(c) = ui.clip_rect(sr) {
                            self.targets.push((c, Action::SelectAccentSwatch(rgb)));
                            self.list_targets.push((c, Action::SelectAccentSwatch(rgb)));
                        }
                    }
                    let hex_btn_r = ui.text_field(
                        content_x + content_w - 126.0,
                        cy + 5.0,
                        114.0,
                        40.0,
                        "ACCENT HEX",
                        &theme_cfg.custom_accent_hex,
                        "#9A7BFF",
                        self.catalog.editing == Some("theme_accent"),
                    );
                    if let Some(c) = ui.clip_rect(hex_btn_r) {
                        self.targets.push((c, Action::Field("theme_accent")));
                    }
                    self.list_targets
                        .push((hex_btn_r, Action::Field("theme_accent")));
                }
                cy += 62.0;

                // 5. Custom Background & Surface Colors
                ui.text(
                    Face::SemiBold,
                    12.5,
                    content_x,
                    cy,
                    my3_accent(),
                    "CUSTOM SOLID BACKGROUND & SURFACE COLORS",
                );
                cy += 22.0;
                if cy + 52.0 >= list_top && cy <= list_bottom {
                    ui.rounded(content_x, cy, content_w, 50.0, 12.0, my3_card_bg());
                    ui.stroke_rounded(content_x, cy, content_w, 50.0, 8.0, 2.0, my3_card_border());
                    let bg_swatches = if resolved.is_light {
                        THEME_BG_SWATCHES_LIGHT
                    } else {
                        THEME_BG_SWATCHES_DARK
                    };
                    let sw_size = 30.0;
                    let sw_gap = 8.0;
                    for (i, (rgb, hex_str, _name)) in bg_swatches.into_iter().enumerate() {
                        let sx = content_x + 12.0 + i as f32 * (sw_size + sw_gap);
                        if sx + sw_size > content_x + content_w - 238.0 {
                            break;
                        }
                        let sr = [sx, cy + 10.0, sw_size, sw_size];
                        let is_sel = theme_cfg.custom_bg_hex.eq_ignore_ascii_case(hex_str);
                        ui.rounded(sr[0], sr[1], sr[2], sr[3], 15.0, color::hex(rgb, 255));
                        ui.stroke_rounded(
                            sr[0],
                            sr[1],
                            sr[2],
                            sr[3],
                            15.0,
                            if is_sel { 2.0 } else { 1.0 },
                            if is_sel { my3_accent() } else { my3_border() },
                        );
                        if let Some(c) = ui.clip_rect(sr) {
                            self.targets.push((c, Action::SelectBgSwatch(rgb)));
                            self.list_targets.push((c, Action::SelectBgSwatch(rgb)));
                        }
                    }
                    let bg_hex_r = ui.text_field(
                        content_x + content_w - 232.0,
                        cy + 5.0,
                        108.0,
                        40.0,
                        "BG HEX",
                        &theme_cfg.custom_bg_hex,
                        "#13111C",
                        self.catalog.editing == Some("theme_bg"),
                    );
                    if let Some(c) = ui.clip_rect(bg_hex_r) {
                        self.targets.push((c, Action::Field("theme_bg")));
                    }
                    self.list_targets
                        .push((bg_hex_r, Action::Field("theme_bg")));

                    let surf_hex_r = ui.text_field(
                        content_x + content_w - 118.0,
                        cy + 5.0,
                        108.0,
                        40.0,
                        "CARD HEX",
                        &theme_cfg.custom_surface_hex,
                        "#1D192B",
                        self.catalog.editing == Some("theme_surface"),
                    );
                    if let Some(c) = ui.clip_rect(surf_hex_r) {
                        self.targets.push((c, Action::Field("theme_surface")));
                    }
                    self.list_targets
                        .push((surf_hex_r, Action::Field("theme_surface")));
                }
                cy += 62.0;

                // 6. Custom Gradient Direction & Color Stops
                ui.text(
                    Face::SemiBold,
                    12.5,
                    content_x,
                    cy,
                    my3_accent(),
                    "CUSTOM GRADIENT DIRECTION & COLOR STOPS",
                );
                cy += 22.0;
                if cy + 44.0 >= list_top && cy <= list_bottom {
                    let dir_w = (content_w - 18.0) * 0.25;
                    for (i, dir) in GradientDirection::ALL.into_iter().enumerate() {
                        let r = [content_x + i as f32 * (dir_w + 6.0), cy, dir_w, 36.0];
                        button(
                            ui,
                            &mut self.targets,
                            r,
                            dir.label(),
                            Action::SetGradientDirection(dir),
                            theme_cfg.gradient_direction == dir,
                        );
                        self.list_targets
                            .push((r, Action::SetGradientDirection(dir)));
                    }
                }
                cy += 44.0;

                if cy + 54.0 >= list_top && cy <= list_bottom {
                    ui.rounded(content_x, cy, content_w, 50.0, 12.0, my3_card_bg());
                    ui.stroke_rounded(content_x, cy, content_w, 50.0, 8.0, 2.0, my3_card_border());
                    let stop_w = ((content_w - 36.0) / 3.0).max(80.0);
                    for (i, (lbl, hex_val, field_name)) in [
                        (
                            "Stop 1",
                            theme_cfg.gradient_start_hex.as_str(),
                            "theme_grad_start",
                        ),
                        (
                            if theme_cfg.use_three_stops {
                                "Mid Stop"
                            } else {
                                "Mid (Off)"
                            },
                            theme_cfg.gradient_mid_hex.as_str(),
                            "theme_grad_mid",
                        ),
                        (
                            "End Stop",
                            theme_cfg.gradient_end_hex.as_str(),
                            "theme_grad_end",
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = ui.text_field(
                            content_x + 8.0 + i as f32 * (stop_w + 8.0),
                            cy + 5.0,
                            stop_w,
                            40.0,
                            lbl,
                            hex_val,
                            "#1A1333",
                            self.catalog.editing == Some(field_name),
                        );
                        if let Some(c) = ui.clip_rect(r) {
                            self.targets.push((c, Action::Field(field_name)));
                        }
                        self.list_targets.push((r, Action::Field(field_name)));
                    }
                }
                cy += 58.0;

                if cy + 44.0 >= list_top && cy <= list_bottom {
                    let half = (content_w - 8.0) * 0.5;
                    let three_r = [content_x, cy, half, 38.0];
                    button(
                        ui,
                        &mut self.targets,
                        three_r,
                        if theme_cfg.use_three_stops {
                            "3-Stop Gradient: Enabled"
                        } else {
                            "2-Stop Gradient (Tap for 3)"
                        },
                        Action::ToggleGradientThreeStops,
                        theme_cfg.use_three_stops,
                    );
                    self.list_targets
                        .push((three_r, Action::ToggleGradientThreeStops));

                    let mid_lbl = format!(
                        "Mid Stop Position: {:.0}%",
                        theme_cfg.gradient_mid_pos * 100.0
                    );
                    let mid_r = [content_x + half + 8.0, cy, half, 38.0];
                    button(
                        ui,
                        &mut self.targets,
                        mid_r,
                        &mid_lbl,
                        Action::StepGradientMidPos(1),
                        false,
                    );
                    self.list_targets
                        .push((mid_r, Action::StepGradientMidPos(1)));
                }

                ui.set_clip(None);
            }
            SettingsCategory::Controls => {
                let studio_offset = 196.0;
                let count = 26;
                let max_scroll =
                    (studio_offset + count as f32 * step_y - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let style = touch_cfg.control_style;
                let is_mcpe = style == horizon_client::touch::ControlStyle::Mcpe;
                let is_goy = style == horizon_client::touch::ControlStyle::GoyControl;
                let sys_name = style.label();
                let sys_presets = horizon_client::touch::Settings::list_presets(&game_home, style);
                let preset_label = format!(
                    "{} ({} presets) v",
                    touch_cfg.preset_name,
                    sys_presets.len()
                );
                let preset_sub = format!(
                    "{}  •  controls/{}/{}.json{}",
                    touch_cfg.preset_description,
                    style.storage_subdir(),
                    touch_cfg.preset_id,
                    if touch_cfg.is_default_preset() {
                        " (Protected Default)"
                    } else {
                        ""
                    }
                );
                let editor_title = format!("{} Control Editor", sys_name);
                let editor_sub = match style {
                    horizon_client::touch::ControlStyle::Mcpe => {
                        "Customize MCPE controls with exact Minecraft sprites, size, opacity & alignment"
                    }
                    horizon_client::touch::ControlStyle::GoyControl => {
                        "Customize GoyControl buttons, custom keys, toggle, swipe & pass-through"
                    }
                };
                let preset_row_title = format!("{} Preset Selector", sys_name);
                let copy_title = format!("Copy {} Preset ('{}')", sys_name, touch_cfg.preset_name);
                let copy_btn_label = if self.catalog.editing == Some("profile_name")
                    && self.catalog.config.preset_edit_mode == "copy"
                {
                    "Typing Name..."
                } else if self.catalog.editing == Some("profile_desc")
                    && self.catalog.config.preset_edit_mode == "copy"
                {
                    "Typing Desc..."
                } else {
                    "Copy Preset"
                };
                let edit_meta_title = format!("Edit {} Preset Name & Description", sys_name);
                let edit_meta_sub = if touch_cfg.is_default_preset() {
                    "Default layout is protected and cannot be renamed or overwritten; use Copy Preset"
                } else {
                    "Pencil / Edit: rename or update description of the selected user preset"
                };
                let edit_meta_btn = if touch_cfg.is_default_preset() {
                    "Protected"
                } else if self.catalog.editing == Some("profile_name")
                    && self.catalog.config.preset_edit_mode == "edit"
                {
                    "Typing Name..."
                } else if self.catalog.editing == Some("profile_desc")
                    && self.catalog.config.preset_edit_mode == "edit"
                {
                    "Typing Desc..."
                } else {
                    "Edit (Pencil)"
                };

                let mouse_sens = format!("{:.0}%", opts.sensitivity * 200.0);
                let touch_sens = format!("{:.0}%", touch_cfg.sensitivity * 100.0);
                let btn_scale = format!("{:.0}%", touch_cfg.button_scale * 100.0);
                let ptr_size = format!("{:.0}%", touch_cfg.virtual_mouse_pointer_scale * 100.0);
                let gyro_sens = format!("{:.0}%", touch_cfg.gyro_sensitivity * 100.0);
                let touch_sens_frac = ((touch_cfg.sensitivity - 0.20) / 2.30).clamp(0.0, 1.0);
                let btn_scale_frac = ((touch_cfg.button_scale - 0.50) / 1.50).clamp(0.0, 1.0);
                let ptr_size_frac =
                    ((touch_cfg.virtual_mouse_pointer_scale - 0.50) / 1.50).clamp(0.0, 1.0);
                let gyro_sens_frac = ((touch_cfg.gyro_sensitivity - 0.20) / 2.80).clamp(0.0, 1.0);
                let mouse_sens_frac = opts.sensitivity.clamp(0.0, 1.0);
                let scheme_str = touch_cfg.mode.label();
                let zone_str = touch_cfg.joystick_style.move_area.label();
                let invert_y_active = opts.invert_y || touch_cfg.invert_y;
                let sprint_latch_active = opts.toggle_sprint || touch_cfg.sprint_toggle;

                let rows: [(&str, &str, SettingControl<'_>); 26] = [
                    (
                        "LAYOUT STUDIO, IMPORT & EXPORT PRESETS",
                        "Material 3 HUD editor, automatic MCPE/GoyControl file importer & location picker export",
                        SettingControl::SectionHeader(sys_name, Icon::MenuEquals),
                    ),
                    (
                        &editor_title,
                        editor_sub,
                        SettingControl::Button(
                            "Customize Controls",
                            Action::OpenControlEditor,
                            true,
                        ),
                    ),
                    (
                        &preset_row_title,
                        &preset_sub,
                        SettingControl::Button(&preset_label, Action::ControlProfileChooser, false),
                    ),
                    (
                        "Import Controls from File Manager",
                        "Pick a control .json file; auto-detects MCPE or GoyControl and saves to its folder",
                        SettingControl::Button("Import Controls", Action::ImportControlProfile, true),
                    ),
                    (
                        "Export Active Control Preset",
                        "Open system File Manager to choose where to save your exported control .json",
                        SettingControl::Button("Export Controls", Action::ExportControlProfile, false),
                    ),
                    (
                        &copy_title,
                        "Duplicate selected layout into a new independent preset (asks to replace if same name)",
                        if self.catalog.editing == Some("profile_name") {
                            SettingControl::TextField {
                                label: "PRESET NAME",
                                value: &self.catalog.config.custom_profile_name,
                                hint: "Enter preset name",
                                active: true,
                                action: Action::Field("profile_name"),
                            }
                        } else {
                            SettingControl::Button(copy_btn_label, Action::CopyActivePreset, false)
                        },
                    ),
                    (
                        &edit_meta_title,
                        edit_meta_sub,
                        if self.catalog.editing == Some("profile_desc") {
                            SettingControl::TextField {
                                label: "DESCRIPTION",
                                value: &self.catalog.config.custom_profile_desc,
                                hint: "Enter preset description",
                                active: true,
                                action: Action::Field("profile_desc"),
                            }
                        } else {
                            SettingControl::Button(
                                edit_meta_btn,
                                Action::EditActivePresetMeta,
                                false,
                            )
                        },
                    ),
                    (
                        "CAMERA LOOK & AIMING SENSITIVITY",
                        "Touch swipe responsiveness, 3D look multiplier, Y-axis inversion & crosshair mode",
                        SettingControl::SectionHeader("CAMERA", Icon::Shaders),
                    ),
                    (
                        "Sensitivity (Touch Look Speed)",
                        "Direct finger drag camera rotation speed multiplier",
                        SettingControl::Slider {
                            value_label: &touch_sens,
                            fraction: touch_sens_frac,
                            minus_action: Action::TouchSensDelta(-0.10),
                            plus_action: Action::TouchSensDelta(0.10),
                        },
                    ),
                    (
                        "3D Camera Base Sensitivity",
                        "Base in-game 3D look sensitivity stored in options.txt",
                        SettingControl::Slider {
                            value_label: &mouse_sens,
                            fraction: mouse_sens_frac,
                            minus_action: Action::MouseSensDelta(-0.05),
                            plus_action: Action::MouseSensDelta(0.05),
                        },
                    ),
                    (
                        "Invert Y-Axis",
                        "Inverts vertical camera look direction for touch and mouse",
                        SettingControl::Toggle(invert_y_active, Action::ToggleInvertY),
                    ),
                    (
                        "Split Touch (Aim & Look)",
                        "Separates aiming and camera look with center crosshair",
                        SettingControl::Toggle(touch_cfg.crosshair(), Action::ToggleSplitControls),
                    ),
                    (
                        "MOVEMENT, HUD SCALE & ERGONOMICS",
                        "On-screen button scale, thumbstick vs D-Pad, active touch zone & haptics",
                        SettingControl::SectionHeader("ERGONOMICS", Icon::Settings),
                    ),
                    (
                        "HUD Button Scale",
                        "Global size multiplier for on-screen touch buttons",
                        SettingControl::Slider {
                            value_label: &btn_scale,
                            fraction: btn_scale_frac,
                            minus_action: Action::ButtonScaleDelta(-0.10),
                            plus_action: Action::ButtonScaleDelta(0.10),
                        },
                    ),
                    (
                        "Movement Control Scheme",
                        "Switch between classic D-Pad buttons and analog thumb joystick",
                        SettingControl::Button(scheme_str, Action::ToggleControlScheme, false),
                    ),
                    (
                        "Joystick Active Touch Zone",
                        "Choose Follow Finger, Mid-Bottom Left, Right Side, or Fixed origin",
                        SettingControl::Button(zone_str, Action::CycleJoystickZone, false),
                    ),
                    (
                        "Left-Handed HUD Mirroring",
                        "Mirrors movement controls to the right side of the screen",
                        SettingControl::Toggle(touch_cfg.left_handed, Action::ToggleLeftHanded),
                    ),
                    (
                        "Toggle Sprint Mode",
                        "Latch sprint on a single tap instead of holding the sprint button",
                        SettingControl::Toggle(sprint_latch_active, Action::ToggleSprintLatch),
                    ),
                    (
                        "Inventory Walk Controls",
                        "Keep movement controls active while inventory or chest screens are open",
                        SettingControl::Toggle(
                            touch_cfg.inventory_controls,
                            Action::ToggleInventoryControls,
                        ),
                    ),
                    (
                        "Auto-Jump",
                        "Automatically jump when walking up 1-block terrain steps",
                        SettingControl::Toggle(opts.auto_jump, Action::ToggleAutoJump),
                    ),
                    (
                        "Haptic Touch Vibration",
                        "Tactile vibration feedback when pressing HUD buttons and breaking blocks",
                        SettingControl::Toggle(touch_cfg.vibrate, Action::ToggleTouchVibrate),
                    ),
                    (
                        "VIRTUAL MOUSE & GYROSCOPE MOTION",
                        "Windows 11 menu cursor scaling and motion-assisted gyroscope aiming",
                        SettingControl::SectionHeader("POINTER & GYRO", Icon::Play),
                    ),
                    (
                        "Authoritative Virtual Mouse",
                        "Enable virtual mouse pointer in menus and on-demand in GoyControl",
                        SettingControl::Toggle(
                            touch_cfg.virtual_mouse_enabled,
                            Action::ToggleVirtualMouseEnabled,
                        ),
                    ),
                    (
                        "Virtual Cursor Scale",
                        "Adjust size of the Windows 11 virtual mouse arrow in menus",
                        SettingControl::Slider {
                            value_label: &ptr_size,
                            fraction: ptr_size_frac,
                            minus_action: Action::PointerSizeDelta(-0.10),
                            plus_action: Action::PointerSizeDelta(0.10),
                        },
                    ),
                    (
                        "Gyroscope Aiming",
                        "Tilt your phone for fine bow and crosshair aiming adjustments",
                        SettingControl::Toggle(touch_cfg.gyroscope, Action::ToggleGyro),
                    ),
                    (
                        "Gyroscope Sensitivity",
                        "Fine-tune motion tilt speed when Gyroscope Aiming is enabled",
                        SettingControl::Slider {
                            value_label: &gyro_sens,
                            fraction: gyro_sens_frac,
                            minus_action: Action::GyroSensDelta(-0.10),
                            plus_action: Action::GyroSensDelta(0.10),
                        },
                    ),
                ];

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));

                // M3 Expressive Control Engine Hero Selector Cards
                let picker_y = list_top - self.catalog.scroll;
                if picker_y + 66.0 >= list_top && picker_y <= list_bottom {
                    let half_w = (content_w - 10.0) * 0.5;
                    for (i, (title, sub, badge, selected, action)) in [
                        (
                            "MCPE (Default)",
                            "Vanilla touch sprites, D-Pad & thumbstick",
                            "CLASSIC HUD",
                            is_mcpe,
                            Action::SelectControlMode(horizon_client::touch::ControlStyle::Mcpe),
                        ),
                        (
                            "GoyControl",
                            "Custom multi-bind HUD, macros & pass-through",
                            "PRO OVERLAY",
                            is_goy,
                            Action::SelectControlMode(
                                horizon_client::touch::ControlStyle::GoyControl,
                            ),
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let rx = content_x + i as f32 * (half_w + 10.0);
                        let rect = [rx, picker_y, half_w, 66.0];
                        if let Some(c) = ui.clip_rect(rect) {
                            self.targets.push((c, action));
                        }
                        self.list_targets.push((rect, action));
                        ui.rounded(
                            rx,
                            picker_y,
                            half_w,
                            66.0,
                            18.0,
                            if selected {
                                my3_surface()
                            } else {
                                my3_card_bg()
                            },
                        );
                        ui.stroke_rounded(
                            rx,
                            picker_y,
                            half_w,
                            66.0,
                            10.0,
                            2.0,
                            if selected {
                                my3_accent()
                            } else {
                                my3_card_border()
                            },
                        );
                        if selected {
                            ui.rounded(rx + 4.0, picker_y + 12.0, 4.0, 42.0, 2.0, my3_accent());
                        }
                        let rad_x = rx + 16.0;
                        let rad_y = picker_y + 23.0;
                        ui.stroke_rounded(
                            rad_x,
                            rad_y,
                            20.0,
                            20.0,
                            10.0,
                            1.8,
                            if selected { my3_accent() } else { my3_muted() },
                        );
                        if selected {
                            ui.rounded(rad_x + 5.0, rad_y + 5.0, 10.0, 10.0, 5.0, my3_accent());
                        }
                        let chip_w = 78.0;
                        let chip_x = rx + half_w - chip_w - 10.0;
                        ui.rounded(
                            chip_x,
                            picker_y + 10.0,
                            chip_w,
                            20.0,
                            10.0,
                            if selected {
                                my3_accent_soft()
                            } else {
                                my3_surface_high()
                            },
                        );
                        ui.centered_fit(
                            Face::SemiBold,
                            11.0,
                            [chip_x + 4.0, picker_y + 10.0, chip_w - 8.0, 22.0],
                            if selected { my3_accent() } else { my3_muted() },
                            if selected { "ACTIVE" } else { badge },
                        );
                        let text_x = rx + 44.0;
                        let max_w = (half_w - 134.0).max(56.0);
                        let fitted = ui.fit_text(Face::SemiBold, 14.5, title, max_w);
                        ui.text(
                            Face::SemiBold,
                            14.5,
                            text_x,
                            picker_y + 11.0,
                            my3_text(),
                            &fitted,
                        );
                        let sub_max_w = (half_w - 54.0).max(60.0);
                        let fitted_sub = ui.fit_text(Face::Regular, 11.5, sub, sub_max_w);
                        ui.text(
                            Face::Regular,
                            11.5,
                            text_x,
                            picker_y + 36.0,
                            my3_muted(),
                            &fitted_sub,
                        );
                    }
                }

                // Material Design 3 Control Studio Workbench Card (Two-tier: Full-width Header + 3-Button Action Bar)
                let wb_y = list_top + 74.0 - self.catalog.scroll;
                let wb_h = 114.0;
                if wb_y + wb_h >= list_top && wb_y <= list_bottom {
                    ui.rounded(content_x, wb_y, content_w, wb_h, 10.0, my3_surface());
                    ui.stroke_rounded(content_x, wb_y, content_w, wb_h, 10.0, 2.0, my3_accent());
                    ui.rounded(
                        content_x + 14.0,
                        wb_y + 12.0,
                        42.0,
                        42.0,
                        13.0,
                        my3_accent_soft(),
                    );
                    ui.icon(
                        Icon::Gamepad,
                        content_x + 25.0,
                        wb_y + 23.0,
                        20.0,
                        my3_accent(),
                    );
                    let studio_hdr = format!(
                        "{} Studio  •  Active Preset: {}",
                        sys_name, touch_cfg.preset_name
                    );
                    let hdr_max = (content_w - 82.0).max(120.0);
                    let fitted_hdr = ui.fit_text(Face::SemiBold, 14.0, &studio_hdr, hdr_max);
                    ui.text(
                        Face::SemiBold,
                        14.0,
                        content_x + 66.0,
                        wb_y + 10.0,
                        my3_text(),
                        &fitted_hdr,
                    );
                    let path_tag = format!(
                        "Storage: {}/{}.json  •  {} buttons",
                        style.storage_subdir(),
                        touch_cfg.preset_id,
                        if is_goy {
                            touch_cfg.custom_buttons.len()
                        } else {
                            14 + touch_cfg.custom_buttons.len()
                        }
                    );
                    let fitted_path = ui.fit_text(Face::Regular, 11.2, &path_tag, hdr_max);
                    ui.text(
                        Face::Regular,
                        11.2,
                        content_x + 66.0,
                        wb_y + 30.0,
                        my3_muted(),
                        &fitted_path,
                    );
                    let fitted_desc =
                        ui.fit_text(Face::Regular, 10.8, &touch_cfg.preset_description, hdr_max);
                    ui.text(
                        Face::Regular,
                        10.8,
                        content_x + 66.0,
                        wb_y + 47.0,
                        my3_accent(),
                        &fitted_desc,
                    );

                    // Studio Quick Action Buttons along the bottom row of the Workbench Card
                    let btn_gap = 8.0;
                    let btn_w_sm = ((content_w - 28.0 - 2.0 * btn_gap) / 3.0).max(76.0);
                    let btn_y_wb = wb_y + 68.0;
                    let r_editor = [content_x + 14.0, btn_y_wb, btn_w_sm, 36.0];
                    let r_import = [r_editor[0] + btn_w_sm + btn_gap, btn_y_wb, btn_w_sm, 36.0];
                    let r_export = [r_import[0] + btn_w_sm + btn_gap, btn_y_wb, btn_w_sm, 36.0];
                    for (rect, lbl, act, primary) in [
                        (r_editor, "Open Editor", Action::OpenControlEditor, true),
                        (r_import, "Import JSON", Action::ImportControlProfile, false),
                        (r_export, "Export Save", Action::ExportControlProfile, false),
                    ] {
                        button(ui, &mut self.targets, rect, lbl, act, primary);
                        self.list_targets.push((rect, act));
                    }
                }

                let grid_total = draw_setting_grid(
                    ui,
                    &mut self.targets,
                    &mut self.list_targets,
                    &mut self.anim,
                    rows,
                    content_x,
                    content_w,
                    list_top + studio_offset,
                    list_top,
                    list_bottom,
                    self.catalog.scroll,
                    step_y,
                    card_h,
                    ime_top_dp.is_none(),
                );
                let grid_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let grid_max = (studio_offset + grid_total + grid_ime - (list_bottom - list_top)).max(0.0);
                self.list_view = Some([list_top, list_bottom, grid_max]);
                self.catalog.scroll = self.catalog.scroll.min(grid_max);
                ui.set_clip(None);
            }
            SettingsCategory::Experimental => {
                let c = &self.catalog.config;
                let count = 9;
                let max_scroll = (count as f32 * step_y - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let active_mode_badge = if c.super_perf_mode {
                    "Super Perf Active"
                } else if c.battery_perf_mode {
                    "Battery Saver Active"
                } else if c.max_fps_mode {
                    "260 FPS Uncapped"
                } else {
                    "Balanced Default"
                };

                let rows: [(&str, &str, SettingControl<'_>); 9] = [
                    (
                        "PERFORMANCE PROFILES & GPU PIPELINE",
                        "Hardware-tuned presets for Mali-G52 / Adreno GPUs and high-refresh displays",
                        SettingControl::SectionHeader(active_mode_badge, Icon::Flask),
                    ),
                    (
                        "Super Performance Mode",
                        "Aggressive chunk culling, fast clouds, minimal particles & Vulkan batching",
                        SettingControl::Toggle(c.super_perf_mode, Action::ToggleSuperPerf),
                    ),
                    (
                        "Battery Performance Mode",
                        "Caps framerate to 60 FPS with VSync and reduces background worker wakeups",
                        SettingControl::Toggle(c.battery_perf_mode, Action::ToggleBatteryPerf),
                    ),
                    (
                        "Max FPS Mode (Uncapped 260 FPS)",
                        "Disables VSync, unlocks framerate ceiling and requests maximum display Hz",
                        SettingControl::Toggle(c.max_fps_mode, Action::ToggleMaxFpsMode),
                    ),
                    (
                        "LOW-LATENCY INPUT, STREAMING & SCHEDULER",
                        "Direct touch dispatch, 4 MiB chunk upload budget boost & Android ADPF thermal hints",
                        SettingControl::SectionHeader("Engine Tuning", Icon::Gear),
                    ),
                    (
                        "Zero-Latency Touch Pipeline",
                        "Bypasses redundant pointer filtering for instant camera & virtual mouse response",
                        SettingControl::Toggle(
                            c.zero_latency_touch,
                            Action::ToggleZeroLatencyTouch,
                        ),
                    ),
                    (
                        "Fast Chunk Mesh Upload Boost",
                        "Increases per-frame GPU upload budget to 4 MiB to eliminate movement stutter",
                        SettingControl::Toggle(c.fast_chunk_upload, Action::ToggleFastChunkUpload),
                    ),
                    (
                        "Android ADPF Performance Hints",
                        "Sends real-time CPU thermal & frame-work hints to the Android scheduler",
                        SettingControl::Toggle(
                            c.device.performance_hints,
                            Action::PerformanceHints,
                        ),
                    ),
                    (
                        "Detailed GPU Pass Profiling",
                        "Records per-pass GPU timings in diagnostic reports (adds minor overhead)",
                        SettingControl::Toggle(c.device.gpu_profile, Action::GpuProfile),
                    ),
                ];

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                let grid_total = draw_setting_grid(
                    ui,
                    &mut self.targets,
                    &mut self.list_targets,
                    &mut self.anim,
                    rows,
                    content_x,
                    content_w,
                    list_top + 0.0,
                    list_top,
                    list_bottom,
                    self.catalog.scroll,
                    step_y,
                    card_h,
                    ime_top_dp.is_none(),
                );
                let grid_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let grid_max = (0.0 + grid_total + grid_ime - (list_bottom - list_top)).max(0.0);
                self.list_view = Some([list_top, list_bottom, grid_max]);
                self.catalog.scroll = self.catalog.scroll.min(grid_max);
                ui.set_clip(None);
            }
            SettingsCategory::Diagnostics => {
                let c = &self.catalog.config;
                let count = 7;
                let max_scroll = (count as f32 * step_y - (list_bottom - list_top)).max(0.0);
                self.catalog.scroll = self.catalog.scroll.clamp(0.0, max_scroll);
                self.list_view = Some([list_top, list_bottom, max_scroll]);

                let has_err = self.home.join("android-error.txt").is_file();
                let health_badge = if has_err {
                    "Crash Log Recorded"
                } else {
                    "Runtime Healthy"
                };

                let rows: [(&str, &str, SettingControl<'_>); 7] = [
                    (
                        "RUNTIME HEALTH & CRASH DIAGNOSTICS",
                        "Live engine summary, shader/Vulkan health check, crash logs & ZIP bundle export",
                        SettingControl::SectionHeader(health_badge, Icon::Terminal),
                    ),
                    (
                        "Inspect logs & device summary",
                        "Open interactive Diagnostics & Runtime Health Summary dialog",
                        SettingControl::Button("View Summary", Action::Logs, true),
                    ),
                    (
                        "Export diagnostic report (.zip)",
                        "Packages logs and device info into a local ZIP for troubleshooting",
                        SettingControl::Button("Export ZIP", Action::ExportDiagnostics, false),
                    ),
                    (
                        "FRAME TELEMETRY & WORLD STORAGE",
                        "JSONL frame-time recorder and direct access to profile world saves",
                        SettingControl::SectionHeader("Telemetry & Saves", Icon::Folder),
                    ),
                    (
                        "Record gameplay performance",
                        "Captures frame-time and chunk-build telemetry during Play (up to 30 min)",
                        SettingControl::Toggle(c.record_performance, Action::RecordPerformance),
                    ),
                    (
                        "Export raw performance data (.jsonl)",
                        "Share or inspect recorded frame telemetry in Android Files",
                        SettingControl::Button("Export JSONL", Action::ExportPerformance, false),
                    ),
                    (
                        "World backup & file manager",
                        "Open worlds folder in system Files to back up or copy saves",
                        SettingControl::Button("World Files", Action::WorldFiles, false),
                    ),
                ];

                ui.set_clip(Some([
                    content_x - 2.0,
                    list_top,
                    content_w + 4.0,
                    (list_bottom - list_top).max(1.0),
                ]));
                let grid_total = draw_setting_grid(
                    ui,
                    &mut self.targets,
                    &mut self.list_targets,
                    &mut self.anim,
                    rows,
                    content_x,
                    content_w,
                    list_top + 0.0,
                    list_top,
                    list_bottom,
                    self.catalog.scroll,
                    step_y,
                    card_h,
                    ime_top_dp.is_none(),
                );
                let grid_ime = if ime_top_dp.is_some() { 180.0 } else { 0.0 };
                let grid_max = (0.0 + grid_total + grid_ime - (list_bottom - list_top)).max(0.0);
                self.list_view = Some([list_top, list_bottom, grid_max]);
                self.catalog.scroll = self.catalog.scroll.min(grid_max);
                ui.set_clip(None);
            }
            SettingsCategory::Account => {
                let status_line = self.login.status(&self.catalog.config.name);
                let active_name = self
                    .login
                    .profile
                    .clone()
                    .unwrap_or_else(|| self.catalog.config.name.clone());
                let saved_count = self.login.saved_accounts.len();
                let mut cur_y = list_top;
                let gap = 10.0;

                // Error banner (glass, danger outline)
                if let Some(err_msg) = self.error.as_deref() {
                    let err_h = 40.0;
                    let danger = horizon_client::ui_theme::active_theme().danger;
                    ui.rounded(content_x, cur_y, content_w, err_h, 10.0, color::with_alpha(danger, 0.22));
                    ui.stroke_rounded(content_x, cur_y, content_w, err_h, 10.0, 1.0, danger);
                    ui.text_clipped(
                        Face::SemiBold,
                        12.0,
                        content_x + 14.0,
                        cur_y + 12.0,
                        content_w - 28.0,
                        my3_text(),
                        &format!("Account Error: {err_msg}"),
                    );
                    cur_y += err_h + gap;
                }

                let avail_h = (list_bottom - cur_y).max(120.0);
                let card_h = ((avail_h - 2.0 * gap) / 3.0).clamp(62.0, 84.0);
                let col_h = card_h * 3.0 + gap * 2.0;
                let left_w = (content_w * 0.40).clamp(150.0, 250.0);
                let right_x = content_x + left_w + gap;
                let right_w = (content_w - left_w - gap).max(120.0);

                // Left: profile card
                glass(ui, content_x, cur_y, left_w, col_h, 12.0, None);
                if self.login.signed_in {
                    ui.stroke_rounded(content_x, cur_y, left_w, col_h, 12.0, 1.5, my3_accent());
                }
                let av = 52.0;
                ui.avatar_head_2d(content_x + (left_w - av) * 0.5, cur_y + 12.0, av, &active_name);
                let in_w = left_w - 20.0;
                let fit_name = ui.fit_text(Face::SemiBold, 15.5, &active_name, in_w);
                let nw = ui.measure(Face::SemiBold, 15.5, &fit_name);
                ui.text(
                    Face::SemiBold,
                    15.5,
                    content_x + (left_w - nw) * 0.5,
                    cur_y + 12.0 + av + 6.0,
                    my3_text(),
                    &fit_name,
                );
                let sub_acct = if self.login.signed_in {
                    let provider = self.login.provider_name();
                    loc(
                        &format!("{provider} · signed in"),
                        &format!("{provider} · sudah masuk"),
                    )
                } else {
                    status_line.clone()
                };
                let fit_sub = ui.fit_text(Face::Regular, 11.5, &sub_acct, in_w);
                let sw = ui.measure(Face::Regular, 11.5, &fit_sub);
                ui.text(
                    Face::Regular,
                    11.5,
                    content_x + (left_w - sw) * 0.5,
                    cur_y + 12.0 + av + 27.0,
                    my3_muted(),
                    &fit_sub,
                );
                let b_h = 36.0;
                let saved_label = loc(
                    &format!("Saved accounts ({saved_count})"),
                    &format!("Akun tersimpan ({saved_count})"),
                );
                let mut by = cur_y + col_h - 10.0 - b_h;
                if self.login.signed_in {
                    button(
                        ui,
                        &mut self.targets,
                        [content_x + 10.0, by, in_w, b_h],
                        "Sign Out",
                        Action::SignOut,
                        false,
                    );
                    by -= b_h + 8.0;
                }
                button(
                    ui,
                    &mut self.targets,
                    [content_x + 10.0, by, in_w, b_h],
                    &saved_label,
                    Action::SavedAccounts,
                    false,
                );

                // Right: three compact provider cards
                let providers: [(&str, &str, &str, Action, bool); 3] = [
                    (
                        "Microsoft / Xbox",
                        "Online servers",
                        "Sign In",
                        Action::MicrosoftAccount,
                        true,
                    ),
                    (
                        "Ely.by",
                        "Custom skins",
                        "Sign In",
                        Action::ElySignIn,
                        true,
                    ),
                    (
                        "Offline profile",
                        "Singleplayer & LAN",
                        "Set Up",
                        Action::OfflineAccount,
                        false,
                    ),
                ];
                let cta_w = (right_w * 0.34).clamp(78.0, 110.0);
                for (i, (title, sub, cta, act, hi)) in providers.into_iter().enumerate() {
                    let cy = cur_y + i as f32 * (card_h + gap);
                    glass(ui, right_x, cy, right_w, card_h, 12.0, None);
                    let t_max = (right_w - cta_w - 34.0).max(60.0);
                    let fit_t = ui.fit_text(Face::SemiBold, 15.0, title, t_max);
                    let fit_s = ui.fit_text(Face::Regular, 12.0, sub, t_max);
                    ui.text(Face::SemiBold, 15.0, right_x + 14.0, cy + card_h * 0.5 - 18.0, my3_text(), &fit_t);
                    ui.text(Face::Regular, 12.0, right_x + 14.0, cy + card_h * 0.5 + 3.0, my3_muted(), &fit_s);
                    button(
                        ui,
                        &mut self.targets,
                        [right_x + right_w - cta_w - 12.0, cy + (card_h - 38.0) * 0.5, cta_w, 38.0],
                        cta,
                        act,
                        hi,
                    );
                }
                let _ = cur_y;
            }
            SettingsCategory::Overview => {}
        }
    }

    pub(super) fn activate(&mut self, events: &ActiveEventLoop) -> Result<()> {
        if self.session_worker.is_some() && self.chooser.is_none() && !self.exit_confirmation {
            return Ok(());
        }
        let (Some(r), Some(gui)) = (&self.renderer, &self.gui) else {
            return Ok(());
        };
        let mut b = HudBatch::new([r.config.width, r.config.height]);
        let ui = Ui::mobile(&gui.atlas, &mut b, (0.0, 0.0));
        let p = self.focus.and_then(|index| self.targets.get(index)).map_or(
            [
                self.cursor.0 as f32 / ui.density,
                self.cursor.1 as f32 / ui.density,
            ],
            |([x, y, w, h], _)| [x + w / 2.0, y + h / 2.0],
        );
        let action = self
            .targets
            .iter()
            .rev()
            .find(|([x, y, w, h], _)| {
                (*x..*x + *w).contains(&p[0]) && (*y..*y + *h).contains(&p[1])
            })
            .map(|(_, a)| *a);
        if crate::documents::busy() {
            return Ok(());
        }
        if self.catalog.busy()
            && !matches!(
                action,
                Some(
                    Action::PauseCatalogDownload
                        | Action::CancelCatalogDownload
                        | Action::Page(_)
                        | Action::Account
                )
            )
        {
            return Ok(());
        }
        self.feedback = action.map(|action| (action, std::time::Instant::now()));
        self.focus = None;
        if action.is_some() && horizon_client::official_install::ready(&self.home) {
            let audio = self.audio.get_or_insert_with(|| {
                let mut audio = horizon_client::audio::Audio::new(
                    &self.home.join(".local/horizon-client/26.3"),
                );
                let settings = horizon_client::settings::Settings::load(
                    &self
                        .catalog
                        .config
                        .game_home(&self.home)
                        .join("options.txt"),
                );
                audio.master = settings.volumes[0];
                let mut volumes = settings.volumes;
                volumes[0] = 1.0;
                horizon_client::settings::set_source_volumes(volumes);
                audio
            });
            audio.play_button_click();
        }
        match action {
            Some(Action::PauseInstall) => {
                let next = !self.install_paused.load(Ordering::Relaxed);
                self.install_paused.store(next, Ordering::Relaxed);
            }
            Some(Action::CancelInstall) => {
                self.install_cancelled.store(true, Ordering::Relaxed);
                self.install_paused.store(false, Ordering::Relaxed);
                self.worker = None;
                self.catalog.status = "Game preparation cancelled.".into();
            }
            Some(Action::PauseCatalogDownload) => {
                self.catalog.toggle_pause();
            }
            Some(Action::CancelCatalogDownload) => {
                self.catalog.cancel_download();
            }
            Some(Action::ConfirmExit) => {
                events.exit();
            }
            Some(Action::SettingsCat(cat)) => {
                self.catalog.page = Page::Settings;
                self.catalog.settings_category = cat;
                OPEN_SETTING_INFO.with(|c| c.set(0));
                self.catalog.scroll = 0.0;
                self.anim.trigger_page_transition();
            }
            Some(Action::OpenProject(index)) => {
                if let Some(project) = self.catalog.results.get(index).cloned() {
                    self.catalog
                        .open_project_modal(&self.home, project, None, Some(index));
                }
            }
            Some(Action::LumiTab(on)) => {
                self.catalog.lumi_tab = on;
                self.catalog.offset = 0;
                self.catalog.scroll = 0.0;
            }
            Some(Action::OpenBundledProject(id)) => {
                if let Some((_, title, desc)) = horizon_client::mod_list::ANDROID_BUNDLED
                    .iter()
                    .find(|(bid, _, _)| *bid == id)
                {
                    let project = crate::browser::Project {
                        source: crate::browser::SourceId::Horizon,
                        id: (*id).to_owned(),
                        slug: (*id).to_owned(),
                        title: (*title).to_owned(),
                        summary: (*desc).to_owned(),
                        author: match id {
                            "punchy" => "Dev Punchy Man",
                            "liteminer" => "Kaf",
                            "freecam" | "litematica" | "liveboard" => "Nyxraa",
                            "armorhud" | "customhud" | "freelook" => "Starling Extras",
                            _ => "LumiNyx Built-in",
                        }
                        .into(),
                        downloads: 0,
                        icon: None,
                        page: String::new(),
                        kind: crate::browser::Kind::Mod,
                        license: match id {
                            "punchy" => "All rights reserved (Dev Punchy Man)",
                            "liteminer" => "MIT",
                            "freecam" | "litematica" | "liveboard" => "MIT",
                            "armorhud" | "customhud" | "freelook" => "See the mod's source",
                            _ => "MIT / Apache-2.0",
                        }
                        .into(),
                        game_versions: vec![crate::browser::GAME.into()],
                        loaders: vec!["horizon".into()],
                    };
                    self.catalog
                        .open_project_modal(&self.home, project, Some(id), None);
                }
            }
            Some(Action::CloseProjectModal) => {
                self.catalog.project_modal = None;
                self.catalog.modal_worker = None;
            }
            Some(Action::SelectModalVersion(v_idx)) => {
                if let Some(modal) = &mut self.catalog.project_modal {
                    modal.selected_version = v_idx;
                }
            }
            Some(Action::InstallModalProject) => {
                if let Some(modal) = self.catalog.project_modal.take() {
                    self.catalog.modal_worker = None;
                    if let Some(id) = modal.bundled_id {
                        self.toggle_bundled_mod(id)?;
                    } else if let Some(idx) = modal.catalog_index {
                        self.catalog.install(&self.home, idx);
                    }
                }
            }
            Some(Action::UiScale) => self.open_chooser(chooser::Kind::UiScale),
            Some(Action::ChooseUiScale(pct)) => {
                self.catalog.config.ui_scale_percent = pct;
                horizon_client::ui_theme::set_ui_scale_percent(pct);
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                self.catalog.status = format!(
                    "Launcher UI scale set to {}.",
                    self.catalog.config.ui_scale_label()
                );
            }
            // Video settings mutations
            Some(Action::RenderScaleDelta(delta)) => {
                let next_pct = (self.catalog.config.render_scale.percent() as i32 + delta)
                    .clamp(25, 100) as u32;
                let scale = crate::display::RenderScale::new(next_pct);
                self.catalog.config.render_scale = scale;
                let _ = self.catalog.config.save(&self.home);
                crate::display::set_scale(scale);
                self.modify_game_settings(|s| {
                    s.horizon.resolution_scale = next_pct;
                });
                self.modify_touch_settings(|t| {
                    t.resolution_scale_percent = next_pct;
                });
            }
            Some(Action::RenderDistDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.render_distance = (s.render_distance + delta).clamp(2, 32);
                });
            }
            Some(Action::SimDistDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.simulation_distance = (s.simulation_distance + delta).clamp(5, 32);
                });
            }
            Some(Action::FovDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.fov = (s.fov + delta).clamp(30.0, 110.0);
                });
            }
            Some(Action::CycleMaxFps) => {
                let mut now_uncapped = false;
                self.modify_game_settings(|s| {
                    s.max_fps = match s.max_fps {
                        0..=45 => 60,
                        46..=75 => 90,
                        76..=105 => 120,
                        106..=200 => 260,
                        _ => 30,
                    };
                    if s.max_fps >= 260 {
                        s.vsync = false;
                        s.horizon.present_mode = horizon_client::graphics::PresentMode::Immediate;
                        s.inactivity_fps_limit = "minimized".into();
                        now_uncapped = true;
                    }
                });
                self.catalog.config.max_fps_mode = now_uncapped;
                if now_uncapped {
                    self.catalog.config.battery_perf_mode = false;
                }
                let _ = self.catalog.config.save(&self.home);
            }
            Some(Action::CycleGraphicsPreset) => {
                self.modify_game_settings(|s| {
                    s.graphics_preset = match s.graphics_preset.as_str() {
                        "fast" => "fancy".into(),
                        "fancy" => "fabulous".into(),
                        _ => "fast".into(),
                    };
                });
            }
            Some(Action::ToggleVsync) => {
                let mut vsync_now = false;
                let mut fps_now = 120;
                self.modify_game_settings(|s| {
                    s.vsync = !s.vsync;
                    vsync_now = s.vsync;
                    fps_now = s.max_fps;
                    s.horizon.present_mode = if s.vsync {
                        horizon_client::graphics::PresentMode::Fifo
                    } else {
                        horizon_client::graphics::PresentMode::Immediate
                    };
                });
                if vsync_now {
                    self.catalog.config.max_fps_mode = false;
                } else if fps_now >= 260 {
                    self.catalog.config.max_fps_mode = true;
                    self.catalog.config.battery_perf_mode = false;
                }
                let _ = self.catalog.config.save(&self.home);
            }
            Some(Action::ToggleSmoothLighting) => {
                self.modify_game_settings(|s| s.smooth_lighting = !s.smooth_lighting);
            }
            Some(Action::CycleClouds) => {
                self.modify_game_settings(|s| {
                    s.clouds = match s.clouds.as_str() {
                        "false" => "fast".into(),
                        "fast" => "true".into(),
                        _ => "false".into(),
                    };
                });
            }
            Some(Action::ToggleMenuBlur) => {
                self.modify_game_settings(|s| {
                    s.menu_blur = if s.menu_blur > 0 { 0 } else { 4 };
                });
            }
            // Experimental settings mutations
            Some(Action::ToggleLanguage) => {
                self.catalog.config.language_id = !self.catalog.config.language_id;
                horizon_client::ui_theme::i18n::set_indonesian(self.catalog.config.language_id);
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::ToggleSuperPerf) => {
                self.catalog.config.super_perf_mode = !self.catalog.config.super_perf_mode;
                if self.catalog.config.super_perf_mode {
                    self.catalog.config.battery_perf_mode = false;
                    self.catalog.config.renderer = crate::catalog::RendererMode::Vulkan;
                }
                horizon_client::ui_theme::motion::set_reduced_motion(
                    self.catalog.config.super_perf_mode || self.catalog.config.battery_perf_mode,
                );
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.super_perf_mode {
                    "Super Performance Mode enabled: fast chunk culling, minimal particles & Vulkan batching."
                } else {
                    "Super Performance Mode disabled."
                }
                .into();
            }
            Some(Action::ToggleBatteryPerf) => {
                self.catalog.config.battery_perf_mode = !self.catalog.config.battery_perf_mode;
                if self.catalog.config.battery_perf_mode {
                    self.catalog.config.super_perf_mode = false;
                    self.catalog.config.max_fps_mode = false;
                    self.catalog.config.device.display_hz = 60;
                } else if self.catalog.config.device.display_hz == 60 {
                    self.catalog.config.device.display_hz = 0;
                }
                crate::device_runtime::configure(self.catalog.config.device);
                horizon_client::ui_theme::motion::set_reduced_motion(
                    self.catalog.config.super_perf_mode || self.catalog.config.battery_perf_mode,
                );
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.battery_perf_mode {
                    "Battery Performance Mode enabled: 60 FPS cap with VSync and balanced workers."
                } else {
                    "Battery Performance Mode disabled."
                }
                .into();
            }
            Some(Action::ToggleMaxFpsMode) => {
                self.catalog.config.max_fps_mode = !self.catalog.config.max_fps_mode;
                if self.catalog.config.max_fps_mode {
                    self.catalog.config.battery_perf_mode = false;
                    if self.catalog.config.device.display_hz < 120 {
                        self.catalog.config.device.display_hz = 120;
                    }
                } else {
                    if self.catalog.config.device.display_hz == 120 {
                        self.catalog.config.device.display_hz = 0;
                    }
                    self.modify_game_settings(|s| {
                        s.max_fps = 120;
                        s.vsync = true;
                        s.horizon.present_mode = horizon_client::graphics::PresentMode::Auto;
                    });
                }
                crate::device_runtime::configure(self.catalog.config.device);
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.max_fps_mode {
                    "Max FPS Mode enabled: 260 FPS uncapped with VSync disabled and high-refresh requested."
                } else {
                    "Max FPS Mode disabled (balanced 120 FPS default restored)."
                }
                .into();
            }
            Some(Action::ToggleZeroLatencyTouch) => {
                self.catalog.config.zero_latency_touch = !self.catalog.config.zero_latency_touch;
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.zero_latency_touch {
                    "Zero-Latency Touch Pipeline active: zero deadzone on look and virtual mouse."
                } else {
                    "Standard touch pipeline active."
                }
                .into();
            }
            Some(Action::ToggleFastChunkUpload) => {
                self.catalog.config.fast_chunk_upload = !self.catalog.config.fast_chunk_upload;
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.catalog.status = if self.catalog.config.fast_chunk_upload {
                    "Fast Chunk Mesh Upload Boost active."
                } else {
                    "Standard chunk mesh upload active."
                }
                .into();
            }
            // Controls & Control Editor actions
            Some(Action::SelectControlMode(style)) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let mut touch = horizon_client::touch::Settings::load_from(
                    &game_home.join("horizon-touch.json"),
                );
                touch.switch_control_system(&game_home, style);
                self.catalog.status = format!(
                    "Control Mode set to {} (Active preset: '{}').",
                    style.label(),
                    touch.preset_name
                );
            }
            Some(Action::OpenControlEditor) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let mut tc = horizon_client::touch::TouchControls::default();
                tc.settings = horizon_client::touch::Settings::load_from(
                    &game_home.join("horizon-touch.json"),
                );
                tc.open_editor();
                self.control_editor = Some(tc);
            }
            Some(Action::CloseControlEditor) => {
                if let Some(mut tc) = self.control_editor.take() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    if !tc.settings.is_default_preset() {
                        let _ = tc.settings.save_replace_preset(&game_home);
                    } else {
                        let _ = tc.settings.save_to(&game_home.join("horizon-touch.json"));
                    }
                    self.catalog.status = format!(
                        "Saved {} preset '{}'.",
                        tc.settings.control_style.label(),
                        tc.settings.preset_name
                    );
                }
            }
            Some(Action::ControlProfileChooser) => {
                self.open_chooser(chooser::Kind::ControlProfile);
            }
            Some(Action::ChooseControlProfile(idx)) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let mut touch = horizon_client::touch::Settings::load_from(
                    &game_home.join("horizon-touch.json"),
                );
                let style = touch.control_style;
                let presets = horizon_client::touch::Settings::list_presets(&game_home, style);
                if let Some(meta) = presets.get(idx as usize) {
                    touch.select_preset(&game_home, style, &meta.id);
                    self.catalog.status = format!(
                        "Selected {} preset '{}' ({}).",
                        style.label(),
                        meta.name,
                        meta.description
                    );
                }
                self.chooser = None;
            }
            Some(Action::CopyActivePreset) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = horizon_client::touch::Settings::load_from(
                    &game_home.join("horizon-touch.json"),
                );
                self.catalog.config.preset_edit_mode = "copy".into();
                self.catalog.config.custom_profile_name = format!("{} Copy", touch.preset_name);
                self.catalog.config.custom_profile_desc = touch.preset_description.clone();
                self.catalog.editing = Some("profile_name");
                crate::platform::show(&self.catalog.config.custom_profile_name);
                self.catalog.status = format!(
                    "Step 1/2: Enter new {} preset name and press Enter.",
                    touch.control_style.label()
                );
            }
            Some(Action::EditActivePresetMeta) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = horizon_client::touch::Settings::load_from(
                    &game_home.join("horizon-touch.json"),
                );
                if touch.is_default_preset() {
                    self.catalog.status = format!(
                        "{} Default preset is protected and cannot be renamed or overwritten. Use 'Copy Preset' to create an editable copy.",
                        touch.control_style.label()
                    );
                } else {
                    self.catalog.config.preset_edit_mode = "edit".into();
                    self.catalog.config.custom_profile_name = touch.preset_name.clone();
                    self.catalog.config.custom_profile_desc = touch.preset_description.clone();
                    self.catalog.editing = Some("profile_name");
                    crate::platform::show(&self.catalog.config.custom_profile_name);
                    self.catalog.status = format!(
                        "Step 1/2: Edit {} preset name and press Enter.",
                        touch.control_style.label()
                    );
                }
            }
            Some(Action::SaveControlProfileAsNew) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = horizon_client::touch::Settings::load_from(
                    &game_home.join("horizon-touch.json"),
                );
                self.catalog.config.preset_edit_mode = "copy".into();
                self.catalog.config.custom_profile_name = format!("{} Copy", touch.preset_name);
                self.catalog.config.custom_profile_desc = touch.preset_description.clone();
                self.catalog.editing = Some("profile_name");
                crate::platform::show(&self.catalog.config.custom_profile_name);
                self.catalog.status = format!(
                    "Step 1/2: Enter new {} preset name and press Enter.",
                    touch.control_style.label()
                );
            }
            Some(Action::ConfirmReplaceDuplicatePreset) => {
                if let Some((_, name, desc)) = self.catalog.duplicate_preset_confirm.take() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    let mut touch = horizon_client::touch::Settings::load_from(
                        &game_home.join("horizon-touch.json"),
                    );
                    if let Ok(meta) = touch.save_or_replace_preset_by_name(&game_home, &name, &desc)
                    {
                        self.catalog.status = format!(
                            "Replaced {} preset '{}' (controls/{}/{}.json).",
                            meta.system.label(),
                            meta.name,
                            meta.system.storage_subdir(),
                            meta.id
                        );
                    }
                }
            }
            Some(Action::CancelReplaceDuplicatePreset) => {
                self.catalog.duplicate_preset_confirm = None;
                self.catalog.status = "Cancelled replacing existing control preset.".into();
            }
            Some(Action::ExportControlProfile) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let touch = horizon_client::touch::Settings::load_from(
                    &game_home.join("horizon-touch.json"),
                );
                let clean = horizon_client::touch::Settings::sanitize_profile_name(&touch.preset_id);
                let suggested_name = format!("horizon-controls-{clean}.json");
                if let Ok(saved_path) = touch.export_profile(&self.home, &game_home, &touch.preset_id) {
                    self.catalog.fm_clipboard = Some((vec![saved_path], false));
                }
                match serde_json::to_vec_pretty(&touch) {
                    Ok(bytes) => {
                        match crate::documents::begin_control_export(
                            game_home.clone(),
                            suggested_name.clone(),
                            bytes,
                        ) {
                            Ok(()) => {
                                self.catalog.status = format!(
                                    "Select where to save '{}' (also saved in controls/{}/ and copied to clipboard).",
                                    suggested_name,
                                    touch.control_style.storage_subdir()
                                );
                            }
                            Err(_) => {
                                self.catalog.status = format!(
                                    "Saved '{}' in controls/{}/{}.json and copied to File Manager clipboard.",
                                    suggested_name,
                                    touch.control_style.storage_subdir(),
                                    touch.preset_id
                                );
                            }
                        }
                    }
                    Err(e) => self.catalog.status = e.to_string(),
                }
            }
            Some(Action::ImportControlProfile) => {
                let game_home = self.catalog.config.game_home(&self.home);
                horizon_client::touch::Settings::ensure_system_storage(
                    &game_home,
                    horizon_client::touch::ControlStyle::Mcpe,
                );
                horizon_client::touch::Settings::ensure_system_storage(
                    &game_home,
                    horizon_client::touch::ControlStyle::GoyControl,
                );
                match crate::documents::begin_control_import(game_home) {
                    Ok(()) => {
                        self.catalog.status =
                            "Pick a control .json file — Horizon will auto-detect MCPE or GoyControl and save it in the right folder."
                                .into();
                    }
                    Err(err) => {
                        self.catalog.status = err;
                    }
                }
            }
            Some(Action::MouseSensDelta(delta)) => {
                self.modify_game_settings(|s| {
                    s.sensitivity = (s.sensitivity + delta).clamp(0.05, 1.0);
                });
            }
            Some(Action::TouchSensDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.sensitivity = (t.sensitivity + delta).clamp(0.10, 3.0);
                });
            }
            Some(Action::VirtualMouseSpeedDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.virtual_mouse_sensitivity =
                        (t.virtual_mouse_sensitivity + delta).clamp(0.25, 3.0);
                });
            }
            Some(Action::ButtonScaleDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.button_scale = (t.button_scale + delta).clamp(0.60, 1.60);
                });
            }
            Some(Action::ToggleControlScheme) => {
                self.modify_touch_settings(|t| {
                    t.mode = match t.mode {
                        horizon_client::touch::Mode::Crosshair => horizon_client::touch::Mode::Tap,
                        horizon_client::touch::Mode::Tap => horizon_client::touch::Mode::Dpad,
                        horizon_client::touch::Mode::Dpad => horizon_client::touch::Mode::Crosshair,
                    };
                });
            }
            Some(Action::ToggleSplitControls) => {
                self.modify_touch_settings(|t| t.toggle_split_touch());
            }
            Some(Action::ToggleSprintLatch) => {
                self.modify_touch_settings(|t| t.sprint_toggle = !t.sprint_toggle);
            }
            Some(Action::ToggleLeftHanded) => {
                self.modify_touch_settings(|t| t.left_handed = !t.left_handed);
            }
            Some(Action::ToggleInvertY) => {
                let mut next = false;
                self.modify_game_settings(|s| {
                    s.invert_y = !s.invert_y;
                    next = s.invert_y;
                });
                self.modify_touch_settings(|t| t.invert_y = next);
            }
            Some(Action::ToggleGyro) => {
                self.modify_touch_settings(|t| t.gyroscope = !t.gyroscope);
            }
            Some(Action::GyroSensDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.gyro_sensitivity = (t.gyro_sensitivity + delta).clamp(0.10, 3.0);
                });
            }
            Some(Action::ToggleVirtualMouseEnabled) => {
                self.modify_touch_settings(|t| {
                    t.virtual_mouse_enabled = !t.virtual_mouse_enabled;
                });
            }
            Some(Action::PointerSizeDelta(delta)) => {
                self.modify_touch_settings(|t| {
                    t.virtual_mouse_pointer_scale =
                        (t.virtual_mouse_pointer_scale + delta).clamp(0.50, 2.00);
                });
            }
            Some(Action::CycleJoystickZone) => {
                self.modify_touch_settings(|t| {
                    t.joystick_style.move_area = t.joystick_style.move_area.next();
                });
            }
            Some(Action::ToggleTouchVibrate) => {
                self.modify_touch_settings(|t| t.vibrate = !t.vibrate);
            }
            Some(Action::ToggleAutoJump) => {
                self.modify_game_settings(|s| s.auto_jump = !s.auto_jump);
            }
            Some(Action::ToggleInventoryControls) => {
                self.modify_touch_settings(|t| t.inventory_controls = !t.inventory_controls);
            }
            Some(Action::Immersive) => {
                self.catalog.config.screen.immersive ^= true;
                self.catalog.config.save(&self.home)?;
                self.configure_screen();
            }
            Some(Action::Cutout) => {
                self.catalog.config.screen.avoid_cutout ^= true;
                self.catalog.config.save(&self.home)?;
                self.configure_screen();
            }
            Some(Action::Aspect) => self.open_chooser(chooser::Kind::Aspect),
            Some(Action::ChooseAspect(aspect)) => {
                self.catalog.config.screen.aspect = aspect;
                self.catalog.config.save(&self.home)?;
                self.configure_screen();
                self.chooser = None;
            }
            Some(Action::CacheBudget) => self.open_chooser(chooser::Kind::CacheBudget),
            Some(Action::ChooseCacheBudget(mib)) => {
                self.catalog.config.cache_budget_mib = mib.min(1024);
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                self.catalog.status = "Disposable cache budget saved. Applies on next Play; not a total RAM or VRAM limit.".into();
            }
            Some(Action::ToggleBundled(id)) => {
                if LUMI_MODS.contains(&id) && !self.catalog.bundled_enabled.contains(id) {
                    if prepare_progress(id).is_none() {
                        PREPARING_MODS.with(|p| p.borrow_mut().push((id, std::time::Instant::now())));
                        self.catalog.status = format!("Menyiapkan {id}...");
                    }
                } else {
                    self.toggle_bundled_mod(id)?;
                }
            }
            Some(Action::GameFiles) => {
                self.catalog.status = if crate::platform::open_documents(crate::document_store::ROOT) {
                    "Game files opened. Worlds, mods, packs, shaders and reports are available here."
                } else { "Open system Files > LumiNyx Launcher." }.into();
            }
            Some(Action::WorldFiles) => {
                let id = crate::document_store::folder_id(self.catalog.config.profile, "worlds");
                self.catalog.status = if crate::platform::open_documents(&id) {
                    "Copy a complete world folder to back up or import. Finish copying before Play; never replace an existing world silently."
                } else { "Open system Files > LumiNyx Launcher > Worlds. Copy complete world folders while the game is closed." }.into();
            }
            Some(Action::WorkerLimit) => self.open_chooser(chooser::Kind::WorkerLimit),
            Some(Action::ChooseWorkerLimit(limit)) => {
                self.catalog.config.worker_limit = limit.min(64);
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                self.catalog.status = "Chunk worker ceiling saved. Applies on the next Play; other engine threads are unchanged.".into();
            }
            Some(Action::DisplayHz) => self.open_chooser(chooser::Kind::DisplayHz),
            Some(Action::ChooseDisplayHz(hz)) => {
                self.catalog.config.device.display_hz = hz;
                self.catalog.config.device.sanitize();
                self.catalog.config.save(&self.home)?;
                crate::device_runtime::configure(self.catalog.config.device);
                self.chooser = None;
            }
            Some(Action::PerformanceHints) => {
                self.catalog.config.device.performance_hints ^= true;
                self.catalog.status="ADPF gives Android CPU frame-work hints on supported devices. It does not cap FPS or guarantee a speedup.".into();
                self.catalog.config.save(&self.home)?;
                crate::device_runtime::configure(self.catalog.config.device);
            }
            Some(Action::GpuProfile) => {
                self.catalog.config.device.gpu_profile ^= true;
                self.catalog.status="Detailed GPU profiling records diagnostics and has overhead. Reports remain on this device.".into();
                self.catalog.config.save(&self.home)?;
                crate::device_runtime::configure(self.catalog.config.device);
            }

            Some(Action::ShaderSource(origin)) => {
                self.catalog.config.shader_source = origin;
                self.catalog.config.save(&self.home)?;
                self.catalog.offset = 0;
                self.catalog.scroll = 0.0;
                self.catalog.browse(&self.home);
            }
            Some(Action::ModSource(origin)) => {
                self.catalog.config.mod_source = origin;
                self.catalog.config.save(&self.home)?;
                self.catalog.offset = 0;
                self.catalog.scroll = 0.0;
                self.catalog.browse(&self.home);
            }
            Some(Action::SetCompilerMode(mode)) => {
                self.catalog.compiler_mode = mode;
                self.anim.trigger_page_transition();
            }
            Some(Action::CompilerRunQuery) => {
                crate::platform::hide();
                self.catalog.run_compiler_from_query(&self.home);
            }
            Some(Action::CompilerPortLocal(idx)) => {
                self.catalog.run_compiler_on_local(&self.home, idx);
            }
            Some(Action::OpenFolder(kind)) => {
                crate::platform::hide();
                let rel_dir = match kind {
                    horizon_client::content_files::Kind::Mods => "horizon-mods",
                    horizon_client::content_files::Kind::Packs => "resourcepacks",
                    horizon_client::content_files::Kind::Shaders => "shaderpacks",
                };
                self.catalog.page = crate::catalog::Page::Installed;
                self.catalog.installed_sub_tab = crate::catalog::InstalledSubTab::FileManager;
                self.catalog.fm_navigate(&self.home, rel_dir.to_owned());
                self.anim.trigger_page_transition();
                self.catalog.status = format!("Opened '{rel_dir}' in Profile File Manager.");
            }
            Some(Action::Import(kind)) => {
                crate::platform::hide();
                let home = self.catalog.config.game_home(&self.home);
                if let Err(e) = crate::documents::begin(kind, home) {
                    self.catalog.status = e;
                }
            }
            Some(Action::ToggleSection(i)) => {
                self.catalog.sections[i] = !self.catalog.sections[i];
                self.catalog.scroll = 0.0;
            }
            Some(Action::ToggleLocal(i)) => self.catalog.toggle_local(&self.home, i),
            Some(Action::DeleteLocal(i)) => {
                self.catalog.pending_delete = self.catalog.local.get(i).cloned();
                if let Some(item) = &self.catalog.pending_delete {
                    self.chooser = Some(super::chooser::Chooser::confirm_delete(item.file.clone()));
                }
            }
            Some(Action::ConfirmDeleteLocal) => {
                self.catalog.remove_local(&self.home);
                self.chooser = None;
            }
            Some(Action::Repository) => {
                self.catalog.status = if crate::platform::open_repository() {
                    "Repository opened in browser."
                } else {
                    "No browser available to open the repository."
                }
                .into();
            }
            Some(Action::Discord) => {
                self.catalog.status = if crate::platform::open_url("https://discord.gg/YUPg39CAs")
                {
                    "Discord opened in browser."
                } else {
                    "No browser available to open Discord."
                }
                .into();
            }
            Some(Action::Account) => {
                self.anim.account_card = false;
                self.catalog.editing = None;
                crate::platform::hide();
                self.login.refresh_status();
                self.login.visible = true;
                self.login.offline = false;
                self.login.ely = false;
                if self.login.signed_in {
                    // Already signed in: open the selector, with the current
                    // Microsoft/Ely.by account called out, instead of asking
                    // the player to choose a provider again.
                    self.login.providers = false;
                    self.login.choosing = true;
                    self.login.account_offset = 0;
                } else {
                    self.login.providers = true;
                    self.login.choosing = false;
                }
            }
            Some(Action::BgMenu) => {
                self.anim.bg_menu = !self.anim.bg_menu;
                self.anim.bg_menu_at = std::time::Instant::now();
                self.anim.account_card = false;
            }
            Some(Action::BgUpload) => {
                self.anim.bg_menu = false;
                match crate::documents::begin_into_dir(self.home.join("backgrounds")) {
                    Ok(()) => {
                        self.catalog.status =
                            "Pilih foto, GIF, atau video MP4 (maks 15 detik).".into();
                    }
                    Err(error) => self.catalog.status = error,
                }
            }
            Some(Action::BgDefault) => {
                self.anim.bg_menu = false;
                if let Ok(entries) = std::fs::read_dir(self.home.join("backgrounds")) {
                    for entry in entries.flatten() {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
                stop_video_background();
                horizon_client::ui_theme::set_custom_background(None);
                self.catalog.status = "Background bawaan LumiNyx dipakai.".into();
            }
            Some(Action::AccountCard) => {
                self.anim.account_card = !self.anim.account_card;
                self.anim.account_card_at = std::time::Instant::now();
                self.anim.bg_menu = false;
                self.login.refresh_status();
            }
            Some(Action::MusicAdd) => {
                let dir = self.music.dir().to_path_buf();
                match crate::documents::begin_into_dir(dir) {
                    Ok(()) => self.catalog.status = "Pilih file lagu dari HP".into(),
                    Err(err) => self.catalog.status = err,
                }
            }
            Some(Action::MusicToggle) => {
                self.music.rescan_if_due();
                if self.music.count() == 0 {
                    self.catalog.status = "Belum ada lagu: tambahkan dulu".into();
                } else {
                    self.music.toggle();
                }
            }
            Some(Action::MusicNext) => {
                if self.music.count() == 0 {
                    self.catalog.status = "Belum ada lagu: tambahkan dulu".into();
                } else {
                    self.music.next();
                }
            }
            Some(Action::MusicDelete) => {
                self.music.delete_current();
            }
            Some(Action::MousePickImage) => {
                self.cursor_image.clear_folder();
                let dir = self.cursor_image.dir().to_path_buf();
                match crate::documents::begin_into_dir(dir) {
                    Ok(()) => self.catalog.status = "Pilih gambar atau GIF untuk mouse".into(),
                    Err(err) => self.catalog.status = err,
                }
            }
            Some(Action::MouseResetImage) => {
                self.cursor_image.clear_folder();
                self.catalog.status = "Mouse kembali ke panah bawaan".into();
            }
            Some(Action::BackupSaves) => {
                let game_home = self.catalog.config.game_home(&self.home);
                let saves = game_home.join("saves");
                if !saves.is_dir() {
                    self.catalog.status = "Belum ada dunia untuk dicadangkan".into();
                } else {
                    match crate::documents::export_folder_prepared(
                        &self.home,
                        self.catalog.config.profile,
                        &saves,
                    ) {
                        Ok((_, _, msg)) => self.catalog.status = msg,
                        Err(e) => self.catalog.status = e,
                    }
                }
            }
            Some(Action::StreakCard) => {
                self.streak.open = !self.streak.open;
                self.anim.account_card = false;
                self.anim.bg_menu = false;
            }
            Some(Action::SettingInfo(key)) => {
                OPEN_SETTING_INFO.with(|c| c.set(if c.get() == key { 0 } else { key }));
            }
            Some(Action::StreakKeep) => {}
            Some(Action::StreakRestore) => {
                self.streak.restore();
            }
            Some(Action::AccountCardClose) => {
                self.anim.account_card = false;
                self.anim.bg_menu = false;
            }
            Some(Action::AccountAdd) => {
                self.anim.account_card = false;
                self.catalog.editing = None;
                crate::platform::hide();
                self.login.refresh_status();
                self.login.visible = true;
                self.login.offline = false;
                self.login.ely = false;
                self.login.choosing = false;
                self.login.providers = true;
            }
            Some(Action::AddAccount) => {
                self.login.choosing = false;
                self.login.providers = true;
                self.login.offline = false;
                self.login.ely = false;
                self.login.visible = true;
            }
            Some(Action::OfflineAccount | Action::MicrosoftAccount) => {
                self.login.providers = false;
                self.login.offline = matches!(action, Some(Action::OfflineAccount));
                self.login.ely = false;
                self.login.choosing = false;
                self.login.visible = true;
            }
            Some(Action::SavedAccounts) => {
                self.login.providers = false;
                self.login.refresh_status();
                self.login.choosing = true;
                self.login.ely = false;
            }
            Some(Action::SavedPage(next)) => {
                if next && self.login.account_offset + 3 < self.login.saved_accounts.len() {
                    self.login.account_offset += 3;
                } else if !next {
                    self.login.account_offset = self.login.account_offset.saturating_sub(3);
                }
            }
            Some(Action::SelectAccount(index)) => {
                let mut accounts = crate::account::Accounts::load();
                if let Some(account) = self.login.saved_accounts.get(index)
                    && accounts.accounts.iter().any(|a| a.key() == account.key())
                {
                    accounts.selected = Some(account.key());
                    accounts.save()?;
                }
                self.session_ready = false;
                self.prepared_session = None;
                self.session_worker = None;
                self.login.refresh_status();
                self.refresh_wardrobe_account();
            }
            Some(Action::DeleteAccount(index)) => {
                self.login.remove_saved(index);
                self.session_ready = false;
                self.prepared_session = None;
                self.session_worker = None;
                self.refresh_wardrobe_account();
            }
            Some(Action::SelectOffline) => {
                self.catalog.config.save(&self.home)?;
                self.catalog.editing = None;
                crate::platform::hide();
                self.login.hide();
                let mut accounts = crate::account::Accounts::load();
                accounts.selected = None;
                accounts.save()?;
                self.session_ready = false;
                self.prepared_session = None;
                self.session_worker = None;
                self.login.choosing = false;
                self.login.refresh_status();
                self.refresh_wardrobe_account();
            }
            Some(Action::ElySignIn) => {
                self.login.providers = false;
                self.login.close();
                self.login.ely = true;
                self.login.visible = true;
            }
            Some(Action::SubmitEly) => {
                self.catalog.editing = None;
                crate::platform::hide();
                self.session_ready = false;
                self.prepared_session = None;
                self.session_worker = None;
                if !self.login.pending() {
                    self.login.start_ely();
                }
            }
            Some(Action::CloseLogin) => {
                self.login.hide();
                crate::platform::hide();
                self.catalog.editing = None;
                self.refresh_wardrobe_account();
            }
            Some(Action::DeviceSignIn) => {
                self.session_ready = false;
                self.prepared_session = None;
                self.session_worker = None;
                self.login
                    .start_device(&self.catalog.config.microsoft_client_id);
            }
            Some(Action::CopyLoginCode) => self.login.copy_code(),
            Some(Action::CancelLogin) => {
                self.login.close();
                self.login.visible = true;
            }
            Some(Action::ReviewApp) => self.login.review_app(),
            Some(Action::SignIn) => {
                self.session_ready = false;
                self.prepared_session = None;
                self.session_worker = None;
                self.login.start(&self.catalog.config.microsoft_client_id);
            }
            Some(Action::SignOut) => {
                self.anim.account_card = false;
                self.session_ready = false;
                self.prepared_session = None;
                self.session_worker = None;
                self.login.sign_out();
                self.refresh_wardrobe_account();
            }
            Some(Action::LoginLink) => self.login.open_link(),
            Some(Action::Page(page)) => {
                self.anim.account_card = false;
                if page == Page::Skins {
                    self.wardrobe.open(
                        &self.catalog.config.name,
                        &self.catalog.config.microsoft_client_id,
                    );
                }
                self.catalog.editing = None;
                self.catalog.project_modal = None;
                self.catalog.modal_worker = None;
                if crate::platform::active() {
                    crate::platform::hide();
                }
                if page == Page::Settings && self.catalog.page == Page::Settings {
                    self.catalog.settings_category = SettingsCategory::Overview;
                }
                self.catalog.page = page;
                self.catalog.scroll = 0.0;
                self.error = None;
                self.catalog.offset = 0;
                self.catalog.browse(&self.home);
            }
            Some(Action::Play) => self.action(events)?,
            Some(Action::WardrobeIntroTab) => {
                self.wardrobe.intro_tab = true;
                self.catalog.scroll = 0.0;
            }
            Some(Action::WardrobeIntro(style)) => self.wardrobe.set_intro_style(style),
            Some(Action::WardrobeIntroPreview) => {
                self.wardrobe.restart_intro();
                self.catalog.page = Page::Play;
                self.catalog.scroll = 0.0;
            }
            Some(Action::WardrobeKind(cape)) => {
                self.wardrobe.set_tab(cape);
                self.catalog.scroll = 0.0;
            }
            Some(Action::WardrobeSelect(index)) => self.wardrobe.select(index),
            Some(Action::WardrobeImport) => self.wardrobe.import(),
            Some(Action::WardrobeCloud) => self
                .wardrobe
                .cloud(&self.catalog.config.microsoft_client_id, None),
            Some(Action::WardrobeUpload) => self.wardrobe.cloud(
                &self.catalog.config.microsoft_client_id,
                Some(wardrobe::CloudAction::Upload),
            ),
            Some(Action::WardrobeActivateCape(index)) => self.wardrobe.cloud(
                &self.catalog.config.microsoft_client_id,
                Some(wardrobe::CloudAction::Cape(index)),
            ),
            Some(Action::WardrobeUseCloud) => self.wardrobe.use_cloud(),
            Some(Action::WardrobeModel) => self.wardrobe.model(),
            Some(Action::WardrobeModelSet(slim)) => self.wardrobe.set_model(slim),
            Some(Action::WardrobeRotate(direction)) => {
                self.wardrobe.camera.rotate(-direction as f32 * 25.0, 0.0);
                self.wardrobe.preview();
            }
            Some(Action::WardrobeZoom(inward)) => {
                self.wardrobe
                    .camera
                    .zoom(if inward { 1.15 } else { 1.0 / 1.15 });
                self.wardrobe.preview();
            }
            Some(Action::WardrobeHideCape) => self.wardrobe.hide_cape(),
            Some(Action::Search) => {
                crate::platform::hide();
                self.catalog.offset = 0;
                self.catalog.scroll = 0.0;
                self.catalog.search(&self.home);
            }
            Some(Action::FinishNameEdit) => {
                if self.catalog.editing == Some("name") {
                    self.refresh_wardrobe_account();
                }
                self.catalog.editing = None;
                crate::platform::hide();
                self.catalog.config.touch_name_changed();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::Field(name)) => {
                if let Some(value) = self.login.field(name) {
                    self.catalog.editing = Some(name);
                    if name == "ely_password" || name == "ely_otp" {
                        crate::platform::show_secret(value);
                    } else {
                        crate::platform::show(value);
                    }
                    return Ok(());
                }
                if name == "render_scale" {
                    self.catalog.render_scale_text =
                        self.catalog.config.render_scale.percent().to_string();
                    self.chooser = None;
                }
                self.catalog.editing = Some(name);
                let initial = match name {
                    "name" => &self.catalog.config.name,
                    "profile_name" => &self.catalog.config.custom_profile_name,
                    "profile_desc" => &self.catalog.config.custom_profile_desc,
                    "server" => &self.catalog.config.server,
                    "render_scale" => &self.catalog.render_scale_text,
                    "client_id" => &self.catalog.config.microsoft_client_id,
                    "theme_bg" => &self.catalog.config.theme.custom_bg_hex,
                    "theme_surface" => &self.catalog.config.theme.custom_surface_hex,
                    "theme_accent" => &self.catalog.config.theme.custom_accent_hex,
                    "theme_grad_start" => &self.catalog.config.theme.gradient_start_hex,
                    "theme_grad_mid" => &self.catalog.config.theme.gradient_mid_hex,
                    "theme_grad_end" => &self.catalog.config.theme.gradient_end_hex,
                    "installed_search" => &self.catalog.installed_query,
                    "compiler_query" => &self.catalog.compiler_query,
                    "fm_rename" | "fm_new_folder" => &self.catalog.fm_input_text,
                    _ => &self.catalog.query,
                };
                crate::platform::show(initial);
            }
            Some(Action::Install(i)) => self.catalog.install(&self.home, i),
            Some(Action::Next) => {
                let is_horizon_paged = self.catalog.page == Page::Mods
                    || (self.catalog.page == Page::Shaders
                        && self.catalog.config.shader_source
                            == crate::shader_catalog::Origin::Horizon);
                if is_horizon_paged {
                    let bundled_count = if self.catalog.page == Page::Mods {
                        let query = self.catalog.query.trim().to_lowercase();
                        horizon_client::mod_list::ANDROID_BUNDLED
                            .iter()
                            .filter(|(id, title, _)| {
                                query.is_empty()
                                    || id.contains(&query)
                                    || title.to_lowercase().contains(&query)
                            })
                            .count()
                    } else {
                        0
                    };
                    let cat_count = self
                        .catalog
                        .results
                        .iter()
                        .filter(|p| {
                            !(self.catalog.page == Page::Mods
                                && p.source == crate::browser::SourceId::Horizon
                                && horizon_client::mod_list::ANDROID_BUNDLED
                                    .iter()
                                    .any(|(id, _, _)| *id == p.id))
                        })
                        .count();
                    let total = bundled_count + cat_count;
                    if self.catalog.offset + crate::catalog::CATALOG_PAGE_SIZE < total {
                        self.catalog.offset += crate::catalog::CATALOG_PAGE_SIZE;
                        self.catalog.scroll = 0.0;
                    }
                } else if self.catalog.results.len() >= crate::catalog::CATALOG_PAGE_SIZE {
                    self.catalog.offset += crate::catalog::CATALOG_PAGE_SIZE;
                    self.catalog.scroll = 0.0;
                    self.catalog.search(&self.home);
                }
            }
            Some(Action::Previous) => {
                if self.catalog.offset >= crate::catalog::CATALOG_PAGE_SIZE {
                    self.catalog.offset -= crate::catalog::CATALOG_PAGE_SIZE;
                    self.catalog.scroll = 0.0;
                    let is_horizon_paged = self.catalog.page == Page::Mods
                        || (self.catalog.page == Page::Shaders
                            && self.catalog.config.shader_source
                                == crate::shader_catalog::Origin::Horizon);
                    if !is_horizon_paged {
                        self.catalog.search(&self.home);
                    }
                }
            }
            Some(Action::Profile) => self.open_chooser(chooser::Kind::Profile),
            Some(Action::Renderer) => self.open_chooser(chooser::Kind::Renderer),
            Some(Action::RenderScale) => self.open_chooser(chooser::Kind::RenderScale),
            Some(Action::ChooseRenderScale(scale)) => {
                self.catalog.config.render_scale = scale;
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                crate::display::set_scale(scale);
            }
            Some(Action::Orientation) => self.open_chooser(chooser::Kind::Orientation),
            Some(Action::InputHost) => self.open_chooser(chooser::Kind::InputHost),
            Some(Action::ChooseInputHost(mode)) => {
                self.catalog.config.input_host = mode;
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                crate::configure_input_mode(mode);
            }
            Some(Action::ChooseOrientation(mode)) => {
                self.catalog.config.orientation = mode;
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
                crate::platform::set_orientation(mode);
            }
            Some(Action::ChooseRenderer(mode)) => {
                self.catalog.config.renderer = mode;
                self.catalog.config.save(&self.home)?;
                self.chooser = None;
            }
            Some(Action::ChooseProfile(profile)) => {
                std::fs::create_dir_all(if profile == 0 {
                    self.home.clone()
                } else {
                    self.home
                        .join("profiles")
                        .join(format!("profile-{profile}"))
                })?;
                self.catalog.config.profile = profile;
                self.catalog.config.save(&self.home)?;
                self.catalog.refresh(&self.home);
                self.chooser = None;
            }
            Some(Action::Dismiss) => {
                self.exit_confirmation = false;
                self.chooser = None;
                if self.session_worker.is_none() {
                    self.session_ready = false;
                    self.prepared_session = None;
                }
            }
            Some(Action::Logs) => {
                self.catalog.status = crate::diagnostics::summary(&self.home);
                if let Ok(error) = std::fs::read_to_string(self.home.join("android-error.txt")) {
                    self.catalog.status = format!(
                        "Last handled error: {}. {}",
                        crate::diagnostics::redact(&error),
                        self.catalog.status
                    );
                }
                self.diagnostics_modal_open = true;
            }
            Some(Action::CloseDiagnosticsSummary) => {
                self.diagnostics_modal_open = false;
            }
            Some(Action::CloseWhatsNew) => {
                self.close_whats_new();
            }
            Some(Action::OpenReportsFolder) => {
                self.diagnostics_modal_open = false;
                self.catalog.status = if crate::platform::open_documents("reports") {
                    "Opened Reports folder in system Files.".into()
                } else {
                    "Reports are saved under LumiNyx Launcher > Reports.".into()
                };
            }
            Some(Action::ToggleLauncherAnimations) => {
                self.catalog.config.disable_launcher_animations =
                    !self.catalog.config.disable_launcher_animations;
                horizon_client::ui_theme::motion::set_launcher_animations_disabled(
                    self.catalog.config.disable_launcher_animations,
                );
                self.catalog.config.save(&self.home)?;
                self.catalog.status = if self.catalog.config.disable_launcher_animations {
                    "Launcher animations disabled (instant page & modal transitions)."
                } else {
                    "Launcher animations enabled."
                }
                .into();
            }
            Some(Action::ToggleGameAnimations) => {
                let next = !self.catalog.config.disable_game_animations;
                self.catalog.config.disable_game_animations = next;
                horizon_client::ui_theme::motion::set_game_animations_disabled(next);
                self.catalog.config.save(&self.home)?;
                self.catalog.config.apply_experimental_to_game(&self.home);
                self.modify_touch_settings(|t| t.disable_game_animations = next);
                self.catalog.status = if next {
                    "In-game animations disabled (static textures, instant FOV/menus, no view bobbing)."
                } else {
                    "In-game animations enabled."
                }
                .into();
            }
            Some(Action::ExportDiagnostics) if self.diagnostic_export.is_none() => {
                let home = self.home.clone();
                let (sender, receiver) = mpsc::channel();
                self.diagnostic_export = Some(receiver);
                self.catalog.status =
                    "Preparing local diagnostic ZIP. No upload; review before sharing.".into();
                std::thread::spawn(move || {
                    let result = crate::diagnostics::export(&home).map(|p| {
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    });
                    let _ = sender.send(result);
                });
            }
            Some(Action::ExportDiagnostics) => {}
            Some(Action::RecordPerformance) => {
                self.catalog.config.record_performance = !self.catalog.config.record_performance;
                if !self.catalog.config.record_performance {
                    crate::performance::stop();
                }
                self.catalog.config.save(&self.home)?;
                self.catalog.status = if self.catalog.config.record_performance {
                    "Recording starts on Play. Detailed timings add overhead. Return here to save the report."
                } else { "Performance recording off." }.into();
            }
            Some(Action::ExportPerformance) => {
                self.catalog.status = match crate::performance::export(&self.home) {
                    Ok(()) => "Reports opened in Files. Copy or share a report from there.".into(),
                    Err(e) => e,
                };
            }
            Some(Action::SelectThemePreset(preset)) => {
                self.catalog.config.theme.apply_preset(preset);
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Applied '{}' theme.", preset.label());
            }
            Some(Action::SetThemeAppearance(appearance)) => {
                self.catalog.config.theme.appearance = appearance;
                if self.catalog.config.theme.preset
                    == horizon_client::ui_theme::ThemePreset::DaylightFrost
                    && appearance == horizon_client::ui_theme::ThemeAppearance::Dark
                {
                    self.catalog.config.theme.preset =
                        horizon_client::ui_theme::ThemePreset::LumiNyx;
                }
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Switched to {}.", appearance.label());
            }
            Some(Action::SetThemeBackgroundMode(mode)) => {
                let was_custom = self.catalog.config.theme.background_mode
                    == horizon_client::ui_theme::BackgroundMode::Custom;
                self.catalog.config.theme.background_mode = mode;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Background style set to {}.", mode.label());
                // Custom GIF: pick a file the first time, or when Custom is tapped again.
                if mode == horizon_client::ui_theme::BackgroundMode::Custom
                    && (was_custom
                        || !(horizon_client::ui_theme::custom_background_loaded()
                            || custom_background_file_exists(&self.home)))
                {
                    match crate::documents::begin_into_dir(self.home.join("backgrounds")) {
                        Ok(()) => {
                            self.catalog.status =
                                "Pilih foto, GIF, atau video MP4 (maks 15 detik)."
                                    .into();
                        }
                        Err(error) => self.catalog.status = error,
                    }
                }
            }
            Some(Action::SetGradientDirection(dir)) => {
                self.catalog.config.theme.gradient_direction = dir;
                self.catalog.config.theme.background_mode =
                    horizon_client::ui_theme::BackgroundMode::Gradient;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = format!("Gradient direction set to {}.", dir.label());
            }
            Some(Action::ToggleGradientThreeStops) => {
                self.catalog.config.theme.use_three_stops =
                    !self.catalog.config.theme.use_three_stops;
                self.catalog.config.theme.background_mode =
                    horizon_client::ui_theme::BackgroundMode::Gradient;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::StepGradientMidPos(dir)) => {
                let cur = self.catalog.config.theme.gradient_mid_pos;
                let next = if dir >= 0 {
                    if cur < 0.35 {
                        0.50
                    } else if cur < 0.65 {
                        0.75
                    } else {
                        0.25
                    }
                } else if cur > 0.65 {
                    0.50
                } else {
                    0.25
                };
                self.catalog.config.theme.gradient_mid_pos = next;
                self.catalog.config.theme.background_mode =
                    horizon_client::ui_theme::BackgroundMode::Gradient;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectAccentSwatch(rgb)) => {
                self.catalog.config.theme.custom_accent_hex =
                    horizon_client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset = horizon_client::ui_theme::ThemePreset::Custom;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectBgSwatch(rgb)) => {
                self.catalog.config.theme.custom_bg_hex =
                    horizon_client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset = horizon_client::ui_theme::ThemePreset::Custom;
                self.catalog.config.theme.background_mode =
                    horizon_client::ui_theme::BackgroundMode::Solid;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectGradStartSwatch(rgb)) => {
                self.catalog.config.theme.gradient_start_hex =
                    horizon_client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset = horizon_client::ui_theme::ThemePreset::Custom;
                self.catalog.config.theme.background_mode =
                    horizon_client::ui_theme::BackgroundMode::Gradient;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::SelectGradEndSwatch(rgb)) => {
                self.catalog.config.theme.gradient_end_hex =
                    horizon_client::ui_theme::format_hex_color(rgb);
                self.catalog.config.theme.preset = horizon_client::ui_theme::ThemePreset::Custom;
                self.catalog.config.theme.background_mode =
                    horizon_client::ui_theme::BackgroundMode::Gradient;
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::StepBgBlur(dir)) => {
                let theme = &mut self.catalog.config.theme;
                theme.custom_blur = (theme.custom_blur as i8 + dir).clamp(0, 4) as u8;
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::StepBgDim(dir)) => {
                let theme = &mut self.catalog.config.theme;
                theme.custom_dim = (i16::from(theme.custom_dim) + i16::from(dir) * 10)
                    .clamp(0, 80) as u8;
                self.catalog.config.save(&self.home)?;
            }
            Some(Action::ResetTheme) => {
                self.catalog.config.theme =
                    horizon_client::ui_theme::LauncherThemeConfig::default();
                horizon_client::ui_theme::set_active_theme(self.catalog.config.theme.resolve());
                self.anim.trigger_theme_pulse();
                self.catalog.config.save(&self.home)?;
                self.catalog.status = "Theme reset to LumiNyx default.".into();
            }
            Some(Action::SkipIntro) => {
                self.anim.intro_done = true;
            }
            Some(Action::SetInstalledSubTab(tab)) => {
                self.catalog.installed_sub_tab = tab;
                self.catalog.editing = None;
                crate::platform::hide();
                self.catalog.scroll = 0.0;
                if tab == crate::catalog::InstalledSubTab::FileManager {
                    self.catalog.refresh_fm(&self.home);
                }
                self.anim.trigger_page_transition();
            }
            Some(Action::SetInstalledFilter(filter)) => {
                self.catalog.installed_filter = filter;
                self.catalog.scroll = 0.0;
                self.anim.trigger_page_transition();
            }
            Some(Action::CycleInstalledSort) => {
                self.catalog.installed_sort = self.catalog.installed_sort.next();
                self.catalog.sort_local_items();
                self.catalog.scroll = 0.0;
            }
            Some(Action::ExportLocal(idx)) => {
                if let Some(item) = self.catalog.local.get(idx).cloned() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    crate::document_store::sync_mods_folder(&game_home);
                    let path = if let Some(bid) = item.file.strip_prefix("builtin:") {
                        game_home.join("horizon-mods").join(format!("{bid}.mod.json"))
                    } else {
                        let direct = game_home.join(&item.file);
                        if direct.exists() {
                            direct
                        } else {
                            game_home.join(item.kind.folder()).join(&item.file)
                        }
                    };
                    if path.is_dir() {
                        match crate::documents::export_folder_prepared(
                            &self.home,
                            self.catalog.config.profile,
                            &path,
                        ) {
                            Ok((zip_path, _, msg)) => {
                                self.catalog.fm_clipboard = Some((vec![zip_path], false));
                                self.catalog.status = msg;
                            }
                            Err(e) => self.catalog.status = e,
                        }
                    } else {
                        self.catalog.fm_clipboard = Some((vec![path.clone()], false));
                        self.catalog.status = match crate::documents::export_file(
                            &self.home,
                            self.catalog.config.profile,
                            &path,
                        ) {
                            Ok(msg) => msg,
                            Err(e) => e,
                        };
                    }
                }
            }
            Some(Action::FmNavigateRoot(rel)) => {
                self.catalog.fm_navigate(&self.home, (*rel).to_owned());
                self.anim.trigger_page_transition();
            }
            Some(Action::FmBreadcrumb(depth)) => {
                if depth == 0 {
                    self.catalog.fm_navigate(&self.home, String::new());
                } else {
                    let target = self
                        .catalog
                        .fm_current_dir
                        .split('/')
                        .filter(|s| !s.is_empty())
                        .take(depth)
                        .collect::<Vec<_>>()
                        .join("/");
                    self.catalog.fm_navigate(&self.home, target);
                }
            }
            Some(Action::FmBack) => {
                let _ = self.catalog.fm_back(&self.home);
            }
            Some(Action::FmForward) => {
                let _ = self.catalog.fm_forward(&self.home);
            }
            Some(Action::FmUp) => {
                self.catalog.fm_up(&self.home);
            }
            Some(Action::FmOpenEntry(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    if entry.is_dir {
                        self.catalog.fm_navigate(&self.home, entry.rel_path);
                    } else {
                        let game_home = self.catalog.config.game_home(&self.home);
                        match crate::document_store::fm_details(
                            &self.home,
                            &game_home,
                            &entry.rel_path,
                        ) {
                            Ok(details) => {
                                self.catalog.fm_modal =
                                    Some(crate::catalog::FmModal::Details(details));
                            }
                            Err(e) => self.catalog.status = e,
                        }
                    }
                }
            }
            Some(Action::FmToggleSelect(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx) {
                    let rel = entry.rel_path.clone();
                    if !self.catalog.fm_selected.remove(&rel) {
                        self.catalog.fm_selected.insert(rel);
                    }
                }
            }
            Some(Action::FmSelectAll) => {
                for entry in &self.catalog.fm_entries {
                    self.catalog.fm_selected.insert(entry.rel_path.clone());
                }
            }
            Some(Action::FmClearSelection) => {
                self.catalog.fm_selected.clear();
            }
            Some(Action::FmCopy) => {
                self.catalog.fm_copy_or_cut(&self.home, false);
            }
            Some(Action::FmCut) => {
                self.catalog.fm_copy_or_cut(&self.home, true);
            }
            Some(Action::FmPaste) => {
                self.catalog.fm_paste_here(&self.home);
            }
            Some(Action::FmImportHere) => {
                let game_home = self.catalog.config.game_home(&self.home);
                match crate::document_store::resolve_fm_path(
                    &self.home,
                    &game_home,
                    &self.catalog.fm_current_dir,
                ) {
                    Ok(target_dir) => {
                        if let Err(e) = crate::documents::begin_into_dir(target_dir) {
                            self.catalog.status = e;
                        }
                    }
                    Err(e) => self.catalog.status = e,
                }
            }
            Some(Action::FmImportFolderHere) => {
                let game_home = self.catalog.config.game_home(&self.home);
                match crate::document_store::resolve_fm_path(
                    &self.home,
                    &game_home,
                    &self.catalog.fm_current_dir,
                ) {
                    Ok(target_dir) => {
                        if let Err(e) = crate::documents::begin_folder_into_dir(target_dir) {
                            self.catalog.status = e;
                        }
                    }
                    Err(e) => self.catalog.status = e,
                }
            }
            Some(Action::FmOpenNewFolder) => {
                self.catalog.fm_input_text = "New Folder".into();
                self.catalog.fm_modal = Some(crate::catalog::FmModal::NewFolder);
                self.catalog.editing = Some("fm_new_folder");
                crate::platform::show(&self.catalog.fm_input_text);
            }
            Some(Action::FmSubmitNewFolder) => {
                self.catalog.fm_submit_new_folder(&self.home);
            }
            Some(Action::FmOpenRename(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    if crate::document_store::is_protected_root_folder(&entry.rel_path) {
                        self.catalog.status =
                            "Built-in profile root folders cannot be renamed.".into();
                    } else {
                        self.catalog.fm_input_text = entry.name;
                        self.catalog.fm_modal = Some(crate::catalog::FmModal::Rename {
                            target_rel: entry.rel_path,
                        });
                        self.catalog.editing = Some("fm_rename");
                        crate::platform::show(&self.catalog.fm_input_text);
                    }
                }
            }
            Some(Action::FmOpenRenameSelected) => {
                if let Some(rel) = self.catalog.fm_selected.iter().next().cloned() {
                    if crate::document_store::is_protected_root_folder(&rel) {
                        self.catalog.status =
                            "Built-in profile root folders cannot be renamed.".into();
                    } else {
                        let cur_name = rel.rsplit_once('/').map_or(rel.as_str(), |(_, n)| n);
                        self.catalog.fm_input_text = cur_name.to_owned();
                        self.catalog.fm_modal =
                            Some(crate::catalog::FmModal::Rename { target_rel: rel });
                        self.catalog.editing = Some("fm_rename");
                        crate::platform::show(&self.catalog.fm_input_text);
                    }
                } else {
                    self.catalog.status = "Select a single file or folder to rename.".into();
                }
            }
            Some(Action::FmSubmitRename) => {
                self.catalog.fm_submit_rename(&self.home);
            }
            Some(Action::FmRequestDeleteSingle(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    if crate::document_store::is_protected_root_folder(&entry.rel_path) {
                        self.catalog.status =
                            "Built-in profile root folders cannot be deleted.".into();
                    } else {
                        self.catalog.fm_modal = Some(crate::catalog::FmModal::ConfirmDelete {
                            paths: vec![entry.rel_path],
                        });
                    }
                }
            }
            Some(Action::FmRequestDeleteSelected) => {
                if self.catalog.fm_selected.is_empty() {
                    self.catalog.status = "Select one or more items to delete.".into();
                } else {
                    let paths: Vec<String> = self
                        .catalog
                        .fm_selected
                        .iter()
                        .filter(|p| !crate::document_store::is_protected_root_folder(p))
                        .cloned()
                        .collect();
                    if paths.is_empty() {
                        self.catalog.status =
                            "Built-in profile root folders cannot be deleted.".into();
                    } else {
                        self.catalog.fm_modal =
                            Some(crate::catalog::FmModal::ConfirmDelete { paths });
                    }
                }
            }
            Some(Action::FmConfirmDelete) => {
                self.catalog.fm_confirm_delete(&self.home);
            }
            Some(Action::FmOpenDetails(idx)) => {
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    match crate::document_store::fm_details(&self.home, &game_home, &entry.rel_path)
                    {
                        Ok(details) => {
                            self.catalog.fm_modal = Some(crate::catalog::FmModal::Details(details));
                        }
                        Err(e) => self.catalog.status = e,
                    }
                }
            }
            Some(Action::FmExportSingle(idx)) => {
                self.catalog.fm_modal = None;
                if let Some(entry) = self.catalog.fm_entries.get(idx).cloned() {
                    let game_home = self.catalog.config.game_home(&self.home);
                    match crate::document_store::resolve_fm_path(
                        &self.home,
                        &game_home,
                        &entry.rel_path,
                    ) {
                        Ok(path) => {
                            if path.is_dir() {
                                match crate::documents::export_folder_prepared(
                                    &self.home,
                                    self.catalog.config.profile,
                                    &path,
                                ) {
                                    Ok((zip_path, _, msg)) => {
                                        self.catalog.fm_clipboard = Some((vec![zip_path], false));
                                        self.catalog.status = msg;
                                    }
                                    Err(e) => self.catalog.status = e,
                                }
                            } else {
                                self.catalog.fm_clipboard = Some((vec![path.clone()], false));
                                self.catalog.status = match crate::documents::export_file(
                                    &self.home,
                                    self.catalog.config.profile,
                                    &path,
                                ) {
                                    Ok(msg) => msg,
                                    Err(e) => e,
                                };
                            }
                        }
                        Err(e) => self.catalog.status = e,
                    }
                }
            }
            Some(Action::FmExportSelected) => {
                let target_rel = self.catalog.fm_selected.iter().next().cloned().or_else(|| {
                    (!self.catalog.fm_current_dir.is_empty())
                        .then(|| self.catalog.fm_current_dir.clone())
                });
                if let Some(rel) = target_rel {
                    let game_home = self.catalog.config.game_home(&self.home);
                    match crate::document_store::resolve_fm_path(&self.home, &game_home, &rel) {
                        Ok(path) => {
                            if path.is_dir() {
                                match crate::documents::export_folder_prepared(
                                    &self.home,
                                    self.catalog.config.profile,
                                    &path,
                                ) {
                                    Ok((zip_path, _, msg)) => {
                                        self.catalog.fm_clipboard = Some((vec![zip_path], false));
                                        self.catalog.status = msg;
                                    }
                                    Err(e) => self.catalog.status = e,
                                }
                            } else {
                                self.catalog.fm_clipboard = Some((vec![path.clone()], false));
                                self.catalog.status = match crate::documents::export_file(
                                    &self.home,
                                    self.catalog.config.profile,
                                    &path,
                                ) {
                                    Ok(msg) => msg,
                                    Err(e) => e,
                                };
                            }
                        }
                        Err(e) => self.catalog.status = e,
                    }
                } else {
                    self.catalog.status = "Select a file or folder (or tap Export on any row) to export.".into();
                }
            }
            Some(Action::OpenUpdateScreen) => {
                self.catalog.update_ui_open = true;
                self.catalog.update_anim_time = 0.0;
            }
            Some(Action::OpenNotes) => {
                self.notes_open = true;
                self.notes_sel = 0;
            }
            Some(Action::NotesVersion(index)) => {
                self.notes_sel = index;
            }
            Some(Action::CloseUpdateScreen) => {
                self.catalog.update_ui_open = false;
                crate::updater::dismiss();
            }
            Some(Action::TriggerUpdateInstall) => {
                self.catalog.status = if crate::platform::open_url("https://luminyxx.netlify.app") {
                    loc("Opening the download page.", "Membuka halaman unduh.")
                } else {
                    loc("No browser available.", "Browser tidak tersedia.")
                };
            }
            Some(Action::CheckForUpdates) => {
                self.catalog.status = "Checking for updates...".into();
                crate::updater::check_in_background();
            }
            Some(Action::FmCloseModal) => {
                self.catalog.fm_modal = None;
                self.catalog.editing = None;
                crate::platform::hide();
            }
            None => {}
        }
        Ok(())
    }

    fn toggle_bundled_mod(&mut self, id: &'static str) -> Result<()> {
        let game = self.catalog.config.game_home(&self.home);
        let mut list = horizon_client::mod_list::ModList::load(&game);
        let enabled = list.enabled.contains(id) && !list.disabled.contains(id);
        if enabled {
            list.enabled.remove(id);
            list.disabled.insert(id.into());
        } else {
            list.disabled.remove(id);
            list.enabled.insert(id.into());
        }
        std::fs::create_dir_all(&game)?;
        std::fs::write(game.join(horizon_client::mod_list::FILE), list.serialize())?;
        self.catalog.refresh(&self.home);
        self.catalog.status = format!(
            "Bundled {id} {}. Applies on Play; settings are in Options > Mods.",
            if enabled {
                "disabled"
            } else {
                "installed & enabled"
            }
        );
        Ok(())
    }

    fn modify_game_settings(&mut self, f: impl FnOnce(&mut horizon_client::settings::Settings)) {
        let game_home = self.catalog.config.game_home(&self.home);
        let _ = std::fs::create_dir_all(&game_home);
        let path = game_home.join("options.txt");
        let mut s = horizon_client::settings::Settings::load(&path);
        f(&mut s);
        s.save(&path);
    }

    fn modify_touch_settings(&mut self, f: impl FnOnce(&mut horizon_client::touch::Settings)) {
        let game_home = self.catalog.config.game_home(&self.home);
        let _ = std::fs::create_dir_all(&game_home);
        let mut t =
            horizon_client::touch::Settings::load_from(&game_home.join("horizon-touch.json"));
        f(&mut t);
        if !t.is_default_preset() {
            let _ = t.save_replace_preset(&game_home);
        } else {
            let _ = t.save_to(&game_home.join("horizon-touch.json"));
        }
    }

    fn apply_slider_fraction(&mut self, action: Action, frac: f32) {
        let t = frac.clamp(0.0, 1.0);
        match action {
            Action::RenderScaleDelta(_) => {
                let next_pct = (25.0 + t * 75.0).round() as u32;
                let scale = crate::display::RenderScale::new(next_pct);
                self.catalog.config.render_scale = scale;
                let _ = self.catalog.config.save(&self.home);
                crate::display::set_scale(scale);
                self.modify_game_settings(|s| {
                    s.horizon.resolution_scale = next_pct;
                });
                self.modify_touch_settings(|ts| {
                    ts.resolution_scale_percent = next_pct;
                });
            }
            Action::RenderDistDelta(_) => {
                let rd = (2.0 + t * 30.0).round() as i32;
                self.modify_game_settings(|s| s.render_distance = rd.clamp(2, 32));
            }
            Action::SimDistDelta(_) => {
                let sd = (5.0 + t * 27.0).round() as i32;
                self.modify_game_settings(|s| s.simulation_distance = sd.clamp(5, 32));
            }
            Action::FovDelta(_) => {
                let fov = (30.0 + t * 80.0).round();
                self.modify_game_settings(|s| s.fov = fov.clamp(30.0, 110.0));
            }
            Action::TouchSensDelta(_) => {
                let v = ((0.10 + t * 2.90) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| ts.sensitivity = v.clamp(0.10, 3.0));
            }
            Action::MouseSensDelta(_) => {
                let v = ((0.05 + t * 0.95) * 100.0).round() / 100.0;
                self.modify_game_settings(|s| s.sensitivity = v.clamp(0.05, 1.0));
            }
            Action::ButtonScaleDelta(_) => {
                let v = ((0.60 + t * 1.00) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| ts.button_scale = v.clamp(0.60, 1.60));
            }
            Action::PointerSizeDelta(_) => {
                let v = ((0.50 + t * 1.50) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| {
                    ts.virtual_mouse_pointer_scale = v.clamp(0.50, 2.0)
                });
            }
            Action::GyroSensDelta(_) => {
                let v = ((0.10 + t * 2.90) * 100.0).round() / 100.0;
                self.modify_touch_settings(|ts| ts.gyro_sensitivity = v.clamp(0.10, 3.0));
            }
            _ => {}
        }
    }

    pub(super) fn ui_density(&self) -> f32 {
        let (Some(r), Some(gui)) = (&self.renderer, &self.gui) else {
            return 1.0;
        };
        let mut batch = HudBatch::new([r.config.width, r.config.height]);
        Ui::mobile(&gui.atlas, &mut batch, (0.0, 0.0)).density
    }

    pub(super) fn touch_event(&mut self, events: &ActiveEventLoop, t: Touch) -> Result<()> {
        if self.catalog.page == Page::Skins
            && !self.login.visible
            && self.wardrobe.gesture(&t, self.ui_density())
        {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return Ok(());
        }
        if self.catalog.page == Page::Play && !self.login.visible && self.worker.is_none() {
            // Home: the character follows a finger dragged on it; the tap logic below still runs.
            let density = self.ui_density();
            let _ = self.wardrobe.gesture(&t, density);
        }
        self.focus = None;
        self.pending_focus = None;
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        self.cursor = (t.location.x, t.location.y);

        // Route all touches in the MCPE + GoyControl Editor through touch_hud_editor
        // and persist changes directly to the active profile's game_home.
        if self.control_editor.is_some() {
            let (rw, rh) = self.renderer.as_ref().map_or((1920, 1080), |r| {
                (r.config.width.max(1), r.config.height.max(1))
            });
            let game_home = self.catalog.config.game_home(&self.home);
            let prev_cwd = std::env::current_dir().ok();
            let _ = std::env::set_current_dir(&game_home);
            if let (Some(tc), Some(gui)) = (&mut self.control_editor, &self.gui) {
                tc.viewport(rw, rh);
                let mut b = HudBatch::new([rw, rh]);
                let norm = [
                    (t.location.x as f32 / rw as f32).clamp(0.0, 1.0),
                    (t.location.y as f32 / rh as f32).clamp(0.0, 1.0),
                ];
                let ended = matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                let closed = horizon_client::touch_ui::touch_hud_editor(
                    tc,
                    &mut b,
                    &gui.atlas,
                    t.id,
                    norm,
                    t.phase == TouchPhase::Started,
                    ended,
                );
                if let Some(ed) = &mut tc.editor
                    && std::mem::take(&mut ed.keyboard_request)
                {
                    let text = if ed.editing_save_desc {
                        ed.save_desc_input.clone()
                    } else {
                        ed.save_name_input.clone()
                    };
                    crate::platform::show(&text);
                }
                if ended || closed {
                    let _ = tc.settings.save_to(&game_home.join("horizon-touch.json"));
                }
                if closed || tc.editor.is_none() {
                    self.catalog.status = format!(
                        "Saved {} preset '{}' (controls/{}/{}.json).",
                        tc.settings.control_style.label(),
                        tc.settings.preset_name,
                        tc.settings.control_style.storage_subdir(),
                        tc.settings.preset_id
                    );
                    self.control_editor = None;
                }
            }
            if let Some(prev) = prev_cwd {
                let _ = std::env::set_current_dir(prev);
            }
            return Ok(());
        }

        let density = self.ui_density();
        let px = t.location.x as f32 / density;
        let py = t.location.y as f32 / density;
        match t.phase {
            TouchPhase::Started => {
                let hit_slider = SLIDER_TRACK_TARGETS.with(|list| {
                    list.borrow()
                        .iter()
                        .rev()
                        .find(|([x, y, w, h], _, _, _)| {
                            (*x..*x + *w).contains(&px) && (*y..*y + *h).contains(&py)
                        })
                        .map(|(_, action, bar_x, bar_w)| (*action, *bar_x, *bar_w))
                });
                if let Some((action, bar_x, bar_w)) = hit_slider {
                    ACTIVE_SLIDER_DRAG.with(|c| c.set(Some((action, bar_x, bar_w))));
                    self.drag = None;
                    let frac = ((px - bar_x) / bar_w.max(1.0)).clamp(0.0, 1.0);
                    self.apply_slider_fraction(action, frac);
                } else {
                    ACTIVE_SLIDER_DRAG.with(|c| c.set(None));
                    self.drag = Some(super::gesture::Drag::new(t.location.x, t.location.y));
                }
            }
            TouchPhase::Moved => {
                if let Some((action, bar_x, bar_w)) = ACTIVE_SLIDER_DRAG.with(|c| c.get()) {
                    let frac = ((px - bar_x) / bar_w.max(1.0)).clamp(0.0, 1.0);
                    self.apply_slider_fraction(action, frac);
                } else {
                    let density_f64 = density as f64;
                    if let Some(drag) = &mut self.drag {
                        let delta = drag.update(t.location.x, t.location.y, density_f64);
                        if drag.moved {
                            if let Some(chooser) = &mut self.chooser {
                                chooser.scroll = (chooser.scroll + delta).max(0.0);
                            } else if let Some(modal) = &mut self.catalog.project_modal {
                                modal.scroll = (modal.scroll + delta).max(0.0);
                            } else if self
                                .list_view
                                .is_some_and(|view| drag.origin_y() / density_f64 >= view[0] as f64)
                            {
                                self.catalog.scroll = (self.catalog.scroll + delta).max(0.0);
                            }
                        }
                    }
                }
            }
            TouchPhase::Ended => {
                if ACTIVE_SLIDER_DRAG.with(|c| c.take()).is_some() {
                    self.drag = None;
                } else if self.drag.take().is_some_and(|drag| !drag.moved) {
                    self.activate(events)?;
                }
            }
            TouchPhase::Cancelled => {
                ACTIVE_SLIDER_DRAG.with(|c| c.set(None));
                self.drag = None;
            }
        }
        Ok(())
    }
    pub(super) fn type_key(&mut self, key: KeyEvent) {
        if key.physical_key == PhysicalKey::Code(KeyCode::Escape)
            || key.logical_key
                == winit::keyboard::Key::Named(winit::keyboard::NamedKey::BrowserBack)
        {
            if !key.repeat {
                self.request_back();
            }
            return;
        }
        let editor_typing = self
            .control_editor
            .as_ref()
            .and_then(|tc| tc.editor.as_ref())
            .is_some_and(|ed| ed.save_dialog_open);
        if self.catalog.editing.is_none() && !editor_typing {
            return;
        }
        let out = match key.physical_key {
            PhysicalKey::Code(KeyCode::Backspace) => Some(Output::Backspace),
            PhysicalKey::Code(KeyCode::Enter) => {
                crate::platform::hide();
                Some(Output::Enter)
            }
            _ => key.text.map(|s| Output::Text(s.into())),
        };
        if let Some(out) = out {
            self.edit_text(out);
        }
    }
}

fn format_downloads(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn wrap_text_lines(ui: &Ui, face: Face, size: f32, text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if lines.last().is_some_and(|l: &String| !l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if ui.measure(face, size, &candidate) <= max_w || current.is_empty() {
                current = candidate;
            } else {
                lines.push(current);
                current = word.to_owned();
            }
            if lines.len() >= 16 {
                break;
            }
        }
        if !current.is_empty() && lines.len() < 16 {
            lines.push(current);
        }
        if lines.len() >= 16 {
            break;
        }
    }
    if lines.is_empty() {
        lines.push("No additional description available.".into());
    }
    lines
}

/// Picture types accepted as the Custom background.
fn is_background_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            ["gif", "png", "jpg", "jpeg", "webp", "mp4", "m4v", "3gp", "webm", "mkv"]
                .iter()
                .any(|ext| e.eq_ignore_ascii_case(ext))
        })
}

fn is_video_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            ["mp4", "m4v", "3gp", "webm", "mkv"]
                .iter()
                .any(|ext| e.eq_ignore_ascii_case(ext))
        })
}

/// The last background problem, shown once in the launcher's notice card.
static BG_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn set_background_error(message: String) {
    *BG_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
}

fn take_background_error() -> Option<String> {
    BG_ERROR.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Whether a background picture has already been imported.
fn custom_background_file_exists(home: &std::path::Path) -> bool {
    std::fs::read_dir(home.join("backgrounds"))
        .map(|entries| entries.flatten().any(|entry| is_background_file(&entry.path())))
        .unwrap_or(false)
}

/// While the Custom background is selected, watches `<home>/backgrounds` (every ~1.5 s) for
/// the newest picture and decodes it on a worker thread. Videos are ignored.
fn custom_background_poll(home: &std::path::Path, blur: u8) {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};
    static EMBEDDED: AtomicBool = AtomicBool::new(false);
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    pump_video();
    let has_file = {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        match *last {
            Some((at, has)) if at.elapsed() < Duration::from_millis(1200) => has,
            _ => {
                let has = custom_background_file_exists(home);
                *last = Some((Instant::now(), has));
                has
            }
        }
    };
    if has_file {
        EMBEDDED.store(false, Ordering::Relaxed);
        custom_background_poll_files(home, blur);
    } else if default_video() {
        // The built-in video is starting or playing; the colour grid stands in until the
        // first frame arrives.
        if !horizon_client::ui_theme::custom_background_loaded() {
            horizon_client::ui_theme::set_custom_background(Some(embedded_background()));
        }
    } else if !EMBEDDED.load(Ordering::Relaxed)
        || !horizon_client::ui_theme::custom_background_loaded()
    {
        horizon_client::ui_theme::set_custom_background(Some(embedded_background()));
        EMBEDDED.store(true, Ordering::Relaxed);
    }
}

/// The video file now playing as the background (the built-in one or the player's).
static VIDEO_SOURCE: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
static VIDEO_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static VIDEO_SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static DEFAULT_VIDEO_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const DEFAULT_VIDEO: &[u8] = include_bytes!("../../assets/luminyx_bg.mp4");

fn default_video_path() -> Option<std::path::PathBuf> {
    Some(crate::platform::cache_dir()?.join("luminyx_bg.mp4"))
}

/// Stops the video background and forgets its source.
fn stop_video_background() {
    crate::lumi_video::stop();
    *VIDEO_SOURCE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn begin_video(path: &std::path::Path) -> bool {
    let Some(cache) = crate::platform::cache_dir() else {
        return false;
    };
    VIDEO_ID.store(horizon_client::ui_theme::next_backdrop_id(), Ordering::Relaxed);
    VIDEO_SERIAL.store(0, Ordering::Relaxed);
    let started = crate::lumi_video::start(path, &cache);
    if started {
        *VIDEO_SOURCE.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.to_path_buf());
    }
    started
}

/// Keeps the built-in LumiNyx video playing. Returns false when it cannot (it failed or is
/// switched off), so the caller falls back to the colour-grid background.
fn default_video() -> bool {
    if DEFAULT_VIDEO_FAILED.load(Ordering::Relaxed) {
        return false;
    }
    if crate::lumi_video::running() {
        return true;
    }
    let Some(path) = default_video_path() else {
        DEFAULT_VIDEO_FAILED.store(true, Ordering::Relaxed);
        return false;
    };
    let same_size = std::fs::metadata(&path).map(|m| m.len()).ok() == Some(DEFAULT_VIDEO.len() as u64);
    if !same_size && std::fs::write(&path, DEFAULT_VIDEO).is_err() {
        DEFAULT_VIDEO_FAILED.store(true, Ordering::Relaxed);
        return false;
    }
    if begin_video(&path) {
        true
    } else {
        // A failure message from the video module (for example "switched off") is shown by
        // the next pump; if there is none, the start itself failed.
        if crate::lumi_video::failure().is_none() {
            set_background_error("Video bawaan tidak bisa dimulai, pakai background gambar.".into());
        }
        DEFAULT_VIDEO_FAILED.store(true, Ordering::Relaxed);
        false
    }
}

/// Runs every frame: shows a failure once, and puts the newest decoded video frame on the
/// background as a full-resolution GPU picture.
fn pump_video() {
    if let Some(message) = crate::lumi_video::failure() {
        let source = VIDEO_SOURCE.lock().unwrap_or_else(|e| e.into_inner()).take();
        crate::lumi_video::stop();
        match source {
            Some(path) if Some(&path) != default_video_path().as_ref() => {
                let _ = std::fs::remove_file(&path);
                set_background_error(format!("Video gagal diputar: {message}"));
            }
            _ => {
                DEFAULT_VIDEO_FAILED.store(true, Ordering::Relaxed);
                set_background_error(format!("Video bawaan gagal ({message}), pakai background gambar."));
            }
        }
        horizon_client::ui_theme::set_custom_background(None);
        return;
    }
    if !crate::lumi_video::running() {
        return;
    }
    crate::lumi_video::watched();
    if let Some(frame) = crate::lumi_video::take_frame() {
        let serial = VIDEO_SERIAL.fetch_add(1, Ordering::Relaxed) + 1;
        horizon_client::ui_theme::set_custom_background(Some(
            horizon_client::ui_theme::CustomBackground {
                cols: 0,
                rows: 0,
                frames: Vec::new(),
                delays_ms: Vec::new(),
                image: Some(std::sync::Arc::new(horizon_client::hud::BackdropImage {
                    id: VIDEO_ID.load(Ordering::Relaxed),
                    width: frame.width,
                    height: frame.height,
                    frames: vec![frame.rgba],
                    delays_ms: vec![33],
                    serial,
                })),
            },
        ));
    }
}

/// The LumiNyx animated background: 100 frames (10 fps) of a 96x54 colour grid, built into
/// the app from the project's background video.
fn embedded_background() -> horizon_client::ui_theme::CustomBackground {
    const COLS: usize = 96;
    const ROWS: usize = 54;
    static RAW: &[u8] = include_bytes!("../../assets/luminyx_bg_96x54.rgb");
    let size = COLS * ROWS * 3;
    let frames: Vec<Vec<u32>> = RAW
        .chunks_exact(size)
        .map(|frame| {
            frame
                .chunks_exact(3)
                .map(|p| (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]))
                .collect()
        })
        .collect();
    let delays_ms = vec![100; frames.len()];
    horizon_client::ui_theme::CustomBackground {
        cols: COLS as u32,
        rows: ROWS as u32,
        frames,
        delays_ms,
        image: None,
    }
}

fn custom_background_poll_files(home: &std::path::Path, blur: u8) {
    use std::sync::Mutex;
    use std::time::{Duration, Instant, SystemTime};
    static LAST_CHECK: Mutex<Option<Instant>> = Mutex::new(None);
    static LOADED: Mutex<Option<(std::path::PathBuf, SystemTime, u8)>> = Mutex::new(None);
    static LOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !horizon_client::ui_theme::active_theme().is_custom || LOADING.load(Ordering::Relaxed) {
        return;
    }
    {
        let mut last = LAST_CHECK.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            return;
        }
        *last = Some(Instant::now());
    }
    // "Newest" is the file that appeared last, not the one with the latest modified time:
    // an imported copy can keep its source's older timestamp and would never be picked.
    static SEEN: Mutex<Option<(u64, std::collections::HashMap<std::path::PathBuf, u64>)>> =
        Mutex::new(None);
    let mut newest: Option<(std::path::PathBuf, SystemTime, u64)> = None;
    if let Ok(entries) = std::fs::read_dir(home.join("backgrounds")) {
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let first_scan = seen.is_none();
        let (counter, order) = seen.get_or_insert_with(|| (0, std::collections::HashMap::new()));
        for entry in entries.flatten() {
            let path = entry.path();
            if !is_background_file(&path) {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let rank = match order.get(&path) {
                Some(rank) => *rank,
                None => {
                    // Files already there at start share rank 0; later arrivals count up.
                    let rank = if first_scan {
                        0
                    } else {
                        *counter += 1;
                        *counter
                    };
                    order.insert(path.clone(), rank);
                    rank
                }
            };
            if newest
                .as_ref()
                .is_none_or(|(_, t, r)| (rank, modified) > (*r, *t))
            {
                newest = Some((path, modified, rank));
            }
        }
        order.retain(|path, _| path.exists());
    }
    let newest = newest.map(|(path, modified, _)| (path, modified));
    let Some((path, modified)) = newest else {
        return;
    };
    let key = (path, modified, blur);
    if is_video_file(&key.0) {
        let same = LOADED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() == Some(&key);
        if !(same && crate::lumi_video::running()) && !crate::lumi_video::disabled() {
            let size = std::fs::metadata(&key.0).map(|m| m.len()).unwrap_or(0);
            if size > 40 * 1024 * 1024 {
                let _ = std::fs::remove_file(&key.0);
                set_background_error("Video lebih dari 40 MB, pakai yang lebih kecil.".into());
            } else if begin_video(&key.0) {
                if !horizon_client::ui_theme::custom_background_loaded() {
                    horizon_client::ui_theme::set_custom_background(Some(embedded_background()));
                }
            } else {
                let _ = std::fs::remove_file(&key.0);
                if crate::lumi_video::failure().is_none() {
                    set_background_error("Video tidak bisa dimulai.".into());
                }
            }
        }
        *LOADED.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
        return;
    }
    if crate::lumi_video::running() {
        stop_video_background();
    }
    if LOADED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() == Some(&key)
        && horizon_client::ui_theme::custom_background_loaded()
    {
        return;
    }
    LOADING.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        let path = &key.0;
        let is_gif = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        let decoded = if is_gif {
            decode_custom_gif(path)
        } else {
            decode_custom_picture(path, key.2)
        };
        match decoded {
            Ok(background) => {
                horizon_client::ui_theme::set_custom_background(Some(background));
                // Keep only the newest background on disk.
                if let Some(dir) = path.parent()
                    && let Ok(entries) = std::fs::read_dir(dir)
                {
                    for entry in entries.flatten() {
                        let other = entry.path();
                        if is_background_file(&other) && other != *path {
                            let _ = std::fs::remove_file(other);
                        }
                    }
                }
            }
            Err(error) => {
                log::warn!("Custom background: {error}");
                // Drop the unreadable file so the previous background comes back, and say why.
                let _ = std::fs::remove_file(path);
                set_background_error(format!("Background gagal dimuat: {error}"));
            }
        }
        *LOADED.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
        LOADING.store(false, Ordering::Relaxed);
    });
}

/// Decodes a still picture at its own resolution (shrunk once to at most 1280 px on the
/// longer side, never enlarged) for the GPU backdrop texture. The renderer cover-fits it.
fn decode_custom_picture(
    path: &std::path::Path,
    _blur: u8,
) -> std::result::Result<horizon_client::ui_theme::CustomBackground, String> {
    use image::imageops::FilterType;
    const MAX_SIDE: u32 = 1280;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > 20 * 1024 * 1024 {
        return Err("Picture is larger than 20 MB".into());
    }
    let picture = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let picture = if picture.width() > MAX_SIDE || picture.height() > MAX_SIDE {
        picture.resize(MAX_SIDE, MAX_SIDE, FilterType::Lanczos3)
    } else {
        picture
    };
    let mut rgba = picture.to_rgba8();
    for pixel in rgba.pixels_mut() {
        pixel.0[3] = 255;
    }
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err("Picture is empty".into());
    }
    Ok(horizon_client::ui_theme::CustomBackground {
        cols: 0,
        rows: 0,
        frames: Vec::new(),
        delays_ms: Vec::new(),
        image: Some(std::sync::Arc::new(horizon_client::hud::BackdropImage {
            id: horizon_client::ui_theme::next_backdrop_id(),
            width,
            height,
            frames: vec![rgba.into_raw()],
            delays_ms: vec![1000],
            serial: 0,
        })),
    })
}

/// A colour between `a` and `b` (`t` 0..1), channel by channel including alpha.
fn mix_color(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let from = ((a >> shift) & 0xFF) as f32;
        let to = ((b >> shift) & 0xFF) as f32;
        (from + (to - from) * t.clamp(0.0, 1.0)).round() as u32
    };
    (channel(24) << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// English or Indonesian text for strings that are built at run time.
/// The colour and label of a change kind.
fn note_tag(kind: crate::release_notes::Kind) -> (u32, String) {
    let (en, id) = kind.label();
    let color = match kind {
        crate::release_notes::Kind::New => color::hex(0x5FD8A8, 255),
        crate::release_notes::Kind::Fast => color::hex(0xF5C26B, 255),
        crate::release_notes::Kind::Fix => color::hex(0xF2A08A, 255),
    };
    (color, loc(en, id))
}

/// Lines of changes: a coloured tag and the text, wrapped, until the room runs out.
fn draw_note_rows(ui: &mut Ui, x: f32, top: f32, w: f32, bottom: f32, rows: &[(Option<crate::release_notes::Kind>, String)]) {
    let tag_w = 78.0;
    let text_x = x + tag_w + 10.0;
    let text_w = (w - tag_w - 10.0).max(40.0);
    let mut y = top;
    ui.set_clip(Some([x, top, w, (bottom - top).max(1.0)]));
    for (kind, text) in rows {
        let lines = wrap_text_lines(ui, Face::Regular, 12.5, text, text_w);
        let row_h = lines.len().max(1) as f32 * 17.0 + 8.0;
        if y + row_h > bottom {
            break;
        }
        if let Some(kind) = kind {
            let (tint, label) = note_tag(*kind);
            ui.rounded(x, y, tag_w, 18.0, 5.0, color::with_alpha(tint, 0.20));
            ui.centered_fit(Face::SemiBold, 11.0, [x, y, tag_w, 18.0], tint, &label);
        }
        for (i, line) in lines.iter().enumerate() {
            ui.text(Face::Regular, 12.5, text_x, y + 1.0 + i as f32 * 17.0, my3_text(), line);
        }
        y += row_h;
    }
    ui.set_clip(None);
}

fn loc(en: &str, id: &str) -> String {
    let text = if horizon_client::ui_theme::i18n::indonesian() {
        id
    } else {
        en
    };
    text.to_owned()
}

/// The LN mark (transparent background) for the top-left corner; `false` if it could not be
/// drawn. `width` dp wide, the height follows the picture.
fn luminyx_mark(ui: &mut Ui, x: f32, y: f32, width: f32) -> bool {
    static MARK: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    let rgba = MARK.get_or_init(|| {
        image::load_from_memory(include_bytes!("../../assets/luminyx_mark.png"))
            .ok()
            .map(|picture| picture.to_rgba8().into_raw())
    });
    rgba.as_ref()
        .is_some_and(|rgba| ui.image("luminyx-mark", 96, 86, rgba, x, y, width, width * 86.0 / 96.0))
}

/// The round Nyxraa logo (a badge on the voice chat mod's icon); `false` when it could not be drawn.
fn nyxraa_badge(ui: &mut Ui, x: f32, y: f32, size: f32) -> bool {
    static BADGE: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    let rgba = BADGE.get_or_init(|| {
        image::load_from_memory(include_bytes!("../../assets/nyxraa_badge.png"))
            .ok()
            .map(|picture| picture.to_rgba8().into_raw())
    });
    rgba.as_ref()
        .is_some_and(|rgba| ui.image("nyxraa-badge", 96, 96, rgba, x, y, size, size))
}

/// Draws the LumiNyx icon; `false` when it could not be drawn.
fn luminyx_logo(ui: &mut Ui, x: f32, y: f32, size: f32) -> bool {
    static LOGO: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    let rgba = LOGO.get_or_init(|| {
        image::load_from_memory(include_bytes!(
            "../../../../packaging/android/res/drawable-nodpi/launcher_icon.png"
        ))
        .ok()
        .map(|picture| {
            picture
                .resize_exact(96, 96, image::imageops::FilterType::Triangle)
                .to_rgba8()
                .into_raw()
        })
    });
    rgba.as_ref()
        .is_some_and(|rgba| ui.image("luminyx-logo", 96, 96, rgba, x, y, size, size))
}

/// Decodes a GIF into at most 48 frames, each shrunk once to at most 512 px on the longer
/// side (never enlarged), for the GPU backdrop texture. The GPU smooths and cover-fits it.
fn decode_custom_gif(
    path: &std::path::Path,
) -> std::result::Result<horizon_client::ui_theme::CustomBackground, String> {
    use image::{AnimationDecoder, imageops};
    const MAX_SIDE: u32 = 512;
    const MAX_FRAMES: usize = 48;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > 40 * 1024 * 1024 {
        return Err("GIF is larger than 40 MB".into());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
        .map_err(|e| e.to_string())?;
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut delays_ms: Vec<u32> = Vec::new();
    let mut target: Option<(u32, u32)> = None;
    for frame in decoder.into_frames().take(MAX_FRAMES) {
        let frame = frame.map_err(|e| e.to_string())?;
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay = (numer / denom.max(1)).clamp(20, 1000);
        let buffer = frame.into_buffer();
        let (sw, sh) = buffer.dimensions();
        if sw == 0 || sh == 0 {
            continue;
        }
        let (tw, th) = *target.get_or_insert_with(|| {
            let scale = (MAX_SIDE as f32 / sw.max(sh) as f32).min(1.0);
            (
                ((sw as f32 * scale).round() as u32).max(1),
                ((sh as f32 * scale).round() as u32).max(1),
            )
        });
        let mut small = if (sw, sh) == (tw, th) {
            buffer
        } else {
            imageops::resize(&buffer, tw, th, imageops::FilterType::Triangle)
        };
        for pixel in small.pixels_mut() {
            pixel.0[3] = 255;
        }
        frames.push(small.into_raw());
        delays_ms.push(delay);
    }
    let (width, height) = target.ok_or_else(|| "GIF has no frames".to_string())?;
    Ok(horizon_client::ui_theme::CustomBackground {
        cols: 0,
        rows: 0,
        frames: Vec::new(),
        delays_ms: Vec::new(),
        image: Some(std::sync::Arc::new(horizon_client::hud::BackdropImage {
            id: horizon_client::ui_theme::next_backdrop_id(),
            width,
            height,
            frames,
            delays_ms,
            serial: 0,
        })),
    })
}
