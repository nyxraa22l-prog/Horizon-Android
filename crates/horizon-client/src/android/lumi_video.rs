//! The launcher's video background: the Java side (`LumiVideo`) decodes with the phone's
//! hardware decoder and hands every frame to [`native_frame`], which converts it to RGBA for
//! the launcher's GPU backdrop texture. Nothing here touches the window or the surface.

use jni::{
    JNIEnv,
    objects::{JByteBuffer, JClass, JObject, JString, JValue},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

/// One converted frame, ready for the GPU texture.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static STATE: AtomicI32 = AtomicI32::new(0);
static ERROR: Mutex<String> = Mutex::new(String::new());
static LATEST: Mutex<Option<Frame>> = Mutex::new(None);
static LAST_WATCHED_MS: AtomicU64 = AtomicU64::new(0);
static GUARD: OnceLock<PathBuf> = OnceLock::new();
static GUARD_CHECKED: AtomicBool = AtomicBool::new(false);
static DISABLED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Whether a video was started and has not stopped or failed.
pub fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

/// Set when an earlier start never produced a frame (the app died): video stays off.
pub fn disabled() -> bool {
    DISABLED.load(Ordering::Relaxed)
}

/// `Some(message)` once the Java side reported a failure; cleared by `stop`.
pub fn failure() -> Option<String> {
    (STATE.load(Ordering::Relaxed) == 3)
        .then(|| ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone())
}

/// The newest frame not taken yet.
pub fn take_frame() -> Option<Frame> {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Called every time the launcher draws; tells the decoder someone is watching.
pub fn watched() {
    LAST_WATCHED_MS.store(now_ms(), Ordering::Relaxed);
}

/// Starts playing `path` (looping). A marker file is kept until the first frame arrives: if
/// the previous run died before that, video is switched off instead of crashing again.
pub fn start(path: &Path, cache: &Path) -> bool {
    if disabled() {
        return false;
    }
    let guard = GUARD.get_or_init(|| cache.join("lumi_video_guard")).clone();
    if !GUARD_CHECKED.swap(true, Ordering::Relaxed) && guard.exists() {
        let _ = std::fs::remove_file(&guard);
        DISABLED.store(true, Ordering::Relaxed);
        *ERROR.lock().unwrap_or_else(|e| e.into_inner()) =
            "Video dimatikan karena percobaan sebelumnya berhenti mendadak".into();
        STATE.store(3, Ordering::Relaxed);
        return false;
    }
    let _ = std::fs::write(&guard, b"1");
    let text = path.to_string_lossy().to_string();
    let started = crate::platform::with_context(|env, activity| {
        let path = JObject::from(env.new_string(&text)?);
        env.call_method(
            activity,
            "lumiVideoStart",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&path)],
        )?;
        Ok(())
    })
    .is_some();
    if started {
        STATE.store(1, Ordering::Relaxed);
        RUNNING.store(true, Ordering::Relaxed);
        LAST_WATCHED_MS.store(now_ms(), Ordering::Relaxed);
        *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    } else {
        let _ = std::fs::remove_file(&guard);
    }
    started
}

/// Stops the decoder (for the game, a new background, or after a failure).
pub fn stop() {
    if RUNNING.swap(false, Ordering::Relaxed) || STATE.load(Ordering::Relaxed) != 0 {
        let _ = crate::platform::with_context(|env, activity| {
            env.call_method(activity, "lumiVideoStop", "()V", &[])?;
            Ok(())
        });
    }
    STATE.store(0, Ordering::Relaxed);
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    if let Some(guard) = GUARD.get() {
        let _ = std::fs::remove_file(guard);
    }
}

#[unsafe(export_name = "Java_dev_horizon_android_LumiVideo_nativeState")]
pub extern "system" fn native_state(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    state: i32,
    message: JString<'_>,
) {
    if state == 3 {
        let text: String = env
            .get_string(&message)
            .map(String::from)
            .unwrap_or_else(|_| "Video gagal diputar".to_string());
        *ERROR.lock().unwrap_or_else(|e| e.into_inner()) = text;
        RUNNING.store(false, Ordering::Relaxed);
        if let Some(guard) = GUARD.get() {
            let _ = std::fs::remove_file(guard);
        }
    }
    STATE.store(state, Ordering::Relaxed);
}

