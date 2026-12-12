//! Synthetic payloads in the shapes of real MAGMA responses, for tests only.
//! Names, codes and texts are invented; no real MAGMA data is committed.

use serde_json::{Value, json};

pub const UUID_A: &str = "00000000-0000-4000-8000-00000000000a";
pub const UUID_B: &str = "00000000-0000-4000-8000-00000000000b";
pub const UUID_C: &str = "00000000-0000-4000-8000-00000000000c";

/// Level text in MAGMA's format.
pub fn level_text(level: i64) -> &'static str {
    match level {
        1 => "Level I (Normal)",
        2 => "Level II (Waspada)",
        3 => "Level III (Siaga)",
        _ => "Level IV (Awas)",
    }
}

/// `/api/v2/volcano/list/status-date`: `(name, level, date)`.
pub fn status_date(volcanoes: &[(&str, i64, &str)]) -> String {
    let groups: Vec<Value> = (1..=4)
        .map(|level| {
            let list: Vec<Value> = volcanoes
                .iter()
                .filter(|v| v.1 == level)
                .map(|(name, _, date)| json!({ "name": name, "date": date }))
                .collect();
            json!({
                "level": level,
                "status": level_text(level),
                "jumlah": list.len(),
                "daftar_gunungapi": list,
            })
        })
        .collect();
    json!({ "url": "https://contoh.invalid/status", "latest": groups }).to_string()
}

/// `/api/v2/volcano/var`: `(code, name, level, recommendation)`.
pub fn var(entries: &[(&str, &str, i64, &str)]) -> String {
    let list: Vec<Value> = entries
        .iter()
        .map(|(code, name, level, recommendation)| {
            json!({
                "gunung_api": {
                    "code": code, "nama": name, "deskripsi": "sintetis", "status": level,
                    "koordinat": { "latitude": -7.5, "longitude": 110.4 },
                    "elevation": 2968.0
                },
                "laporan_terakhir": {
                    "noticenumber": "202601010600",
                    "tanggal": "2026-01-01",
                    "dibuat_oleh": "Petugas Uji",
                    "visual": { "deskripsi": "v", "lainnya": "l", "foto": "f" },
                    "klimatologi": { "deskripsi": "k" },
                    "gempa": { "deskripsi": ["g"], "grafik": "x" },
                    "rekomendasi": recommendation
                },
                "url": "https://contoh.invalid/var",
                "share": { "url": "u", "description": "d", "photo": "p" }
            })
        })
        .collect();
    Value::Array(list).to_string()
}

/// `/api/v2/volcano/list`: `(code, name, level)`.
pub fn volcano_list(entries: &[(&str, &str, i64)]) -> String {
    let list: Vec<Value> = entries
        .iter()
        .map(|(code, name, level)| {
            json!({
                "ga_code": code, "smithsonian_id": 999_001, "ga_nama_gapi": name,
                "ga_kab_gapi": "Kabupaten Uji", "ga_prov_gapi": "Provinsi Uji",
                "ga_koter_gapi": "Kota Uji", "ga_elev_gapi": 2968.0,
                "ga_lon_gapi": 110.4, "ga_lat_gapi": -7.5, "ga_status": level,
                "has_vona": false, "url": "https://contoh.invalid/list",
                "since": { "date": "2026-01-01 00:00:00.000000", "timezone_type": 3, "timezone": "Asia/Jakarta" }
            })
        })
        .collect();
    Value::Array(list).to_string()
}

/// `/api/v2/press-release`: `(id, title, volcano code)`, newest first.
pub fn press_releases(items: &[(&str, &str, Option<&str>)]) -> String {
    let data: Vec<Value> = items
        .iter()
        .map(|(id, title, code)| {
            json!({
                "id": id, "title": title, "route": format!("laporan-{id}"),
                "letter_number": "B-0001/GL.03/BGV/2026", "date": "2026-01-01T00:00:00Z",
                "author": "Petugas Uji",
                "volcano": code.map(|c| json!({ "code": c, "name": "Gunung Uji" })),
                "thumbnail": "t", "detail_url": "https://contoh.invalid/press"
            })
        })
        .collect();
    json!({
        "data": data,
        "links": { "first": "f", "last": "l", "prev": null, "next": null },
        "meta": { "current_page": 1, "last_page": 1, "per_page": 15, "total": items.len() }
    })
    .to_string()
}

