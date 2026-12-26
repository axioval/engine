//! The explanatory images of a package: a viewer shows them, so each must be
//! what it is declared to be, and an SVG must be a picture and nothing else.

use quick_xml::events::Event;
use quick_xml::reader::Reader;

/// SVG elements that run, animate, embed or link something.
const ACTIVE: [&str; 11] = [
    "a",
    "animate",
    "animatemotion",
    "animatetransform",
    "embed",
    "foreignobject",
    "iframe",
    "object",
    "script",
    "set",
    "style",
];

/// Refuses an image that is not of `media_type`, or an SVG that could do more
/// than show itself.
pub(crate) fn check(media_type: &str, bytes: &[u8]) -> Result<(), String> {
    let matches = match media_type {
        "image/svg+xml" => return svg(bytes),
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    };
    if matches {
        Ok(())
    } else {
        Err(format!("its content is not {media_type}"))
    }
}

/// An element's or attribute's name without its prefix, lowercase.
fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

fn svg(bytes: &[u8]) -> Result<(), String> {
    let malformed = |_| "it is not well-formed XML".to_owned();
    let active = || "it holds active or foreign content".to_owned();
    let text = std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_owned())?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = true;
    let mut depth = 0_usize;
    let mut root: Option<String> = None;
    loop {
        match reader.read_event().map_err(malformed)? {
            Event::Start(element) | Event::Empty(element) if root.is_some() && depth == 0 => {
                drop(element);
                return Err("it is not well-formed XML".into());
            }
            event @ (Event::Start(_) | Event::Empty(_)) => {
                let opens = matches!(event, Event::Start(_));
                let (Event::Start(element) | Event::Empty(element)) = event else {
                    unreachable!("matched above");
                };
                let name = local(element.name().as_ref());
                if ACTIVE.contains(&name.as_str()) {
                    return Err(active());
                }
                root.get_or_insert(name);
                for attribute in element.attributes() {
                    let attribute =
                        attribute.map_err(|_| "it is not well-formed XML".to_owned())?;
                    let key = attribute.key.as_ref();
                    // A namespace is a name, not a reference.
                    if key == "xmlns" || key.starts_with("xmlns:") {
                        continue;
                    }
                    let value = attribute
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map_err(|_| "it is not well-formed XML".to_owned())?;
                    if !inert(&local(key), value.trim()) {
                        return Err(active());
                    }
                }
                depth += usize::from(opens);
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::DocType(_) | Event::PI(_) => return Err(active()),
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 {
        return Err("it is not well-formed XML".into());
    }
    match root.as_deref() {
        Some("svg") => Ok(()),
        _ => Err("its root element is not `svg`".into()),
    }
}

/// Whether an attribute only states something about the picture: no event
/// handler, no style, and no reference out of the document.
fn inert(name: &str, value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    let inner_url = || {
        value
            .strip_prefix("url(#")
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
            })
    };
    !name.starts_with("on")
        && !matches!(name, "base" | "style")
        && (name != "href" || value.is_empty() || value.starts_with('#'))
        && (!value.contains("url(") || inner_url())
        && !["data:", "javascript:", "http://", "https://", "//"]
            .iter()
            .any(|foreign| value.contains(foreign))
}

#[cfg(test)]
mod tests {
    use super::check;

    const SVG: &str = "image/svg+xml";

    #[test]
    fn an_image_is_what_it_is_declared_to_be() {
        assert!(check("image/png", b"\x89PNG\r\n\x1a\nrest").is_ok());
        assert!(check("image/jpeg", b"\xff\xd8\xff\xe0").is_ok());
        assert!(check("image/webp", b"RIFF\x04\0\0\0WEBPVP8 ").is_ok());
        assert!(check("image/png", b"\xff\xd8\xff\xe0").is_err());
        assert!(check("image/webp", b"RIFF").is_err());
        assert!(check("image/gif", b"GIF89a").is_err());
    }

    #[test]
    fn an_svg_is_a_picture_and_nothing_else() {
        let svg = |inner: &str| {
            format!(
                "<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" \
                 xmlns:xlink=\"http://www.w3.org/1999/xlink\">{inner}</svg>"
            )
        };
        for inert in [
            "",
            "<title>A wall</title><rect width=\"4\" fill=\"url(#hatch)\"/>",
            "<use xlink:href=\"#wall\"/>",
        ] {
            assert_eq!(check(SVG, svg(inert).as_bytes()), Ok(()), "{inert}");
        }
        for active in [
            "<script>alert(1)</script>",
            "<rect onclick=\"x()\"/>",
            "<a href=\"#x\">x</a>",
            "<use href=\"other.svg#x\"/>",
            "<image href=\"https://example.org/x.png\"/>",
            "<rect fill=\"url(https://example.org/x)\"/>",
            "<rect style=\"fill:red\"/>",
            "<g><animate/></g>",
            "<?php echo 1 ?>",
        ] {
            assert!(check(SVG, svg(active).as_bytes()).is_err(), "{active}");
        }
        for broken in [
            "<svg>",
            "<svg></svg><svg></svg>",
            "<p></p>",
            "",
            "<!DOCTYPE svg [<!ENTITY x \"y\">]><svg/>",
        ] {
            assert!(check(SVG, broken.as_bytes()).is_err(), "{broken}");
        }
    }
}
