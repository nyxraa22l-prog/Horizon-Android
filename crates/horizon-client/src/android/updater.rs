//! In-app GitHub release update detection and installer for Android.
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub const CURRENT_VERSION: &str = "1.1.1";
pub const REPO: &str = "nyxraa22l-prog/LumiNyx-Launcher";
/// Off until LumiNyx Launcher publishes its own releases.
const UPDATE_CHECK_ENABLED: bool = true;
const MAX_HTTP_ATTEMPTS: u32 = 3;
const APK_ZIP_MAGIC: [u8; 4] = [0x50, 0x4B, 0x03, 0x04];

#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub title: String,
    pub changelog: String,
    pub download_url: Option<String>,
    pub asset_name: String,
    pub size_bytes: u64,
    pub expected_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Available(ReleaseInfo),
    Downloading {
        progress: f32,
        downloaded: u64,
        total: u64,
    },
    Downloaded {
        path: PathBuf,
        version: String,
    },
    Error(String),
    Dismissed,
}

static STATUS: Mutex<Option<UpdateStatus>> = Mutex::new(None);
static CHECKING: AtomicBool = AtomicBool::new(false);
static DOWNLOADING: AtomicBool = AtomicBool::new(false);

pub fn get_status() -> UpdateStatus {
    STATUS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or(UpdateStatus::Idle)
}

pub fn set_status(new_status: UpdateStatus) {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(new_status);
}

pub fn dismiss() {
    set_status(UpdateStatus::Dismissed);
}

/// Parses version string into numeric tuple (major, minor, patch, build/prerelease).
pub fn parse_version(raw: &str) -> (u32, u32, u32, u32) {
    let clean = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let mut parts = clean.split(&['.', '-', '+'][..]);
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let build = parts.find_map(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch, build)
}

/// Returns true if `remote` is strictly higher than `current`.
pub fn is_newer_version(remote: &str, current: &str) -> bool {
    parse_version(remote) > parse_version(current)
}

/// Returns true for transient HTTP status codes worth retrying with backoff.
pub fn should_retry_http_status(status: u16) -> bool {
    status == 408 || (500..=599).contains(&status)
}

/// Exponential retry delay in milliseconds for 1-based retry attempts, capped at 6.4s.
pub fn retry_backoff_ms(attempt: u32) -> u64 {
    400u64.saturating_mul(1u64 << attempt.min(4))
}

/// Parses `Retry-After` seconds or GitHub's `X-RateLimit-Reset` Unix timestamp.
pub fn parse_retry_after_secs(
    retry_after: Option<&str>,
    rate_limit_reset: Option<&str>,
    now_unix_secs: u64,
) -> Option<u64> {
    if let Some(secs) = retry_after
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
    {
        return Some(secs);
    }
    rate_limit_reset
        .and_then(|s| s.trim().parse::<u64>().ok())
        .and_then(|reset| reset.checked_sub(now_unix_secs))
        .filter(|&n| n > 0)
}

/// Maps an HTTP status code from GitHub Releases into a user-actionable error.
pub fn classify_github_http_error(status: u16, retry_after: Option<&str>) -> String {
    match status {
        403 | 429 => {
            if let Some(secs) = retry_after.map(str::trim).filter(|s| !s.is_empty()) {
                format!("GitHub API rate limit reached. Try again in {secs}s.")
            } else {
                "GitHub API rate limit reached. Try again in a few minutes.".into()
            }
        }
        404 => "No published release found yet.".into(),
        408 => "GitHub Releases request timed out (HTTP 408).".into(),
        500..=599 => format!("GitHub Releases is temporarily unavailable (HTTP {status})."),
        _ => format!("GitHub Releases returned HTTP {status}."),
    }
}

