//! CAP parsing (ADR-0004 §1): the Atom feed `/api/public/cap/feed` and CAP 1.2
//! alerts `/api/public/cap/ven/{uuid}`. Texts are kept verbatim; polygons are
//! parsed only when they are valid closed rings, never repaired or guessed.
//! Document type declarations are refused (no entity expansion).

use roxmltree::{Document, Node};
use serde::Serialize;

use crate::MagmaError;
use crate::config::is_uuid;

const ATOM_NS: &str = "http://www.w3.org/2005/Atom";
const CAP_NS: &str = "urn:oasis:names:tc:emergency:cap:1.2";

/// The CAP feed: newest entries first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CapFeed {
    /// Feed `updated`, verbatim.
    pub updated: Option<String>,
    /// Entries in feed order.
    pub entries: Vec<CapFeedEntry>,
}

/// One feed entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CapFeedEntry {
    /// Atom `id`, e.g. `urn:magma:ven:<uuid>`.
    pub id: String,
    /// What the entry announces.
    pub kind: CapEntryKind,
    /// Title, verbatim.
    pub title: Option<String>,
    /// Entry `updated`, verbatim.
    pub updated: Option<String>,
    /// `href` of the entry link.
    pub link: Option<String>,
    /// Summary, verbatim.
    pub summary: Option<String>,
}

/// Kind of a feed entry, from its `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CapEntryKind {
    /// Volcano Eruption Notice; `uuid` is canonical, so it is safe in a path.
    Ven {
        /// Event UUID.
        uuid: String,
    },
    /// Aviation notice (not used by GFC, ADR-0004 §1).
    Vona {
        /// Notice number.
        notice: String,
    },
    /// Anything else.
    Other,
}

/// A CAP 1.2 alert (first `info` block).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CapAlert {
    /// `identifier` (event UUID).
    pub identifier: String,
    /// `sender`.
    pub sender: Option<String>,
    /// `sent`, verbatim: the publication time.
    pub sent: String,
    /// `status`, e.g. "Actual".
    pub status: Option<String>,
    /// `msgType`, e.g. "Alert".
    pub msg_type: Option<String>,
    /// `event`.
    pub event: Option<String>,
    /// `effective`, verbatim.
    pub effective: Option<String>,
    /// `expires`, verbatim: end of the alert window.
    pub expires: Option<String>,
    /// `senderName`.
    pub sender_name: Option<String>,
    /// `headline`, verbatim.
    pub headline: Option<String>,
    /// `description`, verbatim.
    pub description: Option<String>,
    /// `instruction` (the recommendation), byte for byte.
    pub instruction: Option<String>,
    /// `web`.
    pub web: Option<String>,
    /// Parameter `alert_level`, verbatim.
    pub alert_level: Option<String>,
    /// Hazard areas.
    pub areas: Vec<CapArea>,
}

/// One CAP `area`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CapArea {
    /// `areaDesc`, verbatim.
    pub area_desc: Option<String>,
    /// Valid polygons (closed rings of ≥ 4 points).
    pub polygons: Vec<Vec<LatLon>>,
    /// Polygons that were not valid rings and were dropped (show "perlu verifikasi manual").
    pub invalid_polygons: usize,
    /// Geocode `smithsonian`, verbatim.
    pub smithsonian: Option<String>,
}

/// A WGS 84 point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LatLon {
    /// Latitude, degrees.
    pub lat: f64,
    /// Longitude, degrees.
    pub lon: f64,
}

/// Parses the Atom feed.
pub fn parse_feed(body: &[u8]) -> Result<CapFeed, MagmaError> {
    let doc = document(body)?;
    let feed = root(&doc, ATOM_NS, "feed")?;
    let entries = children(feed, ATOM_NS, "entry")
        .map(|entry| {
            let id = child_trimmed(entry, ATOM_NS, "id")
                .ok_or_else(|| MagmaError::Parse("entri feed CAP tanpa <id>".into()))?;
            Ok(CapFeedEntry {
                kind: entry_kind(&id),
                title: child_text(entry, ATOM_NS, "title"),
                updated: child_trimmed(entry, ATOM_NS, "updated"),
                link: child(entry, ATOM_NS, "link")
                    .and_then(|l| l.attribute("href"))
                    .map(str::to_owned),
                summary: child_text(entry, ATOM_NS, "summary"),
                id,
            })
        })
        .collect::<Result<Vec<_>, MagmaError>>()?;
    Ok(CapFeed {
        updated: child_trimmed(feed, ATOM_NS, "updated"),
        entries,
    })
}

