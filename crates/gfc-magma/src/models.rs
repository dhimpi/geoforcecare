//! Typed views of the MAGMA JSON responses GFC uses (ADR-0004 §1). Only the
//! fields GFC needs are kept, and texts are copied byte for byte. The `gempa`,
//! `visual` and `klimatologi` sections of a VAR are deliberately not parsed:
//! they must not feed any model (ADR-0004 §4).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::MagmaError;

fn from_json<'a, T: Deserialize<'a>>(body: &'a [u8], what: &str) -> Result<T, MagmaError> {
    serde_json::from_slice(body).map_err(|e| MagmaError::Parse(format!("{what}: {e}")))
}

/// A string or a number, kept as text (IDs are numbers in some responses).
/// Anything else (null, objects) reads as absent.
fn opt_text<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Option::<Value>::deserialize(d)? {
        Some(Value::String(s)) => Some(s),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    })
}

/// Like [`opt_text`], but required.
fn text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    opt_text(d)?.ok_or_else(|| serde::de::Error::custom("teks atau angka wajib ada"))
}

/// `/api/v2/volcano/list/status-date`: official level text and its date ("tanggal berlaku").
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatusDate {
    /// One group per level, in MAGMA's order.
    pub groups: Vec<StatusGroup>,
}

/// The volcanoes at one level.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatusGroup {
    /// Level number (1–4).
    pub level: i64,
    /// Official level text, verbatim, e.g. "Level II (Waspada)".
    pub status: String,
    /// Volcanoes at this level.
    pub volcanoes: Vec<StatusDateEntry>,
}

/// One volcano in a level group.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatusDateEntry {
    /// Name as MAGMA writes it (this endpoint carries no code).
    pub name: String,
    /// MAGMA's date for the level, verbatim. Shown as "Tanggal berlaku", MAGMA's own
    /// term (the endpoint is "Tingkat Aktivitas Gunung Api dan Tanggal Berlaku"),
    /// with no further interpretation (KTK §8.3).
    pub date: Option<String>,
}

/// The level of one volcano, for display and change detection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VolcanoStatus {
    /// Level number.
    pub level: i64,
    /// Official level text, verbatim.
    pub status: String,
    /// MAGMA's date for the level ("tanggal berlaku"), verbatim.
    pub date: Option<String>,
}

impl StatusDate {
    /// Parses the response body.
    pub fn parse(body: &[u8]) -> Result<Self, MagmaError> {
        #[derive(Deserialize)]
        struct Raw {
            latest: Vec<RawGroup>,
        }
        #[derive(Deserialize)]
        struct RawGroup {
            level: i64,
            status: String,
            #[serde(default)]
            daftar_gunungapi: Option<Vec<RawEntry>>,
        }
        #[derive(Deserialize)]
        struct RawEntry {
            name: String,
            #[serde(default)]
            date: Option<String>,
        }

        let raw: Raw = from_json(body, "status-date")?;
        let groups = raw
            .latest
            .into_iter()
            .map(|g| StatusGroup {
                level: g.level,
                status: g.status,
                volcanoes: g
                    .daftar_gunungapi
                    .unwrap_or_default()
                    .into_iter()
                    .map(|e| StatusDateEntry {
                        name: e.name,
                        date: e.date,
                    })
                    .collect(),
            })
            .collect();
        Ok(Self { groups })
    }

    /// One entry per volcano name.
    pub fn by_name(&self) -> BTreeMap<String, VolcanoStatus> {
        self.groups
            .iter()
            .flat_map(|g| {
                g.volcanoes.iter().map(move |v| {
                    let status = VolcanoStatus {
                        level: g.level,
                        status: g.status.clone(),
                        date: v.date.clone(),
                    };
                    (v.name.clone(), status)
                })
            })
            .collect()
    }
}

/// One volcano from `/api/v2/volcano/var`: its latest VAR (Volcanic Activity Report).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VarEntry {
    /// Volcano code, e.g. "MAR".
    pub code: String,
    /// Volcano name.
    pub name: String,
    /// Level number (`gunung_api.status`); the level text comes from `status-date`.
    pub level: Option<i64>,
    /// Summit latitude.
    pub latitude: Option<f64>,
    /// Summit longitude.
    pub longitude: Option<f64>,
    /// Elevation in metres.
    pub elevation_m: Option<f64>,
    /// `noticenumber` of the report, as text.
    pub notice_number: Option<String>,
    /// Report date (`tanggal`), verbatim.
    pub report_date: Option<String>,
    /// Report author (`dibuat_oleh`).
    pub reported_by: Option<String>,
    /// Recommendation (`rekomendasi`), byte for byte.
    pub recommendation: Option<String>,
    /// Link to the report on MAGMA.
    pub url: Option<String>,
}

