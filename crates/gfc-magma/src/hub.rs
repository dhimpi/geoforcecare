//! Background poller (ADR-0004): one task owns the source and polls each
//! endpoint on its own interval. Readers get the latest snapshot through cheap
//! getters; on-demand requests go through a TTL cache, and concurrent requests
//! for the same path share one upstream fetch (single-flight).
//!
//! - Scheduled data ([`MagmaHub::status_date`], [`MagmaHub::var`], …) is
//!   polled at start and then on its interval, and always comes wrapped in
//!   [`Attributed`].
//! - On demand ([`MagmaHub::fetch`], [`MagmaHub::cap_alert`],
//!   [`MagmaHub::ven_detail`]) covers only the ADR-0004 endpoints, cached for
//!   `cache_ttl`, with at most `on_demand_per_hour` upstream fetches per hour.
//! - Events ([`MagmaHub::subscribe`]): status changes, new eruption notices
//!   (CAP alert and VEN detail fetched once each), new special reports, and
//!   stops or pauses. The first poll after start only sets the baseline.
//! - Errors: 401/403 or a missing token stop every `/api/v2` request until a
//!   restart, with no login retry; 429 pauses that scope for `Retry-After`;
//!   other failures retry with exponential backoff. The last good data stays
//!   available and turns stale with age.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use serde::Serialize;
use thiserror::Error;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::Instant;

use crate::attributed::{Attributed, DataMode};
use crate::cap::{self, CapAlert, CapEntryKind, CapFeed, CapFeedEntry};
use crate::changes::{NewItemDetector, StatusChange, StatusTracker};
use crate::client::{Fetched, now_unix};
use crate::config::{expand_path, is_uuid};
use crate::endpoints::{self, Auth, path_of};
use crate::models::{
    self, PressRelease, PressReleasePage, StatusDate, VarEntry, VenDetail, VolcanoListEntry,
};
use crate::persist::DiskCache;
use crate::schedule::{self, DEFAULT_SCHEDULE, JobKind, PollJob};
use crate::source::{LoginPolicy, MagmaSource};
use crate::{MIN_CACHE_TTL_SECS, MIN_LOGIN_INTERVAL_SECS, MagmaError};

/// Hub settings. [`HubConfig::default`] follows ADR-0004.
#[derive(Debug, Clone)]
pub struct HubConfig {
    /// How long an on-demand response is reused (`MAGMA_CACHE_TTL_SECS`, ≥ 3 s).
    pub cache_ttl: Duration,
    /// Age after which data is flagged "mungkin tidak terkini"
    /// (`MAGMA_STALE_AFTER_SECS`). Scheduled data allows at least two polling
    /// intervals, so a 6-hourly list is not flagged after 15 minutes.
    pub stale_after: Duration,
    /// What is polled and how often.
    pub schedule: Vec<PollJob>,
    /// Whether the hub may log in (default: never; reuse the stored token).
    pub login: LoginPolicy,
    /// Longest wait between retries of a failing job.
    pub max_backoff: Duration,
    /// Upstream fetches per hour for on-demand requests (protects the App ID quota).
    pub on_demand_per_hour: usize,
    /// On-demand responses kept in memory.
    pub max_cached: usize,
    /// Events buffered per subscriber; slower subscribers miss the oldest.
    pub event_capacity: usize,
    /// Folder that keeps the last answers across restarts (`MAGMA_CACHE_DIR`,
    /// absolute, outside the repository). `None`: memory only.
    pub cache_dir: Option<PathBuf>,
}

impl Default for HubConfig {
    fn default() -> Self {
        Self {
            cache_ttl: Duration::from_secs(60),
            stale_after: Duration::from_secs(900),
            schedule: DEFAULT_SCHEDULE.to_vec(),
            login: LoginPolicy::ReuseTokenOnly,
            max_backoff: Duration::from_secs(30 * 60),
            on_demand_per_hour: 60,
            max_cached: 256,
            event_capacity: 64,
            cache_dir: None,
        }
    }
}

impl HubConfig {
    /// Defaults, plus `MAGMA_CACHE_TTL_SECS` and `MAGMA_STALE_AFTER_SECS`.
    pub fn from_env() -> Result<Self, MagmaError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// Like [`HubConfig::from_env`] with a custom lookup (for tests).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, MagmaError> {
        let mut cfg = Self::default();
        if let Some(ttl) = env_secs(&get, "MAGMA_CACHE_TTL_SECS")? {
            cfg.cache_ttl = ttl;
        }
        if let Some(stale) = env_secs(&get, "MAGMA_STALE_AFTER_SECS")? {
            cfg.stale_after = stale;
        }
        if let Some(raw) = get("MAGMA_CACHE_DIR")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
        {
            let dir = expand_path(&raw, get("HOME")).map_err(|_| {
                MagmaError::Config(
                    "MAGMA_CACHE_DIR harus path absolut (atau diawali ~/ dengan HOME di-set)"
                        .into(),
                )
            })?;
            cfg.cache_dir = Some(dir);
        }
        cfg.validate()?;
        Ok(cfg)
    }

    /// Checks the competition limits and internal consistency.
    pub fn validate(&self) -> Result<(), MagmaError> {
        if self.cache_ttl < Duration::from_secs(MIN_CACHE_TTL_SECS) {
            return Err(MagmaError::Config(format!(
                "MAGMA_CACHE_TTL_SECS minimal {MIN_CACHE_TTL_SECS} (KTK §3.4)"
            )));
        }
        if self.stale_after < self.cache_ttl {
            return Err(MagmaError::Config(
                "MAGMA_STALE_AFTER_SECS tidak boleh lebih kecil dari MAGMA_CACHE_TTL_SECS".into(),
            ));
        }
        if !(1..=4_096).contains(&self.event_capacity) || self.max_cached == 0 {
            return Err(MagmaError::Config(
                "event_capacity harus 1–4096 dan max_cached minimal 1".into(),
            ));
        }
        if self
            .cache_dir
            .as_ref()
            .is_some_and(|dir| !dir.is_absolute())
        {
            return Err(MagmaError::Config(
                "MAGMA_CACHE_DIR harus path absolut".into(),
            ));
        }
        schedule::validate(&self.schedule)
    }
}

fn env_secs(
    get: &impl Fn(&str) -> Option<String>,
    key: &str,
) -> Result<Option<Duration>, MagmaError> {
    let Some(raw) = get(key) else {
        return Ok(None);
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    raw.parse::<u64>()
        .map(|secs| Some(Duration::from_secs(secs)))
        .map_err(|_| MagmaError::Config(format!("{key} harus bilangan bulat detik")))
}

/// Why an on-demand request failed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HubError {
    /// Not an on-demand endpoint of ADR-0004, or an invalid ID.
    #[error("tidak diizinkan untuk permintaan sesuai kebutuhan (ADR-0004): {0}")]
    NotAllowed(String),
    /// `/api/v2` requests stopped until a restart.
    #[error("permintaan /api/v2 dihentikan sampai restart: {0}")]
    Halted(String),
    /// MAGMA asked to wait (429), or the login guard does.
    #[error("permintaan ditahan; coba lagi dalam {0} s")]
    Paused(u64),
    /// The hourly on-demand budget is used up.
    #[error("batas {0} permintaan sesuai kebutuhan per jam tercapai")]
    BudgetExhausted(usize),
    /// The hub task has stopped.
    #[error("hub MAGMA sudah berhenti")]
    Closed,
    /// The source failed or the answer could not be parsed.
    #[error("{0}")]
    Upstream(String),
}

impl From<MagmaError> for HubError {
    fn from(err: MagmaError) -> Self {
        HubError::Upstream(err.to_string())
    }
}

/// One event, labelled with the hub's mode.
#[derive(Debug, Clone, Serialize)]
pub struct HubEvent {
    /// LIVE or SIMULASI: the same as the hub.
    pub mode: DataMode,
    /// When the hub emitted it (Unix seconds).
    pub at_unix: u64,
    /// What happened.
    pub event: MagmaEvent,
}

/// What the hub noticed.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MagmaEvent {
    /// A volcano's level, level text or effective date changed in `status-date`.
    StatusChanged(StatusChange),
    /// A new eruption notice (VEN) in the CAP feed.
    NewEruptionNotice(EruptionNotice),
    /// A new special report.
    NewSpecialReport(PressRelease),
    /// `/api/v2` requests stopped until a restart (401/403, missing token).
    BearerHalted {
        /// The error that stopped them.
        reason: String,
    },
    /// MAGMA answered 429; requests in `scope` resume after the pause.
    RateLimited {
        /// `"bearer"` (`/api/v2`, quota per App ID) or `"public"`.
        scope: &'static str,
        /// Pause length.
        retry_after_secs: u64,
    },
}

