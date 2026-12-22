//! Coordinate reference systems by their EPSG codes, strictly read.
//!
//! Two sources share a map only when both name one system. Names are
//! written in several forms (`EPSG:25832`, an OGC URN or URL, a compound of
//! a plan and a height system), so a name is read into the codes it states,
//! and one that is not surely such a form is not read at all
//! ([`ReferenceSystem::parse`]). No system is ever converted into another.
//!
//! What a code means is known here only for the systems listed: which
//! compound systems join which plan and height system
//! ([`ReferenceSystem::plan`], [`ReferenceSystem::height`]), and which plan
//! systems state easting before northing, in metres
//! ([`ReferenceSystem::metres_per_unit`]). A system not listed is never
//! guessed at.

/// The plan systems whose axes are easting then northing, in metres, as
/// inclusive ranges of EPSG codes.
const EAST_NORTH_METRES: &[(u32, u32)] = &[
    (2056, 2056),   // CH1903+ / LV95
    (2100, 2100),   // GGRS87 / Greek Grid
    (2154, 2154),   // RGF93 v1 / Lambert-93
    (3003, 3004),   // Monte Mario / Italy zones 1 and 2
    (3067, 3067),   // EUREF-FIN / TM35FIN(E,N)
    (3763, 3763),   // ETRS89 / Portugal TM06
    (3765, 3765),   // HTRS96 / Croatia TM
    (3794, 3794),   // Slovenia 1996 / Slovene National Grid
    (3812, 3812),   // ETRS89 / Belgian Lambert 2008
    (3942, 3950),   // RGF93 v1 / CC42 to CC50
    (4647, 4647),   // ETRS89 / UTM zone 32N (zE-N)
    (5243, 5243),   // ETRS89 / LCC Germany (E-N)
    (5514, 5514),   // S-JTSK / Krovak East North
    (5649, 5650),   // ETRS89 / UTM zones 31N and 33N (zE-N)
    (5676, 5679),   // DHDN / 3-degree Gauss-Kruger zones 2 to 5 (E-N)
    (21781, 21781), // CH1903 / LV03
    (23028, 23038), // ED50 / UTM zones 28N to 38N
    (23700, 23700), // HD72 / EOV
    (25828, 25837), // ETRS89 / UTM zones 28N to 37N
    (27700, 27700), // OSGB36 / British National Grid
    (28992, 28992), // Amersfoort / RD New
    (31370, 31370), // BD72 / Belgian Lambert 72
    (32601, 32660), // WGS 84 / UTM zones 1N to 60N
    (32701, 32760), // WGS 84 / UTM zones 1S to 60S
];

/// Compound systems: the code, its plan system and its height system.
const COMPOUND: &[(u32, u32, u32)] = &[
    (5554, 25831, 5783), // ETRS89 / UTM zone 31N + DHHN92 height
    (5555, 25832, 5783),
    (5556, 25833, 5783),
    (5698, 2154, 5720), // RGF93 v1 / Lambert-93 + NGF-IGN69 height
    (5699, 2154, 5721),
    (5971, 25831, 5941), // ETRS89 / UTM zone 31N + NN2000 height
    (5972, 25832, 5941),
    (5973, 25833, 5941),
    (6171, 25831, 5776), // ETRS89 / UTM zone 31N + NN54 height
    (6172, 25832, 5776),
    (6173, 25833, 5776),
    (6190, 31370, 5710), // BD72 / Belgian Lambert 72 + Ostend height
    (7405, 27700, 5701), // OSGB36 / British National Grid + ODN height
    (7415, 28992, 5709), // Amersfoort / RD New + NAP height
    (7416, 25832, 5799), // ETRS89 / UTM zone 32N + DVR90 height
    (7417, 25833, 5799),
    (8370, 3812, 5710), // ETRS89 / Belgian Lambert 2008 + Ostend height
];

/// Height systems by the names models write, upper case and without
/// spaces; each a height in metres.
const HEIGHTS: &[(&str, u32)] = &[
    ("DHHN2016", 7837),
    ("DHHN92", 5783),
    ("DVR90", 5799),
    ("NAP", 5709),
    ("NGF-IGN69", 5720),
    ("NGF-IGN78", 5721),
    ("NN2000", 5941),
    ("NN54", 5776),
    ("ODN", 5701),
    ("OSTEND", 5710),
];

/// A coordinate reference system by the EPSG codes its name states.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReferenceSystem {
    plan: u32,
    height: Option<u32>,
}

