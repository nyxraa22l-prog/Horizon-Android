//! The version history: one text file that also makes the GitHub release notes, so the update
//! list in the app and the release page always say the same.

/// What kind of change a line is.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    New,
    Fast,
    Fix,
}

impl Kind {
    /// The label as (English, Indonesian).
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Kind::New => ("New", "Baru"),
            Kind::Fast => ("Faster", "Lebih cepat"),
            Kind::Fix => ("Fixed", "Perbaikan"),
        }
    }
}

pub struct Note {
    pub kind: Kind,
    pub id: &'static str,
    pub en: &'static str,
}

pub struct Release {
    pub version: &'static str,
    pub date: &'static str,
    pub notes: Vec<Note>,
}

const SOURCE: &str = include_str!("../../assets/release_notes.txt");

/// Every version in the file, newest first.
pub fn releases() -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    for line in SOURCE.lines() {
        let head = line.strip_prefix("# ").filter(|head| head.contains('|'));
        if let Some(head) = head {
            let mut parts = head.split('|');
            out.push(Release {
                version: parts.next().unwrap_or("").trim(),
                date: parts.next().unwrap_or("").trim(),
                notes: Vec::new(),
            });
        } else if let Some(release) = out.last_mut() {
            let mut parts = line.split('|');
            let (Some(kind), Some(id), Some(en)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let kind = match kind.trim() {
                "new" => Kind::New,
                "fast" => Kind::Fast,
                "fix" => Kind::Fix,
                _ => continue,
            };
            release.notes.push(Note { kind, id: id.trim(), en: en.trim() });
        }
    }
    out
}

/// The lines of a release body from GitHub, with the kind when one starts with a known label.
pub fn parse_body(body: &str) -> Vec<(Option<Kind>, String)> {
    let mut rows = Vec::new();
    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("Unduh di ") || line.starts_with("LumiNyx Launcher") {
            continue;
        }
        let tagged = [Kind::New, Kind::Fast, Kind::Fix].into_iter().find_map(|kind| {
            let (en, id) = kind.label();
            [id, en].into_iter().find_map(|label| line.strip_prefix(label).and_then(|rest| rest.strip_prefix(':')).map(|rest| (kind, rest.trim())))
        });
        match tagged {
            Some((kind, text)) => rows.push((Some(kind), text.to_owned())),
            None => rows.push((None, line.trim_start_matches(['#', '-', '*', ' ']).to_owned())),
        }
    }
    rows
}
