//! Native account panel; authentication is shared with the desktop launcher.
use super::pages::{Action, button};
use crate::account::{self, Account, Accounts, Secrets, SignIn, SignInState};
use horizon_client::ui_theme::{Face, GradientDirection, Icon, Ui, color};

fn login_surface() -> u32 {
    horizon_client::ui_theme::active_theme().surface
}
fn login_surface_high() -> u32 {
    horizon_client::ui_theme::active_theme().surface_bright
}
fn login_border() -> u32 {
    horizon_client::ui_theme::active_theme().border
}
fn login_text() -> u32 {
    horizon_client::ui_theme::active_theme().text_primary
}
fn login_muted() -> u32 {
    horizon_client::ui_theme::active_theme().text_muted
}
fn login_accent() -> u32 {
    horizon_client::ui_theme::active_theme().accent
}
fn login_border_strong() -> u32 {
    horizon_client::ui_theme::active_theme().border_strong
}
fn login_surface_selected() -> u32 {
    horizon_client::ui_theme::active_theme().surface_selected
}
fn login_danger() -> u32 {
    horizon_client::ui_theme::active_theme().danger
}
fn login_diamond() -> u32 {
    color::hex(0x38BDF8, 255)
}

pub(super) struct Login {
    pub choosing: bool,
    pub providers: bool,
    pub offline: bool,
    pub saved_accounts: Vec<Account>,
    pub account_offset: usize,
    pub ely: bool,
    pub username: String,
    pub password: String,
    pub otp: String,
    pub visible: bool,
    pub signed_in: bool,
    pub profile: Option<String>,
    task: Option<SignIn>,
    auto_open_device: bool,
    state: Option<SignInState>,
    message: String,
}
impl Login {
    pub fn new() -> Self {
        let mut login = Self {
            choosing: false,
            providers: false,
            offline: false,
            saved_accounts: vec![],
            account_offset: 0,
            ely: false,
            username: String::new(),
            password: String::new(),
            otp: String::new(),
            visible: false,
            signed_in: false,
            profile: None,
            task: None,
            auto_open_device: false,
            state: None,
            message: String::new(),
        };
        login.refresh_status();
        login
    }
    pub(super) fn refresh_status(&mut self) {
        let accounts = Accounts::load();
        let account = accounts.selected().cloned();
        self.saved_accounts = accounts.accounts;
        self.profile = account.as_ref().map(|a| a.name.clone());
        self.signed_in = account.is_some_and(|a| {
            account::store()
                .get(&a.key())
                .ok()
                .flatten()
                .is_some_and(|s| serde_json::from_str::<Secrets>(&s).is_ok())
        });
    }
    pub(super) fn provider_name(&self) -> &'static str {
        self.profile
            .as_deref()
            .and_then(|name| self.saved_accounts.iter().find(|a| a.name == name))
            .map(|a| match a.provider {
                account::Provider::Ely => "Ely.by",
                account::Provider::Microsoft => "Microsoft",
            })
            .unwrap_or("Microsoft")
    }

    pub fn status(&self, offline_name: &str) -> String {
        match (&self.profile, self.signed_in) {
            (Some(name), true) => {
                if horizon_client::ui_theme::i18n::indonesian() {
                    format!("Sudah masuk sebagai {name} · {}", self.provider_name())
                } else {
                    format!("Already signed in as {name} · {}", self.provider_name())
                }
            }
            (Some(name), false) => format!("Sign-in required for {name}"),
            _ if self.pending() => "Signing in...".into(),
            _ if !offline_name.trim().is_empty() => format!("Offline: {offline_name}"),
            _ => "Offline / Sign in".into(),
        }
    }

    pub fn pending(&self) -> bool {
        self.task.is_some()
    }
    pub fn hide(&mut self) {
        self.password.clear();
        self.otp.clear();
        self.visible = false;
    }
    pub fn close(&mut self) {
        self.password.clear();
        self.otp.clear();
        self.auto_open_device = false;
        if let Some(task) = self.task.take() {
            task.cancel();
        }
        self.state = None;
        self.visible = false;
    }
    pub fn start(&mut self, id: &str) {
        self.start_device(id);
        self.auto_open_device = true;
    }
    pub fn start_device(&mut self, id: &str) {
        self.close();
        self.ely = false;
        self.choosing = false;
        self.visible = true;
        let id = id.trim();
        if !account::legacy_client(id)
            && (id.len() != 36
                || !id.chars().enumerate().all(|(i, c)| {
                    if [8, 13, 18, 23].contains(&i) {
                        c == '-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                }))
        {
            self.message =
                "Register our Microsoft public client application first, then enter its client ID."
                    .into();
            return;
        }
        self.message.clear();
        self.task = Some(SignIn::start_with_client_id(Some(id.into())));
        self.state = Some(SignInState::Starting);
    }
    /// Reports completion so views can switch their provider-scoped selection,
    /// including when the account panel was closed during browser sign-in.
    pub fn poll(&mut self) -> bool {
        let mut completed = false;
        if let Some(task) = &self.task {
            self.state = Some(task.state());
            if let Some(SignInState::Done(result)) = &self.state {
                self.message = match result {
                    Ok(a) => format!("Signed in as {}", a.name),
                    Err(e) => e.clone(),
                };
                self.task = None;
                self.refresh_status();
                completed = true;
            }
        }
        if self.auto_open_device && matches!(self.state, Some(SignInState::Code(_))) {
            self.auto_open_device = false;
            self.open_link();
        }
        completed
    }
    pub fn start_ely(&mut self) {
        if let Some(task) = self.task.take() {
            task.cancel();
        }
        self.message.clear();
        self.task = Some(SignIn::start_ely(
            self.username.clone(),
            std::mem::take(&mut self.password),
            std::mem::take(&mut self.otp),
        ));
        self.state = Some(SignInState::Starting);
    }
    pub fn field(&self, name: &str) -> Option<&str> {
        match name {
            "ely_username" => Some(&self.username),
            "ely_password" => Some(&self.password),
            "ely_otp" => Some(&self.otp),
            _ => None,
        }
    }
    pub fn edit(&mut self, field: Option<&str>, output: &horizon_client::osk::Output) -> bool {
        let value = match field {
            Some("ely_username") => &mut self.username,
            Some("ely_password") => &mut self.password,
            Some("ely_otp") => &mut self.otp,
            _ => return false,
        };
        match output {
            horizon_client::osk::Output::Text(text) if value.len() + text.len() <= 1024 => {
                value.push_str(text);
            }
            horizon_client::osk::Output::Backspace => {
                value.pop();
            }
            _ => {}
        }
        true
    }
    pub fn sign_out(&mut self) {
        self.close();
        self.visible = true;
        let mut accounts = Accounts::load();
        if let Some(a) = accounts.selected().cloned() {
            self.message = match accounts
                .remove_when_idle(account::store(), &a.key())
                .and_then(|_| accounts.save())
            {
                Ok(()) => "Signed out. Offline play is available.".into(),
                Err(e) => e,
            };
        }
        self.refresh_status();
    }
    /// Forgets the saved account at `index` and its stored secrets.
    pub fn remove_saved(&mut self, index: usize) {
        let mut accounts = Accounts::load();
        if let Some(a) = self.saved_accounts.get(index).cloned() {
            self.message = match accounts
                .remove_when_idle(account::store(), &a.key())
                .and_then(|_| accounts.save())
            {
                Ok(()) => "Account removed.".into(),
                Err(e) => e,
            };
        }
        self.refresh_status();
        if self.account_offset >= self.saved_accounts.len() {
            self.account_offset = 0;
        }
    }
    pub fn copy_code(&mut self) {
        if let Some(SignInState::Code(code)) = &self.state {
            self.message = if crate::platform::copy_login_code(&code.user_code) {
                "Code copied. Paste it on the Microsoft page.".into()
            } else {
                "Could not copy the code. Try again.".into()
            };
        }
    }
    pub fn open_link(&mut self) {
        if let Some(SignInState::Code(code)) = &self.state {
            let mut url = url::Url::parse(&code.verification_uri).ok();
            if let Some(uri) = &mut url {
                uri.query_pairs_mut().append_pair("otc", &code.user_code);
            }
            let url = url
                .map(String::from)
                .unwrap_or_else(|| code.verification_uri.clone());
            self.copy_code();
            if let Err(e) = crate::platform::open_login_url(&url) {
                self.message = e;
            }
        }
    }
    pub fn review_app(&mut self) {
        if let Err(e) = crate::platform::open_login_url("https://aka.ms/mce-reviewappid") {
            self.message = e;
        }
    }
    pub fn session(id: &str) -> Result<Option<(Account, Secrets)>, String> {
        account::session::selected_session(id.trim())
    }
    #[allow(clippy::too_many_arguments)]
    fn account_row(
        &self,
        ui: &mut Ui,
        targets: &mut Vec<([f32; 4], Action)>,
        rect: [f32; 4],
        name: &str,
        detail: &str,
        current: bool,
        action: Action,
    ) {
        let [x, y, w, h] = rect;
        let fill = if current {
            login_surface_selected()
        } else {
            login_surface()
        };
        let border_col = if current {
            login_accent()
        } else {
            login_border()
        };
        ui.rounded(x, y, w, h, 12.0, fill);
        ui.stroke_rounded(x, y, w, h, 12.0, 1.5, border_col);
        let avatar = (h - 12.0).clamp(32.0, 40.0);
        ui.avatar_head_2d(x + 10.0, y + (h - avatar) * 0.5, avatar, name);
        let tx = x + avatar + 22.0;
        let fitted = ui.fit_text(Face::SemiBold, 14.0, name, (w - avatar - 60.0).max(60.0));
        ui.text(Face::SemiBold, 14.0, tx, y + 7.0, login_text(), &fitted);
        let detail = if current {
            format!("{detail} · Active")
        } else {
            detail.to_owned()
        };
        let fitted_detail = ui.fit_text(Face::Regular, 12.0, &detail, (w - avatar - 60.0).max(60.0));
        ui.text(
            Face::Regular,
            12.0,
            tx,
            y + h - 22.0,
            if current {
                login_accent()
            } else {
                login_muted()
            },
            &fitted_detail,
        );
        if current {
            ui.icon(
                Icon::Check,
                x + w - 32.0,
                y + (h - 18.0) * 0.5,
                18.0,
                login_accent(),
            );
        }
        targets.push(([x, y, w, h], action));
    }

    /// The left panel shared by every account dialog: the face, the name, a status chip.
    fn profile_panel(
        &self,
        ui: &mut Ui,
        rect: [f32; 4],
        name: &str,
        chip: &str,
        online: bool,
        status: &str,
    ) {
        let [x, y, w, h] = rect;
        ui.rounded(x, y, w, h, 16.0, login_surface());
        ui.stroke_rounded(x, y, w, h, 16.0, 1.5, color::with_alpha(login_accent(), 0.55));
        let halo = (h * 0.36).clamp(70.0, 150.0).min(w - 30.0);
        let hx = x + (w - halo) * 0.5;
        let hy = y + 16.0;
        ui.rounded(hx, hy, halo, halo, halo * 0.5, color::with_alpha(login_accent(), 0.16));
        let avatar = halo * 0.62;
        ui.avatar_head_2d(
            hx + (halo - avatar) * 0.5,
            hy + (halo - avatar) * 0.5,
            avatar,
            name,
        );
        let name_y = hy + halo + 10.0;
        let fitted = ui.fit_text(Face::SemiBold, 17.0, name, w - 24.0);
        ui.centered_fit(
            Face::SemiBold,
            17.0,
            [x + 12.0, name_y, w - 24.0, 24.0],
            login_text(),
            &fitted,
        );
        let tone = if online { login_accent() } else { login_muted() };
        let chip_fit = ui.fit_text(Face::Medium, 11.5, chip, w - 56.0);
        let chip_w = (ui.measure(Face::Medium, 11.5, &chip_fit) + 36.0).min(w - 16.0);
        let chip_x = x + (w - chip_w) * 0.5;
        let chip_y = name_y + 30.0;
        ui.rounded(chip_x, chip_y, chip_w, 24.0, 12.0, color::with_alpha(tone, 0.18));
        ui.rounded(chip_x + 11.0, chip_y + 9.0, 6.0, 6.0, 3.0, tone);
        ui.centered_fit(
            Face::Medium,
            11.5,
            [chip_x + 16.0, chip_y, chip_w - 16.0, 24.0],
            tone,
            &chip_fit,
        );
        let status_fit = ui.fit_text(Face::Regular, 11.5, status, w - 20.0);
        ui.centered_fit(
            Face::Regular,
            11.5,
            [x + 10.0, chip_y + 30.0, w - 20.0, 18.0],
            login_muted(),
            &status_fit,
        );
        if h >= 300.0 {
            ui.centered_fit(
                Face::Medium,
                10.5,
                [x + 8.0, y + h - 28.0, w - 16.0, 16.0],
                login_muted(),
                "LUMINYX LAUNCHER",
            );
        }
    }

    pub fn draw(
        &self,
        ui: &mut Ui,
        targets: &mut Vec<([f32; 4], Action)>,
        offline_name: &str,
        editing: Option<&str>,
        modal_anim: f32,
    ) {
        targets.clear();
        let modal_t = modal_anim.clamp(0.2, 1.0);
        let scale_in = 0.95 + 0.05 * modal_t;
        let w = (ui.w - 24.0).min(860.0) * scale_in;
        let h = (ui.h - 20.0).min(560.0) * scale_in;
        let x = (ui.w - w) * 0.5;
        let mut y = (ui.h - h) * 0.5 + (1.0 - modal_t) * 14.0;
        if editing.is_some()
            && let Some(bottom_px) = crate::native_ime::viewport_bottom()
        {
            let ime_top_dp = bottom_px as f32 / ui.density;
            if ime_top_dp < ui.h - 16.0 {
                y = y.min((ime_top_dp - h - 8.0).max(6.0));
            }
        }
        let theme = horizon_client::ui_theme::active_theme();
        ui.fill(
            0.0,
            0.0,
            ui.w,
            ui.h,
            color::with_alpha(theme.bg_solid, 0.65 * modal_t),
        );
        ui.rounded(
            x + 2.0,
            y + 8.0,
            w,
            h,
            18.0,
            color::hex(0x000000, (110.0 * modal_t) as u8),
        );
        ui.rounded(x, y, w, h, 18.0, theme.bg_solid);
        ui.stroke_rounded(x, y, w, h, 18.0, 2.0, color::with_alpha(login_accent(), 0.8));
        ui.fill_gradient(
            x + 24.0,
            y + 1.0,
            w - 48.0,
            2.0,
            GradientDirection::Horizontal,
            color::hex(0x8B7CFF, 255),
            color::hex(0x2DD4E8, 255),
            None,
            16,
        );

        let wide = w >= 520.0;
        let pad = 14.0;
        let lw = if wide { (w * 0.30).clamp(170.0, 250.0) } else { 0.0 };
        let rx0 = if wide { x + pad + lw + 16.0 } else { x + 20.0 };
        let rend = x + w - 20.0;
        let cw = (rend - rx0).max(160.0);

        let offline_label = if offline_name.trim().is_empty() {
            "Offline player"
        } else {
            offline_name
        };
        let (title, subtitle): (&str, String) = if self.providers {
            ("Accounts", "Choose how you want to play".into())
        } else if self.choosing {
            let line = if let Some(name) = &self.profile {
                if self.signed_in {
                    format!("Signed in as {name} with {}", self.provider_name())
                } else {
                    format!("Sign in required for {name}")
                }
            } else {
                "Choose an account or play offline".into()
            };
            ("Your accounts", line)
        } else if self.ely {
            (
                "Ely.by account",
                "Credentials go only to authserver.ely.by".into(),
            )
        } else if self.offline {
            (
                "Offline profile",
                "A local name for single-player and LAN".into(),
            )
        } else {
            let line = if let Some(name) = &self.profile {
                if self.signed_in {
                    loc_id(
                        format!("Already signed in as {name}"),
                        format!("Sudah masuk sebagai {name}"),
                    )
                } else {
                    format!("Sign in to use {name}")
                }
            } else {
                "Xbox and Minecraft profile".into()
            };
            ("Microsoft account", line)
        };

        // The left profile panel.
        if wide {
            let panel = [x + pad, y + pad, lw, h - 2.0 * pad];
            if self.providers || self.choosing {
                let name = self
                    .profile
                    .clone()
                    .unwrap_or_else(|| offline_label.to_owned());
                let chip = if self.profile.is_some() {
                    self.provider_name().to_owned()
                } else {
                    "Offline".to_owned()
                };
                let ok = self.profile.is_none() || self.signed_in;
                let status = if ok { "Sedang dipakai" } else { "Perlu masuk lagi" };
                self.profile_panel(ui, panel, &name, &chip, ok, status);
            } else if self.ely {
                let name = if self.username.trim().is_empty() {
                    "Akun Ely.by".to_owned()
                } else {
                    self.username.clone()
                };
                let status = if self.pending() {
                    "Sedang masuk..."
                } else {
                    "Belum masuk"
                };
                self.profile_panel(ui, panel, &name, "Ely.by", false, status);
            } else if self.offline {
                self.profile_panel(
                    ui,
                    panel,
                    offline_label,
                    "Offline",
                    true,
                    "Hanya lokal",
                );
            } else {
                let name = self
                    .profile
                    .clone()
                    .unwrap_or_else(|| offline_label.to_owned());
                let chip = if self.signed_in {
                    "Microsoft · Tersambung"
                } else {
                    "Microsoft · Belum tersambung"
                };
                let status = self.status(offline_name);
                self.profile_panel(ui, panel, &name, chip, self.signed_in, &status);
            }
        }

        // Header: back, title, close.
        if !self.providers {
            let back = [rx0, y + 16.0, 40.0, 40.0];
            ui.rounded(back[0], back[1], back[2], back[3], 12.0, login_surface_high());
            ui.stroke_rounded(back[0], back[1], back[2], back[3], 12.0, 1.5, login_border());
            ui.icon(
                Icon::ArrowLeft,
                back[0] + 11.0,
                back[1] + 11.0,
                18.0,
                login_text(),
            );
            targets.push((back, Action::Account));
        }
        let close = [rend - 40.0, y + 16.0, 40.0, 40.0];
        ui.rounded(close[0], close[1], close[2], close[3], 12.0, login_surface_high());
        ui.stroke_rounded(close[0], close[1], close[2], close[3], 12.0, 1.5, login_border());
        ui.icon(
            Icon::Close,
            close[0] + 11.0,
            close[1] + 11.0,
            18.0,
            login_text(),
        );
        targets.push((close, Action::CloseLogin));
        let text_x = if self.providers { rx0 } else { rx0 + 52.0 };
        let title_max_w = (rend - 50.0 - text_x).max(70.0);
        let fitted_title = ui.fit_text(Face::SemiBold, 21.0, title, title_max_w);
        ui.text(Face::SemiBold, 21.0, text_x, y + 14.0, login_text(), &fitted_title);
        let fitted = ui.fit_text(Face::Regular, 12.5, &subtitle, title_max_w);
        ui.text(Face::Regular, 12.5, text_x, y + 41.0, login_muted(), &fitted);
        ui.fill_gradient(
            rx0,
            y + 66.0,
            cw,
            2.0,
            GradientDirection::Horizontal,
            color::with_alpha(color::hex(0x8B7CFF, 255), 0.75),
            color::with_alpha(color::hex(0x2DD4E8, 255), 0.75),
            None,
            16,
        );

        let content_y = y + 80.0;
        let footer_h = 46.0;
        let footer_y = y + h - footer_h - 16.0;
        let content_h = (footer_y - 10.0 - content_y).max(60.0);
        let gap = 8.0;
        let field_h = ((content_h - 58.0) / 3.0 - gap).clamp(46.0, 54.0);

        if self.providers {
            let gap = 10.0;
            let rh = ((content_h - 3.0 * gap) / 4.0).clamp(46.0, 68.0);
            let on_ms = self.profile.is_some() && self.provider_name() == "Microsoft";
            let on_ely = self.profile.is_some() && self.provider_name() == "Ely.by";
            let on_off = self.profile.is_none();
            let emerald = login_accent();
            let diamond = login_diamond();
            let slate = login_muted();
            for (i, (label, note, action, mark, badge_col, active)) in [
                (
                    "Microsoft",
                    "Xbox & Minecraft",
                    Action::MicrosoftAccount,
                    "M",
                    emerald,
                    on_ms,
                ),
                (
                    "Ely.by",
                    "Alternative auth & 2FA",
                    Action::ElySignIn,
                    "E",
                    diamond,
                    on_ely,
                ),
                (
                    "Offline",
                    "Local & LAN play",
                    Action::OfflineAccount,
                    "O",
                    slate,
                    on_off,
                ),
                (
                    "Saved accounts",
                    "Switch profile",
                    Action::SavedAccounts,
                    "S",
                    emerald,
                    false,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let cy = content_y + i as f32 * (rh + gap);
                ui.rounded(rx0, cy, cw, rh, 12.0, login_surface());
                ui.stroke_rounded(
                    rx0,
                    cy,
                    cw,
                    rh,
                    12.0,
                    1.5,
                    if active {
                        login_accent()
                    } else {
                        login_border()
                    },
                );
                let badge = (rh - 20.0).clamp(30.0, 42.0);
                let by = cy + (rh - badge) * 0.5;
                ui.rounded(
                    rx0 + 12.0,
                    by,
                    badge,
                    badge,
                    10.0,
                    color::with_alpha(badge_col, 0.18),
                );
                ui.stroke_rounded(
                    rx0 + 12.0,
                    by,
                    badge,
                    badge,
                    10.0,
                    1.5,
                    color::with_alpha(badge_col, 0.65),
                );
                let mw = ui.measure(Face::SemiBold, 16.0, mark);
                ui.text(
                    Face::SemiBold,
                    16.0,
                    rx0 + 12.0 + (badge - mw) * 0.5,
                    by + (badge - 20.0) * 0.5,
                    badge_col,
                    mark,
                );
                let tx = rx0 + 12.0 + badge + 14.0;
                let text_w = (cw - (tx - rx0) - 44.0).max(60.0);
                let label_fit = ui.fit_text(Face::SemiBold, 15.0, label, text_w);
                ui.text(
                    Face::SemiBold,
                    15.0,
                    tx,
                    cy + rh * 0.5 - 19.0,
                    login_text(),
                    &label_fit,
                );
                let note_fit = ui.fit_text(Face::Regular, 12.0, note, text_w);
                ui.text(
                    Face::Regular,
                    12.0,
                    tx,
                    cy + rh * 0.5 + 2.0,
                    login_muted(),
                    &note_fit,
                );
                if active {
                    let chip_w = 56.0;
                    let chip_x = rx0 + cw - 44.0 - chip_w;
                    ui.rounded(
                        chip_x,
                        cy + (rh - 22.0) * 0.5,
                        chip_w,
                        22.0,
                        11.0,
                        color::with_alpha(login_accent(), 0.2),
                    );
                    ui.centered_fit(
                        Face::Medium,
                        11.0,
                        [chip_x, cy + (rh - 22.0) * 0.5, chip_w, 22.0],
                        login_accent(),
                        "Aktif",
                    );
                }
                ui.icon(
                    Icon::ArrowRight,
                    rx0 + cw - 34.0,
                    cy + (rh - 18.0) * 0.5,
                    18.0,
                    login_muted(),
                );
                targets.push(([rx0, cy, cw, rh], action));
            }
            button(
                ui,
                targets,
                [rx0, footer_y, cw, footer_h],
                "Close",
                Action::CloseLogin,
                false,
            );
            return;
        }

        if self.choosing {
            let row_gap = 8.0;
            let max_rows = ((content_h + row_gap) / (46.0 + row_gap)).floor().clamp(2.0, 4.0) as usize;
            let row_h = ((content_h - (max_rows.saturating_sub(1)) as f32 * row_gap) / max_rows as f32)
                .clamp(46.0, 58.0);
            let offline_current = self.profile.is_none();
            self.account_row(
                ui,
                targets,
                [rx0, content_y, cw, row_h],
                offline_label,
                "Offline profile",
                offline_current,
                Action::SelectOffline,
            );
            for (row, (index, account)) in self
                .saved_accounts
                .iter()
                .enumerate()
                .skip(self.account_offset)
                .take(max_rows.saturating_sub(1))
                .enumerate()
            {
                let detail = if account.provider == account::Provider::Ely {
                    "Ely.by"
                } else {
                    "Microsoft"
                };
                let current = self.profile.as_deref() == Some(account.name.as_str());
                let cy = content_y + (row + 1) as f32 * (row_h + row_gap);
                self.account_row(
                    ui,
                    targets,
                    [rx0, cy, (cw - 48.0).max(80.0), row_h],
                    &account.name,
                    detail,
                    current,
                    Action::SelectAccount(index),
                );
                // Trash button to forget this saved account.
                let trash = [rx0 + cw - 40.0, cy, 40.0, row_h];
                ui.rounded(trash[0], trash[1], trash[2], trash[3], 12.0, login_surface());
                ui.stroke_rounded(
                    trash[0],
                    trash[1],
                    trash[2],
                    trash[3],
                    12.0,
                    1.5,
                    horizon_client::ui_theme::active_theme().danger,
                );
                ui.icon(
                    Icon::Trash,
                    trash[0] + (trash[2] - 18.0) * 0.5,
                    trash[1] + (trash[3] - 18.0) * 0.5,
                    18.0,
                    horizon_client::ui_theme::active_theme().danger,
                );
                targets.push((trash, Action::DeleteAccount(index)));
            }
            let nav = 44.0;
            button(
                ui,
                targets,
                [rx0, footer_y, nav, footer_h],
                "<",
                Action::SavedPage(false),
                false,
            );
            button(
                ui,
                targets,
                [rx0 + nav + 8.0, footer_y, nav, footer_h],
                ">",
                Action::SavedPage(true),
                false,
            );
            let after = rx0 + 2.0 * (nav + 8.0) + 6.0;
            let rest = (rend - after).max(120.0);
            let add_w = (rest - 8.0) * 0.55;
            button(
                ui,
                targets,
                [after, footer_y, add_w, footer_h],
                "Add account",
                Action::AddAccount,
                false,
            );
            button(
                ui,
                targets,
                [after + add_w + 8.0, footer_y, rest - add_w - 8.0, footer_h],
                "Done",
                Action::CloseLogin,
                true,
            );
            return;
        }

        if self.ely {
            for (i, (name, label, value, secret, placeholder)) in [
                (
                    "ely_username",
                    "Username or email",
                    self.username.as_str(),
                    false,
                    "Username or email",
                ),
                (
                    "ely_password",
                    "Password",
                    self.password.as_str(),
                    true,
                    "Password",
                ),
                (
                    "ely_otp",
                    "Two-factor code (optional)",
                    self.otp.as_str(),
                    true,
                    "Optional",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let fy = content_y + i as f32 * (field_h + gap);
                let display = if secret {
                    "*".repeat(value.chars().count().min(40))
                } else {
                    value.to_owned()
                };
                let focused = editing == Some(name);
                ui.text_field(rx0, fy, cw, field_h, label, &display, placeholder, focused);
                targets.push(([rx0, fy, cw, field_h], Action::Field(name)));
            }
            if editing.is_some_and(|field| field.starts_with("ely_")) {
                button(
                    ui,
                    targets,
                    [rx0, footer_y, cw, footer_h],
                    "Done editing",
                    Action::FinishNameEdit,
                    true,
                );
                return;
            }
            let note_y = content_y + 3.0 * (field_h + gap) + 4.0;
            let banner_avail = (footer_y - 10.0 - note_y).max(0.0);
            if !self.message.is_empty() && banner_avail >= 36.0 {
                status_banner(
                    ui,
                    rx0,
                    note_y,
                    cw,
                    banner_avail.min(54.0),
                    &self.message,
                    is_error_message(&self.message),
                );
            } else if self.message.is_empty() && banner_avail >= 24.0 {
                let pill = "authserver.ely.by";
                let pill_w = ui.measure(Face::Medium, 11.5, pill) + 22.0;
                ui.rounded(rx0, note_y, pill_w, 24.0, 12.0, color::with_alpha(login_diamond(), 0.18));
                ui.centered_fit(
                    Face::Medium,
                    11.5,
                    [rx0, note_y, pill_w, 24.0],
                    login_diamond(),
                    pill,
                );
                let hint = ui.fit_text(
                    Face::Regular,
                    12.0,
                    "Leave two-factor code empty unless 2FA is enabled.",
                    (cw - pill_w - 12.0).max(40.0),
                );
                ui.text(
                    Face::Regular,
                    12.0,
                    rx0 + pill_w + 10.0,
                    note_y + 4.0,
                    login_muted(),
                    &hint,
                );
            }
            let back_w = ((cw - 8.0) * 0.34).clamp(96.0, 150.0);
            button(
                ui,
                targets,
                [rx0, footer_y, back_w, footer_h],
                "Back",
                Action::Account,
                false,
            );
            button(
                ui,
                targets,
                [rx0 + 8.0 + back_w, footer_y, cw - 8.0 - back_w, footer_h],
                if self.pending() {
                    "Signing in..."
                } else {
                    "Sign in to Ely.by"
                },
                Action::SubmitEly,
                true,
            );
            return;
        }

        if self.offline {
            let focused = editing == Some("name");
            ui.text_field(
                rx0,
                content_y,
                cw,
                58.0,
                "Player name",
                offline_name,
                "Enter a name",
                focused,
            );
            targets.push(([rx0, content_y, cw, 58.0], Action::Field("name")));
            let used = offline_name.chars().count();
            let count = format!("{used}/16");
            let count_w = ui.measure(Face::Medium, 12.0, &count);
            ui.text(
                Face::Medium,
                12.0,
                rx0 + cw - count_w,
                content_y + 66.0,
                login_muted(),
                &count,
            );
            let bar_y = content_y + 90.0;
            ui.rounded(rx0, bar_y, cw, 6.0, 3.0, color::with_alpha(login_muted(), 0.25));
            let ratio = (used as f32 / 16.0).clamp(0.0, 1.0);
            if ratio > 0.0 {
                ui.rounded(
                    rx0,
                    bar_y,
                    (cw * ratio).max(6.0),
                    6.0,
                    3.0,
                    if used >= 16 { login_danger() } else { login_accent() },
                );
            }
            let pill = "Hanya lokal";
            let pill_w = ui.measure(Face::Medium, 11.5, pill) + 22.0;
            ui.rounded(rx0, bar_y + 18.0, pill_w, 24.0, 12.0, color::with_alpha(login_accent(), 0.18));
            ui.centered_fit(
                Face::Medium,
                11.5,
                [rx0, bar_y + 18.0, pill_w, 24.0],
                login_accent(),
                pill,
            );
            let note = ui.fit_text(
                Face::Regular,
                12.0,
                "This name is local; it is not an online identity.",
                (cw - pill_w - 12.0).max(40.0),
            );
            ui.text(
                Face::Regular,
                12.0,
                rx0 + pill_w + 10.0,
                bar_y + 22.0,
                login_muted(),
                &note,
            );
            if focused {
                button(
                    ui,
                    targets,
                    [rx0, footer_y, cw, footer_h],
                    "Done editing",
                    Action::FinishNameEdit,
                    true,
                );
                return;
            }
            let back_w = ((cw - 8.0) * 0.34).clamp(96.0, 150.0);
            button(
                ui,
                targets,
                [rx0, footer_y, back_w, footer_h],
                "Back",
                Action::Account,
                false,
            );
            button(
                ui,
                targets,
                [rx0 + 8.0 + back_w, footer_y, cw - 8.0 - back_w, footer_h],
                "Use offline account",
                Action::SelectOffline,
                true,
            );
            return;
        }

        // Microsoft
        let card_h = 86.0;
        let card = [rx0, content_y, cw, card_h];
        ui.rounded(card[0], card[1], card[2], card[3], 14.0, login_surface());
        ui.stroke_rounded(
            card[0],
            card[1],
            card[2],
            card[3],
            14.0,
            1.5,
            if self.signed_in {
                login_accent()
            } else {
                login_border_strong()
            },
        );
        let display_name = self.profile.as_deref().unwrap_or(offline_name);
        ui.avatar_head_2d(card[0] + 14.0, card[1] + 15.0, 56.0, display_name);
        let name_x = card[0] + 84.0;
        let fitted = ui.fit_text(Face::SemiBold, 17.0, display_name, card[2] - 100.0);
        ui.text(
            Face::SemiBold,
            17.0,
            name_x,
            card[1] + 13.0,
            login_text(),
            &fitted,
        );
        let status = self.status(offline_name);
        let fitted = ui.fit_text(Face::Regular, 12.5, &status, card[2] - 100.0);
        ui.text(
            Face::Regular,
            12.5,
            name_x,
            card[1] + 39.0,
            if self.signed_in {
                login_accent()
            } else {
                login_muted()
            },
            &fitted,
        );
        ui.text(
            Face::Regular,
            12.0,
            name_x,
            card[1] + 60.0,
            login_muted(),
            if self.signed_in {
                "Microsoft · Connected"
            } else {
                "Microsoft · Not connected"
            },
        );

        let sec_footer_y = footer_y - footer_h - 8.0;
        let mut row_y = content_y + card_h + 12.0;
        if let Some(SignInState::Code(code)) = &self.state {
            let code_h = 84.0;
            ui.rounded(rx0, row_y, cw, code_h, 12.0, login_surface_high());
            ui.stroke_rounded(rx0, row_y, cw, code_h, 12.0, 1.5, login_accent());
            ui.text(
                Face::SemiBold,
                12.0,
                rx0 + 14.0,
                row_y + 11.0,
                login_accent(),
                "SIGN-IN CODE",
            );
            ui.text(
                Face::SemiBold,
                28.0,
                rx0 + 14.0,
                row_y + 32.0,
                login_text(),
                &code.user_code,
            );
            row_y += code_h + 10.0;
            let half = (cw - 12.0) * 0.5;
            if row_y + footer_h <= sec_footer_y - 6.0 {
                button(
                    ui,
                    targets,
                    [rx0, row_y, half, footer_h],
                    "Copy code",
                    Action::CopyLoginCode,
                    false,
                );
                button(
                    ui,
                    targets,
                    [rx0 + 12.0 + half, row_y, half, footer_h],
                    "Open browser",
                    Action::LoginLink,
                    false,
                );
                row_y += footer_h + 8.0;
            }
        } else {
            let text = if self.signed_in {
                "Your account is saved on this device. Sessions renew automatically."
            } else {
                "You sign in inside Microsoft's browser; this app never sees your password."
            };
            row_y = paragraph(ui, rx0, row_y, cw, text, login_muted(), 2) + 8.0;
        }
        let message = if matches!(&self.state, Some(SignInState::Starting)) {
            "Requesting a sign-in code..."
        } else {
            self.message.as_str()
        };
        if !message.is_empty() && row_y + 36.0 <= sec_footer_y - 6.0 {
            let avail_banner = (sec_footer_y - 8.0 - row_y).min(54.0);
            status_banner(
                ui,
                rx0,
                row_y,
                cw,
                avail_banner,
                message,
                is_error_message(message),
            );
            row_y += avail_banner + 8.0;
        }
        if self.message.contains("not approved by Mojang") && row_y + footer_h <= sec_footer_y - 6.0
        {
            button(
                ui,
                targets,
                [rx0, row_y, cw, footer_h],
                "Request Minecraft API approval",
                Action::ReviewApp,
                false,
            );
        }
        let (label, action) = if matches!(&self.state, Some(SignInState::Code(_))) {
            ("Copy code and open browser", Action::LoginLink)
        } else if self.pending() {
            ("Restart browser sign-in", Action::SignIn)
        } else if self.signed_in {
            ("Switch Microsoft account", Action::SignIn)
        } else {
            ("Sign in with browser", Action::SignIn)
        };
        button(
            ui,
            targets,
            [rx0, footer_y, cw, footer_h],
            label,
            action,
            true,
        );
        let half = (cw - 12.0) * 0.5;
        button(
            ui,
            targets,
            [rx0, sec_footer_y, half, footer_h],
            "Device code",
            Action::DeviceSignIn,
            false,
        );
        let second_rect = [rx0 + 12.0 + half, sec_footer_y, half, footer_h];
        if self.pending() {
            button(ui, targets, second_rect, "Cancel", Action::CancelLogin, false);
        } else if self.profile.is_some() {
            danger_button(ui, targets, second_rect, "Sign out", Action::SignOut);
        } else {
            button(ui, targets, second_rect, "Back", Action::Account, false);
        }
    }
}

fn danger_button(
    ui: &mut Ui,
    targets: &mut Vec<([f32; 4], Action)>,
    rect: [f32; 4],
    label: &str,
    action: Action,
) {
    let [x, y, w, h] = rect;
    let tone = login_danger();
    ui.rounded(x, y, w, h, 10.0, color::with_alpha(tone, 0.14));
    ui.stroke_rounded(x, y, w, h, 10.0, 1.5, color::with_alpha(tone, 0.8));
    ui.centered_fit(Face::Medium, 14.0, [x, y, w, h], tone, label);
    targets.push((rect, action));
}

impl Drop for Login {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.cancel();
        }
    }
}

fn is_error_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("error")
        || lower.contains("failed")
        || lower.contains("invalid")
        || lower.contains("could not")
        || lower.contains("cannot")
        || lower.contains("denied")
        || lower.contains("not approved")
        || lower.contains("register our microsoft")
        || lower.contains("expired")
        || lower.contains("timed out")
        || lower.contains("incorrect")
        || lower.contains("wrong")
}

fn status_banner(ui: &mut Ui, x: f32, y: f32, w: f32, h: f32, message: &str, is_error: bool) {
    let tone = if is_error {
        login_danger()
    } else if message.to_ascii_lowercase().contains("two-factor")
        || message.to_ascii_lowercase().contains("2fa")
        || message.to_ascii_lowercase().contains("totp")
    {
        login_diamond()
    } else {
        login_accent()
    };
    ui.rounded(x, y, w, h, 8.0, color::with_alpha(tone, 0.16));
    ui.stroke_rounded(x, y, w, h, 8.0, 2.0, color::with_alpha(tone, 0.85));
    let lines = if h >= 46.0 { 2 } else { 1 };
    let text_y = if lines == 1 {
        y + (h - 14.0) * 0.5
    } else {
        y + 8.0
    };
    paragraph(ui, x + 12.0, text_y, (w - 24.0).max(40.0), message, login_text(), lines);
}

fn paragraph(ui: &mut Ui, x: f32, y: f32, w: f32, text: &str, tone: u32, max_lines: usize) -> f32 {
    let limit = (w / 6.8).max(16.0) as usize;
    let mut line = String::new();
    let mut row = 0usize;
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + word.len() + 1 > limit {
            ui.text(Face::Regular, 12.5, x, y + row as f32 * 18.0, tone, &line);
            row += 1;
            line.clear();
            if row >= max_lines {
                break;
            }
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if row < max_lines && !line.is_empty() {
        ui.text(Face::Regular, 12.5, x, y + row as f32 * 18.0, tone, &line);
        row += 1;
    }
    y + row as f32 * 18.0
}

fn loc_id(en: String, id: String) -> String {
    if horizon_client::ui_theme::i18n::indonesian() {
        id
    } else {
        en
    }
}