/// A new eruption with both official versions of its texts.
#[derive(Debug, Clone, Serialize)]
pub struct EruptionNotice {
    /// The feed entry.
    pub entry: CapFeedEntry,
    /// Event UUID.
    pub uuid: String,
    /// CAP alert (`sent`, `expires`, polygons), if it could be fetched.
    pub cap: Option<Attributed<Arc<CapAlert>>>,
    /// VEN detail (`tingkat_aktivitas`, `rekomendasi`), if it could be fetched.
    pub ven: Option<Attributed<Arc<VenDetail>>>,
    /// VEN `rekomendasi` equals CAP `instruction` byte for byte; `None` when a
    /// side is missing. Anything but `Some(true)` means: do not seal
    /// automatically, mark "perlu verifikasi" (ADR-0004 §3.4).
    pub recommendation_matches: Option<bool>,
    /// VEN `tingkat_aktivitas` equals CAP `alert_level`; `None` when a side is missing.
    pub level_matches: Option<bool>,
}

/// Hub state for the Audit page and logs (no secrets).
#[derive(Debug, Clone, Serialize)]
pub struct HubHealth {
    /// LIVE or SIMULASI.
    pub mode: DataMode,
    /// Why `/api/v2` requests stopped, if they did.
    pub bearer_halted: Option<String>,
    /// End of a pause of `/api/v2` requests (Unix seconds).
    pub bearer_paused_until_unix: Option<u64>,
    /// End of a pause of public requests (Unix seconds).
    pub public_paused_until_unix: Option<u64>,
    /// On-demand upstream fetches in the last hour.
    pub on_demand_last_hour: usize,
    /// One entry per scheduled job.
    pub jobs: Vec<JobHealth>,
    /// Answers loaded from `cache_dir` at start.
    pub disk_loaded: usize,
    /// Last problem reading or writing `cache_dir`, if any.
    pub disk_error: Option<String>,
}

/// State of one scheduled job.
#[derive(Debug, Clone, Serialize)]
pub struct JobHealth {
    /// What the job polls.
    pub kind: JobKind,
    /// Its path.
    pub path: &'static str,
    /// Its interval.
    pub every_secs: u64,
    /// Last successful poll (Unix seconds).
    pub last_ok_unix: Option<u64>,
    /// Failures since the last success.
    pub consecutive_failures: u32,
    /// Last error message.
    pub last_error: Option<String>,
    /// `false` once the job stopped for good (e.g. `/api/v2` halted).
    pub active: bool,
}

// ---- handle ----------------------------------------------------------------

const HOUR: Duration = Duration::from_secs(3_600);
/// Feed and report IDs remembered for change detection (the feed holds 50).
const SEEN_IDS: usize = 1_024;
/// Pause after a 429 without `Retry-After`: the quota is counted per minute.
const DEFAULT_RETRY_AFTER_SECS: u64 = 60;

/// Handle to the poller. Cheap to clone; the task stops when every handle is
/// dropped or [`MagmaHub::shutdown`] is called.
#[derive(Clone)]
pub struct MagmaHub {
    shared: Arc<Shared>,
    commands: mpsc::Sender<Command>,
    events: broadcast::Sender<HubEvent>,
}

enum Command {
    Fetch {
        path_and_query: String,
        reply: oneshot::Sender<Result<Attributed<Arc<Fetched>>, HubError>>,
    },
    Shutdown,
}

impl MagmaHub {
    /// Starts the poller on the current Tokio runtime. With `cache_dir`, the
    /// answers kept there are served right away; every job is polled at once
    /// unless its answer on disk is younger than its interval.
    pub fn start<S: MagmaSource>(source: S, cfg: HubConfig) -> Result<Self, MagmaError> {
        cfg.validate()?;
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| {
            MagmaError::Config("MagmaHub::start harus dipanggil di dalam runtime Tokio".into())
        })?;
        let mode = source.mode();
        let disk = cfg
            .cache_dir
            .as_deref()
            .map(|root| DiskCache::open(root, mode))
            .transpose()?;
        let shared = Arc::new(Shared {
            mode,
            cache_ttl: cfg.cache_ttl,
            stale_after_secs: cfg.stale_after.as_secs(),
            state: RwLock::new(State::new(mode)),
        });
        let (commands, inbox) = mpsc::channel(64);
        let (events, _) = broadcast::channel(cfg.event_capacity);
        let mut actor = Actor::new(
            source,
            cfg,
            Arc::clone(&shared),
            events.clone(),
            inbox,
            disk,
        );
        actor.restore();
        actor.publish_health();
        runtime.spawn(actor.run());
        Ok(Self {
            shared,
            commands,
            events,
        })
    }

    /// LIVE or SIMULASI, from the source.
    pub fn mode(&self) -> DataMode {
        self.shared.mode
    }

    /// Receives events from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<HubEvent> {
        self.events.subscribe()
    }

    /// Current state of the poller.
    pub fn health(&self) -> HubHealth {
        self.shared.read().health.clone()
    }

    /// Latest `status-date`.
    pub fn status_date(&self) -> Option<Attributed<Arc<StatusDate>>> {
        let mode = self.shared.mode;
        self.shared
            .read()
            .status_date
            .as_ref()
            .map(|s| s.attributed(mode))
    }

    /// Latest VAR per volcano.
    pub fn var(&self) -> Option<Attributed<Arc<Vec<VarEntry>>>> {
        let mode = self.shared.mode;
        self.shared.read().var.as_ref().map(|s| s.attributed(mode))
    }

    /// Latest volcano list.
    pub fn volcano_list(&self) -> Option<Attributed<Arc<Vec<VolcanoListEntry>>>> {
        let mode = self.shared.mode;
        self.shared
            .read()
            .volcano_list
            .as_ref()
            .map(|s| s.attributed(mode))
    }

    /// Latest page of special reports.
    pub fn press_releases(&self) -> Option<Attributed<Arc<PressReleasePage>>> {
        let mode = self.shared.mode;
        self.shared
            .read()
            .press_releases
            .as_ref()
            .map(|s| s.attributed(mode))
    }

    /// Latest CAP feed; `published_at` is the feed's `updated`.
    pub fn cap_feed(&self) -> Option<Attributed<Arc<CapFeed>>> {
        let mode = self.shared.mode;
        self.shared
            .read()
            .cap_feed
            .as_ref()
            .map(|s| s.attributed(mode))
    }

    /// GETs an on-demand endpoint of ADR-0004 through the cache.
    pub async fn fetch(&self, path_and_query: &str) -> Result<Attributed<Arc<Fetched>>, HubError> {
        let path = path_of(path_and_query);
        let allowed = endpoints::match_documented(path).is_some_and(schedule::on_demand_allowed);
        if !allowed {
            return Err(HubError::NotAllowed(path.to_owned()));
        }
        if let Some(hit) = self.shared.fresh(path_and_query) {
            return Ok(hit);
        }
        let (reply, answer) = oneshot::channel();
        let command = Command::Fetch {
            path_and_query: path_and_query.to_owned(),
            reply,
        };
        self.commands
            .send(command)
            .await
            .map_err(|_| HubError::Closed)?;
        answer.await.map_err(|_| HubError::Closed)?
    }

    /// CAP alert of one eruption; `published_at` is CAP `sent`.
    pub async fn cap_alert(&self, uuid: &str) -> Result<Attributed<Arc<CapAlert>>, HubError> {
        if !is_uuid(uuid) {
            return Err(HubError::NotAllowed("UUID kejadian tidak valid".into()));
        }
        alert_from(self.fetch(&cap_path(uuid)).await?)
    }

    /// VEN detail of one eruption (the ID is the CAP UUID); `published_at` is
    /// its `iso_datetime`.
    pub async fn ven_detail(&self, id: &str) -> Result<Attributed<Arc<VenDetail>>, HubError> {
        if !is_uuid(id) {
            return Err(HubError::NotAllowed("UUID kejadian tidak valid".into()));
        }
        ven_from(self.fetch(&ven_path(id)).await?)
    }

    /// Stops the poller. Cached data stays readable through the getters.
    pub async fn shutdown(&self) {
        // An error only means the task has stopped already.
        let _ = self.commands.send(Command::Shutdown).await;
    }
}

fn cap_path(uuid: &str) -> String {
    format!("/api/public/cap/ven/{uuid}")
}

fn ven_path(uuid: &str) -> String {
    format!("/api/v2/volcano/ven/{uuid}")
}

fn alert_from(raw: Attributed<Arc<Fetched>>) -> Result<Attributed<Arc<CapAlert>>, HubError> {
    let alert = cap::parse_alert(&raw.data.body)?;
    let sent = Some(alert.sent.clone());
    Ok(raw.map(|_| Arc::new(alert)).with_published_at(sent))
}

fn ven_from(raw: Attributed<Arc<Fetched>>) -> Result<Attributed<Arc<VenDetail>>, HubError> {
    let ven = models::parse_ven_detail(&raw.data.body)?;
    let published = ven.iso_datetime.clone();
    Ok(raw.map(|_| Arc::new(ven)).with_published_at(published))
}