/// Returns true if `raw` is a valid 64-character hexadecimal SHA-256 digest.
pub fn is_valid_sha256_hex(raw: &str) -> bool {
    raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Extracts an expected lowercase SHA-256 digest from GitHub's asset `digest`
/// field (e.g. `"sha256:<hex>"`) or from the release notes body.
pub fn extract_expected_sha256(
    asset_digest: Option<&str>,
    release_body: &str,
    asset_name: &str,
) -> Option<String> {
    if let Some(raw) = asset_digest {
        let trimmed = raw.trim();
        let hex = trimmed
            .strip_prefix("sha256:")
            .or_else(|| trimmed.strip_prefix("SHA256:"))
            .unwrap_or(trimmed)
            .trim();
        if is_valid_sha256_hex(hex) {
            return Some(hex.to_ascii_lowercase());
        }
    }

    let mut fallback = None;
    for line in release_body.lines() {
        let lower = line.to_ascii_lowercase();
        let has_asset = !asset_name.is_empty() && line.contains(asset_name);
        let has_sha_label = lower.contains("sha256") || lower.contains("sha-256");
        if !has_asset && !has_sha_label {
            continue;
        }
        for token in line.split(|c: char| !c.is_ascii_alphanumeric()) {
            if is_valid_sha256_hex(token) {
                let hex = token.to_ascii_lowercase();
                if has_asset {
                    return Some(hex);
                }
                if fallback.is_none() {
                    fallback = Some(hex);
                }
            }
        }
    }
    fallback
}

/// Verifies a computed SHA-256 hex digest against an optional expected digest.
pub fn verify_sha256_hex(actual_hex: &str, expected_hex: Option<&str>) -> Result<(), String> {
    if let Some(expected) = expected_hex.map(str::trim).filter(|s| !s.is_empty()) {
        if !actual_hex.eq_ignore_ascii_case(expected) {
            return Err("Downloaded APK failed SHA-256 integrity check. Try again.".into());
        }
    }
    Ok(())
}

fn sanitize_asset_filename(raw: &str) -> String {
    let candidate = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "." && *s != "..");
    candidate.unwrap_or("horizon-update.apk").to_owned()
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn extract_retry_after_header(response: &ureq::Response) -> Option<String> {
    parse_retry_after_secs(
        response.header("Retry-After"),
        response.header("X-RateLimit-Reset"),
        now_unix_secs(),
    )
    .map(|secs| secs.to_string())
}

/// Fetches the latest release from the repository with bounded retries and rate-limit handling.
pub fn check_for_update() -> Result<Option<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut last_err = String::new();
    let mut resp_opt = None;
    for attempt in 0..MAX_HTTP_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(retry_backoff_ms(attempt)));
        }
        match ureq::get(&url)
            .set("User-Agent", &format!("LumiNyx-Launcher/{CURRENT_VERSION}"))
            .set("Accept", "application/vnd.github.v3+json")
            .timeout(std::time::Duration::from_secs(12))
            .call()
        {
            Ok(r) => {
                resp_opt = Some(r);
                break;
            }
            Err(ureq::Error::Status(code, response)) => {
                let retry_after = extract_retry_after_header(&response);
                last_err = classify_github_http_error(code, retry_after.as_deref());
                if !should_retry_http_status(code) {
                    return Err(last_err);
                }
            }
            Err(e) => {
                last_err = format!("Could not reach GitHub Releases: {e}");
            }
        }
    }
    let resp = resp_opt.ok_or(last_err)?;

    let val: Value = serde_json::from_reader(resp.into_reader())
        .map_err(|e| format!("Invalid release JSON response: {e}"))?;

    let tag = val["tag_name"].as_str().unwrap_or("").trim().to_owned();
    let name = val["name"].as_str().unwrap_or(&tag).trim().to_owned();
    let changelog = val["body"]
        .as_str()
        .unwrap_or("New release with improvements and fixes.")
        .trim()
        .to_owned();

    let remote_ver = tag.trim_start_matches('v').trim_start_matches('V');
    if !is_newer_version(remote_ver, CURRENT_VERSION) {
        return Ok(None);
    }

    let mut download_url = None;
    let mut asset_name = format!("horizon-{tag}.apk");
    let mut size_bytes = 0u64;
    let mut asset_digest: Option<String> = None;

    if let Some(assets) = val["assets"].as_array() {
        for asset in assets {
            let a_name = asset["name"].as_str().unwrap_or("");
            if a_name.ends_with(".apk") {
                asset_name = a_name.to_owned();
                download_url = asset["browser_download_url"].as_str().map(str::to_owned);
                size_bytes = asset["size"].as_u64().unwrap_or(0);
                asset_digest = asset["digest"].as_str().map(str::to_owned);
                break;
            }
        }
    }

    let expected_sha256 =
        extract_expected_sha256(asset_digest.as_deref(), &changelog, &asset_name);

    Ok(Some(ReleaseInfo {
        version: remote_ver.to_owned(),
        tag_name: tag,
        title: name,
        changelog,
        download_url,
        asset_name,
        size_bytes,
        expected_sha256,
    }))
}