impl ReferenceSystem {
    /// The system `name` states: `EPSG:<code>` (or the bare code), an OGC
    /// URN or URL naming one EPSG code, or a compound of a plan and a
    /// height system (`EPSG:25832+7837`, a compound URN or URL), or the
    /// German surveying authorities' name of ETRS89 / UTM, alone or with a
    /// height (`urn:adv:crs:ETRS89_UTM32*DE_DHHN2016_NH`). A known
    /// compound code is read as the two systems it joins. `None` for any
    /// other text, never a reading of part of it.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let name = folded(name);
        if let Some(name) = name.strip_prefix("URN:ADV:CRS:") {
            return surveyed(name);
        }
        let (first, second) = if let Some(query) =
            opengis(&name).and_then(|path| path.strip_prefix("CRS-COMPOUND?"))
        {
            let (first, second) = query.split_once('&')?;
            (
                single(first.strip_prefix("1=")?)?,
                Some(single(second.strip_prefix("2=")?)?),
            )
        } else if let Some(parts) = name.strip_prefix("URN:OGC:DEF:CRS,") {
            let (first, second) = parts.split_once(',')?;
            let part = |part: &str| registered(part.strip_prefix("CRS:")?);
            (part(first)?, Some(part(second)?))
        } else if let Some((first, second)) = name.split_once('+') {
            (single(first)?, Some(single(second)?))
        } else {
            (single(&name)?, None)
        };
        let compound = COMPOUND.iter().find(|(code, ..)| *code == first);
        match (compound, second) {
            (Some((_, plan, height)), None) => Some(Self {
                plan: *plan,
                height: Some(*height),
            }),
            // A compound has a plan system for its first part.
            (Some(_), Some(_)) => None,
            (None, height) => Some(Self {
                plan: first,
                height,
            }),
        }
    }

    /// The EPSG code of the plan system.
    #[must_use]
    pub fn plan(&self) -> u32 {
        self.plan
    }

    /// The EPSG code of the height system, when the name states one.
    #[must_use]
    pub fn height(&self) -> Option<u32> {
        self.height
    }

    /// The metres per unit of plan coordinates written as easting then
    /// northing: 1 for a system known to have such axes in metres, `None`
    /// for any other, whose unit or axis order is not known here.
    #[must_use]
    pub fn metres_per_unit(&self) -> Option<f64> {
        EAST_NORTH_METRES
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&self.plan))
            .then_some(1.0)
    }
}

/// The EPSG code of the height system `name` states: a code in one of the
/// forms [`ReferenceSystem::parse`] reads, or a name in common use
/// (`DHHN2016`, `NAP`), with or without `height` after it. `None` for any
/// other text.
#[must_use]
pub fn height_system(name: &str) -> Option<u32> {
    let folded = folded(name);
    single(&folded).or_else(|| {
        let bare = folded.strip_suffix("HEIGHT").unwrap_or(&folded);
        HEIGHTS
            .iter()
            .find(|(known, _)| *known == bare)
            .map(|(_, code)| *code)
    })
}

/// A system by the name the German surveying authorities register,
/// `ETRS89_UTM<zone>` and, after a `*`, its height system. The easting has no
/// zone before it, so each is `EPSG:258<zone>`.
fn surveyed(name: &str) -> Option<ReferenceSystem> {
    let (plan, height) = match name.split_once('*') {
        Some((plan, height)) => (plan, Some(height)),
        None => (name, None),
    };
    let zone = plan
        .strip_prefix("ETRS89_UTM")
        .and_then(|zone| zone.parse::<u32>().ok())
        .filter(|zone| (28..=37).contains(zone))?;
    let height = match height {
        None => None,
        Some("DE_DHHN92_NH") => Some(5783),
        Some("DE_DHHN2016_NH") => Some(7837),
        Some(_) => return None,
    };
    Some(ReferenceSystem {
        plan: 25_800 + zone,
        height,
    })
}