/// `Some(a == b)` when both sides exist.
fn same(a: Option<&String>, b: Option<&String>) -> Option<bool> {
    Some(a? == b?)
}

// ---- shared state ------------------------------------------------------------

struct Shared {
    mode: DataMode,
    cache_ttl: Duration,
    stale_after_secs: u64,
    state: RwLock<State>,
}

struct State {
    status_date: Option<Snapshot<StatusDate>>,
    var: Option<Snapshot<Vec<VarEntry>>>,
    volcano_list: Option<Snapshot<Vec<VolcanoListEntry>>>,
    press_releases: Option<Snapshot<PressReleasePage>>,
    cap_feed: Option<Snapshot<CapFeed>>,
    cache: HashMap<String, Cached>,
    health: HubHealth,
}

impl State {
    fn new(mode: DataMode) -> Self {
        Self {
            status_date: None,
            var: None,
            volcano_list: None,
            press_releases: None,
            cap_feed: None,
            cache: HashMap::new(),
            health: HubHealth {
                mode,
                bearer_halted: None,
                bearer_paused_until_unix: None,
                public_paused_until_unix: None,
                on_demand_last_hour: 0,
                jobs: Vec::new(),
                disk_loaded: 0,
                disk_error: None,
            },
        }
    }
}

/// The latest parsed answer of one scheduled job.
struct Snapshot<T> {
    data: Arc<T>,
    published_at: Option<String>,
    fetched_at_unix: u64,
    stale_after_secs: u64,
}

impl<T> Snapshot<T> {
    fn new(
        data: Arc<T>,
        published_at: Option<String>,
        fetched_at_unix: u64,
        stale_after_secs: u64,
    ) -> Self {
        Self {
            data,
            published_at,
            fetched_at_unix,
            stale_after_secs,
        }
    }

    fn attributed(&self, mode: DataMode) -> Attributed<Arc<T>> {
        Attributed::new(
            Arc::clone(&self.data),
            mode,
            self.published_at.clone(),
            self.fetched_at_unix,
            now_unix(),
            self.stale_after_secs,
        )
    }
}

/// One on-demand answer.
struct Cached {
    fetched: Arc<Fetched>,
    /// When this process fetched it; `None` for an answer loaded from disk,
    /// which is never fresh and is served only when MAGMA cannot answer.
    at: Option<Instant>,
}

impl Shared {
    fn read(&self) -> RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, State> {
        self.state.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn attributed(&self, fetched: &Arc<Fetched>) -> Attributed<Arc<Fetched>> {
        Attributed::new(
            Arc::clone(fetched),
            self.mode,
            None,
            fetched.fetched_at_unix,
            now_unix(),
            self.stale_after_secs,
        )
    }

    /// The cached answer for `key` if it is younger than the TTL.
    fn fresh(&self, key: &str) -> Option<Attributed<Arc<Fetched>>> {
        let state = self.read();
        let cached = state
            .cache
            .get(key)
            .filter(|c| c.at.is_some_and(|at| at.elapsed() < self.cache_ttl))?;
        Some(self.attributed(&cached.fetched))
    }

    /// The cached answer for `key` whatever its age.
    fn cached(&self, key: &str) -> Option<Attributed<Arc<Fetched>>> {
        let state = self.read();
        state.cache.get(key).map(|c| self.attributed(&c.fetched))
    }

    /// Caches a fresh answer; returns the keys evicted to stay within `max_entries`.
    fn store(&self, key: &str, fetched: Arc<Fetched>, max_entries: usize) -> Vec<String> {
        let mut state = self.write();
        let cached = Cached {
            fetched,
            at: Some(Instant::now()),
        };
        state.cache.insert(key.to_owned(), cached);
        let mut evicted = Vec::new();
        while state.cache.len() > max_entries {
            // Answers from disk go first, then the oldest.
            let oldest = state
                .cache
                .iter()
                .min_by_key(|(_, c)| (c.at, c.fetched.fetched_at_unix))
                .map(|(k, _)| k.clone());
            let Some(oldest) = oldest else {
                break;
            };
            state.cache.remove(&oldest);
            evicted.push(oldest);
        }
        evicted
    }

    /// Caches an answer loaded from disk (never fresh).
    fn restore(&self, fetched: Fetched) {
        let key = fetched.path_and_query.clone();
        let cached = Cached {
            fetched: Arc::new(fetched),
            at: None,
        };
        self.write().cache.insert(key, cached);
    }
}

// ---- poller task ---------------------------------------------------------------

struct Actor<S> {
    source: S,
    cfg: HubConfig,
    shared: Arc<Shared>,
    events: broadcast::Sender<HubEvent>,
    inbox: mpsc::Receiver<Command>,
    jobs: Vec<JobState>,
    halted: Option<String>,
    bearer_paused_until: Option<Instant>,
    public_paused_until: Option<Instant>,
    on_demand_log: VecDeque<Instant>,
    status: StatusTracker,
    feed_ids: NewItemDetector,
    report_ids: NewItemDetector,
    disk: Option<DiskCache>,
    disk_loaded: usize,
    disk_error: Option<String>,
}

/// What change detection needs from a stored snapshot.
enum Stored {
    StatusDate(Arc<StatusDate>),
    PressReleases(Arc<PressReleasePage>),
    CapFeed(Arc<CapFeed>),
    Other,
}

struct JobState {
    job: PollJob,
    auth: Auth,
    /// `None` once the job stopped for good.
    next_at: Option<Instant>,
    failures: u32,
    last_ok_unix: Option<u64>,
    last_error: Option<String>,
}

/// Why a request may not be sent now.
enum Blocked {
    /// `/api/v2` stopped until a restart.
    Halted(String),
    /// Paused until then.
    Until(Instant),
}

/// What an error means for the requests after it.
enum Action {
    /// Stop every `/api/v2` request until a restart.
    HaltBearer,
    /// Pause requests of the same scope.
    Pause { secs: u64, rate_limited: bool },
    /// Only this request failed.
    Retry,
}

impl<S: MagmaSource> Actor<S> {
    fn new(
        source: S,
        cfg: HubConfig,
        shared: Arc<Shared>,
        events: broadcast::Sender<HubEvent>,
        inbox: mpsc::Receiver<Command>,
        disk: Option<DiskCache>,
    ) -> Self {
        let now = Instant::now();
        let jobs = cfg
            .schedule
            .iter()
            .map(|&job| JobState {
                job,
                auth: endpoints::match_documented(job.path()).map_or(Auth::Bearer, |e| e.auth),
                next_at: Some(now),
                failures: 0,
                last_ok_unix: None,
                last_error: None,
            })
            .collect();
        Self {
            source,
            cfg,
            shared,
            events,
            inbox,
            jobs,
            halted: None,
            bearer_paused_until: None,
            public_paused_until: None,
            on_demand_log: VecDeque::new(),
            status: StatusTracker::new(),
            feed_ids: NewItemDetector::new(SEEN_IDS),
            report_ids: NewItemDetector::new(SEEN_IDS),
            disk,
            disk_loaded: 0,
            disk_error: None,
        }
    }

    async fn run(mut self) {
        loop {
            let due = self.jobs.iter().filter_map(|j| j.next_at).min();
            tokio::select! {
                biased;
                () = sleep_until(due) => self.run_due_jobs().await,
                command = self.inbox.recv() => match command {
                    Some(Command::Fetch { path_and_query, reply }) => {
                        let result = self.fetch_cached(&path_and_query, true).await;
                        // The requester may have gone away; nothing to do then.
                        let _ = reply.send(result);
                    }
                    Some(Command::Shutdown) | None => break,
                },
            }
            self.publish_health();
        }
    }

    async fn run_due_jobs(&mut self) {
        let now = Instant::now();
        for i in 0..self.jobs.len() {
            if self.jobs[i].next_at.is_some_and(|t| t <= now) {
                self.poll(i).await;
            }
        }
    }

    async fn poll(&mut self, i: usize) {
        let (job, auth) = (self.jobs[i].job, self.jobs[i].auth);
        if let Err(blocked) = self.ready(auth).await {
            self.jobs[i].next_at = match blocked {
                Blocked::Halted(_) => None,
                Blocked::Until(until) => Some(until),
            };
            return;
        }
        let result = match self.source.fetch(job.path()).await {
            Ok(fetched) => self.ingest(job, &fetched),
            Err(err) => {
                self.apply(auth, fetch_action(&err, auth), &err);
                Err(err)
            }
        };
        match result {
            Ok(eruptions) => {
                self.job_succeeded(i);
                for entry in eruptions {
                    self.announce_eruption(entry).await;
                }
            }
            Err(err) => self.job_failed(i, &err),
        }
    }

