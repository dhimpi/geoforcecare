//! Poll schedule (ADR-0004 §1–§2): which endpoint is fetched how often, and
//! which endpoints may be fetched on demand.

use std::time::Duration;

use serde::Serialize;

use crate::endpoints::{self, Auth, Endpoint};
use crate::{MIN_CACHE_TTL_SECS, MagmaError};

/// What a scheduled poll fetches. Each kind has one fixed path, one parser and
/// one snapshot in the hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum JobKind {
    /// `/api/public/cap/feed`: new eruption notices (public, outside the App ID quota).
    CapFeed,
    /// `/api/v2/volcano/list/status-date`: official level text and effective date.
    StatusDate,
    /// `/api/v2/press-release`: special reports on activity-level changes.
    PressRelease,
    /// `/api/v2/volcano/var`: latest VAR per volcano (recommendation text).
    Var,
    /// `/api/v2/volcano/list`: codes, coordinates, Smithsonian IDs.
    VolcanoList,
}

impl JobKind {
    /// Every kind, in the default polling order.
    pub const ALL: [JobKind; 5] = [
        JobKind::CapFeed,
        JobKind::StatusDate,
        JobKind::PressRelease,
        JobKind::Var,
        JobKind::VolcanoList,
    ];

    /// The documented path this kind polls.
    pub const fn path(self) -> &'static str {
        match self {
            JobKind::CapFeed => "/api/public/cap/feed",
            JobKind::StatusDate => "/api/v2/volcano/list/status-date",
            JobKind::PressRelease => "/api/v2/press-release",
            JobKind::Var => "/api/v2/volcano/var",
            JobKind::VolcanoList => "/api/v2/volcano/list",
        }
    }
}

/// One scheduled poll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollJob {
    /// What is fetched.
    pub kind: JobKind,
    /// Interval between successful polls (≥ 3 s, KTK §3.4).
    pub every: Duration,
}

impl PollJob {
    /// A job polling `kind` every `every`.
    pub const fn new(kind: JobKind, every: Duration) -> Self {
        Self { kind, every }
    }

    /// The documented path this job polls.
    pub const fn path(&self) -> &'static str {
        self.kind.path()
    }
}

/// The schedule of ADR-0004 §1.
pub const DEFAULT_SCHEDULE: [PollJob; 5] = [
    PollJob::new(JobKind::CapFeed, Duration::from_secs(60)),
    PollJob::new(JobKind::StatusDate, Duration::from_secs(60)),
    PollJob::new(JobKind::PressRelease, Duration::from_secs(10 * 60)),
    PollJob::new(JobKind::Var, Duration::from_secs(15 * 60)),
    PollJob::new(JobKind::VolcanoList, Duration::from_secs(6 * 60 * 60)),
];

/// Endpoints fetched only when needed (ADR-0004 §1), always through the cache.
pub const ON_DEMAND: [&str; 5] = [
    "/api/public/cap/ven/{uuid}",
    "/api/v2/volcano/ven/{id}",
    "/api/v2/volcano/var/{code}/{noticenumber}",
    "/api/v2/press-release/{route}",
    "/api/public/geohazard/my-location",
];

/// Checks a schedule: every interval ≥ 3 s and each kind at most once.
pub fn validate(schedule: &[PollJob]) -> Result<(), MagmaError> {
    for (i, job) in schedule.iter().enumerate() {
        if job.every < Duration::from_secs(MIN_CACHE_TTL_SECS) {
            return Err(MagmaError::Config(format!(
                "interval polling {} di bawah {MIN_CACHE_TTL_SECS} s (KTK §3.4)",
                job.path()
            )));
        }
        if schedule[..i].iter().any(|other| other.kind == job.kind) {
            return Err(MagmaError::Config(format!(
                "{} dijadwalkan lebih dari sekali",
                job.path()
            )));
        }
    }
    Ok(())
}

/// Scheduled requests per day that count against the App ID quota (`/api/v2`).
pub fn bearer_requests_per_day(schedule: &[PollJob]) -> u64 {
    const DAY_MS: u128 = 86_400_000;
    schedule
        .iter()
        .filter(|j| endpoints::match_documented(j.path()).is_some_and(|e| e.auth == Auth::Bearer))
        .map(|j| u64::try_from(DAY_MS.div_ceil(j.every.as_millis().max(1))).unwrap_or(u64::MAX))
        .fold(0, u64::saturating_add)
}

/// `true` if `endpoint` may be fetched on demand.
pub fn on_demand_allowed(endpoint: &Endpoint) -> bool {
    ON_DEMAND.contains(&endpoint.template)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::endpoints::{Auth, DOCUMENTED, match_documented};

    #[test]
    fn default_schedule_matches_adr_0004() {
        let got: Vec<(&str, u64)> = DEFAULT_SCHEDULE
            .iter()
            .map(|j| (j.path(), j.every.as_secs()))
            .collect();
        assert_eq!(
            got,
            [
                ("/api/public/cap/feed", 60),
                ("/api/v2/volcano/list/status-date", 60),
                ("/api/v2/press-release", 600),
                ("/api/v2/volcano/var", 900),
                ("/api/v2/volcano/list", 21_600),
            ]
        );
    }

    #[test]
    fn scheduled_quota_use_is_1684_requests_per_day() {
        // ADR-0004 §2: 1.440 + 144 + 96 + 4; the CAP feed is public.
        assert_eq!(bearer_requests_per_day(&DEFAULT_SCHEDULE), 1_684);
    }

    #[test]
    fn job_paths_are_documented_literal_endpoints() {
        for kind in JobKind::ALL {
            let endpoint = match_documented(kind.path()).unwrap();
            assert_eq!(endpoint.template, kind.path());
        }
        assert_eq!(
            match_documented(JobKind::CapFeed.path()).unwrap().auth,
            Auth::Public
        );
    }

    #[test]
    fn default_schedule_is_valid() {
        validate(&DEFAULT_SCHEDULE).unwrap();
    }

    #[test]
    fn polling_faster_than_3_s_is_refused() {
        let fast = [PollJob::new(
            JobKind::StatusDate,
            Duration::from_millis(2_999),
        )];
        let err = validate(&fast).unwrap_err();
        assert!(matches!(err, MagmaError::Config(_)), "{err}");
        validate(&[PollJob::new(JobKind::StatusDate, Duration::from_secs(3))]).unwrap();
    }

    #[test]
    fn a_kind_is_polled_by_one_job_only() {
        let twice = [
            PollJob::new(JobKind::Var, Duration::from_secs(900)),
            PollJob::new(JobKind::Var, Duration::from_secs(600)),
        ];
        assert!(matches!(validate(&twice), Err(MagmaError::Config(_))));
    }

    #[test]
    fn only_adr_listed_endpoints_are_fetched_on_demand() {
        for template in ON_DEMAND {
            let endpoint = DOCUMENTED.iter().find(|e| e.template == template).unwrap();
            assert!(on_demand_allowed(endpoint), "{template}");
        }
        for path in [
            "/api/v2/volcano/list",
            "/api/v2/volcano/list/status",
            "/api/v2/volcano/var/KRA",
            "/api/v2/volcano/helicorder",
            "/api/public/cap/vona/2026SMR2330",
        ] {
            assert!(
                !on_demand_allowed(match_documented(path).unwrap()),
                "{path}"
            );
        }
    }
}
