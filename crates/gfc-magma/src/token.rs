//! Token state on disk (`MAGMA_TOKEN_STATE_PATH`, mode 0600, folder 0700) and the
//! login guard (KTK §3.2: at most one login per hour per credential).
//!
//! The token stays valid for the whole credential period (ADR-0003), so the
//! adapter logs in once and reuses the stored token.

use std::fmt;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::{MIN_LOGIN_INTERVAL_SECS, MagmaError};

/// GFC's own cap on failed logins per hour. The server locks the App ID after
/// 10 failures, even for the correct secret, so we stop far earlier.
pub const MAX_FAILED_LOGINS_PER_HOUR: usize = 3;

const HOUR_SECS: u64 = 3_600;
const DAY_SECS: u64 = 86_400;

/// Persisted login state. The token value is never shown by `Debug`.
#[derive(Default, Serialize, Deserialize)]
pub struct TokenState {
    #[serde(default)]
    pub(crate) token: Option<String>,
    /// `type` from the login response (`Bearer`).
    #[serde(default)]
    pub token_type: Option<String>,
    /// `expired_at` from the login response (`YYYY-MM-DD HH:MM:SS`).
    #[serde(default)]
    pub expired_at: Option<String>,
    /// `days_remaining` from the login response.
    #[serde(default)]
    pub days_remaining: Option<i64>,
    /// Unix time of the last successful login.
    #[serde(default)]
    pub last_login_ok_at: Option<u64>,
    /// Unix times of failed logins (401/403) in the last hour.
    #[serde(default)]
    pub failed_login_at: Vec<u64>,
}

impl Drop for TokenState {
    fn drop(&mut self) {
        if let Some(token) = self.token.as_mut() {
            token.zeroize();
        }
    }
}

impl fmt::Debug for TokenState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenState")
            .field("token", &self.token.as_ref().map(|_| "<disensor>"))
            .field("token_type", &self.token_type)
            .field("expired_at", &self.expired_at)
            .field("days_remaining", &self.days_remaining)
            .field("last_login_ok_at", &self.last_login_ok_at)
            .field("failed_login_at", &self.failed_login_at)
            .finish()
    }
}

impl TokenState {
    /// `true` if a token is stored (it may still be expired).
    pub fn has_token(&self) -> bool {
        self.token.as_deref().is_some_and(|t| !t.is_empty())
    }

    pub(crate) fn token(&self) -> Option<&str> {
        self.token.as_deref().filter(|t| !t.is_empty())
    }

    /// End of validity per the docs: the end of the `expired_at` day, i.e. 00:00 UTC
    /// of the next day. `None` if `expired_at` is missing or unparsable.
    pub fn token_expires_at_unix(&self) -> Option<u64> {
        let date = self.expired_at.as_deref()?.get(..10)?;
        let mut parts = date.split('-');
        let year: i64 = parts.next()?.parse().ok()?;
        let month: u32 = parts.next()?.parse().ok()?;
        let day: u32 = parts.next()?.parse().ok()?;
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let days = days_from_civil(year, month, day) + 1;
        u64::try_from(days).ok().map(|d| d * DAY_SECS)
    }

    /// `true` if a token is stored and not past its documented expiry.
    pub fn token_usable(&self, now: u64) -> bool {
        self.has_token() && self.token_expires_at_unix().is_none_or(|exp| now < exp)
    }

    /// Login guard (KTK §3.2): refuse within an hour of the last successful login,
    /// and after [`MAX_FAILED_LOGINS_PER_HOUR`] failures within the last hour.
    pub fn check_login_allowed(&self, now: u64) -> Result<(), MagmaError> {
        if let Some(last) = self.last_login_ok_at {
            let elapsed = now.saturating_sub(last);
            if elapsed < MIN_LOGIN_INTERVAL_SECS {
                return Err(MagmaError::LoginTooSoon {
                    elapsed_secs: elapsed,
                    min_secs: MIN_LOGIN_INTERVAL_SECS,
                });
            }
        }
        let failed = self
            .failed_login_at
            .iter()
            .filter(|&&t| now.saturating_sub(t) < HOUR_SECS)
            .count();
        if failed >= MAX_FAILED_LOGINS_PER_HOUR {
            return Err(MagmaError::TooManyFailedLogins {
                failed,
                limit: MAX_FAILED_LOGINS_PER_HOUR,
            });
        }
        Ok(())
    }

    pub(crate) fn record_failed_login(&mut self, now: u64) {
        self.failed_login_at
            .retain(|&t| now.saturating_sub(t) < HOUR_SECS);
        self.failed_login_at.push(now);
    }

    pub(crate) fn record_login(
        &mut self,
        now: u64,
        token: String,
        token_type: Option<String>,
        expired_at: Option<String>,
        days_remaining: Option<i64>,
    ) {
        if let Some(old) = self.token.as_mut() {
            old.zeroize();
        }
        self.token = Some(token);
        self.token_type = token_type;
        self.expired_at = expired_at;
        self.days_remaining = days_remaining;
        self.last_login_ok_at = Some(now);
        self.failed_login_at.clear();
    }
}