    /// Checks halts and pauses, then makes a token available for `/api/v2`.
    async fn ready(&mut self, auth: Auth) -> Result<(), Blocked> {
        if auth == Auth::Bearer
            && let Some(reason) = &self.halted
        {
            return Err(Blocked::Halted(reason.clone()));
        }
        if let Some(until) = self.paused_until(auth) {
            return Err(Blocked::Until(until));
        }
        if auth == Auth::Bearer
            && let Err(err) = self.source.prepare_token(self.cfg.login).await
        {
            self.apply(auth, token_action(&err), &err);
            return Err(match (&self.halted, self.paused_until(auth)) {
                (Some(reason), _) => Blocked::Halted(reason.clone()),
                (None, Some(until)) => Blocked::Until(until),
                (None, None) => Blocked::Until(Instant::now() + HOUR),
            });
        }
        Ok(())
    }

    fn apply(&mut self, auth: Auth, action: Action, err: &MagmaError) {
        match action {
            Action::HaltBearer => self.halt(err),
            Action::Pause { secs, rate_limited } => self.pause(auth, secs, rate_limited),
            Action::Retry => {}
        }
    }

    fn halt(&mut self, err: &MagmaError) {
        if self.halted.is_some() {
            return;
        }
        let reason = err.to_string();
        for job in self.jobs.iter_mut().filter(|j| j.auth == Auth::Bearer) {
            job.next_at = None;
            job.last_error = Some(reason.clone());
        }
        self.halted = Some(reason.clone());
        self.emit(MagmaEvent::BearerHalted { reason });
    }

    fn pause(&mut self, auth: Auth, secs: u64, rate_limited: bool) {
        let until = Instant::now() + Duration::from_secs(secs);
        let slot = match auth {
            Auth::Bearer => &mut self.bearer_paused_until,
            Auth::Public => &mut self.public_paused_until,
        };
        *slot = Some(slot.map_or(until, |t| t.max(until)));
        if rate_limited {
            let scope = match auth {
                Auth::Bearer => "bearer",
                Auth::Public => "public",
            };
            self.emit(MagmaEvent::RateLimited {
                scope,
                retry_after_secs: secs,
            });
        }
    }

    /// End of a running pause for `auth`, if any.
    fn paused_until(&self, auth: Auth) -> Option<Instant> {
        let until = match auth {
            Auth::Bearer => self.bearer_paused_until,
            Auth::Public => self.public_paused_until,
        };
        until.filter(|t| *t > Instant::now())
    }

    fn job_succeeded(&mut self, i: usize) {
        let state = &mut self.jobs[i];
        state.failures = 0;
        state.last_ok_unix = Some(now_unix());
        state.last_error = None;
        state.next_at = Some(Instant::now() + state.job.every);
    }

    fn job_failed(&mut self, i: usize, err: &MagmaError) {
        let halted = self.halted.is_some();
        let max_backoff = self.cfg.max_backoff;
        let state = &mut self.jobs[i];
        state.failures = state.failures.saturating_add(1);
        state.last_error = Some(err.to_string());
        state.next_at = if halted && state.auth == Auth::Bearer {
            None
        } else {
            Some(Instant::now() + retry_delay(state.job.every, state.failures, max_backoff))
        };
    }

    /// Parses a scheduled answer, stores and persists the snapshot, emits change
    /// events and returns the new eruption entries to announce, oldest first.
    fn ingest(&mut self, job: PollJob, fetched: &Fetched) -> Result<Vec<CapFeedEntry>, MagmaError> {
        let stored = self.store_snapshot(job, fetched)?;
        self.persist(fetched);
        let mut eruptions = Vec::new();
        match stored {
            Stored::StatusDate(status) => {
                for change in self.status.observe(&status) {
                    self.emit(MagmaEvent::StatusChanged(change));
                }
            }
            Stored::PressReleases(page) => {
                let new = self
                    .report_ids
                    .observe(page.items.iter().map(|p| p.id.as_str()));
                for item in page.items.iter().rev().filter(|p| new.contains(&p.id)) {
                    self.emit(MagmaEvent::NewSpecialReport(item.clone()));
                }
            }
            Stored::CapFeed(feed) => {
                let new = self
                    .feed_ids
                    .observe(feed.entries.iter().map(|e| e.id.as_str()));
                eruptions = feed
                    .entries
                    .iter()
                    .rev()
                    .filter(|e| matches!(e.kind, CapEntryKind::Ven { .. }) && new.contains(&e.id))
                    .cloned()
                    .collect();
            }
            Stored::Other => {}
        }
        Ok(eruptions)
    }

    /// Parses a scheduled answer and replaces its snapshot.
    fn store_snapshot(&self, job: PollJob, fetched: &Fetched) -> Result<Stored, MagmaError> {
        let at = fetched.fetched_at_unix;
        let stale = self
            .cfg
            .stale_after
            .max(job.every.saturating_mul(2))
            .as_secs();
        let body = fetched.body.as_slice();
        Ok(match job.kind {
            JobKind::StatusDate => {
                let data = Arc::new(StatusDate::parse(body)?);
                let snapshot = Snapshot::new(Arc::clone(&data), None, at, stale);
                self.shared.write().status_date = Some(snapshot);
                Stored::StatusDate(data)
            }
            JobKind::Var => {
                let data = Arc::new(models::parse_var(body)?);
                self.shared.write().var = Some(Snapshot::new(data, None, at, stale));
                Stored::Other
            }
            JobKind::VolcanoList => {
                let data = Arc::new(models::parse_volcano_list(body)?);
                self.shared.write().volcano_list = Some(Snapshot::new(data, None, at, stale));
                Stored::Other
            }
            JobKind::PressRelease => {
                let data = Arc::new(models::parse_press_releases(body)?);
                let snapshot = Snapshot::new(Arc::clone(&data), None, at, stale);
                self.shared.write().press_releases = Some(snapshot);
                Stored::PressReleases(data)
            }
            JobKind::CapFeed => {
                let data = Arc::new(cap::parse_feed(body)?);
                let updated = data.updated.clone();
                let snapshot = Snapshot::new(Arc::clone(&data), updated, at, stale);
                self.shared.write().cap_feed = Some(snapshot);
                Stored::CapFeed(data)
            }
        })
    }

    /// Loads the answers kept on disk. A scheduled answer younger than its
    /// interval postpones that job's first poll; on-demand answers are cached
    /// as not fresh. Nothing from disk feeds change detection: the first live
    /// poll is still the baseline.
    fn restore(&mut self) {
        let Some(disk) = &self.disk else {
            return;
        };
        let loaded = disk.load();
        if let Some(first) = loaded.skipped.first() {
            self.disk_error = Some(format!(
                "{} berkas cache dilewati, mis. {first}",
                loaded.skipped.len()
            ));
        }
        let now = Instant::now();
        let now_unix = now_unix();
        let mut on_demand = Vec::new();
        for fetched in loaded.answers {
            let scheduled = self
                .jobs
                .iter()
                .position(|j| j.job.path() == fetched.path_and_query);
            if let Some(i) = scheduled {
                let job = self.jobs[i].job;
                if self.store_snapshot(job, &fetched).is_err() {
                    continue;
                }
                self.disk_loaded += 1;
                let age = now_unix.saturating_sub(fetched.fetched_at_unix);
                if fetched.fetched_at_unix <= now_unix && age < job.every.as_secs() {
                    self.jobs[i].next_at = Some(now + job.every - Duration::from_secs(age));
                }
            } else if endpoints::match_documented(path_of(&fetched.path_and_query))
                .is_some_and(schedule::on_demand_allowed)
            {
                on_demand.push(fetched);
            }
        }
        // Newest first, up to the cache size; older files are removed.
        on_demand.sort_by_key(|f| std::cmp::Reverse(f.fetched_at_unix));
        for (n, fetched) in on_demand.into_iter().enumerate() {
            if n < self.cfg.max_cached {
                self.shared.restore(fetched);
                self.disk_loaded += 1;
            } else {
                self.unpersist(&fetched.path_and_query);
            }
        }
    }

    /// Writes an answer to the disk cache, if there is one.
    fn persist(&mut self, fetched: &Fetched) {
        if let Some(disk) = &self.disk
            && let Err(err) = disk.save(fetched)
        {
            self.disk_error = Some(err.to_string());
        }
    }

    /// Removes an answer from the disk cache, if there is one.
    fn unpersist(&mut self, key: &str) {
        if let Some(disk) = &self.disk
            && let Err(err) = disk.remove(key)
        {
            self.disk_error = Some(err.to_string());
        }
    }