/// Initiates an update check on a background worker thread.
pub fn check_in_background() {
    if !UPDATE_CHECK_ENABLED {
        return;
    }
    if CHECKING.swap(true, Ordering::SeqCst) {
        return;
    }
    set_status(UpdateStatus::Checking);
    if let Err(err) = std::thread::Builder::new()
        .name("UpdateChecker".into())
        .spawn(|| {
            match check_for_update() {
                Ok(Some(info)) => {
                    log::info!("New update available: {}", info.version);
                    set_status(UpdateStatus::Available(info));
                }
                Ok(None) => {
                    log::info!("Horizon is up to date (version {CURRENT_VERSION})");
                    set_status(UpdateStatus::Idle);
                }
                Err(err) => {
                    log::warn!("Update check failed: {err}");
                    set_status(UpdateStatus::Error(err));
                }
            }
            CHECKING.store(false, Ordering::SeqCst);
        })
    {
        CHECKING.store(false, Ordering::SeqCst);
        set_status(UpdateStatus::Error(format!(
            "Failed to start update check: {err}"
        )));
    }
}

fn open_download_with_retries(url: &str) -> Result<ureq::Response, String> {
    let mut last_err = String::new();
    for attempt in 0..MAX_HTTP_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(retry_backoff_ms(attempt)));
        }
        match ureq::get(url)
            .set("User-Agent", &format!("LumiNyx-Launcher/{CURRENT_VERSION}"))
            .timeout(std::time::Duration::from_secs(60))
            .call()
        {
            Ok(resp) => return Ok(resp),
            Err(ureq::Error::Status(code, response)) => {
                let retry_after = extract_retry_after_header(&response);
                last_err = classify_github_http_error(code, retry_after.as_deref());
                if !should_retry_http_status(code) {
                    return Err(last_err);
                }
            }
            Err(e) => {
                last_err = format!("Failed to download update: {e}");
            }
        }
    }
    Err(last_err)
}

