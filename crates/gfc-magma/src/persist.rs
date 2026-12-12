//! The last MAGMA answers on disk (ADR-0004 §3.7, COMPLIANCE A9): after a
//! restart, and after the credentials expire, the hub still serves the last
//! data, flagged stale by its age.
//!
//! One JSON file per answer under `<root>/<MODE>/`, written atomically with
//! private permissions (0600 in a 0700 folder on Unix), like the token state.
//! Files hold the raw body, so loading re-runs the same parsers and official
//! texts stay byte for byte. Only documented endpoints of the hub's own mode
//! are loaded: LIVE and SIMULASI never share a folder.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::MagmaError;
use crate::attributed::DataMode;
use crate::client::Fetched;
use crate::endpoints::{match_documented, path_of};
use crate::token::{create_private_dir, ensure_private, write_private_atomic};

/// Version tag inside every file.
const FORMAT: &str = "gfc-magma-cache/1";
/// Longest file name written (keys are hex-encoded).
const MAX_FILE_NAME: usize = 200;

/// One answer as stored (owned, for reading).
#[derive(Deserialize)]
struct Record {
    format: String,
    mode: DataMode,
    key: String,
    status: u16,
    content_type: Option<String>,
    fetched_at_unix: u64,
    body: String,
}

/// One answer as stored (borrowed, for writing).
#[derive(Serialize)]
struct RecordRef<'a> {
    format: &'a str,
    mode: DataMode,
    key: &'a str,
    status: u16,
    content_type: Option<&'a str>,
    fetched_at_unix: u64,
    body: &'a str,
}

/// The cache folder of one mode.
#[derive(Debug)]
pub(crate) struct DiskCache {
    dir: PathBuf,
    mode: DataMode,
}

/// What [`DiskCache::load`] found.
#[derive(Debug, Default)]
pub(crate) struct Loaded {
    /// Valid answers, oldest first.
    pub(crate) answers: Vec<Fetched>,
    /// Files that were skipped, each with the reason.
    pub(crate) skipped: Vec<String>,
}

impl DiskCache {
    /// Opens `<root>/<MODE>`, creating it (0700 on Unix) if needed.
    pub(crate) fn open(root: &Path, mode: DataMode) -> Result<Self, MagmaError> {
        let dir = root.join(mode.as_str());
        create_private_dir(&dir)?;
        Ok(Self { dir, mode })
    }

    /// Every valid answer of this mode, oldest first.
    pub(crate) fn load(&self) -> Loaded {
        let mut loaded = Loaded::default();
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) => {
                loaded
                    .skipped
                    .push(format!("folder cache tidak terbaca ({})", e.kind()));
                return loaded;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // Skips e.g. a `.tmp` left by an interrupted write.
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            match self.read(&path, &name) {
                Ok(fetched) => loaded.answers.push(fetched),
                Err(reason) => loaded.skipped.push(format!("{name}: {reason}")),
            }
        }
        loaded.answers.sort_by_key(|a| a.fetched_at_unix);
        loaded
    }

    fn read(&self, path: &Path, name: &str) -> Result<Fetched, String> {
        ensure_private(path).map_err(|e| e.to_string())?;
        let bytes = fs::read(path).map_err(|e| format!("gagal membaca ({})", e.kind()))?;
        let record: Record =
            serde_json::from_slice(&bytes).map_err(|e| format!("isi tidak valid: {e}"))?;
        if record.format != FORMAT {
            return Err(format!("format {} tidak dikenal", record.format));
        }
        if record.mode != self.mode {
            return Err(format!(
                "berisi data {}, bukan {}",
                record.mode.as_str(),
                self.mode.as_str()
            ));
        }
        if file_name(&record.key).as_deref() != Some(name) {
            return Err("nama berkas tidak cocok dengan isinya".into());
        }
        let endpoint = match_documented(path_of(&record.key))
            .ok_or_else(|| "endpoint tidak tercantum di dokumentasi resmi".to_owned())?;
        Ok(Fetched {
            path_and_query: record.key,
            endpoint,
            status: record.status,
            content_type: record.content_type,
            body: record.body.into_bytes(),
            fetched_at_unix: record.fetched_at_unix,
        })
    }

    /// Stores one answer, replacing the previous one for the same key.
    pub(crate) fn save(&self, fetched: &Fetched) -> Result<(), MagmaError> {
        let name = file_name(&fetched.path_and_query).ok_or_else(|| {
            MagmaError::Io("kunci cache terlalu panjang untuk nama berkas".into())
        })?;
        let body = std::str::from_utf8(&fetched.body).map_err(|_| {
            MagmaError::Io("isi respons bukan UTF-8; tidak disimpan ke disk".into())
        })?;
        let record = RecordRef {
            format: FORMAT,
            mode: self.mode,
            key: &fetched.path_and_query,
            status: fetched.status,
            content_type: fetched.content_type.as_deref(),
            fetched_at_unix: fetched.fetched_at_unix,
            body,
        };
        let json = serde_json::to_vec(&record)
            .map_err(|e| MagmaError::Io(format!("gagal menyusun cache: {e}")))?;
        write_private_atomic(&self.dir.join(name), &json)
    }

    /// Forgets one answer.
    pub(crate) fn remove(&self, key: &str) -> Result<(), MagmaError> {
        let Some(name) = file_name(key) else {
            return Ok(());
        };
        match fs::remove_file(self.dir.join(name)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(MagmaError::Io(format!(
                "gagal menghapus cache ({})",
                e.kind()
            ))),
        }
    }
}