/// Parses a CAP 1.2 alert.
pub fn parse_alert(body: &[u8]) -> Result<CapAlert, MagmaError> {
    let doc = document(body)?;
    let alert = root(&doc, CAP_NS, "alert")?;
    let required = |name: &str| {
        child_trimmed(alert, CAP_NS, name)
            .ok_or_else(|| MagmaError::Parse(format!("CAP tanpa <{name}>")))
    };
    let identifier = required("identifier")?;
    let sent = required("sent")?;
    let info =
        child(alert, CAP_NS, "info").ok_or_else(|| MagmaError::Parse("CAP tanpa <info>".into()))?;
    Ok(CapAlert {
        identifier,
        sender: child_trimmed(alert, CAP_NS, "sender"),
        sent,
        status: child_trimmed(alert, CAP_NS, "status"),
        msg_type: child_trimmed(alert, CAP_NS, "msgType"),
        event: child_text(info, CAP_NS, "event"),
        effective: child_trimmed(info, CAP_NS, "effective"),
        expires: child_trimmed(info, CAP_NS, "expires"),
        sender_name: child_text(info, CAP_NS, "senderName"),
        headline: child_text(info, CAP_NS, "headline"),
        description: child_text(info, CAP_NS, "description"),
        instruction: child_text(info, CAP_NS, "instruction"),
        web: child_trimmed(info, CAP_NS, "web"),
        alert_level: named_value(info, "parameter", "alert_level"),
        areas: children(info, CAP_NS, "area").map(parse_area).collect(),
    })
}

/// Parses a CAP polygon: whitespace-separated `lat,lon` pairs forming a closed
/// ring of at least 4 points within WGS 84 ranges. `None` for anything else.
pub fn parse_polygon(text: &str) -> Option<Vec<LatLon>> {
    let points = text
        .split_whitespace()
        .map(|pair| {
            let (lat, lon) = pair.split_once(',')?;
            let lat: f64 = lat.parse().ok()?;
            let lon: f64 = lon.parse().ok()?;
            ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon))
                .then_some(LatLon { lat, lon })
        })
        .collect::<Option<Vec<_>>>()?;
    (points.len() >= 4 && points.first() == points.last()).then_some(points)
}

fn parse_area(area: Node<'_, '_>) -> CapArea {
    let mut polygons = Vec::new();
    let mut invalid_polygons = 0;
    for polygon in children(area, CAP_NS, "polygon") {
        match parse_polygon(&text(polygon)) {
            Some(points) => polygons.push(points),
            None => invalid_polygons += 1,
        }
    }
    CapArea {
        area_desc: child_text(area, CAP_NS, "areaDesc"),
        polygons,
        invalid_polygons,
        smithsonian: named_value(area, "geocode", "smithsonian").map(|s| s.trim().to_owned()),
    }
}

fn entry_kind(id: &str) -> CapEntryKind {
    if let Some(uuid) = id.strip_prefix("urn:magma:ven:").filter(|u| is_uuid(u)) {
        return CapEntryKind::Ven {
            uuid: uuid.to_owned(),
        };
    }
    match id.strip_prefix("urn:magma:vona:") {
        Some(notice) if !notice.is_empty() => CapEntryKind::Vona {
            notice: notice.to_owned(),
        },
        _ => CapEntryKind::Other,
    }
}

/// Parses UTF-8 XML. roxmltree refuses DTDs by default, so no entity expansion.
fn document(body: &[u8]) -> Result<Document<'_>, MagmaError> {
    let text =
        std::str::from_utf8(body).map_err(|_| MagmaError::Parse("XML bukan UTF-8".into()))?;
    Document::parse(text).map_err(|e| MagmaError::Parse(format!("XML: {e}")))
}

fn root<'a, 'i>(doc: &'a Document<'i>, ns: &str, name: &str) -> Result<Node<'a, 'i>, MagmaError> {
    let root = doc.root_element();
    if is(root, ns, name) {
        Ok(root)
    } else {
        Err(MagmaError::Parse(format!(
            "elemen akar bukan <{name}> dengan namespace {ns}"
        )))
    }
}

fn is(node: Node<'_, '_>, ns: &str, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace() == Some(ns)
}

fn child<'a, 'i>(node: Node<'a, 'i>, ns: &str, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| is(*c, ns, name))
}

fn children<'a, 'i>(
    node: Node<'a, 'i>,
    ns: &'static str,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |c| is(*c, ns, name))
}

/// All text inside `node` (CDATA included), verbatim.
fn text(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect()
}

fn child_text(node: Node<'_, '_>, ns: &str, name: &str) -> Option<String> {
    child(node, ns, name).map(text)
}