/// `name` without spaces, upper case.
fn folded(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn opengis(name: &str) -> Option<&str> {
    name.strip_prefix("HTTPS://")
        .or_else(|| name.strip_prefix("HTTP://"))?
        .strip_prefix("WWW.OPENGIS.NET/DEF/")
}

/// One EPSG code, in any form naming exactly one.
fn single(name: &str) -> Option<u32> {
    if let Some(rest) = opengis(name).and_then(|path| path.strip_prefix("CRS/")) {
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let (authority, rest) = rest.split_once('/')?;
        let (version, digits) = rest.split_once('/')?;
        return (authority == "EPSG" && is_version(version))
            .then(|| code(digits))
            .flatten();
    }
    if let Some(rest) = name.strip_prefix("URN:OGC:DEF:CRS:") {
        return registered(rest);
    }
    code(name).or_else(|| registered(name))
}

/// `EPSG:<code>` or `EPSG:<version>:<code>`, the version often empty.
fn registered(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("EPSG:")?;
    match rest.split_once(':') {
        Some((version, digits)) if version.is_empty() || is_version(version) => code(digits),
        Some(_) => None,
        None => code(rest),
    }
}

fn is_version(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn code(digits: &str) -> Option<u32> {
    ((4..=6).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(name: &str) -> Option<(u32, Option<u32>)> {
        ReferenceSystem::parse(name).map(|system| (system.plan(), system.height()))
    }

    #[test]
    fn a_plan_system_is_read_in_every_form() {
        for name in [
            "EPSG:25832",
            "epsg: 25832",
            "25832",
            "EPSG::25832",
            "urn:ogc:def:crs:EPSG::25832",
            "urn:ogc:def:crs:EPSG:9.9.1:25832",
            "http://www.opengis.net/def/crs/EPSG/0/25832",
            "https://www.opengis.net/def/crs/EPSG/0/25832/",
        ] {
            assert_eq!(codes(name), Some((25832, None)), "{name}");
        }
    }

    #[test]
    fn a_compound_is_its_plan_and_its_height_system() {
        for name in [
            "EPSG:25832+7837",
            "EPSG:25832+EPSG:7837",
            "urn:ogc:def:crs,crs:EPSG::25832,crs:EPSG::7837",
            "https://www.opengis.net/def/crs-compound?1=http://www.opengis.net/def/crs/EPSG/0/25832&2=http://www.opengis.net/def/crs/EPSG/0/7837",
        ] {
            assert_eq!(codes(name), Some((25832, Some(7837))), "{name}");
        }
        assert_eq!(codes("EPSG:7415"), Some((28992, Some(5709))));
        assert_eq!(codes("EPSG:5555+7837"), None);
    }

    #[test]
    fn the_surveying_authorities_names_are_read() {
        assert_eq!(codes("urn:adv:crs:ETRS89_UTM32"), Some((25832, None)));
        assert_eq!(
            codes("urn:adv:crs:ETRS89_UTM33*DE_DHHN2016_NH"),
            Some((25833, Some(7837)))
        );
        assert_eq!(
            codes("urn:adv:crs:ETRS89_UTM32*DE_DHHN92_NH"),
            Some((25832, Some(5783)))
        );
        for name in [
            "urn:adv:crs:ETRS89_UTM32*DE_DHHN12_NOH",
            "urn:adv:crs:DE_DHDN_3GK4*DE_DHHN92_NH",
            "urn:adv:crs:ETRS89_UTM99",
        ] {
            assert_eq!(codes(name), None, "{name}");
        }
    }

    #[test]
    fn any_other_text_is_not_read() {
        for name in [
            "",
            "ETRS89 / UTM zone 32N",
            "ETRS89_UTM32 (EPSG 25832)",
            "EPSG:25832 or EPSG:25833",
            "http://www.opengis.net/def/crs/OGC/1.3/CRS84",
            "https://example.org/EPSG/0/25832",
            "EPSG:25832,EPSG:7837",
            "EPSG:-5832",
            "urn:ogc:def:crs,crs:EPSG::25832,crs:EPSG::7837,crs:EPSG::1",
        ] {
            assert_eq!(codes(name), None, "{name}");
        }
    }

    #[test]
    fn heights_are_read_by_code_or_common_name() {
        for name in ["DHHN2016", "dhhn2016 height", "EPSG:7837", "7837"] {
            assert_eq!(height_system(name), Some(7837), "{name}");
        }
        assert_eq!(height_system("NAP"), Some(5709));
        assert_eq!(height_system("sea level"), None);
        assert_eq!(height_system(""), None);
    }

    #[test]
    fn a_unit_is_known_only_for_listed_east_north_systems() {
        let unit = |name| ReferenceSystem::parse(name).unwrap().metres_per_unit();
        assert_eq!(unit("EPSG:25833"), Some(1.0));
        assert_eq!(unit("EPSG:7415"), Some(1.0));
        // Northing first, feet, degrees.
        for name in ["EPSG:31468", "EPSG:2263", "EPSG:4326"] {
            assert_eq!(unit(name), None, "{name}");
        }
    }
}
