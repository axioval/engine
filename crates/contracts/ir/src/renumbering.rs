//! Which objects of two revisions of a model are the same.
//!
//! An [`ObjectId`] names an object within one revision: a source numbering
//! its objects anew on every export gives every one another id. A source that
//! also knows a name lasting from one export to the next hands the engine
//! [`Identities`](crate::renumbering::Identities), the name of each object,
//! without saying what it is made of. A
//! [`Renumbering`](crate::renumbering::Renumbering) then tells the id an
//! object of one revision has in another.
//!
//! A name only says which two objects are to be compared, never that they are
//! alike. An object without a name of its own, or sharing it with another, is
//! known by its id alone.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::{ObjectId, SourceId};

/// The lasting names of the objects of one revision.
#[derive(Clone, Debug, Default)]
pub struct Identities {
    /// Every object told of, `None` for one known by its id alone.
    names: HashMap<ObjectId, Option<Arc<str>>>,
    objects: HashMap<(SourceId, Arc<str>), ObjectId>,
    /// The objects by their local ids, to find them in a text.
    local: HashMap<String, Vec<ObjectId>>,
    /// Local ids a text cannot be cut into, as they hold more than letters
    /// and digits.
    uncut: Vec<String>,
}

/// The same objects by the same names: the rest is made of them.
impl PartialEq for Identities {
    fn eq(&self, other: &Self) -> bool {
        self.names == other.names
    }
}

impl Eq for Identities {}

impl Identities {
    /// The names of `objects`: every object of a revision, each with its
    /// lasting name where the source knows one. A name two objects of a
    /// source bear is neither's.
    #[must_use]
    pub fn new(objects: impl IntoIterator<Item = (ObjectId, Option<String>)>) -> Self {
        let mut names: HashMap<ObjectId, Option<Arc<str>>> = HashMap::new();
        let mut bearers: HashMap<(SourceId, Arc<str>), Vec<ObjectId>> = HashMap::new();
        for (object, name) in objects {
            let name: Option<Arc<str>> = name.map(Into::into);
            if let Some(name) = &name {
                let bearers = bearers
                    .entry((object.source.clone(), Arc::clone(name)))
                    .or_default();
                if !bearers.contains(&object) {
                    bearers.push(object.clone());
                }
            }
            names.insert(object, name);
        }
        let mut objects = HashMap::new();
        for (name, bearers) in bearers {
            match <[ObjectId; 1]>::try_from(bearers) {
                Ok([bearer]) => {
                    objects.insert(name, bearer);
                }
                Err(bearers) => {
                    for bearer in bearers {
                        names.insert(bearer, None);
                    }
                }
            }
        }
        // An object told of twice bears the name told last.
        objects.retain(|(_, name), object| names.get(object) == Some(&Some(Arc::clone(name))));
        let mut local: HashMap<String, Vec<ObjectId>> = HashMap::new();
        for object in names.keys() {
            local
                .entry(object.local_id.clone())
                .or_default()
                .push(object.clone());
        }
        let uncut = local
            .keys()
            .filter(|id| cut(id).next() != Some(id.as_str()))
            .cloned()
            .collect();
        Self {
            names,
            objects,
            local,
            uncut,
        }
    }

    /// The object's lasting name, if it alone bears one.
    #[must_use]
    pub fn name(&self, object: &ObjectId) -> Option<&str> {
        self.names.get(object)?.as_deref()
    }

    /// Whether no object was told of.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Every object told of with its name, in the order of their ids: what
    /// [`Self::new`] takes to know them alike again.
    #[must_use]
    pub fn told(&self) -> Vec<(&ObjectId, Option<&str>)> {
        let mut told: Vec<_> = self
            .names
            .iter()
            .map(|(object, name)| (object, name.as_deref()))
            .collect();
        told.sort_unstable();
        told
    }

    /// The object of `source` bearing `name`.
    #[must_use]
    pub fn object(&self, source: &SourceId, name: &str) -> Option<&ObjectId> {
        self.objects.get(&(source.clone(), name.into()))
    }
}

