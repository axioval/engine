//! The coordinate reference system a file states, by its EPSG codes.
//!
//! A cloud states it as well-known text (LAS 1.4, E57) or as `GeoTIFF` keys
//! (LAS). Either is read into one name [`ReferenceSystem`] reads
//! (`EPSG:25832+7837`), from the authority codes it states and nothing else:
//! a system described without a code is not guessed from its name or
//! parameters. A unit stated beside the code that is not the metre is
//! refused, since the code says metres.

use axioval_engine::ReferenceSystem;

/// The longest well-known text read, and how deep it may nest.
const MOST_TEXT: usize = 1 << 20;
const DEEPEST: usize = 32;

/// What a file states of its coordinate reference system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stated {
    /// Nothing.
    Nothing,
    /// The system by its EPSG codes, as [`ReferenceSystem::parse`] reads it.
    Codes(String),
    /// Coordinates in another unit than metres.
    OtherUnit,
    /// Something, but no system by a code, and why.
    Unreadable(String),
}

/// One node of well-known text: `KEYWORD[child, …]`, a quoted text or a
/// bare value.
#[derive(Debug, PartialEq)]
enum Node {
    Keyword(String, Vec<Node>),
    Value(String),
}

impl Node {
    fn children(&self) -> &[Node] {
        match self {
            Self::Keyword(_, children) => children,
            Self::Value(_) => &[],
        }
    }

    fn is(&self, names: &[&str]) -> bool {
        matches!(self, Self::Keyword(name, _) if names.contains(&name.as_str()))
    }

    fn child(&self, names: &[&str]) -> Option<&Node> {
        self.children().iter().find(|child| child.is(names))
    }

    fn value(&self, index: usize) -> Option<&str> {
        match self.children().get(index)? {
            Self::Value(value) => Some(value),
            Self::Keyword(..) => None,
        }
    }

    /// The EPSG code the node itself states.
    fn code(&self) -> Option<u32> {
        let id = self.child(&["AUTHORITY", "ID"])?;
        (id.value(0)?.eq_ignore_ascii_case("EPSG"))
            .then(|| id.value(1)?.parse().ok())
            .flatten()
    }

    /// Whether the unit the node itself states is another than the metre.
    fn other_unit(&self) -> bool {
        self.child(&["UNIT", "LENGTHUNIT"]).is_some_and(|unit| {
            unit.value(1).and_then(|factor| factor.parse::<f64>().ok()) != Some(1.0)
        })
    }
}

struct Text<'a> {
    rest: &'a str,
}

impl Text<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn node(&mut self, depth: usize) -> Option<Node> {
        if depth > DEEPEST {
            return None;
        }
        self.skip();
        if let Some(after) = self.rest.strip_prefix('"') {
            // A doubled quote stands for one.
            let mut value = String::new();
            let mut parts = after;
            loop {
                let end = parts.find('"')?;
                value.push_str(&parts[..end]);
                parts = &parts[end + 1..];
                let Some(more) = parts.strip_prefix('"') else {
                    break;
                };
                value.push('"');
                parts = more;
            }
            self.rest = parts;
            return Some(Node::Value(value));
        }
        let end = self
            .rest
            .find(['[', '(', ']', ')', ',', '"'])
            .unwrap_or(self.rest.len());
        let word = self.rest[..end].trim().to_owned();
        self.rest = &self.rest[end..];
        if word.is_empty() {
            return None;
        }
        if !self.rest.starts_with(['[', '(']) {
            return Some(Node::Value(word));
        }
        self.rest = &self.rest[1..];
        let mut children = Vec::new();
        loop {
            children.push(self.node(depth + 1)?);
            self.skip();
            let closed = self.rest.starts_with([']', ')']);
            if !closed && !self.rest.starts_with(',') {
                return None;
            }
            self.rest = &self.rest[1..];
            if closed {
                return Some(Node::Keyword(word.to_ascii_uppercase(), children));
            }
        }
    }
}

const PROJECTED: &[&str] = &["PROJCS", "PROJCRS", "PROJECTEDCRS"];
const VERTICAL: &[&str] = &["VERT_CS", "VERTCRS", "VERTICALCRS"];
const COMPOUND: &[&str] = &["COMPD_CS", "COMPOUNDCRS"];

/// The system `text` states: well-known text, or a name
/// [`ReferenceSystem::parse`] reads as it is.
pub(crate) fn from_text(text: &str) -> Stated {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if text.is_empty() {
        return Stated::Nothing;
    }
    if text.len() > MOST_TEXT {
        return Stated::Unreadable("its coordinate reference system is over 1 MiB of text".into());
    }
    if ReferenceSystem::parse(text).is_some() {
        return Stated::Codes(text.to_owned());
    }
    let mut parser = Text { rest: text };
    let root = parser.node(0).filter(|_| {
        parser.skip();
        parser.rest.is_empty()
    });
    let Some(root) = root else {
        return Stated::Unreadable(
            "its coordinate reference system is no well-known text that can be read".into(),
        );
    };
    let (plan, height) = if root.is(COMPOUND) {
        (root.child(PROJECTED), root.child(VERTICAL))
    } else {
        (Some(&root).filter(|root| root.is(PROJECTED)), None)
    };
    let Some(plan) = plan else {
        return Stated::Unreadable("its coordinate reference system is no projected one".into());
    };
    if plan.other_unit() || height.is_some_and(Node::other_unit) {
        return Stated::OtherUnit;
    }
    let Some(code) = plan.code() else {
        return Stated::Unreadable(
            "its coordinate reference system is described without an EPSG code".into(),
        );
    };
    codes(code, height.and_then(Node::code))
}

