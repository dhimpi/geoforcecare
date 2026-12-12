//! One row per volcano for the Live page (ADR-0004 §3.1–3.2): the official level
//! text and its date ("tanggal berlaku") from `status-date`, the latest VAR recommendation
//! with its date, and the code and coordinates from `volcano/list`. Texts stay
//! verbatim; nothing is predicted or reinterpreted.

use std::collections::HashMap;

use serde::Serialize;

use crate::models::{StatusDate, VarEntry, VolcanoListEntry};

/// What the Live page shows for one volcano.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VolcanoOverview {
    /// Name as in `status-date`.
    pub name: String,
    /// Code from `volcano/list`, when the name is listed there.
    pub code: Option<String>,
    /// Level number from `status-date`.
    pub level: i64,
    /// Official level text, verbatim.
    pub level_text: String,
    /// MAGMA's date for the level ("tanggal berlaku": the latest report that set or
    /// confirmed it, not the day the level began), verbatim.
    pub level_date: Option<String>,
    /// Latest published recommendation, verbatim, with its type and date.
    pub recommendation: Option<Recommendation>,
    /// Summit latitude (centre of radius zones).
    pub latitude: Option<f64>,
    /// Summit longitude.
    pub longitude: Option<f64>,
    /// Elevation in metres.
    pub elevation_m: Option<f64>,
    /// `volcano/list` disagrees with `status-date` (another level, or the name
    /// is missing): show "perlu verifikasi" next to the official status.
    pub needs_verification: bool,
}

/// A recommendation with the publication it comes from (ADR-0004 §3.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Recommendation {
    /// Publication type, e.g. `"VAR"`.
    pub kind: &'static str,
    /// The recommendation, byte for byte.
    pub text: String,
    /// Publication date, verbatim.
    pub published: Option<String>,
    /// Report number, when the publication has one.
    pub notice_number: Option<String>,
}

/// Joins the snapshots: `status-date` names the volcanoes, `volcano/list`
/// matches them by name, and VAR by code. Highest level first, then by name.
pub fn overview(
    status: &StatusDate,
    list: Option<&[VolcanoListEntry]>,
    var: Option<&[VarEntry]>,
) -> Vec<VolcanoOverview> {
    let listed: HashMap<&str, &VolcanoListEntry> = list
        .unwrap_or_default()
        .iter()
        .map(|v| (v.name.as_str(), v))
        .collect();
    let reports: HashMap<&str, &VarEntry> = var
        .unwrap_or_default()
        .iter()
        .map(|v| (v.code.as_str(), v))
        .collect();

    let mut rows: Vec<VolcanoOverview> = status
        .by_name()
        .into_iter()
        .map(|(name, status)| {
            let entry = listed.get(name.as_str()).copied();
            let report = entry.and_then(|e| reports.get(e.code.as_str()).copied());
            let needs_verification =
                list.is_some() && entry.is_none_or(|e| e.level != Some(status.level));
            VolcanoOverview {
                code: entry.map(|e| e.code.clone()),
                level: status.level,
                level_text: status.status,
                level_date: status.date,
                recommendation: report.and_then(recommendation),
                latitude: entry.and_then(|e| e.latitude),
                longitude: entry.and_then(|e| e.longitude),
                elevation_m: entry.and_then(|e| e.elevation_m),
                needs_verification,
                name,
            }
        })
        .collect();
    rows.sort_by(|a, b| b.level.cmp(&a.level).then_with(|| a.name.cmp(&b.name)));
    rows
}

fn recommendation(report: &VarEntry) -> Option<Recommendation> {
    Some(Recommendation {
        kind: "VAR",
        text: report.recommendation.clone()?,
        published: report.report_date.clone(),
        notice_number: report.notice_number.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{parse_var, parse_volcano_list};
    use crate::testdata;

    fn status(entries: &[(&str, i64, &str)]) -> StatusDate {
        StatusDate::parse(testdata::status_date(entries).as_bytes()).unwrap()
    }

    #[test]
    fn rows_join_status_list_and_var_verbatim() {
        let status = status(&[
            ("Gunung Uji B", 1, "2026-01-01"),
            ("Gunung Uji A", 3, "2026-02-01"),
        ]);
        let list = parse_volcano_list(
            testdata::volcano_list(&[("AAA", "Gunung Uji A", 3), ("BBB", "Gunung Uji B", 1)])
                .as_bytes(),
        )
        .unwrap();
        let rec = "Radius 3 km —\n  \"kawah\" & sekitarnya. ";
        let var = parse_var(testdata::var(&[("AAA", "Gunung Uji A", 3, rec)]).as_bytes()).unwrap();

        let rows = overview(&status, Some(&list), Some(&var));
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            ["Gunung Uji A", "Gunung Uji B"],
            "highest level first"
        );

        let a = &rows[0];
        assert_eq!(a.code.as_deref(), Some("AAA"));
        assert_eq!((a.level, a.level_text.as_str()), (3, "Level III (Siaga)"));
        assert_eq!(a.level_date.as_deref(), Some("2026-02-01"));
        assert_eq!((a.latitude, a.longitude), (Some(-7.5), Some(110.4)));
        assert!(!a.needs_verification);
        let recommendation = a.recommendation.as_ref().unwrap();
        assert_eq!(recommendation.kind, "VAR");
        assert_eq!(recommendation.text, rec);
        assert_eq!(recommendation.published.as_deref(), Some("2026-01-01"));
        assert_eq!(
            recommendation.notice_number.as_deref(),
            Some("202601010600")
        );

        assert_eq!(rows[1].recommendation, None, "no VAR for BBB");
    }

    #[test]
    fn disagreeing_or_missing_list_entries_need_verification() {
        let status = status(&[
            ("Gunung Uji A", 2, "2026-01-01"),
            ("Gunung Uji C", 1, "2026-01-01"),
        ]);
        let list =
            parse_volcano_list(testdata::volcano_list(&[("AAA", "Gunung Uji A", 3)]).as_bytes())
                .unwrap();
        let rows = overview(&status, Some(&list), None);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.needs_verification), "{rows:?}");
        assert_eq!(rows[1].code, None);

        let without_list = overview(&status, None, None);
        assert!(
            without_list.iter().all(|r| !r.needs_verification),
            "nothing to compare against yet"
        );
    }
}