/// The ids a text may hold: runs of letters, digits, `_` and `$`, one begun
/// by each `#`.
fn cut(text: &str) -> impl Iterator<Item = &str> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '$');
    let mut rest = text;
    std::iter::from_fn(move || {
        let start = rest.find(|c: char| plain(c) || c == '#')?;
        let run = &rest[start..];
        let end = run
            .char_indices()
            .skip(1)
            .find(|(_, c)| !plain(*c))
            .map_or(run.len(), |(at, _)| at);
        rest = &run[end..];
        Some(&run[..end])
    })
}

/// What the objects of one revision are called in another.
#[derive(Clone, Debug)]
pub struct Renumbering {
    from: Arc<Identities>,
    to: Arc<Identities>,
}

impl Renumbering {
    /// From the ids of `from` to those of `to`.
    #[must_use]
    pub fn new(from: Arc<Identities>, to: Arc<Identities>) -> Self {
        Self { from, to }
    }

    /// The id `object` has in the other revision: that of the object bearing
    /// its name, or, for one known by its id alone in both, its own. `None`
    /// for one with no counterpart.
    #[must_use]
    pub fn object(&self, object: &ObjectId) -> Option<ObjectId> {
        match self.from.name(object) {
            Some(name) => self.to.object(&object.source, name).cloned(),
            None => self.to.name(object).is_none().then(|| object.clone()),
        }
    }

    /// Whether `text` holds as it is in the other revision: it mentions no
    /// object that has another id there. Any run of characters reading like
    /// an object's local id counts as a mention, so a text no one knows the
    /// parts of is never taken for one naming nothing.
    #[must_use]
    pub fn keeps(&self, text: &str) -> bool {
        let same = |local: &str| {
            self.from.local.get(local).is_none_or(|objects| {
                objects
                    .iter()
                    .all(|object| self.object(object).as_ref() == Some(object))
            })
        };
        let digits = |run: &str| {
            run[1..]
                .find(|c: char| !c.is_ascii_digit())
                .map_or(run.len(), |at| at + 1)
        };
        cut(text).all(|run| same(run) && (!run.starts_with('#') || same(&run[..digits(run)])))
            && self
                .from
                .uncut
                .iter()
                .all(|local| !text.contains(local.as_str()) || same(local))
    }
}

/// By which names a thread shows its objects.
struct Naming {
    identities: Arc<Identities>,
    /// The objects shown so far.
    shown: Vec<ObjectId>,
    /// Where each stands there, for a thread showing them by their place.
    places: Option<HashMap<ObjectId, usize>>,
}

thread_local! {
    static NAMING: RefCell<Option<Naming>> = const { RefCell::new(None) };
}

/// While held, the calling thread shows an object ([`fmt::Debug`]) by its
/// lasting name where it has one, so that what two revisions show of the same
/// objects is the same text ([`naming`]).
#[must_use = "objects are shown by name only while this is held"]
pub struct Named(Option<Naming>);

/// Shows objects by the names in `identities` until the guard is dropped:
/// for a digest of what a value shows of itself, not for a text a reader
/// sees.
pub fn naming(identities: Arc<Identities>) -> Named {
    Named::begin(Naming {
        identities,
        shown: Vec::new(),
        places: None,
    })
}

/// Shows each object as `{n}`, the `n`-th first shown, until the guard is
/// dropped: a text that stays right when the objects bear other ids.
/// [`Named::shown`] tells them in that order.
pub fn placing() -> Named {
    Named::begin(Naming {
        identities: Arc::default(),
        shown: Vec::new(),
        places: Some(HashMap::new()),
    })
}

impl Named {
    fn begin(naming: Naming) -> Self {
        Self(NAMING.with(|current| current.borrow_mut().replace(naming)))
    }

    /// The objects shown while this was held, in the order shown.
    #[must_use]
    pub fn shown(self) -> Vec<ObjectId> {
        NAMING.with(|current| {
            current
                .borrow_mut()
                .as_mut()
                .map(|naming| std::mem::take(&mut naming.shown))
                .unwrap_or_default()
        })
    }
}