fn codes(plan: u32, height: Option<u32>) -> Stated {
    Stated::Codes(match height {
        Some(height) => format!("EPSG:{plan}+{height}"),
        None => format!("EPSG:{plan}"),
    })
}

/// The `GeoTIFF` keys read, and the unit code of the metre.
const PROJECTED_KEY: u16 = 3072;
const PLAN_UNIT_KEY: u16 = 3076;
const VERTICAL_KEY: u16 = 4096;
const HEIGHT_UNIT_KEY: u16 = 4099;
const METRE: u16 = 9001;
const USER_DEFINED: u16 = 32767;

/// The system a `GeoKeyDirectoryTag` record states.
pub(crate) fn from_geo_keys(record: &[u8]) -> Stated {
    let words: Vec<u16> = record
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let (header, entries) = words.as_chunks::<4>();
    let _ = entries;
    let Some(([_, _, _, count], keys)) = header.split_first() else {
        return Stated::Unreadable("its GeoTIFF keys are cut short".into());
    };
    if keys.len() < usize::from(*count) {
        return Stated::Unreadable("its GeoTIFF keys are cut short".into());
    }
    let key = |wanted: u16| {
        keys[..usize::from(*count)]
            .iter()
            // Location 0: the value itself stands in the entry.
            .find(|[key, location, ..]| *key == wanted && *location == 0)
            .map(|[.., value]| *value)
            .filter(|value| *value != 0)
    };
    let other = |unit: u16| key(unit).is_some_and(|unit| unit != METRE);
    if other(PLAN_UNIT_KEY) || other(HEIGHT_UNIT_KEY) {
        return Stated::OtherUnit;
    }
    match key(PROJECTED_KEY) {
        None => Stated::Unreadable("its GeoTIFF keys name no projected system".into()),
        Some(USER_DEFINED) => Stated::Unreadable(
            "its coordinate reference system is described without an EPSG code".into(),
        ),
        Some(plan) => codes(
            u32::from(plan),
            key(VERTICAL_KEY)
                .filter(|code| *code != USER_DEFINED)
                .map(u32::from),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTM: &str = r#"PROJCS["ETRS89 / UTM zone 32N",GEOGCS["ETRS89",DATUM["x",
        SPHEROID["GRS 1980",6378137,298.257222101,AUTHORITY["EPSG","7019"]]],
        UNIT["degree",0.0174532925199433],AUTHORITY["EPSG","4258"]],
        UNIT["metre",1,AUTHORITY["EPSG","9001"]],AUTHORITY["EPSG","25832"]]"#;

    #[test]
    fn a_system_is_read_by_its_own_code_never_a_parts() {
        assert_eq!(from_text(UTM), Stated::Codes("EPSG:25832".into()));
        let uncoded = UTM.replace(r#",AUTHORITY["EPSG","25832"]]"#, "]");
        assert!(matches!(from_text(&uncoded), Stated::Unreadable(why) if why.contains("EPSG")));
        let compound = format!(
            r#"COMPD_CS["both",{UTM},VERT_CS["DHHN2016 height",VERT_DATUM["d",2005],
            UNIT["metre",1],AUTHORITY["EPSG","7837"]]]"#
        );
        assert_eq!(
            from_text(&compound),
            Stated::Codes("EPSG:25832+7837".into())
        );
        let second = r#"PROJCRS["a ""b"" [c",BASEGEOGCRS["g",ID["EPSG",4258]],
            CS[Cartesian,2],LENGTHUNIT["metre",1.0],ID["EPSG",25833]]"#;
        assert_eq!(from_text(second), Stated::Codes("EPSG:25833".into()));
        assert_eq!(from_text(" EPSG:7415\0"), Stated::Codes("EPSG:7415".into()));
        assert_eq!(from_text("\0 "), Stated::Nothing);
    }

    #[test]
    fn another_unit_or_a_malformed_text_is_unreadable() {
        let feet = UTM.replace(r#"UNIT["metre",1,"#, r#"UNIT["foot",0.3048,"#);
        assert_eq!(from_text(&feet), Stated::OtherUnit);
        let deep = "A[".repeat(100_000);
        for text in [
            "PROJCS[",
            "PROJCS[\"a",
            "PROJCS[]",
            "local grid",
            &UTM[..40],
            &deep,
            r#"GEOGCS["WGS 84",AUTHORITY["EPSG","4326"]]"#,
        ] {
            assert!(
                matches!(from_text(text), Stated::Unreadable(_)),
                "{text:.40}"
            );
        }
    }

    #[test]
    fn geotiff_keys_are_read_by_code() {
        let record = |entries: &[[u16; 4]]| -> Vec<u8> {
            let count = u16::try_from(entries.len()).unwrap();
            std::iter::once([1, 1, 0, count])
                .chain(entries.iter().copied())
                .flatten()
                .flat_map(u16::to_le_bytes)
                .collect()
        };
        let plan = [3072, 0, 1, 25832];
        assert_eq!(
            from_geo_keys(&record(&[plan, [3076, 0, 1, 9001], [4096, 0, 1, 7837]])),
            Stated::Codes("EPSG:25832+7837".into())
        );
        assert_eq!(
            from_geo_keys(&record(&[plan])),
            Stated::Codes("EPSG:25832".into())
        );
        assert_eq!(
            from_geo_keys(&record(&[plan, [3076, 0, 1, 9002]])),
            Stated::OtherUnit
        );
        for refused in [
            record(&[[3072, 0, 1, 32767]]),
            record(&[]),
            record(&[plan])[..12].to_vec(),
            Vec::new(),
        ] {
            assert!(matches!(from_geo_keys(&refused), Stated::Unreadable(_)));
        }
    }
}
