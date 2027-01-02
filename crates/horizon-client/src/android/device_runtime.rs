//! Optional native frame-rate requests, gyro and ADPF. No API-30+ load-time symbols.
#[path = "device_gyro.rs"]
mod gyro_sensor;
#[path = "device_math.rs"]
mod math;
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void},
    time::Instant,
};
#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(n: *const c_char, f: c_int) -> *mut c_void;
    fn dlsym(h: *mut c_void, n: *const c_char) -> *mut c_void;
    fn gettid() -> c_int;
}
type SetFrameRateFn = unsafe extern "C" fn(*mut c_void, f32, i8) -> i32;
type GetHintManagerFn = unsafe extern "C" fn() -> *mut c_void;
type CreateHintSessionFn = unsafe extern "C" fn(*mut c_void, *const i32, usize, i64) -> *mut c_void;
type UpdateTargetWorkDurationFn = unsafe extern "C" fn(*mut c_void, i64) -> i32;
type ReportActualWorkDurationFn = unsafe extern "C" fn(*mut c_void, i64) -> i32;
type CloseHintSessionFn = unsafe extern "C" fn(*mut c_void);

struct NativeSymbols {
    set_frame_rate: Option<SetFrameRateFn>,
    get_hint_manager: Option<GetHintManagerFn>,
    create_hint_session: Option<CreateHintSessionFn>,
    update_target_work_duration: Option<UpdateTargetWorkDurationFn>,
    report_actual_work_duration: Option<ReportActualWorkDurationFn>,
    close_hint_session: Option<CloseHintSessionFn>,
}

impl NativeSymbols {
    fn load(lib: *mut c_void) -> Self {
        unsafe fn resolve<F>(lib: *mut c_void, name: &std::ffi::CStr) -> Option<F> {
            if lib.is_null() {
                return None;
            }
            let ptr = unsafe { dlsym(lib, name.as_ptr()) };
            if ptr.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute_copy(&ptr) })
            }
        }
        unsafe {
            Self {
                set_frame_rate: resolve(lib, c"ANativeWindow_setFrameRate"),
                get_hint_manager: resolve(lib, c"APerformanceHint_getManager"),
                create_hint_session: resolve(lib, c"APerformanceHint_createSession"),
                update_target_work_duration: resolve(
                    lib,
                    c"APerformanceHint_updateTargetWorkDuration",
                ),
                report_actual_work_duration: resolve(
                    lib,
                    c"APerformanceHint_reportActualWorkDuration",
                ),
                close_hint_session: resolve(lib, c"APerformanceHint_closeSession"),
            }
        }
    }
}