    /// Fetches both official versions of a new eruption once, then announces it.
    async fn announce_eruption(&mut self, entry: CapFeedEntry) {
        let CapEntryKind::Ven { uuid } = &entry.kind else {
            return;
        };
        let uuid = uuid.clone();
        let cap = self
            .fetch_cached(&cap_path(&uuid), false)
            .await
            .ok()
            .and_then(|raw| alert_from(raw).ok());
        let ven = self
            .fetch_cached(&ven_path(&uuid), false)
            .await
            .ok()
            .and_then(|raw| ven_from(raw).ok());
        let recommendation_matches = same(
            cap.as_ref().and_then(|c| c.data.instruction.as_ref()),
            ven.as_ref().and_then(|v| v.data.recommendation.as_ref()),
        );
        let level_matches = same(
            cap.as_ref().and_then(|c| c.data.alert_level.as_ref()),
            ven.as_ref().and_then(|v| v.data.activity_level.as_ref()),
        );
        self.emit(MagmaEvent::NewEruptionNotice(EruptionNotice {
            entry,
            uuid,
            cap,
            ven,
            recommendation_matches,
            level_matches,
        }));
    }

    /// One GET through the cache. `budgeted` requests count against the hourly
    /// on-demand budget; the hub's own follow-up of a new eruption does not.
    async fn fetch_cached(
        &mut self,
        key: &str,
        budgeted: bool,
    ) -> Result<Attributed<Arc<Fetched>>, HubError> {
        if let Some(hit) = self.shared.fresh(key) {
            return Ok(hit);
        }
        let auth = endpoints::match_documented(path_of(key))
            .map(|e| e.auth)
            .ok_or_else(|| HubError::NotAllowed(path_of(key).to_owned()))?;
        if let Err(blocked) = self.ready(auth).await {
            let err = match blocked {
                Blocked::Halted(reason) => HubError::Halted(reason),
                Blocked::Until(until) => HubError::Paused(
                    until
                        .saturating_duration_since(Instant::now())
                        .as_secs()
                        .max(1),
                ),
            };
            return self.cached_or(key, err);
        }
        if budgeted && !self.take_budget() {
            let err = HubError::BudgetExhausted(self.cfg.on_demand_per_hour);
            return self.cached_or(key, err);
        }
        match self.source.fetch(key).await {
            Ok(fetched) => {
                let fetched = Arc::new(fetched);
                let evicted = self
                    .shared
                    .store(key, Arc::clone(&fetched), self.cfg.max_cached);
                for old in &evicted {
                    self.unpersist(old);
                }
                self.persist(&fetched);
                Ok(self.shared.attributed(&fetched))
            }
            Err(err) => {
                self.apply(auth, fetch_action(&err, auth), &err);
                self.cached_or(key, err.into())
            }
        }
    }

    /// Stale-if-error: the last cached copy (flagged stale by its age), else `err`.
    fn cached_or(&self, key: &str, err: HubError) -> Result<Attributed<Arc<Fetched>>, HubError> {
        self.shared.cached(key).ok_or(err)
    }

    /// Records one on-demand fetch if the hourly budget allows it.
    fn take_budget(&mut self) -> bool {
        let now = Instant::now();
        while self
            .on_demand_log
            .front()
            .is_some_and(|t| now.duration_since(*t) >= HOUR)
        {
            self.on_demand_log.pop_front();
        }
        if self.on_demand_log.len() >= self.cfg.on_demand_per_hour {
            return false;
        }
        self.on_demand_log.push_back(now);
        true
    }

    fn emit(&self, event: MagmaEvent) {
        // Without subscribers the event is dropped; the getters still hold the data.
        let _ = self.events.send(HubEvent {
            mode: self.shared.mode,
            at_unix: now_unix(),
            event,
        });
    }

    fn publish_health(&self) {
        let now = Instant::now();
        let unix_at =
            |t: Instant| now_unix().saturating_add(t.saturating_duration_since(now).as_secs());
        let health = HubHealth {
            mode: self.shared.mode,
            bearer_halted: self.halted.clone(),
            bearer_paused_until_unix: self.paused_until(Auth::Bearer).map(unix_at),
            public_paused_until_unix: self.paused_until(Auth::Public).map(unix_at),
            on_demand_last_hour: self
                .on_demand_log
                .iter()
                .filter(|t| now.duration_since(**t) < HOUR)
                .count(),
            jobs: self
                .jobs
                .iter()
                .map(|j| JobHealth {
                    kind: j.job.kind,
                    path: j.job.path(),
                    every_secs: j.job.every.as_secs(),
                    last_ok_unix: j.last_ok_unix,
                    consecutive_failures: j.failures,
                    last_error: j.last_error.clone(),
                    active: j.next_at.is_some(),
                })
                .collect(),
            disk_loaded: self.disk_loaded,
            disk_error: self.disk_error.clone(),
        };
        self.shared.write().health = health;
    }
}

async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// What a failed GET means for the following requests (SECURITY.md §5.1):
/// 401/403 or a missing token on `/api/v2` stop it; 429 pauses the scope.
fn fetch_action(err: &MagmaError, auth: Auth) -> Action {
    match err {
        MagmaError::Http {
            status: 401 | 403, ..
        }
        | MagmaError::NoToken
            if auth == Auth::Bearer =>
        {
            Action::HaltBearer
        }
        MagmaError::Http {
            status: 429,
            retry_after_secs,
            ..
        } => Action::Pause {
            secs: retry_after(*retry_after_secs),
            rate_limited: true,
        },
        _ => Action::Retry,
    }
}

/// What a failed token preparation means. Rejected credentials or a missing
/// token stop `/api/v2`; any other login failure waits an hour, so a login is
/// never retried within the hourly limit.
fn token_action(err: &MagmaError) -> Action {
    match err {
        MagmaError::Http {
            status: 429,
            retry_after_secs,
            ..
        } => Action::Pause {
            secs: retry_after(*retry_after_secs),
            rate_limited: true,
        },
        MagmaError::Http {
            status: 401 | 403, ..
        } => Action::HaltBearer,
        MagmaError::LoginTooSoon {
            elapsed_secs,
            min_secs,
        } => Action::Pause {
            secs: min_secs
                .saturating_sub(*elapsed_secs)
                .max(MIN_CACHE_TTL_SECS),
            rate_limited: false,
        },
        MagmaError::Transport(_) | MagmaError::Http { .. } | MagmaError::Parse(_) => {
            Action::Pause {
                secs: MIN_LOGIN_INTERVAL_SECS,
                rate_limited: false,
            }
        }
        _ => Action::HaltBearer,
    }
}

fn retry_after(header_secs: Option<u64>) -> u64 {
    header_secs
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
        .clamp(MIN_CACHE_TTL_SECS, 24 * 3_600)
}

/// Delay before retrying a failed job: the interval (capped at 60 s) doubled
/// per consecutive failure, at most `max_backoff`.
fn retry_delay(every: Duration, failures: u32, max_backoff: Duration) -> Duration {
    let base = every.min(Duration::from_secs(60));
    let factor = 1_u32.checked_shl(failures.min(16)).unwrap_or(u32::MAX);
    base.saturating_mul(factor).min(max_backoff.max(base))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::config::MagmaConfig;
    use crate::source::FixtureSource;
    use crate::testdata::{self, UUID_A, UUID_B, UUID_C};
    use crate::{DISCLAIMER, MagmaClient, SIMULATION_SOURCE, STALE_LABEL};

    const FEED: &str = "/api/public/cap/feed";
    const STATUS: &str = "/api/v2/volcano/list/status-date";
    const PRESS: &str = "/api/v2/press-release";
    const VAR: &str = "/api/v2/volcano/var";
    const LIST: &str = "/api/v2/volcano/list";
    const JSON: &str = "application/json";
    const ATOM: &str = "application/atom+xml";
    const XML: &str = "application/xml";

    fn ven_id(uuid: &str) -> String {
        format!("urn:magma:ven:{uuid}")
    }

    /// A fixture answering every scheduled endpoint.
    fn fixture() -> FixtureSource {
        let f = FixtureSource::new();
        f.set_body(FEED, ATOM, testdata::cap_feed(&[&ven_id(UUID_A)]));
        f.set_body(
            STATUS,
            JSON,
            testdata::status_date(&[
                ("Gunung Uji A", 2, "2026-01-01"),
                ("Gunung Uji B", 1, "2026-01-01"),
            ]),
        );
        f.set_body(
            PRESS,
            JSON,
            testdata::press_releases(&[("p1", "Laporan Uji 1", Some("AAA"))]),
        );
        f.set_body(
            VAR,
            JSON,
            testdata::var(&[("AAA", "Gunung Uji A", 2, "Radius 2 km.")]),
        );
        f.set_body(
            LIST,
            JSON,
            testdata::volcano_list(&[("AAA", "Gunung Uji A", 2)]),
        );
        f
    }

    fn start(f: &FixtureSource) -> MagmaHub {
        start_with(f, HubConfig::default())
    }

    fn start_with(f: &FixtureSource, cfg: HubConfig) -> MagmaHub {
        MagmaHub::start(f.clone(), cfg).unwrap()
    }

    /// Lets the hub run everything due now (time is paused in these tests).
    async fn settle() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }

