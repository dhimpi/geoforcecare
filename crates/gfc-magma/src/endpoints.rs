//! Allow-list of the endpoints in the official documentation (Postman collection
//! "MAGMA - OPEN API v2 (Public)", read 2026-12-10, see ADR-0003). The client
//! refuses any path that matches none of these templates (KTK §5.1).

/// Whether an endpoint needs the bearer token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// `Authorization: Bearer <token>` (every `/api/v2/**` endpoint).
    Bearer,
    /// No token (Geospatial API and CAP).
    Public,
}

/// One documented endpoint. `{name}` segments are path variables.
#[derive(Debug)]
pub struct Endpoint {
    /// Path template, e.g. `/api/v2/volcano/var/{code}`.
    pub template: &'static str,
    /// Token requirement.
    pub auth: Auth,
    /// Folder in the documentation.
    pub group: &'static str,
    /// Request name in the documentation.
    pub name: &'static str,
}

const fn ep(
    template: &'static str,
    auth: Auth,
    group: &'static str,
    name: &'static str,
) -> Endpoint {
    Endpoint {
        template,
        auth,
        group,
        name,
    }
}

use Auth::{Bearer, Public as Open};

/// Login endpoint (POST, credentials in the query string). Used only by the client.
pub(crate) const LOGIN_PATH: &str = "/api/login/stakeholder";

/// Every documented GET endpoint. Literal templates come before parameterised
/// ones with the same prefix, so `/latest` and `/filter` resolve to their own entry.
pub const DOCUMENTED: &[Endpoint] = &[
    ep(
        "/api/v2/press-release",
        Bearer,
        "Status dan Informasi",
        "Daftar Laporan Khusus",
    ),
    ep(
        "/api/v2/press-release/{route}",
        Bearer,
        "Status dan Informasi",
        "Detail Laporan Khusus",
    ),
    ep(
        "/api/v2/volcano/list",
        Bearer,
        "Status dan Informasi",
        "Daftar Gunung Api Aktif",
    ),
    ep(
        "/api/v2/volcano/list/status",
        Bearer,
        "Status dan Informasi",
        "Tingkat Aktivitas Gunung Api",
    ),
    ep(
        "/api/v2/volcano/list/status-date",
        Bearer,
        "Status dan Informasi",
        "Tingkat Aktivitas Gunung Api dan Tanggal Berlaku",
    ),
    ep(
        "/api/v2/home/esdm",
        Bearer,
        "Status dan Informasi",
        "Highlights",
    ),
    ep(
        "/api/v2/volcano/var",
        Bearer,
        "Gunung Api / VAR",
        "Daftar Laporan",
    ),
    ep(
        "/api/v2/volcano/var/filter",
        Bearer,
        "Gunung Api / VAR",
        "Cari Laporan",
    ),
    ep(
        "/api/v2/volcano/var/{code}",
        Bearer,
        "Gunung Api / VAR",
        "Laporan Aktivitas per Gunung Api",
    ),
    ep(
        "/api/v2/volcano/var/{code}/{noticenumber}",
        Bearer,
        "Gunung Api / VAR",
        "Laporan Aktivitas by Code dan Noticenumber",
    ),
    ep(
        "/api/v2/volcano/ven",
        Bearer,
        "Gunung Api / VEN",
        "Daftar Kejadian Letusan",
    ),
    ep(
        "/api/v2/volcano/ven/latest",
        Bearer,
        "Gunung Api / VEN",
        "Kejadian Letusan Terkini",
    ),
    ep(
        "/api/v2/volcano/ven/filter",
        Bearer,
        "Gunung Api / VEN",
        "Cari Kejadian Letusan",
    ),
    ep(
        "/api/v2/volcano/ven/{id}",
        Bearer,
        "Gunung Api / VEN",
        "Data per Kejadian Letusan",
    ),
    ep(
        "/api/v2/volcano/vona",
        Bearer,
        "Gunung Api / VONA",
        "Daftar VONA",
    ),
    ep(
        "/api/v2/volcano/vona/latest",
        Bearer,
        "Gunung Api / VONA",
        "VONA Terkini",
    ),
    ep(
        "/api/v2/volcano/vona/filter",
        Bearer,
        "Gunung Api / VONA",
        "Cari VONA",
    ),
    ep(
        "/api/v2/volcano/vona/{uuid}",
        Bearer,
        "Gunung Api / VONA",
        "VONA by ID",
    ),
    ep(
        "/api/v2/volcano/visual",
        Bearer,
        "Gunung Api / Visual",
        "Visual Monitoring",
    ),
    ep(
        "/api/v2/volcano/visual/{id}/detail",
        Bearer,
        "Gunung Api / Visual",
        "Visual by ID",
    ),
    ep(
        "/api/v2/volcano/helicorder",
        Bearer,
        "Gunung Api / Seismik",
        "Helicorder",
    ),
    ep(
        "/api/v2/volcano/helicorder/{scnl}/detail",
        Bearer,
        "Gunung Api / Seismik",
        "Render",
    ),
    ep(
        "/api/v2/ground-movement",
        Bearer,
        "Gerakan Tanah",
        "Daftar Tanggapan Gerakan Tanah",
    ),
    ep(
        "/api/v2/ground-movement/latest",
        Bearer,
        "Gerakan Tanah",
        "Tanggapan Kejadian Terkini",
    ),
    ep(
        "/api/v2/ground-movement/filter",
        Bearer,
        "Gerakan Tanah",
        "Cari Tanggapan Kejadian",
    ),
    ep(
        "/api/v2/ground-movement/{id}",
        Bearer,
        "Gerakan Tanah",
        "Gerakan Tanah by ID",
    ),
    ep(
        "/api/v2/earthquake-tsunami",
        Bearer,
        "Gempa Bumi",
        "Daftar Kajian Gempa Bumi",
    ),
    ep(
        "/api/v2/earthquake-tsunami/latest",
        Bearer,
        "Gempa Bumi",
        "Kejadian Gempa Bumi Terkini",
    ),
    ep(
        "/api/v2/earthquake-tsunami/filter",
        Bearer,
        "Gempa Bumi",
        "Cari Kejadian Gempa Bumi",
    ),
    ep(
        "/api/v2/earthquake-tsunami/{id}",
        Bearer,
        "Gempa Bumi",
        "Gempa by ID",
    ),
    ep(
        "/api/v2/geohazard-dashboard/gunung-api",
        Bearer,
        "Geohazard Dashboard",
        "Tingkat Aktivitas Gunung Api",
    ),
    ep(
        "/api/v2/geohazard-dashboard/rektek",
        Bearer,
        "Geohazard Dashboard",
        "Rekomendasi Teknis",
    ),
    ep(
        "/api/v2/geohazard-dashboard/statistics",
        Bearer,
        "Geohazard Dashboard",
        "Statistics",
    ),
    ep(
        "/api/v2/area/provinces",
        Bearer,
        "Wilayah Administratif",
        "Daftar Provinsi",
    ),
    ep(
        "/api/v2/area/provinces/{id}/cities",
        Bearer,
        "Wilayah Administratif",
        "Daftar Kabupaten dan Kota",
    ),
    ep(
        "/api/v2/area/cities/{id}/districts",
        Bearer,
        "Wilayah Administratif",
        "Daftar Kecamatan",
    ),
    ep(
        "/api/public/geohazard/my-location",
        Open,
        "Geospatial API",
        "Geohazard Location Awareness",
    ),
    ep(
        "/api/public/geohazard/map-layer/wms",
        Open,
        "Geospatial API",
        "WMS Layer",
    ),
    ep(
        "/api/public/geohazard/map-layer/layers",
        Open,
        "Geospatial API",
        "Workspaces & Layers",
    ),
    ep(
        "/api/public/cap/feed",
        Open,
        "Common Alerting Protocol (CAP)",
        "Feed",
    ),
    ep(
        "/api/public/cap/vona/latest/{smithsonianId}",
        Open,
        "Common Alerting Protocol (CAP)",
        "VONA by Volcano",
    ),
    ep(
        "/api/public/cap/vona/{noticeNumber}",
        Open,
        "Common Alerting Protocol (CAP)",
        "VONA by Notice Number",
    ),
    ep(
        "/api/public/cap/ven/{uuid}",
        Open,
        "Common Alerting Protocol (CAP)",
        "VEN by UUID",
    ),
];