/// `/api/public/cap/feed`: Atom entries with the given ids, newest first.
pub fn cap_feed(ids: &[&str]) -> String {
    let entries: String = ids
        .iter()
        .map(|id| {
            format!(
                "<entry><id>{id}</id><title>Gunung Uji — Volcanic Eruption</title>\
                 <updated>2026-01-01T10:00:00+07:00</updated>\
                 <link rel=\"alternate\" type=\"application/xml\" href=\"https://contoh.invalid/cap\"/>\
                 <summary>sintetis</summary></entry>"
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <feed xmlns=\"http://www.w3.org/2005/Atom\"><id>urn:magma:cap:feed</id>\
         <title>Uji</title><updated>2026-01-01T10:00:00+07:00</updated>{entries}</feed>"
    )
}

/// `/api/public/cap/ven/{uuid}`: a CAP 1.2 alert with two closed polygons.
pub fn cap_alert(uuid: &str, level: &str, instruction: &str) -> String {
    let instruction = xml_escape(instruction);
    let level = xml_escape(level);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <alert xmlns=\"urn:oasis:names:tc:emergency:cap:1.2\">\
         <identifier>{uuid}</identifier><sender>contoh.invalid</sender>\
         <sent>2026-01-01T10:00:00+07:00</sent><status>Actual</status><msgType>Alert</msgType>\
         <scope>Public</scope><info><language>id-ID</language><category>Geo</category>\
         <event>Volcanic Eruption</event><urgency>Expected</urgency><severity>Severe</severity>\
         <certainty>Observed</certainty><effective>2026-01-01T10:00:00+07:00</effective>\
         <expires>2026-01-01T16:00:00+07:00</expires><senderName>Pengirim Uji</senderName>\
         <headline>Gunung Uji — Volcanic Eruption — {level}</headline>\
         <description>sintetis</description><instruction>{instruction}</instruction>\
         <web>https://contoh.invalid/ven</web>\
         <parameter><valueName>alert_level</valueName><value>{level}</value></parameter>\
         <parameter><valueName>ash_height_m</valueName><value>0</value></parameter>\
         <area><areaDesc>Gunung Uji (Kabupaten Uji)</areaDesc>\
         <polygon>-7.5,110.4 -7.4,110.5 -7.6,110.5 -7.5,110.4</polygon>\
         <polygon>-7.5,110.4 -7.45,110.45 -7.55,110.45 -7.5,110.4</polygon>\
         <geocode><valueName>smithsonian</valueName><value>999001</value></geocode>\
         </area></info></alert>"
    )
}

/// `/api/v2/volcano/ven/{id}`.
pub fn ven_detail(uuid: &str, level: &str, recommendation: &str) -> String {
    json!({
        "success": true,
        "data": {
            "id": uuid, "code_ga": "AAA", "nama_gunung_api": "Gunung Uji A",
            "latitude": -7.5, "longitude": 110.4, "elevation": 2968.0,
            "local_date": "2026-01-01", "local_time": "10:00:00",
            "local_datetime": "2026-01-01 10:00:00", "time_zone": "WIB",
            "iso_datetime": "2026-01-01T10:00:00+07:00", "foto": "f",
            "tingkat_aktivitas": level, "rekomendasi": recommendation,
            "deskripsi": { "visual": "v", "instrumental": "i" },
            "pelapor": "Petugas Uji",
            "share": { "url": "u", "description": "d", "photo": "p" }
        }
    })
    .to_string()
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