    async fn advance(secs: u64) {
        tokio::time::sleep(Duration::from_secs(secs)).await;
    }

    fn drain(rx: &mut broadcast::Receiver<HubEvent>) -> Vec<HubEvent> {
        let mut out = Vec::new();
        while let Ok(event) = rx.try_recv() {
            out.push(event);
        }
        out
    }

    fn kinds(events: &[HubEvent]) -> Vec<&MagmaEvent> {
        events.iter().map(|e| &e.event).collect()
    }

    fn job(hub: &MagmaHub, kind: JobKind) -> JobHealth {
        hub.health()
            .jobs
            .into_iter()
            .find(|j| j.kind == kind)
            .unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn polls_every_endpoint_at_start_then_on_its_interval() {
        let f = fixture();
        let _hub = start(&f);
        settle().await;
        for path in [FEED, STATUS, PRESS, VAR, LIST] {
            assert_eq!(f.calls(path), 1, "{path}");
        }
        advance(61).await;
        assert_eq!(
            (f.calls(FEED), f.calls(STATUS), f.calls(PRESS), f.calls(VAR)),
            (2, 2, 1, 1)
        );
        advance(600).await; // t ≈ 661 s
        assert_eq!(
            (f.calls(STATUS), f.calls(PRESS), f.calls(VAR), f.calls(LIST)),
            (12, 2, 1, 1)
        );
        advance(300).await; // t ≈ 961 s
        assert_eq!((f.calls(PRESS), f.calls(VAR), f.calls(LIST)), (2, 2, 1));
    }

    #[tokio::test(start_paused = true)]
    async fn getters_carry_attribution_and_the_hub_mode() {
        let f = fixture();
        let hub = start(&f);
        settle().await;
        let status = hub.status_date().unwrap();
        assert_eq!(status.mode, DataMode::Simulasi);
        assert_eq!(status.source, SIMULATION_SOURCE);
        assert_eq!(status.disclaimer, DISCLAIMER);
        assert!(!status.stale);
        assert_eq!(
            status.data.by_name()["Gunung Uji A"].status,
            "Level II (Waspada)"
        );
        assert_eq!(
            hub.var().unwrap().data[0].recommendation.as_deref(),
            Some("Radius 2 km.")
        );
        assert_eq!(hub.volcano_list().unwrap().data[0].code, "AAA");
        assert_eq!(hub.press_releases().unwrap().data.items[0].id, "p1");
        let feed = hub.cap_feed().unwrap();
        assert_eq!(
            feed.published_at.as_deref(),
            Some("2026-01-01T10:00:00+07:00")
        );
        assert_eq!(hub.mode(), DataMode::Simulasi);
        let health = hub.health();
        assert_eq!(health.mode, DataMode::Simulasi);
        assert_eq!(health.jobs.len(), 5);
        assert!(
            health
                .jobs
                .iter()
                .all(|j| j.last_ok_unix.is_some() && j.active)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn old_data_is_flagged_stale() {
        let f = fixture();
        f.set_fetched_at(Some(1));
        let hub = start(&f);
        settle().await;
        let status = hub.status_date().unwrap();
        assert!(status.stale);
        assert_eq!(status.stale_label, Some(STALE_LABEL));
    }

    #[tokio::test(start_paused = true)]
    async fn status_changes_are_announced_after_the_baseline() {
        let f = fixture();
        let hub = start(&f);
        let mut rx = hub.subscribe();
        settle().await;
        assert!(drain(&mut rx).is_empty(), "the first poll is the baseline");

        f.set_body(
            STATUS,
            JSON,
            testdata::status_date(&[
                ("Gunung Uji A", 3, "2026-01-05"),
                ("Gunung Uji B", 1, "2026-01-01"),
            ]),
        );
        advance(61).await;
        let events = drain(&mut rx);
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0].mode, DataMode::Simulasi);
        let MagmaEvent::StatusChanged(change) = &events[0].event else {
            panic!("{events:?}");
        };
        assert_eq!(change.name, "Gunung Uji A");
        assert_eq!(change.before.as_ref().map(|s| s.level), Some(2));
        assert_eq!(
            change.after.as_ref().map(|s| s.status.as_str()),
            Some("Level III (Siaga)")
        );
        // The getter already holds the new data when the event arrives.
        assert_eq!(
            hub.status_date().unwrap().data.by_name()["Gunung Uji A"].level,
            3
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_eruption_brings_both_official_texts() {
        let f = fixture();
        let hub = start(&f);
        let mut rx = hub.subscribe();
        settle().await;

        let rec = "Radius 2 km dan perluasan sektoral 3,5 km.";
        f.set_body(
            &cap_path(UUID_B),
            XML,
            testdata::cap_alert(UUID_B, "Level II (Waspada)", rec),
        );
        f.set_body(
            &ven_path(UUID_B),
            JSON,
            testdata::ven_detail(UUID_B, "Level II (Waspada)", rec),
        );
        let ven_b = ven_id(UUID_B);
        let ven_a = ven_id(UUID_A);
        f.set_body(
            FEED,
            ATOM,
            testdata::cap_feed(&[&ven_b, "urn:magma:vona:2026UJI0001", &ven_a]),
        );
        advance(61).await;

        let events = drain(&mut rx);
        assert_eq!(
            events.len(),
            1,
            "VONA and known entries stay quiet: {events:?}"
        );
        let MagmaEvent::NewEruptionNotice(notice) = &events[0].event else {
            panic!("{events:?}");
        };
        assert_eq!(notice.uuid, UUID_B);
        assert_eq!(notice.recommendation_matches, Some(true));
        assert_eq!(notice.level_matches, Some(true));
        let cap = notice.cap.as_ref().unwrap();
        assert_eq!(
            cap.published_at.as_deref(),
            Some("2026-01-01T10:00:00+07:00")
        );
        assert_eq!(cap.data.areas[0].polygons.len(), 2);
        let ven = notice.ven.as_ref().unwrap();
        assert_eq!(ven.data.recommendation.as_deref(), Some(rec));
        assert_eq!(
            ven.published_at.as_deref(),
            Some("2026-01-01T10:00:00+07:00")
        );
        assert_eq!(
            f.calls(&cap_path(UUID_A)),
            0,
            "baseline entries are not fetched"
        );

        // Both answers are cached: asking again sends nothing.
        hub.cap_alert(UUID_B).await.unwrap();
        hub.ven_detail(UUID_B).await.unwrap();
        assert_eq!(
            (f.calls(&cap_path(UUID_B)), f.calls(&ven_path(UUID_B))),
            (1, 1)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn differing_texts_are_flagged_for_verification() {
        let f = fixture();
        let hub = start(&f);
        let mut rx = hub.subscribe();
        settle().await;

        f.set_body(
            &cap_path(UUID_B),
            XML,
            testdata::cap_alert(UUID_B, "Level II (Waspada)", "Radius 3 km."),
        );
        f.set_body(
            &ven_path(UUID_B),
            JSON,
            testdata::ven_detail(UUID_B, "Level III (Siaga)", "Radius 2 km."),
        );
        f.set_body(
            &cap_path(UUID_C),
            XML,
            testdata::cap_alert(UUID_C, "L", "r"),
        );
        let ven_b = ven_id(UUID_B);
        let ven_c = ven_id(UUID_C);
        f.set_body(FEED, ATOM, testdata::cap_feed(&[&ven_c, &ven_b]));
        advance(61).await;

        let notices: Vec<EruptionNotice> = drain(&mut rx)
            .into_iter()
            .filter_map(|e| match e.event {
                MagmaEvent::NewEruptionNotice(n) => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(notices.len(), 2);
        // Oldest first: B, then C.
        assert_eq!(notices[0].uuid, UUID_B);
        assert_eq!(notices[0].recommendation_matches, Some(false));
        assert_eq!(notices[0].level_matches, Some(false));
        // No VEN detail for C (404): nothing to compare.
        assert_eq!(notices[1].uuid, UUID_C);
        assert!(notices[1].ven.is_none());
        assert_eq!(notices[1].recommendation_matches, None);
    }

    #[tokio::test(start_paused = true)]
    async fn new_special_reports_are_announced_oldest_first() {
        let f = fixture();
        let hub = start(&f);
        let mut rx = hub.subscribe();
        settle().await;
        f.set_body(
            PRESS,
            JSON,
            testdata::press_releases(&[
                ("p3", "Laporan Uji 3", None),
                ("p2", "Laporan Uji 2", Some("AAA")),
                ("p1", "Laporan Uji 1", Some("AAA")),
            ]),
        );
        advance(601).await;
        let ids: Vec<String> = drain(&mut rx)
            .into_iter()
            .filter_map(|e| match e.event {
                MagmaEvent::NewSpecialReport(p) => Some(p.id),
                _ => None,
            })
            .collect();
        assert_eq!(ids, ["p2", "p3"]);
    }

    #[tokio::test(start_paused = true)]
    async fn unauthorised_answer_stops_token_requests_until_restart() {
        let f = fixture();
        f.set_status(STATUS, 401, None);
        let hub = start(&f);
        let mut rx = hub.subscribe();
        settle().await;
        let events = drain(&mut rx);
        assert!(
            matches!(kinds(&events).as_slice(), [MagmaEvent::BearerHalted { .. }]),
            "{events:?}"
        );
        assert!(hub.health().bearer_halted.is_some());
        assert!(!job(&hub, JobKind::Var).active);

        advance(3_600).await;
        assert_eq!(f.calls(STATUS), 1, "no retry after 401");
        assert_eq!((f.calls(PRESS), f.calls(VAR), f.calls(LIST)), (0, 0, 0));
        assert!(f.calls(FEED) > 1, "the public CAP feed keeps polling");
        let err = hub.ven_detail(UUID_B).await.unwrap_err();
        assert!(matches!(err, HubError::Halted(_)), "{err}");
    }

    #[tokio::test(start_paused = true)]
    async fn missing_token_stops_token_requests_without_sending() {
        let f = fixture();
        f.set_token_available(false);
        let hub = start(&f);
        let mut rx = hub.subscribe();
        settle().await;
        let events = drain(&mut rx);
        assert!(
            matches!(kinds(&events).as_slice(), [MagmaEvent::BearerHalted { .. }]),
            "{events:?}"
        );
        assert_eq!(
            f.calls(STATUS) + f.calls(PRESS) + f.calls(VAR) + f.calls(LIST),
            0
        );
        assert_eq!(f.calls(FEED), 1);
        assert!(hub.status_date().is_none());
        assert!(hub.cap_feed().is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn rate_limit_pauses_every_token_request_for_retry_after() {
        let f = fixture();
        f.set_status(STATUS, 429, Some(300));
        let hub = start(&f);
        let mut rx = hub.subscribe();
        settle().await;
        let events = drain(&mut rx);
        assert!(
            matches!(
                kinds(&events).as_slice(),
                [MagmaEvent::RateLimited {
                    scope: "bearer",
                    retry_after_secs: 300
                }]
            ),
            "{events:?}"
        );
        // The quota is per App ID, so every /api/v2 request waits.
        assert_eq!((f.calls(PRESS), f.calls(VAR), f.calls(LIST)), (0, 0, 0));
        assert!(hub.health().bearer_paused_until_unix.is_some());

        f.set_body(
            STATUS,
            JSON,
            testdata::status_date(&[("Gunung Uji A", 2, "2026-01-01")]),
        );
        advance(250).await;
        assert_eq!(f.calls(STATUS), 1);
        assert_eq!(f.calls(FEED), 5, "the public feed is not paused");
        advance(400).await; // t ≈ 650 s
        assert!(f.calls(STATUS) >= 2);
        assert_eq!((f.calls(PRESS), f.calls(VAR), f.calls(LIST)), (1, 1, 1));
    }

    #[tokio::test(start_paused = true)]
    async fn failures_back_off_exponentially_and_keep_old_data() {
        let f = fixture();
        let hub = start(&f);
        settle().await;
        f.set_status(STATUS, 503, None);
        advance(60).await; // the poll at 60 s fails; retry at 180 s
        assert_eq!(f.calls(STATUS), 2);
        advance(119).await;
        assert_eq!(f.calls(STATUS), 2);
        advance(1).await; // fails at 180 s; retry at 420 s
        assert_eq!(f.calls(STATUS), 3);
        advance(239).await;
        assert_eq!(f.calls(STATUS), 3);
        advance(1).await;
        assert_eq!(f.calls(STATUS), 4);

        let status_job = job(&hub, JobKind::StatusDate);
        assert_eq!(status_job.consecutive_failures, 3);
        assert!(status_job.last_error.unwrap_or_default().contains("503"));
        assert!(status_job.active);
        assert!(hub.status_date().is_some(), "the last good snapshot stays");
    }

    #[tokio::test(start_paused = true)]
    async fn unparsable_bodies_count_as_failures() {
        let f = fixture();
        f.set_body(VAR, JSON, "<html>galat</html>");
        let hub = start(&f);
        settle().await;
        assert!(hub.var().is_none());
        let var_job = job(&hub, JobKind::Var);
        assert_eq!(var_job.consecutive_failures, 1);
        assert!(
            var_job
                .last_error
                .unwrap_or_default()
                .contains("volcano/var")
        );
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_requests_share_one_fetch_until_the_ttl() {
        let f = fixture();
        f.set_body(
            &cap_path(UUID_B),
            XML,
            testdata::cap_alert(UUID_B, "L", "r"),
        );
        let hub = start(&f);
        settle().await;
        let tasks: Vec<_> = (0..5)
            .map(|_| {
                let hub = hub.clone();
                tokio::spawn(async move { hub.cap_alert(UUID_B).await })
            })
            .collect();
        for task in tasks {
            task.await.unwrap().unwrap();
        }
        assert_eq!(f.calls(&cap_path(UUID_B)), 1);
        advance(61).await;
        hub.cap_alert(UUID_B).await.unwrap();
        assert_eq!(f.calls(&cap_path(UUID_B)), 2, "fetched again after the TTL");
    }

    #[tokio::test(start_paused = true)]
    async fn on_demand_covers_adr_endpoints_and_valid_ids_only() {
        let f = fixture();
        let hub = start(&f);
        settle().await;
        for path in [
            "/api/v2/admin/users",
            "/api/v2/volcano/list",
            "/api/v2/volcano/var/AAA",
            "/api/v2/volcano/helicorder",
        ] {
            assert!(
                matches!(hub.fetch(path).await, Err(HubError::NotAllowed(_))),
                "{path}"
            );
        }
        assert!(matches!(
            hub.cap_alert("../../x").await,
            Err(HubError::NotAllowed(_))
        ));
        assert!(matches!(
            hub.ven_detail("1 OR 1=1").await,
            Err(HubError::NotAllowed(_))
        ));
        assert_eq!(
            f.total_calls(),
            5,
            "only the scheduled polls reached the source"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_on_demand_budget_caps_fetches_per_hour() {
        let f = FixtureSource::new();
        for uuid in [UUID_A, UUID_B, UUID_C] {
            f.set_body(&cap_path(uuid), XML, testdata::cap_alert(uuid, "L", "r"));
        }
        let cfg = HubConfig {
            schedule: Vec::new(),
            on_demand_per_hour: 2,
            ..HubConfig::default()
        };
        let hub = start_with(&f, cfg);
        hub.cap_alert(UUID_A).await.unwrap();
        hub.cap_alert(UUID_B).await.unwrap();
        assert_eq!(
            hub.cap_alert(UUID_C).await.unwrap_err(),
            HubError::BudgetExhausted(2)
        );
        hub.cap_alert(UUID_A).await.unwrap(); // cached: no budget used
        assert_eq!(f.total_calls(), 2);
        assert_eq!(hub.health().on_demand_last_hour, 2);
        advance(3_601).await;
        hub.cap_alert(UUID_C).await.unwrap();
        assert_eq!(f.total_calls(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn a_cached_copy_is_served_when_the_upstream_fails() {
        let f = FixtureSource::new();
        f.set_body(
            &cap_path(UUID_A),
            XML,
            testdata::cap_alert(UUID_A, "L", "r"),
        );
        let cfg = HubConfig {
            schedule: Vec::new(),
            ..HubConfig::default()
        };
        let hub = start_with(&f, cfg);
        let first = hub.cap_alert(UUID_A).await.unwrap();
        f.set_status(&cap_path(UUID_A), 500, None);
        advance(61).await;
        let again = hub.cap_alert(UUID_A).await.unwrap();
        assert_eq!(f.calls(&cap_path(UUID_A)), 2);
        assert_eq!(again.data.identifier, UUID_A);
        assert_eq!(again.fetched_at_unix, first.fetched_at_unix);
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_stops_polling() {
        let f = fixture();
        let hub = start(&f);
        settle().await;
        hub.shutdown().await;
        settle().await;
        assert_eq!(hub.cap_alert(UUID_B).await.unwrap_err(), HubError::Closed);
        advance(120).await;
        assert_eq!(f.calls(FEED), 1, "no polling after shutdown");
    }

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("gfc-magma-hub-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn with_disk(root: &Path) -> HubConfig {
        HubConfig {
            cache_dir: Some(root.to_path_buf()),
            ..HubConfig::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_last_answers_survive_a_restart() {
        let root = temp_root("restart");
        let first = fixture();
        first.set_fetched_at(Some(1_000));
        let hub = start_with(&first, with_disk(&root));
        settle().await;
        let before = hub.status_date().unwrap();
        hub.shutdown().await;
        settle().await;

        // As after the credentials expire: no token, and the feed is unreachable.
        let second = FixtureSource::new();
        second.set_token_available(false);
        second.set_transport_error(FEED);
        let hub = start_with(&second, with_disk(&root));
        settle().await;
        let after = hub.status_date().unwrap();
        assert_eq!(after.data, before.data);
        assert_eq!(after.fetched_at_unix, 1_000);
        assert!(after.stale);
        assert_eq!(after.stale_label, Some(STALE_LABEL));
        assert_eq!(after.mode, DataMode::Simulasi);
        assert!(hub.var().is_some());
        assert!(hub.volcano_list().is_some());
        assert!(hub.press_releases().is_some());
        assert_eq!(
            hub.cap_feed().unwrap().published_at.as_deref(),
            Some("2026-01-01T10:00:00+07:00")
        );
        assert_eq!(hub.health().disk_loaded, 5);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(start_paused = true)]
    async fn fresh_answers_on_disk_postpone_the_first_poll() {
        let root = temp_root("postpone");
        let first = fixture();
        let hub = start_with(&first, with_disk(&root));
        settle().await;
        hub.shutdown().await;
        settle().await;

        let second = fixture();
        let hub = start_with(&second, with_disk(&root));
        settle().await;
        assert_eq!(
            second.total_calls(),
            0,
            "every answer on disk is younger than its interval"
        );
        assert!(hub.status_date().is_some());
        advance(61).await;
        assert_eq!(
            (second.calls(FEED), second.calls(STATUS), second.calls(VAR)),
            (1, 1, 0)
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(start_paused = true)]
    async fn on_demand_answers_survive_a_restart() {
        let root = temp_root("ondemand");
        let cfg = HubConfig {
            schedule: Vec::new(),
            ..with_disk(&root)
        };
        let first = FixtureSource::new();
        first.set_body(
            &cap_path(UUID_A),
            XML,
            testdata::cap_alert(UUID_A, "L", "r"),
        );
        let hub = start_with(&first, cfg.clone());
        hub.cap_alert(UUID_A).await.unwrap();
        hub.shutdown().await;
        settle().await;

        let second = FixtureSource::new();
        second.set_status(&cap_path(UUID_A), 503, None);
        let hub = start_with(&second, cfg);
        assert_eq!(hub.health().disk_loaded, 1);
        let alert = hub.cap_alert(UUID_A).await.unwrap();
        assert_eq!(alert.data.identifier, UUID_A);
        assert_eq!(
            second.calls(&cap_path(UUID_A)),
            1,
            "a copy from disk is not fresh: MAGMA is asked first"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(start_paused = true)]
    async fn evicted_answers_leave_the_disk() {
        let root = temp_root("evict");
        let cfg = HubConfig {
            schedule: Vec::new(),
            max_cached: 1,
            ..with_disk(&root)
        };
        let f = FixtureSource::new();
        for uuid in [UUID_A, UUID_B] {
            f.set_body(&cap_path(uuid), XML, testdata::cap_alert(uuid, "L", "r"));
        }
        let hub = start_with(&f, cfg.clone());
        hub.cap_alert(UUID_A).await.unwrap();
        advance(1).await;
        hub.cap_alert(UUID_B).await.unwrap();
        hub.shutdown().await;
        settle().await;

        let again = FixtureSource::new();
        again.set_status(&cap_path(UUID_A), 503, None);
        again.set_status(&cap_path(UUID_B), 503, None);
        let hub = start_with(&again, cfg);
        assert_eq!(hub.health().disk_loaded, 1);
        assert!(hub.cap_alert(UUID_B).await.is_ok(), "B is still on disk");
        assert!(hub.cap_alert(UUID_A).await.is_err(), "A was evicted");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(start_paused = true)]
    async fn an_unusable_cache_dir_stops_the_start() {
        let root = temp_root("blocked");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("SIMULASI"), b"bukan folder").unwrap();
        assert!(matches!(
            MagmaHub::start(FixtureSource::new(), with_disk(&root)),
            Err(MagmaError::Io(_))
        ));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn config_reads_an_absolute_cache_dir() {
        let dir = std::env::temp_dir().join("gfc-magma-cache-uji");
        let text = dir.to_str().unwrap().to_owned();
        let cfg =
            HubConfig::from_lookup(|k| (k == "MAGMA_CACHE_DIR").then(|| text.clone())).unwrap();
        assert_eq!(cfg.cache_dir.as_deref(), Some(dir.as_path()));
        assert_eq!(HubConfig::from_lookup(|_| None).unwrap().cache_dir, None);
        let relative =
            HubConfig::from_lookup(|k| (k == "MAGMA_CACHE_DIR").then(|| "relatif/cache".into()));
        assert!(relative.is_err());
        let home = std::env::temp_dir();
        let home_text = home.to_str().unwrap().to_owned();
        let cfg = HubConfig::from_lookup(|k| match k {
            "MAGMA_CACHE_DIR" => Some("~/gfc-cache".to_owned()),
            "HOME" => Some(home_text.clone()),
            _ => None,
        })
        .unwrap();
        assert_eq!(cfg.cache_dir, Some(home.join("gfc-cache")));
    }

    #[test]
    fn config_reads_the_environment_and_enforces_limits() {
        let lookup = |ttl: &'static str, stale: &'static str| {
            move |k: &str| match k {
                "MAGMA_CACHE_TTL_SECS" => Some(ttl.to_owned()),
                "MAGMA_STALE_AFTER_SECS" => Some(stale.to_owned()),
                _ => None,
            }
        };
        let cfg = HubConfig::from_lookup(lookup("30", "600")).unwrap();
        assert_eq!(
            (cfg.cache_ttl.as_secs(), cfg.stale_after.as_secs()),
            (30, 600)
        );
        assert_eq!(cfg.schedule, DEFAULT_SCHEDULE);
        assert_eq!(cfg.login, LoginPolicy::ReuseTokenOnly);
        let defaults = HubConfig::from_lookup(|_| None).unwrap();
        assert_eq!(
            (defaults.cache_ttl.as_secs(), defaults.stale_after.as_secs()),
            (60, 900)
        );
        for (ttl, stale) in [("2", "900"), ("60", "30"), ("abc", "900"), ("60", "-1")] {
            assert!(
                HubConfig::from_lookup(lookup(ttl, stale)).is_err(),
                "{ttl}/{stale}"
            );
        }
        let no_events = HubConfig {
            event_capacity: 0,
            ..HubConfig::default()
        };
        assert!(no_events.validate().is_err());
    }

    #[test]
    fn retry_delay_doubles_from_the_interval_up_to_the_cap() {
        let cap = Duration::from_secs(1_800);
        let secs = |every: u64, failures: u32| {
            retry_delay(Duration::from_secs(every), failures, cap).as_secs()
        };
        assert_eq!(
            [
                secs(60, 1),
                secs(60, 2),
                secs(60, 3),
                secs(60, 5),
                secs(60, 40)
            ],
            [120, 240, 480, 1_800, 1_800]
        );
        assert_eq!(secs(21_600, 1), 120, "long intervals retry from 60 s");
        assert_eq!(secs(5, 1), 10);
    }

    #[test]
    fn start_outside_a_runtime_is_an_error() {
        assert!(matches!(
            MagmaHub::start(FixtureSource::new(), HubConfig::default()),
            Err(MagmaError::Config(_))
        ));
    }

    /// Real time: the LIVE client really tries the network for the public feed.
    #[tokio::test]
    async fn live_hub_without_a_token_stops_without_logging_in() {
        let dir = std::env::temp_dir().join(format!("gfc-magma-hub-{}", std::process::id()));
        let state = dir.join("magma_token.json");
        let state = state.to_str().unwrap().to_owned();
        let vars = [
            // Port 9 on loopback: nothing listens, so requests fail locally.
            ("MAGMA_BASE_URL", "https://127.0.0.1:9"),
            ("MAGMA_APP_ID", "0f8fad5b-d9cb-469f-a165-70867728950e"),
            ("MAGMA_SECRET_KEY", "uji-rahasia"),
            ("MAGMA_TOKEN_STATE_PATH", state.as_str()),
            ("MAGMA_CACHE_TTL_SECS", "60"),
        ];
        let cfg = MagmaConfig::from_lookup(|k| {
            vars.iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| (*v).to_owned())
        })
        .unwrap();
        let hub = MagmaHub::start(MagmaClient::new(cfg).unwrap(), HubConfig::default()).unwrap();
        assert_eq!(hub.mode(), DataMode::Live);
        for _ in 0..150 {
            if hub.health().bearer_halted.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let health = hub.health();
        let reason = health.bearer_halted.clone().unwrap_or_default();
        assert!(reason.contains("token"), "{health:?}");
        hub.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