/// The path part of `path_and_query` (everything before `?`).
pub(crate) fn path_of(path_and_query: &str) -> &str {
    path_and_query
        .split_once('?')
        .map_or(path_and_query, |(p, _)| p)
}

/// Finds the documented endpoint for `path` (no query string), if any.
pub fn match_documented(path: &str) -> Option<&'static Endpoint> {
    DOCUMENTED
        .iter()
        .find(|e| matches_template(e.template, path))
}

fn matches_template(template: &str, path: &str) -> bool {
    let mut t = template.split('/');
    let mut p = path.split('/');
    loop {
        match (t.next(), p.next()) {
            (None, None) => return true,
            (Some(ts), Some(ps)) if ts.starts_with('{') => {
                if !is_path_value(ps) {
                    return false;
                }
            }
            (Some(ts), Some(ps)) if ts == ps => {}
            _ => return false,
        }
    }
}

/// A path-variable value: non-empty, no traversal, only unreserved URL characters.
fn is_path_value(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.~:".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documentation_lists_43_get_endpoints() {
        assert_eq!(DOCUMENTED.len(), 43);
        assert_eq!(
            DOCUMENTED.iter().filter(|e| e.auth == Auth::Public).count(),
            7
        );
    }

    #[test]
    fn every_template_matches_an_instance_of_itself() {
        for e in DOCUMENTED {
            let instance = e
                .template
                .split('/')
                .map(|s| if s.starts_with('{') { "KRA" } else { s })
                .collect::<Vec<_>>()
                .join("/");
            assert!(
                match_documented(&instance).is_some(),
                "{} tidak cocok",
                e.template
            );
        }
    }

    #[test]
    fn camera_ids_with_colons_are_accepted() {
        // Visual IDs look like `AMB:PAMB:CCTV:0`; ':' is a valid path character.
        assert_eq!(
            match_documented("/api/v2/volcano/visual/AMB:PAMB:CCTV:0/detail")
                .unwrap()
                .name,
            "Visual by ID"
        );
    }

    #[test]
    fn literal_routes_win_over_path_variables() {
        assert_eq!(
            match_documented("/api/v2/volcano/ven/latest").unwrap().name,
            "Kejadian Letusan Terkini"
        );
        assert_eq!(
            match_documented("/api/v2/volcano/var/filter").unwrap().name,
            "Cari Laporan"
        );
        assert_eq!(
            match_documented("/api/v2/volcano/var/KRA").unwrap().name,
            "Laporan Aktivitas per Gunung Api"
        );
    }

    #[test]
    fn undocumented_or_tricky_paths_are_refused() {
        for path in [
            "/api/v2/volcano/rahasia",
            "/api/v3/volcano/list",
            "/api/v2/volcano/var/KRA/1/2",
            "/api/v2/volcano/var/..",
            "/api/v2/volcano/var/",
            "/api/v2/ground-movement/a%2Fb",
            "/api/v2/volcano/visual/a b/detail",
            "/api/login/stakeholder",
            "api/v2/volcano/list",
        ] {
            assert!(
                match_documented(path).is_none(),
                "{path} seharusnya ditolak"
            );
        }
    }
}