/// One decoded frame (planar or semi-planar YUV 4:2:0, BT.709 limited range) to RGBA.
/// A picture wider than 1280 px is sampled every second pixel to keep the texture small.
/// Returns false when the launcher has not drawn recently, so the decoder can slow down.
#[unsafe(export_name = "Java_dev_horizon_android_LumiVideo_nativeFrame")]
pub extern "system" fn native_frame(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    y: JByteBuffer<'_>,
    u: JByteBuffer<'_>,
    v: JByteBuffer<'_>,
    width: i32,
    height: i32,
    y_stride: i32,
    uv_stride: i32,
    uv_pixel: i32,
) -> jni::sys::jboolean {
    if now_ms().saturating_sub(LAST_WATCHED_MS.load(Ordering::Relaxed)) > 1500 {
        return 0;
    }
    let (Ok(y_ptr), Ok(u_ptr), Ok(v_ptr)) = (
        env.get_direct_buffer_address(&y),
        env.get_direct_buffer_address(&u),
        env.get_direct_buffer_address(&v),
    ) else {
        return 1;
    };
    let (Ok(y_len), Ok(u_len), Ok(v_len)) = (
        env.get_direct_buffer_capacity(&y),
        env.get_direct_buffer_capacity(&u),
        env.get_direct_buffer_capacity(&v),
    ) else {
        return 1;
    };
    if y_ptr.is_null() || u_ptr.is_null() || v_ptr.is_null() {
        return 1;
    }
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    let (ys, uvs, uvp) = (
        y_stride.max(0) as usize,
        uv_stride.max(0) as usize,
        uv_pixel.max(1) as usize,
    );
    if w < 2 || h < 2 || w > 4096 || h > 4096 {
        return 1;
    }
    // SAFETY: the pointers and capacities come from the live direct buffers of an `Image`
    // that stays open for the whole call.
    let (y_data, u_data, v_data) = unsafe {
        (
            std::slice::from_raw_parts(y_ptr, y_len),
            std::slice::from_raw_parts(u_ptr, u_len),
            std::slice::from_raw_parts(v_ptr, v_len),
        )
    };
    let step = if w.max(h) > 1280 { 2 } else { 1 };
    let (ow, oh) = (w / step, h / step);
    // Every index used below must exist in its plane.
    let last_y = (oh - 1) * step * ys + (ow - 1) * step;
    let last_uv = ((oh - 1) * step / 2) * uvs + ((ow - 1) * step / 2) * uvp;
    if last_y >= y_data.len() || last_uv >= u_data.len() || last_uv >= v_data.len() {
        return 1;
    }
    let mut rgba = vec![255u8; ow * oh * 4];
    for oy in 0..oh {
        let sy = oy * step;
        let y_row = &y_data[sy * ys..];
        let u_row = &u_data[(sy / 2) * uvs..];
        let v_row = &v_data[(sy / 2) * uvs..];
        let out = &mut rgba[oy * ow * 4..(oy + 1) * ow * 4];
        for (ox, px) in out.chunks_exact_mut(4).enumerate() {
            let sx = ox * step;
            let luma = i32::from(y_row[sx]) - 16;
            let cb = i32::from(u_row[(sx / 2) * uvp]) - 128;
            let cr = i32::from(v_row[(sx / 2) * uvp]) - 128;
            let c = luma.max(0) * 298;
            px[0] = ((c + 459 * cr + 128) >> 8).clamp(0, 255) as u8;
            px[1] = ((c - 55 * cb - 136 * cr + 128) >> 8).clamp(0, 255) as u8;
            px[2] = ((c + 541 * cb + 128) >> 8).clamp(0, 255) as u8;
        }
    }
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Frame {
        width: ow as u32,
        height: oh as u32,
        rgba,
    });
    if let Some(guard) = GUARD.get() {
        let _ = std::fs::remove_file(guard);
    }
    1
}