struct Runtime {
    _lib: *mut c_void,
    symbols: NativeSymbols,
    window: usize,
    hz: u16,
    rate_status: i32,
    gyro: Option<gyro_sensor::Gyroscope>,
    session: *mut c_void,
    hint_failed: bool,
    target: i64,
    adpf_reports: u64,
    adpf_status: i32,
}
impl Default for Runtime {
    fn default() -> Self {
        let lib = unsafe { dlopen(c"libandroid.so".as_ptr(), 2) };
        let symbols = NativeSymbols::load(lib);
        Self {
            _lib: lib,
            symbols,
            window: 0,
            hz: u16::MAX,
            rate_status: -1,
            gyro: None,
            session: std::ptr::null_mut(),
            hint_failed: false,
            target: 0,
            adpf_reports: 0,
            adpf_status: 0,
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.close_hint();
    }
}
thread_local! {static STATE:RefCell<Runtime>=RefCell::new(Runtime::default());}
impl Runtime {
    fn close_hint(&mut self) {
        if !self.session.is_null() {
            if let Some(close) = self.symbols.close_hint_session {
                unsafe { close(self.session) };
            }
            self.session = std::ptr::null_mut();
        }
    }
}
pub struct Frame {
    start: Instant,
    enabled: bool,
}
/// The actual duration is CPU-side frame work including submission waits, not GPU execution time.
pub fn frame(enabled: bool, hz: u16, active: bool) -> Frame {
    STATE.with(|slot| {
        let mut r = slot.borrow_mut();
        crate::APP.with(|app| {
            if let Some(w) = app.borrow().as_ref().and_then(|a| a.native_window()) {
                let ptr = w.ptr().as_ptr() as usize;
                let requested = if active {
                    if hz == 0 { 120 } else { hz }
                } else {
                    0
                };
                if r.window != ptr || r.hz != requested {
                    r.rate_status = match r.symbols.set_frame_rate {
                        Some(f) => unsafe { f(ptr as *mut c_void, f32::from(requested), 0) },
                        None => -38,
                    };
                    if active {
                        crate::platform::apply_high_refresh_rate(hz);
                    }
                    r.window = ptr;
                    r.hz = requested;
                }
            }
        });
        if !enabled || !active {
            r.close_hint();
            r.hint_failed = false;
            return;
        }
        // Use an explicit frame budget; never infer it from a slow frame itself.
        let target = 1_000_000_000i64 / i64::from(if hz == 0 { 60 } else { hz.min(120) });
        unsafe {
            if r.session.is_null() && !r.hint_failed {
                if let (Some(get), Some(create)) =
                    (r.symbols.get_hint_manager, r.symbols.create_hint_session)
                {
                    let manager = get();
                    if !manager.is_null() {
                        r.session = create(manager, &gettid(), 1, target);
                    }
                }
                r.hint_failed = r.session.is_null();
                r.target = target;
            }
            if !r.session.is_null() && r.target != target {
                if let Some(update) = r.symbols.update_target_work_duration {
                    update(r.session, target);
                }
                r.target = target;
            }
        }
    });
    Frame {
        start: Instant::now(),
        enabled: enabled && active,
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        if self.enabled {
            STATE.with(|s| {
                let mut r = s.borrow_mut();
                if !r.session.is_null()
                    && let Some(report) = r.symbols.report_actual_work_duration
                {
                    r.adpf_status = unsafe {
                        report(
                            r.session,
                            self.start.elapsed().as_nanos().min(i64::MAX as u128) as i64,
                        )
                    };
                    r.adpf_reports += 1;
                }
            });
        }
    }
}
/// Gyro uses Android device axes, remapped by current display rotation.
pub fn gyro(enabled: bool, sensitivity: f32, rotation: i32) -> [f32; 2] {
    STATE.with(|slot| {
        let mut r = slot.borrow_mut();
        if enabled && r.gyro.is_none() {
            r.gyro = gyro_sensor::Gyroscope::spawn();
        }
        r.gyro
            .as_mut()
            .map_or([0.; 2], |gyro| gyro.read(enabled, sensitivity, rotation))
    })
}
pub fn diagnostics() -> serde_json::Value {
    STATE.with(|s| {
        let r = s.borrow();
        serde_json::json!({
            "display_hz_requested": r.hz,
            "display_request_result": r.rate_status,
            "adpf_session_active": !r.session.is_null(),
            "adpf_unavailable": r.hint_failed,
            "gyro_available": r.gyro.as_ref().is_some_and(|g| g.available()),
            "gyro_active": r.gyro.as_ref().is_some_and(|g| g.active()),
            "gyro_samples": r.gyro.as_ref().map_or(0, |g| g.samples),
            "adpf_report_count": r.adpf_reports,
            "adpf_report_status": r.adpf_status,
        })
    })
}

/// Release sensor delivery and hint sessions immediately when the window loses focus.
pub fn suspend() {
    let _ = gyro(false, 1.0, 0);
    let _ = frame(false, 0, false);
}

// One atomic snapshot avoids mixing frequency and flags when the client changes
// its preferences. Touch profiles never own these system settings.
static PREFERENCES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn configure(mut settings: crate::device_preferences::Settings) {
    settings.sanitize();
    let bits = u32::from(settings.display_hz)
        | (u32::from(settings.performance_hints) << 16)
        | (u32::from(settings.gpu_profile) << 17);
    PREFERENCES.store(bits, std::sync::atomic::Ordering::Relaxed);
    crate::platform::apply_high_refresh_rate(settings.display_hz);
}
pub fn preferences() -> crate::device_preferences::Settings {
    let bits = PREFERENCES.load(std::sync::atomic::Ordering::Relaxed);
    crate::device_preferences::Settings {
        display_hz: bits as u16,
        performance_hints: bits & (1 << 16) != 0,
        gpu_profile: bits & (1 << 17) != 0,
    }
}