/// Loads the state; a missing file means "never logged in".
pub fn load(path: &Path) -> Result<TokenState, MagmaError> {
    match fs::read(path) {
        Ok(bytes) => {
            let bytes = Zeroizing::new(bytes);
            ensure_private(path)?;
            serde_json::from_slice(&bytes)
                .map_err(|e| MagmaError::Io(format!("isi berkas state tidak valid: {e}")))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(TokenState::default()),
        Err(e) => Err(MagmaError::Io(format!("gagal membaca ({})", e.kind()))),
    }
}

/// Atomically writes the state: folder 0700, file 0600, write-then-rename.
pub fn save(path: &Path, state: &TokenState) -> Result<(), MagmaError> {
    let json = Zeroizing::new(
        serde_json::to_vec_pretty(state)
            .map_err(|e| MagmaError::Io(format!("gagal menyusun state: {e}")))?,
    );
    write_private_atomic(path, &json)
}

/// Writes raw bytes privately (0600) — used to keep an unparsable 200 login
/// response so the token is not lost.
pub(crate) fn save_raw(path: &Path, bytes: &[u8]) -> Result<(), MagmaError> {
    write_private_atomic(path, bytes)
}

pub(crate) fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<(), MagmaError> {
    let dir = path
        .parent()
        .ok_or_else(|| MagmaError::Io("path state tidak punya folder induk".into()))?;
    create_private_dir(dir)?;
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = Path::new(&tmp_name);
    write_private_file(tmp, bytes)?;
    fs::rename(tmp, path)
        .map_err(|e| MagmaError::Io(format!("gagal mengganti berkas ({})", e.kind())))
}

#[cfg(unix)]
pub(crate) fn create_private_dir(dir: &Path) -> Result<(), MagmaError> {
    use std::os::unix::fs::DirBuilderExt;
    if dir.is_dir() {
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| MagmaError::Io(format!("gagal membuat folder ({})", e.kind())))
}

#[cfg(not(unix))]
pub(crate) fn create_private_dir(dir: &Path) -> Result<(), MagmaError> {
    fs::create_dir_all(dir)
        .map_err(|e| MagmaError::Io(format!("gagal membuat folder ({})", e.kind())))
}

#[cfg(unix)]
fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), MagmaError> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let io = |e: std::io::Error| MagmaError::Io(format!("gagal menulis ({})", e.kind()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(io)?;
    // `mode` only applies on creation; tighten a pre-existing file too.
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(io)?;
    file.write_all(bytes).map_err(io)?;
    file.sync_all().map_err(io)
}

#[cfg(not(unix))]
fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), MagmaError> {
    fs::write(path, bytes).map_err(|e| MagmaError::Io(format!("gagal menulis ({})", e.kind())))
}

#[cfg(unix)]
pub(crate) fn ensure_private(path: &Path) -> Result<(), MagmaError> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path)
        .map_err(|e| MagmaError::Io(format!("gagal membaca izin ({})", e.kind())))?
        .permissions()
        .mode();
    if mode & 0o077 != 0 {
        return Err(MagmaError::Io(format!(
            "izin berkas state terlalu longgar ({:o}); harus 600",
            mode & 0o777
        )));
    }
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn ensure_private(_path: &Path) -> Result<(), MagmaError> {
    Ok(())
}

/// Days since 1970-01-01 for a proleptic Gregorian date (H. Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (i64::from(month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_797_000_000;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("gfc-magma-{tag}-{}-{nanos}", std::process::id()))
    }

    fn with_token(expired_at: &str) -> TokenState {
        let mut s = TokenState::default();
        s.record_login(
            NOW,
            "tok-rahasia".into(),
            Some("Bearer".into()),
            Some(expired_at.into()),
            Some(3),
        );
        s
    }

    #[test]
    fn civil_days_match_known_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 12, 14), 20_801);
    }

    #[test]
    fn token_expires_at_end_of_expired_at_day() {
        let s = with_token("2026-12-13 00:00:00");
        // 2026-12-14 00:00 UTC = 07:00 WIB, matching the organizers' email.
        assert_eq!(s.token_expires_at_unix(), Some(1_797_206_400));
        assert!(s.token_usable(1_797_206_399));
        assert!(!s.token_usable(1_797_206_400));
        assert!(
            with_token("bukan tanggal").token_usable(NOW),
            "unknown expiry: let the server decide"
        );
    }

    #[test]
    fn guard_refuses_second_login_within_an_hour() {
        let s = with_token("2026-12-13 00:00:00");
        assert!(matches!(
            s.check_login_allowed(NOW + 10),
            Err(MagmaError::LoginTooSoon {
                elapsed_secs: 10,
                ..
            })
        ));
        assert!(s.check_login_allowed(NOW + MIN_LOGIN_INTERVAL_SECS).is_ok());
    }

    #[test]
    fn guard_stops_after_failed_logins_and_forgets_old_ones() {
        let mut s = TokenState::default();
        for i in 0..MAX_FAILED_LOGINS_PER_HOUR as u64 {
            assert!(s.check_login_allowed(NOW + i).is_ok());
            s.record_failed_login(NOW + i);
        }
        assert!(matches!(
            s.check_login_allowed(NOW + 100),
            Err(MagmaError::TooManyFailedLogins { .. })
        ));
        assert!(s.check_login_allowed(NOW + HOUR_SECS + 10).is_ok());
    }

    #[test]
    fn debug_never_shows_token() {
        let s = with_token("2026-12-13 00:00:00");
        assert!(!format!("{s:?}").contains("tok-rahasia"));
    }

    #[test]
    fn save_and_load_round_trip_with_private_permissions() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("state/magma_token.json");
        assert!(!load(&path).unwrap().has_token(), "missing file = no token");

        save(&path, &with_token("2026-12-13 00:00:00")).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.token(), Some("tok-rahasia"));
        assert_eq!(loaded.last_login_ok_at, Some(NOW));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            let dir_mode = fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
            assert_eq!(dir_mode, 0o700);

            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(load(&path).is_err(), "world-readable state must be refused");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