/// For identifiers and timestamps: trimmed, and absent when empty.
fn child_trimmed(node: Node<'_, '_>, ns: &str, name: &str) -> Option<String> {
    child_text(node, ns, name)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// `value` of the first `element` (`parameter`, `geocode`) named `wanted`.
fn named_value(parent: Node<'_, '_>, element: &'static str, wanted: &str) -> Option<String> {
    children(parent, CAP_NS, element)
        .find(|p| child_text(*p, CAP_NS, "valueName").is_some_and(|n| n.trim() == wanted))
        .and_then(|p| child_text(p, CAP_NS, "value"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdata::{self, UUID_A, UUID_B};

    #[test]
    fn feed_lists_entries_in_order_with_their_kind() {
        let ven = format!("urn:magma:ven:{UUID_B}");
        let body = testdata::cap_feed(&[&ven, "urn:magma:vona:2026UJI0001", "urn:magma:lain:1"]);
        let feed = parse_feed(body.as_bytes()).unwrap();
        assert_eq!(feed.updated.as_deref(), Some("2026-01-01T10:00:00+07:00"));
        let kinds: Vec<CapEntryKind> = feed.entries.iter().map(|e| e.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                CapEntryKind::Ven {
                    uuid: UUID_B.into()
                },
                CapEntryKind::Vona {
                    notice: "2026UJI0001".into()
                },
                CapEntryKind::Other,
            ]
        );
        let first = &feed.entries[0];
        assert_eq!(first.id, ven);
        assert_eq!(
            first.title.as_deref(),
            Some("Gunung Uji — Volcanic Eruption")
        );
        assert_eq!(first.link.as_deref(), Some("https://contoh.invalid/cap"));
    }

    #[test]
    fn ven_entries_need_a_canonical_uuid() {
        let body = testdata::cap_feed(&["urn:magma:ven:bukan-uuid", "urn:magma:ven:../../x"]);
        let feed = parse_feed(body.as_bytes()).unwrap();
        assert_eq!(feed.entries.len(), 2);
        assert!(feed.entries.iter().all(|e| e.kind == CapEntryKind::Other));
    }

    #[test]
    fn alert_keeps_texts_verbatim_and_reads_polygons() {
        let instruction = "Radius 2 km & perluasan sektoral 3,5 km.\nJangan mendekati \"kawah\".";
        let body = testdata::cap_alert(UUID_A, "Level II (Waspada)", instruction);
        let alert = parse_alert(body.as_bytes()).unwrap();
        assert_eq!(alert.identifier, UUID_A);
        assert_eq!(alert.instruction.as_deref(), Some(instruction));
        assert_eq!(alert.alert_level.as_deref(), Some("Level II (Waspada)"));
        assert_eq!(alert.sent, "2026-01-01T10:00:00+07:00");
        assert_eq!(alert.expires.as_deref(), Some("2026-01-01T16:00:00+07:00"));
        let area = &alert.areas[0];
        assert_eq!(
            area.area_desc.as_deref(),
            Some("Gunung Uji (Kabupaten Uji)")
        );
        assert_eq!(area.polygons.len(), 2);
        assert_eq!(area.invalid_polygons, 0);
        assert_eq!(
            area.polygons[0][0],
            LatLon {
                lat: -7.5,
                lon: 110.4
            }
        );
        assert_eq!(area.smithsonian.as_deref(), Some("999001"));
    }

    #[test]
    fn polygons_must_be_closed_rings_within_range() {
        assert_eq!(
            parse_polygon(" -7.5,110.4 -7.4,110.5\n-7.6,110.5 -7.5,110.4 ").map(|p| p.len()),
            Some(4)
        );
        for bad in [
            "",
            "-7.5,110.4 -7.4,110.5 -7.5,110.4",
            "-7.5,110.4 -7.4,110.5 -7.6,110.5 -7.5,110.3",
            "-95,110 -7.4,110.5 -7.6,110.5 -95,110",
            "-7.5,190 -7.4,110.5 -7.6,110.5 -7.5,190",
            "a,b c,d e,f a,b",
            "NaN,1 1,1 2,2 NaN,1",
            "-7.5;110.4 -7.4;110.5 -7.6;110.5 -7.5;110.4",
        ] {
            assert!(parse_polygon(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn invalid_polygons_are_counted_not_guessed() {
        let body = testdata::cap_alert(UUID_A, "Level II (Waspada)", "r").replacen(
            "<polygon>",
            "<polygon>x,y ",
            1,
        );
        let alert = parse_alert(body.as_bytes()).unwrap();
        assert_eq!(alert.areas[0].polygons.len(), 1);
        assert_eq!(alert.areas[0].invalid_polygons, 1);
    }

    #[test]
    fn wrong_documents_are_parse_errors() {
        let feed = testdata::cap_feed(&[]);
        assert!(matches!(
            parse_alert(feed.as_bytes()),
            Err(MagmaError::Parse(_))
        ));
        let alert = testdata::cap_alert(UUID_A, "L", "r");
        assert!(matches!(
            parse_feed(alert.as_bytes()),
            Err(MagmaError::Parse(_))
        ));
        assert!(matches!(parse_feed(b"<feed>"), Err(MagmaError::Parse(_))));
        assert!(matches!(
            parse_feed(br#"<feed xmlns="urn:lain"/>"#),
            Err(MagmaError::Parse(_))
        ));
        let no_sent = alert.replace("<sent>2026-01-01T10:00:00+07:00</sent>", "");
        assert!(matches!(
            parse_alert(no_sent.as_bytes()),
            Err(MagmaError::Parse(_))
        ));
    }

    #[test]
    fn document_type_declarations_are_refused() {
        let bomb = r#"<?xml version="1.0"?><!DOCTYPE feed [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;&a;&a;">]><feed xmlns="http://www.w3.org/2005/Atom"><title>&b;</title></feed>"#;
        assert!(matches!(
            parse_feed(bomb.as_bytes()),
            Err(MagmaError::Parse(_))
        ));
    }
}