/// Parses `/api/v2/volcano/var`.
pub fn parse_var(body: &[u8]) -> Result<Vec<VarEntry>, MagmaError> {
    #[derive(Deserialize)]
    struct Raw {
        gunung_api: RawVolcano,
        #[serde(default)]
        laporan_terakhir: Option<RawReport>,
        #[serde(default)]
        url: Option<String>,
    }
    #[derive(Deserialize)]
    struct RawVolcano {
        code: String,
        nama: String,
        #[serde(default)]
        status: Option<i64>,
        #[serde(default)]
        koordinat: Option<RawCoordinates>,
        #[serde(default)]
        elevation: Option<f64>,
    }
    #[derive(Deserialize)]
    struct RawCoordinates {
        #[serde(default)]
        latitude: Option<f64>,
        #[serde(default)]
        longitude: Option<f64>,
    }
    // Only these report fields are read; `gempa`, `visual` and `klimatologi`
    // are skipped on purpose (ADR-0004 §4).
    #[derive(Deserialize)]
    struct RawReport {
        #[serde(default, deserialize_with = "opt_text")]
        noticenumber: Option<String>,
        #[serde(default)]
        tanggal: Option<String>,
        #[serde(default, deserialize_with = "opt_text")]
        dibuat_oleh: Option<String>,
        #[serde(default)]
        rekomendasi: Option<String>,
    }

    let raw: Vec<Raw> = from_json(body, "volcano/var")?;
    Ok(raw
        .into_iter()
        .map(|r| {
            let coordinates = r.gunung_api.koordinat;
            let report = r.laporan_terakhir;
            VarEntry {
                code: r.gunung_api.code,
                name: r.gunung_api.nama,
                level: r.gunung_api.status,
                latitude: coordinates.as_ref().and_then(|c| c.latitude),
                longitude: coordinates.as_ref().and_then(|c| c.longitude),
                elevation_m: r.gunung_api.elevation,
                notice_number: report.as_ref().and_then(|p| p.noticenumber.clone()),
                report_date: report.as_ref().and_then(|p| p.tanggal.clone()),
                reported_by: report.as_ref().and_then(|p| p.dibuat_oleh.clone()),
                recommendation: report.and_then(|p| p.rekomendasi),
                url: r.url,
            }
        })
        .collect())
}

/// One volcano from `/api/v2/volcano/list`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VolcanoListEntry {
    /// Volcano code (`ga_code`).
    pub code: String,
    /// Smithsonian volcano number, as text (matches the CAP `smithsonian` geocode).
    pub smithsonian_id: Option<String>,
    /// Name (`ga_nama_gapi`).
    pub name: String,
    /// Regency (`ga_kab_gapi`).
    pub regency: Option<String>,
    /// Province (`ga_prov_gapi`).
    pub province: Option<String>,
    /// Elevation in metres.
    pub elevation_m: Option<f64>,
    /// Summit latitude: the centre of radius zones (ADR-0004 §3.3).
    pub latitude: Option<f64>,
    /// Summit longitude.
    pub longitude: Option<f64>,
    /// Level number (`ga_status`): for ordering and consistency checks only.
    pub level: Option<i64>,
    /// Whether MAGMA lists VONA for this volcano.
    pub has_vona: Option<bool>,
    /// Link on MAGMA.
    pub url: Option<String>,
    /// `since.date`, verbatim: the same date as `status-date` gives for the level.
    pub since: Option<String>,
    /// Time zone of `since`.
    pub since_timezone: Option<String>,
}