/// Downloads the APK atomically on a background thread, verifies SHA-256 and APK magic,
/// and triggers automatic install.
pub fn download_and_install_in_background(info: ReleaseInfo, home: PathBuf) {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(url) = info.download_url.clone() else {
        set_status(UpdateStatus::Error("No APK asset found in release.".into()));
        DOWNLOADING.store(false, Ordering::SeqCst);
        return;
    };

    set_status(UpdateStatus::Downloading {
        progress: 0.0,
        downloaded: 0,
        total: info.size_bytes,
    });

    if let Err(err) = std::thread::Builder::new()
        .name("UpdateDownloader".into())
        .spawn(move || {
            let res = (|| -> Result<PathBuf, String> {
                let updates_dir = home.join("updates");
                std::fs::create_dir_all(&updates_dir).map_err(|e| e.to_string())?;
                let safe_name = sanitize_asset_filename(&info.asset_name);
                let apk_path = updates_dir.join(&safe_name);
                let part_path = updates_dir.join(format!("{safe_name}.part"));

                let resp = open_download_with_retries(&url)?;

                let total_len = resp
                    .header("Content-Length")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(info.size_bytes);

                let stream_res = (|| -> Result<(), String> {
                    let mut reader = resp.into_reader();
                    let mut file = std::fs::File::create(&part_path).map_err(|e| e.to_string())?;
                    let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
                    let mut buffer = [0u8; 65536];
                    let mut header_bytes = [0u8; 4];
                    let mut header_len = 0usize;
                    let mut downloaded = 0u64;

                    loop {
                        use sha2::Digest as _;
                        use std::io::{Read, Write};
                        let n = reader
                            .read(&mut buffer)
                            .map_err(|e| format!("Download error: {e}"))?;
                        if n == 0 {
                            break;
                        }
                        if header_len < APK_ZIP_MAGIC.len() {
                            let take = (APK_ZIP_MAGIC.len() - header_len).min(n);
                            header_bytes[header_len..header_len + take]
                                .copy_from_slice(&buffer[..take]);
                            header_len += take;
                        }
                        hasher.update(&buffer[..n]);
                        file.write_all(&buffer[..n])
                            .map_err(|e| format!("Disk write error: {e}"))?;
                        downloaded += n as u64;

                        let progress = if total_len > 0 {
                            (downloaded as f32 / total_len as f32).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        set_status(UpdateStatus::Downloading {
                            progress,
                            downloaded,
                            total: total_len,
                        });
                    }
                    if downloaded == 0 || header_len < APK_ZIP_MAGIC.len() || header_bytes != APK_ZIP_MAGIC {
                        return Err("Downloaded file is not a valid APK package.".into());
                    }
                    if total_len > 0 && downloaded != total_len {
                        return Err(format!(
                            "Incomplete download ({downloaded} of {total_len} bytes). Try again."
                        ));
                    }
                    let digest = <sha2::Sha256 as sha2::Digest>::finalize(hasher);
                    let actual_hex = format!("{digest:x}");
                    log::info!("Update APK SHA-256: {actual_hex}");
                    verify_sha256_hex(&actual_hex, info.expected_sha256.as_deref())?;
                    file.sync_all().map_err(|e| e.to_string())?;
                    drop(file);
                    std::fs::rename(&part_path, &apk_path).map_err(|e| e.to_string())?;
                    Ok(())
                })();

                if let Err(err) = stream_res {
                    let _ = std::fs::remove_file(&part_path);
                    return Err(err);
                }
                Ok(apk_path)
            })();

            match res {
                Ok(apk_path) => {
                    log::info!("Update downloaded to: {}", apk_path.display());
                    set_status(UpdateStatus::Downloaded {
                        path: apk_path.clone(),
                        version: info.version.clone(),
                    });
                    trigger_install(&apk_path);
                }
                Err(err) => {
                    log::warn!("Download error: {err}");
                    set_status(UpdateStatus::Error(err));
                }
            }
            DOWNLOADING.store(false, Ordering::SeqCst);
        })
    {
        DOWNLOADING.store(false, Ordering::SeqCst);
        set_status(UpdateStatus::Error(format!(
            "Failed to start update download: {err}"
        )));
    }
}

/// Invokes Android package installer through JNI.
pub fn trigger_install(apk_path: &Path) {
    #[cfg(target_os = "android")]
    {
        crate::platform::with_context(|env, activity| {
            let path_str = apk_path.to_string_lossy().into_owned();
            let j_path = env.new_string(&path_str)?;
            let cls = env.get_object_class(activity)?;
            let _ = env.call_static_method(
                &cls,
                "installApk",
                "(Landroid/content/Context;Ljava/lang/String;)V",
                &[
                    jni::objects::JValue::Object(activity),
                    jni::objects::JValue::Object(&j_path.into()),
                ],
            );
            Ok(())
        });
    }
    #[cfg(not(target_os = "android"))]
    {
        log::info!("Triggering APK install on path: {}", apk_path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_parsing_and_comparison() {
        assert_eq!(parse_version("1.0.0"), (1, 0, 0, 0));
        assert_eq!(parse_version("v1.0.1"), (1, 0, 1, 0));
        assert_eq!(parse_version("1.2.3-dev.4"), (1, 2, 3, 4));
        assert_eq!(parse_version("V2.4.6.8"), (2, 4, 6, 8));

        assert!(is_newer_version("1.0.2", "1.0.1"));
        assert!(is_newer_version("1.0.1", "1.0.0"));
        assert!(is_newer_version("v1.1.0", "1.0.0"));
        assert!(is_newer_version("2.0.0", "1.9.9"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(!is_newer_version("0.9.9", "1.0.0"));
    }

    #[test]
    fn github_http_classification_and_retry_policy() {
        assert!(classify_github_http_error(429, Some("60")).contains("60s"));
        assert!(classify_github_http_error(403, None).contains("rate limit"));
        assert!(classify_github_http_error(404, None).contains("No published release"));
        assert!(classify_github_http_error(408, None).contains("408"));
        assert!(classify_github_http_error(503, None).contains("503"));
        assert!(classify_github_http_error(400, None).contains("HTTP 400"));

        assert!(should_retry_http_status(408));
        assert!(should_retry_http_status(500));
        assert!(should_retry_http_status(502));
        assert!(should_retry_http_status(503));
        assert!(should_retry_http_status(504));
        assert!(!should_retry_http_status(200));
        assert!(!should_retry_http_status(400));
        assert!(!should_retry_http_status(401));
        assert!(!should_retry_http_status(403));
        assert!(!should_retry_http_status(404));
        assert!(!should_retry_http_status(429));

        assert_eq!(retry_backoff_ms(1), 800);
        assert_eq!(retry_backoff_ms(2), 1600);
        assert_eq!(retry_backoff_ms(4), 6400);
        assert_eq!(retry_backoff_ms(10), 6400);
    }

    #[test]
    fn retry_after_and_rate_limit_reset_parsing() {
        assert_eq!(parse_retry_after_secs(Some("45"), None, 1_000), Some(45));
        assert_eq!(parse_retry_after_secs(Some("0"), Some("1090"), 1_000), Some(90));
        assert_eq!(parse_retry_after_secs(None, Some("950"), 1_000), None);
        assert_eq!(parse_retry_after_secs(Some("abc"), Some("xyz"), 1_000), None);
    }

    #[test]
    fn sha256_extraction_verification_and_filename_sanitization() {
        let digest = "a".repeat(64);
        let upper = "A".repeat(64);
        assert_eq!(
            extract_expected_sha256(Some(&format!("sha256:{upper}")), "", "horizon.apk"),
            Some(digest.clone())
        );
        let body = format!("Release notes\nSHA-256: {digest}  horizon-v1.0.3.apk\n");
        assert_eq!(
            extract_expected_sha256(None, &body, "horizon-v1.0.3.apk"),
            Some(digest.clone())
        );
        assert_eq!(extract_expected_sha256(Some("sha256:short"), "no hash", "horizon.apk"), None);

        assert!(verify_sha256_hex(&digest, Some(&upper)).is_ok());
        assert!(verify_sha256_hex(&digest, None).is_ok());
        assert!(verify_sha256_hex(&digest, Some(&"b".repeat(64))).is_err());

        assert_eq!(sanitize_asset_filename("../../evil.apk"), "evil.apk");
        assert_eq!(sanitize_asset_filename("horizon-v1.0.3.apk"), "horizon-v1.0.3.apk");
        assert_eq!(sanitize_asset_filename(""), "horizon-update.apk");
    }
}