impl Drop for Named {
    fn drop(&mut self) {
        let outer = self.0.take();
        NAMING.with(|current| *current.borrow_mut() = outer);
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = NAMING.with(|current| {
            let mut current = current.borrow_mut();
            let naming = current.as_mut()?;
            if let Some(places) = &mut naming.places {
                if let Some(place) = places.get(self) {
                    return Some(Err(*place));
                }
                let place = naming.shown.len();
                places.insert(self.clone(), place);
                naming.shown.push(self.clone());
                return Some(Err(place));
            }
            naming.shown.push(self.clone());
            naming.identities.name(self).map(|name| Ok(name.to_owned()))
        });
        let name = match name {
            Some(Err(place)) => return write!(f, "{{{place}}}"),
            Some(Ok(name)) => Some(name),
            None => None,
        };
        let mut shown = f.debug_struct("ObjectId");
        shown.field("source", &self.source);
        match name {
            Some(name) => shown.field("name", &name),
            None => shown.field("local_id", &self.local_id),
        };
        shown.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    fn named(objects: &[(&str, Option<&str>)]) -> Arc<Identities> {
        Arc::new(Identities::new(
            objects
                .iter()
                .map(|(object, name)| (id(object), name.map(str::to_owned))),
        ))
    }

    #[test]
    fn an_object_is_known_again_by_a_name_it_alone_bears() {
        let from = named(&[
            ("#1", Some("wall")),
            ("#2", Some("door")),
            ("#3", Some("twice")),
            ("#4", Some("twice")),
            ("#5", None),
            ("#6", Some("gone")),
            ("#7", None),
        ]);
        let to = named(&[
            ("#1", Some("door")),
            ("#20", Some("wall")),
            ("#3", Some("twice")),
            ("#5", None),
            ("#7", Some("new")),
        ]);
        let to = Renumbering::new(from, to);
        assert_eq!(to.object(&id("#1")), Some(id("#20")));
        assert_eq!(to.object(&id("#2")), Some(id("#1")));
        // Doubled before, it is nobody's; its number bears a name now.
        assert_eq!(to.object(&id("#3")), None);
        assert_eq!(to.object(&id("#5")), Some(id("#5")));
        assert_eq!(to.object(&id("#6")), None);
        assert_eq!(to.object(&id("#7")), None);
    }

    #[test]
    fn a_text_mentioning_an_object_numbered_anew_does_not_hold() {
        let from = named(&[
            ("#12", Some("wall")),
            ("#3", Some("door")),
            ("a wall/7", Some("odd")),
        ]);
        let to = named(&[
            ("#13", Some("wall")),
            ("#3", Some("door")),
            ("x", Some("odd")),
        ]);
        let to = Renumbering::new(from, to);
        for text in [
            "cad:m/#12",
            "#12",
            "of#12m",
            "#1#12",
            "near a wall/7, there",
        ] {
            assert!(!to.keeps(text), "{text}");
        }
        for text in [
            "",
            "cad:m/#3",
            "12 m of #120",
            "#1",
            "axiolid:space",
            "a wall",
        ] {
            assert!(to.keeps(text), "{text}");
        }
    }

    #[test]
    fn objects_are_shown_by_name_only_while_asked_to() {
        #[derive(Debug)]
        #[allow(dead_code)]
        struct Request {
            of: ObjectId,
            past: Vec<ObjectId>,
        }
        let request = Request {
            of: id("#1"),
            past: vec![id("#2")],
        };
        let plain = format!("{request:?}");
        assert!(plain.contains(
            r##"of: ObjectId { source: SourceId { system: "cad", document: "m" }, local_id: "#1" }"##
        ));
        let named_so = |objects: &[(&str, Option<&str>)]| {
            let guard = naming(named(objects));
            let text = format!("{request:?}");
            (text, guard.shown())
        };
        let (text, shown) = named_so(&[("#1", Some("wall")), ("#2", None)]);
        assert!(text.contains(r#"name: "wall" }"#) && text.contains(r##"local_id: "#2" }"##));
        assert_eq!(shown, [id("#1"), id("#2")]);
        assert_eq!(format!("{request:?}"), plain);
    }
}