/// Parses `/api/v2/volcano/list`.
pub fn parse_volcano_list(body: &[u8]) -> Result<Vec<VolcanoListEntry>, MagmaError> {
    #[derive(Deserialize)]
    struct Raw {
        ga_code: String,
        #[serde(default, deserialize_with = "opt_text")]
        smithsonian_id: Option<String>,
        ga_nama_gapi: String,
        #[serde(default)]
        ga_kab_gapi: Option<String>,
        #[serde(default)]
        ga_prov_gapi: Option<String>,
        #[serde(default)]
        ga_elev_gapi: Option<f64>,
        #[serde(default)]
        ga_lon_gapi: Option<f64>,
        #[serde(default)]
        ga_lat_gapi: Option<f64>,
        #[serde(default)]
        ga_status: Option<i64>,
        #[serde(default)]
        has_vona: Option<bool>,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        since: Option<RawSince>,
    }
    #[derive(Deserialize)]
    struct RawSince {
        #[serde(default)]
        date: Option<String>,
        #[serde(default)]
        timezone: Option<String>,
    }

    let raw: Vec<Raw> = from_json(body, "volcano/list")?;
    Ok(raw
        .into_iter()
        .map(|r| VolcanoListEntry {
            code: r.ga_code,
            smithsonian_id: r.smithsonian_id,
            name: r.ga_nama_gapi,
            regency: r.ga_kab_gapi,
            province: r.ga_prov_gapi,
            elevation_m: r.ga_elev_gapi,
            latitude: r.ga_lat_gapi,
            longitude: r.ga_lon_gapi,
            level: r.ga_status,
            has_vona: r.has_vona,
            url: r.url,
            since: r.since.as_ref().and_then(|s| s.date.clone()),
            since_timezone: r.since.and_then(|s| s.timezone),
        })
        .collect())
}

/// One special report (laporan khusus) from `/api/v2/press-release`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PressRelease {
    /// Report ID, as text.
    pub id: String,
    /// Title, verbatim.
    pub title: String,
    /// Route for `/api/v2/press-release/{route}`.
    pub route: String,
    /// Letter number (nomor surat).
    pub letter_number: Option<String>,
    /// Publication date, verbatim.
    pub date: Option<String>,
    /// Author.
    pub author: Option<String>,
    /// Volcano code, when the report is about one volcano.
    pub volcano_code: Option<String>,
    /// Volcano name, when the report is about one volcano.
    pub volcano_name: Option<String>,
    /// Link on MAGMA.
    pub detail_url: Option<String>,
}

/// One page of special reports, newest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PressReleasePage {
    /// Reports on this page.
    pub items: Vec<PressRelease>,
    /// Total number of reports.
    pub total: Option<u64>,
    /// This page number.
    pub current_page: Option<u64>,
    /// Last page number.
    pub last_page: Option<u64>,
}

/// Parses `/api/v2/press-release`.
pub fn parse_press_releases(body: &[u8]) -> Result<PressReleasePage, MagmaError> {
    #[derive(Deserialize)]
    struct Raw {
        data: Vec<RawItem>,
        #[serde(default)]
        meta: Option<RawMeta>,
    }
    #[derive(Deserialize)]
    struct RawItem {
        #[serde(deserialize_with = "text")]
        id: String,
        title: String,
        route: String,
        #[serde(default, deserialize_with = "opt_text")]
        letter_number: Option<String>,
        #[serde(default)]
        date: Option<String>,
        #[serde(default, deserialize_with = "opt_text")]
        author: Option<String>,
        #[serde(default)]
        volcano: Option<RawVolcanoRef>,
        #[serde(default)]
        detail_url: Option<String>,
    }
    #[derive(Deserialize)]
    struct RawVolcanoRef {
        #[serde(default)]
        code: Option<String>,
        #[serde(default)]
        name: Option<String>,
    }
    #[derive(Deserialize)]
    struct RawMeta {
        #[serde(default)]
        total: Option<u64>,
        #[serde(default)]
        current_page: Option<u64>,
        #[serde(default)]
        last_page: Option<u64>,
    }

    let raw: Raw = from_json(body, "press-release")?;
    let items = raw
        .data
        .into_iter()
        .map(|i| PressRelease {
            id: i.id,
            title: i.title,
            route: i.route,
            letter_number: i.letter_number,
            date: i.date,
            author: i.author,
            volcano_code: i.volcano.as_ref().and_then(|v| v.code.clone()),
            volcano_name: i.volcano.and_then(|v| v.name),
            detail_url: i.detail_url,
        })
        .collect();
    let meta = raw.meta;
    Ok(PressReleasePage {
        items,
        total: meta.as_ref().and_then(|m| m.total),
        current_page: meta.as_ref().and_then(|m| m.current_page),
        last_page: meta.and_then(|m| m.last_page),
    })
}