/// `<hex(key)>.json`: reversible, collision-free, only `[0-9a-f]` plus the
/// extension; `None` when too long for a file name.
fn file_name(key: &str) -> Option<String> {
    let mut name = String::with_capacity(key.len() * 2 + 5);
    for byte in key.bytes() {
        // Writing to a String cannot fail.
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".json");
    (name.len() <= MAX_FILE_NAME).then_some(name)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::endpoints::{match_documented, path_of};

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("gfc-magma-persist-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        root
    }

    fn answer(key: &str, body: &str, fetched_at_unix: u64) -> Fetched {
        Fetched {
            path_and_query: key.to_owned(),
            endpoint: match_documented(path_of(key)).unwrap(),
            status: 200,
            content_type: Some("application/json".into()),
            body: body.as_bytes().to_vec(),
            fetched_at_unix,
        }
    }

    fn keys(loaded: &Loaded) -> Vec<&str> {
        loaded
            .answers
            .iter()
            .map(|a| a.path_and_query.as_str())
            .collect()
    }

    #[test]
    fn answers_round_trip_byte_for_byte() {
        let root = temp_root("roundtrip");
        let cache = DiskCache::open(&root, DataMode::Live).unwrap();
        let body = "{\"rekomendasi\":\"Radius 3 km —\\n  \\\"kawah\\\" & sekitarnya. \"}";
        let location = "/api/public/geohazard/my-location?latitude=-0.38&longitude=100.45";
        cache
            .save(&answer("/api/v2/volcano/var", body, 100))
            .unwrap();
        cache.save(&answer(location, "{}", 50)).unwrap();

        let loaded = cache.load();
        assert!(loaded.skipped.is_empty(), "{:?}", loaded.skipped);
        assert_eq!(
            keys(&loaded),
            [location, "/api/v2/volcano/var"],
            "oldest first"
        );
        let var = &loaded.answers[1];
        assert_eq!(var.body, body.as_bytes());
        assert_eq!(var.fetched_at_unix, 100);
        assert_eq!(var.status, 200);
        assert_eq!(var.content_type.as_deref(), Some("application/json"));
        assert_eq!(var.endpoint.template, "/api/v2/volcano/var");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn saving_again_replaces_the_answer() {
        let root = temp_root("replace");
        let cache = DiskCache::open(&root, DataMode::Live).unwrap();
        cache
            .save(&answer("/api/v2/volcano/list", "[1]", 1))
            .unwrap();
        cache
            .save(&answer("/api/v2/volcano/list", "[2]", 2))
            .unwrap();
        let loaded = cache.load();
        assert_eq!(loaded.answers.len(), 1);
        assert_eq!(loaded.answers[0].body, b"[2]");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn modes_never_share_answers() {
        let root = temp_root("modes");
        let live = DiskCache::open(&root, DataMode::Live).unwrap();
        live.save(&answer("/api/v2/volcano/list", "[]", 1)).unwrap();
        let sim = DiskCache::open(&root, DataMode::Simulasi).unwrap();
        assert!(sim.load().answers.is_empty());

        // A SIMULASI file copied into the LIVE folder is refused as well.
        sim.save(&answer("/api/v2/press-release", "{}", 1)).unwrap();
        for entry in fs::read_dir(&sim.dir).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), live.dir.join(entry.file_name())).unwrap();
        }
        let loaded = live.load();
        assert_eq!(keys(&loaded), ["/api/v2/volcano/list"]);
        assert_eq!(loaded.skipped.len(), 1, "{:?}", loaded.skipped);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn corrupt_undocumented_or_renamed_files_are_skipped() {
        let root = temp_root("skip");
        let cache = DiskCache::open(&root, DataMode::Live).unwrap();
        cache
            .save(&answer("/api/v2/volcano/list", "[]", 1))
            .unwrap();

        fs::write(cache.dir.join("rusak.json"), b"{bukan json").unwrap();
        let undocumented = serde_json::json!({
            "format": FORMAT, "mode": "LIVE", "key": "/api/v2/admin", "status": 200,
            "content_type": null, "fetched_at_unix": 1, "body": "x"
        });
        fs::write(
            cache.dir.join(file_name("/api/v2/admin").unwrap()),
            undocumented.to_string(),
        )
        .unwrap();
        fs::copy(
            cache.dir.join(file_name("/api/v2/volcano/list").unwrap()),
            cache.dir.join(file_name("/api/v2/volcano/var").unwrap()),
        )
        .unwrap();

        let loaded = cache.load();
        assert_eq!(keys(&loaded), ["/api/v2/volcano/list"]);
        assert_eq!(loaded.skipped.len(), 3, "{:?}", loaded.skipped);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn remove_forgets_an_answer() {
        let root = temp_root("remove");
        let cache = DiskCache::open(&root, DataMode::Simulasi).unwrap();
        cache
            .save(&answer("/api/v2/volcano/list", "[]", 1))
            .unwrap();
        cache.remove("/api/v2/volcano/list").unwrap();
        cache.remove("/api/v2/volcano/list").unwrap();
        assert!(cache.load().answers.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn bodies_that_are_not_utf8_are_not_written() {
        let root = temp_root("utf8");
        let cache = DiskCache::open(&root, DataMode::Live).unwrap();
        let mut bad = answer("/api/v2/volcano/list", "", 1);
        bad.body = vec![0xff, 0xfe];
        assert!(cache.save(&bad).is_err());
        assert!(cache.load().answers.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn file_names_are_hex_and_bounded() {
        assert_eq!(file_name("/a?b=1").as_deref(), Some("2f613f623d31.json"));
        assert!(file_name(&"x".repeat(100)).is_none());
    }

    #[test]
    fn a_file_in_place_of_the_folder_fails_to_open() {
        let root = temp_root("blocked");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("LIVE"), b"bukan folder").unwrap();
        assert!(DiskCache::open(&root, DataMode::Live).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