/// One eruption from `/api/v2/volcano/ven/{id}`: the texts for a `SignedAlert`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VenDetail {
    /// Event UUID (the same as the CAP identifier).
    pub id: String,
    /// Volcano code (`code_ga`).
    pub code: String,
    /// Volcano name.
    pub name: String,
    /// Summit latitude.
    pub latitude: Option<f64>,
    /// Summit longitude.
    pub longitude: Option<f64>,
    /// Elevation in metres.
    pub elevation_m: Option<f64>,
    /// Local date and time of the eruption, verbatim.
    pub local_datetime: Option<String>,
    /// Time zone of `local_datetime` (WIB/WITA/WIT).
    pub time_zone: Option<String>,
    /// Eruption time in ISO 8601, verbatim.
    pub iso_datetime: Option<String>,
    /// Activity level text (`tingkat_aktivitas`), verbatim.
    pub activity_level: Option<String>,
    /// Recommendation (`rekomendasi`), byte for byte.
    pub recommendation: Option<String>,
    /// Reporter (`pelapor`).
    pub reporter: Option<String>,
}

/// Parses `/api/v2/volcano/ven/{id}`.
pub fn parse_ven_detail(body: &[u8]) -> Result<VenDetail, MagmaError> {
    #[derive(Deserialize)]
    struct Raw {
        success: bool,
        #[serde(default)]
        data: Option<RawData>,
    }
    #[derive(Deserialize)]
    struct RawData {
        #[serde(deserialize_with = "text")]
        id: String,
        code_ga: String,
        nama_gunung_api: String,
        #[serde(default)]
        latitude: Option<f64>,
        #[serde(default)]
        longitude: Option<f64>,
        #[serde(default)]
        elevation: Option<f64>,
        #[serde(default)]
        local_datetime: Option<String>,
        #[serde(default)]
        time_zone: Option<String>,
        #[serde(default)]
        iso_datetime: Option<String>,
        #[serde(default)]
        tingkat_aktivitas: Option<String>,
        #[serde(default)]
        rekomendasi: Option<String>,
        #[serde(default, deserialize_with = "opt_text")]
        pelapor: Option<String>,
    }

    let raw: Raw = from_json(body, "volcano/ven")?;
    let data = match (raw.success, raw.data) {
        (true, Some(data)) => data,
        _ => {
            return Err(MagmaError::Parse(
                "volcano/ven: success=false atau data kosong".into(),
            ));
        }
    };
    Ok(VenDetail {
        id: data.id,
        code: data.code_ga,
        name: data.nama_gunung_api,
        latitude: data.latitude,
        longitude: data.longitude,
        elevation_m: data.elevation,
        local_datetime: data.local_datetime,
        time_zone: data.time_zone,
        iso_datetime: data.iso_datetime,
        activity_level: data.tingkat_aktivitas,
        recommendation: data.rekomendasi,
        reporter: data.pelapor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdata::{self, UUID_A};

    #[test]
    fn status_date_keeps_official_texts_and_dates() {
        let body = testdata::status_date(&[
            ("Gunung Uji A", 2, "2026-02-01"),
            ("Gunung Uji B", 1, "2026-01-01"),
        ]);
        let sd = StatusDate::parse(body.as_bytes()).unwrap();
        assert_eq!(sd.groups.len(), 4);
        assert_eq!(sd.groups[1].status, "Level II (Waspada)");
        let by_name = sd.by_name();
        assert_eq!(by_name.len(), 2);
        assert_eq!(
            by_name["Gunung Uji A"],
            VolcanoStatus {
                level: 2,
                status: "Level II (Waspada)".into(),
                date: Some("2026-02-01".into()),
            }
        );
    }

    #[test]
    fn var_keeps_the_recommendation_byte_for_byte() {
        let rec = "Masyarakat tidak beraktivitas dalam radius 3 km —\n  \"kawah\" & sekitarnya. ";
        let body = testdata::var(&[("AAA", "Gunung Uji A", 2, rec)]);
        let entries = parse_var(body.as_bytes()).unwrap();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.recommendation.as_deref(), Some(rec));
        assert_eq!((e.code.as_str(), e.name.as_str()), ("AAA", "Gunung Uji A"));
        assert_eq!(e.level, Some(2));
        assert_eq!(e.notice_number.as_deref(), Some("202601010600"));
        assert_eq!(e.report_date.as_deref(), Some("2026-01-01"));
        assert_eq!((e.latitude, e.longitude), (Some(-7.5), Some(110.4)));
    }

    #[test]
    fn var_drops_the_sections_that_must_not_feed_models() {
        let body = testdata::var(&[("AAA", "Gunung Uji A", 1, "r")]);
        let json = serde_json::to_string(&parse_var(body.as_bytes()).unwrap()).unwrap();
        for banned in ["gempa", "visual", "klimatologi"] {
            assert!(!json.contains(banned), "{banned} ikut terurai: {json}");
        }
    }

    #[test]
    fn numeric_ids_are_kept_as_text() {
        let body = br#"[{"gunung_api":{"code":"AAA","nama":"Gunung Uji A"},
                         "laporan_terakhir":{"noticenumber":202601010600,"rekomendasi":"r"}}]"#;
        let var = parse_var(body).unwrap();
        assert_eq!(var[0].notice_number.as_deref(), Some("202601010600"));
        assert_eq!(var[0].latitude, None);
    }

    #[test]
    fn volcano_list_keeps_codes_coordinates_and_since() {
        let body = testdata::volcano_list(&[("AAA", "Gunung Uji A", 3)]);
        let list = parse_volcano_list(body.as_bytes()).unwrap();
        let v = &list[0];
        assert_eq!((v.code.as_str(), v.name.as_str()), ("AAA", "Gunung Uji A"));
        assert_eq!(v.smithsonian_id.as_deref(), Some("999001"));
        assert_eq!((v.latitude, v.longitude), (Some(-7.5), Some(110.4)));
        assert_eq!(v.level, Some(3));
        assert_eq!(v.since.as_deref(), Some("2026-01-01 00:00:00.000000"));
        assert_eq!(v.since_timezone.as_deref(), Some("Asia/Jakarta"));
    }

    #[test]
    fn press_releases_parse_with_and_without_a_volcano() {
        let body = testdata::press_releases(&[
            ("p2", "Laporan Uji 2", Some("AAA")),
            ("p1", "Laporan Uji 1", None),
        ]);
        let page = parse_press_releases(body.as_bytes()).unwrap();
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].id, "p2");
        assert_eq!(page.items[0].route, "laporan-p2");
        assert_eq!(page.items[0].volcano_code.as_deref(), Some("AAA"));
        assert_eq!(page.items[1].volcano_code, None);
        assert_eq!(page.total, Some(2));
    }

    #[test]
    fn ven_detail_keeps_level_and_recommendation_verbatim() {
        let body = testdata::ven_detail(UUID_A, "Level II (Waspada)", "Radius 2 km.\n");
        let ven = parse_ven_detail(body.as_bytes()).unwrap();
        assert_eq!(ven.id, UUID_A);
        assert_eq!(ven.code, "AAA");
        assert_eq!(ven.activity_level.as_deref(), Some("Level II (Waspada)"));
        assert_eq!(ven.recommendation.as_deref(), Some("Radius 2 km.\n"));
        assert_eq!(
            ven.iso_datetime.as_deref(),
            Some("2026-01-01T10:00:00+07:00")
        );
    }

    #[test]
    fn unsuccessful_ven_answer_is_a_parse_error() {
        assert!(matches!(
            parse_ven_detail(br#"{"success":false,"data":null}"#),
            Err(MagmaError::Parse(_))
        ));
    }

    #[test]
    fn malformed_bodies_are_parse_errors() {
        for body in [&b"<html>"[..], b"{}", b"[1,2]"] {
            assert!(matches!(StatusDate::parse(body), Err(MagmaError::Parse(_))));
        }
        assert!(matches!(
            parse_var(br#"{"x":1}"#),
            Err(MagmaError::Parse(_))
        ));
        assert!(matches!(
            parse_volcano_list(b"[{}]"),
            Err(MagmaError::Parse(_))
        ));
        assert!(matches!(
            parse_press_releases(b"[]"),
            Err(MagmaError::Parse(_))
        ));
    }
}
