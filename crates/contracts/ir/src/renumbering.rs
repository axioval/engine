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
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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
    /// What a source is known as where that is not its own identity
    /// ([`Self::known_as`]).
    sources: BTreeMap<SourceId, SourceId>,
}

/// The same objects by the same names: the rest is made of them.
impl PartialEq for Identities {
    fn eq(&self, other: &Self) -> bool {
        self.names == other.names && self.sources == other.sources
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
            sources: BTreeMap::new(),
        }
    }

    /// The same, `source` known as `first`: what a model was called in an
    /// earlier revision, whose file may bear another name now. Two sources of
    /// one revision are never known as one; the caller sees to that.
    #[must_use]
    pub fn with_source_known_as(mut self, source: SourceId, first: SourceId) -> Self {
        if source == first {
            self.sources.remove(&source);
        } else {
            self.sources.insert(source, first);
        }
        self
    }

    /// What `source` is known as in every revision: itself unless told.
    #[must_use]
    pub fn known_as<'a>(&'a self, source: &'a SourceId) -> &'a SourceId {
        self.sources.get(source).unwrap_or(source)
    }

    /// The sources known as another, each with that.
    pub fn renamed_sources(&self) -> impl Iterator<Item = (&SourceId, &SourceId)> {
        self.sources.iter()
    }

    /// The same, each source known as the one of `earlier` it shares the most
    /// named objects with, and one sharing none as the one of its own name
    /// was. No two are known as one.
    #[must_use]
    pub fn known_from(mut self, earlier: &[Arc<Self>]) -> Self {
        let mut before: BTreeMap<&SourceId, HashSet<&str>> = BTreeMap::new();
        let mut called: BTreeMap<&SourceId, &SourceId> = BTreeMap::new();
        for revision in earlier {
            for (source, name) in revision.objects.keys() {
                let first = revision.known_as(source);
                before.entry(first).or_default().insert(name);
                // The smallest, whatever order they are told in.
                let called = called.entry(source).or_insert(first);
                *called = first.min(*called);
            }
        }
        let mut shared: BTreeMap<(&SourceId, &SourceId), usize> = BTreeMap::new();
        let now: BTreeSet<&SourceId> = self.names.keys().map(|object| &object.source).collect();
        for (source, name) in self.objects.keys() {
            for (first, names) in &before {
                if first.system == source.system && names.contains(&**name) {
                    *shared.entry((source, *first)).or_default() += 1;
                }
            }
        }
        let mut pairs: Vec<_> = shared.into_iter().collect();
        pairs.sort_by_key(|((source, first), count)| {
            (std::cmp::Reverse(*count), source != first, *source, *first)
        });
        let mut known: BTreeMap<SourceId, SourceId> = BTreeMap::new();
        let mut taken: BTreeSet<SourceId> = BTreeSet::new();
        for ((source, first), _) in pairs {
            if !known.contains_key(source) && !taken.contains(first) {
                known.insert(source.clone(), first.clone());
                taken.insert(first.clone());
            }
        }
        for source in now {
            if known.contains_key(source) {
                continue;
            }
            let own = called.get(source).map_or(source, |first| *first);
            let mut first = own.clone();
            let mut number = 1;
            while !taken.insert(first.clone()) {
                number += 1;
                first.document = [own.document.as_str(), &number.to_string()].join("#");
            }
            known.insert(source.clone(), first);
        }
        known.retain(|source, first| source != first);
        self.sources = known;
        self
    }

    /// The source known as `first`.
    fn source_known_as(&self, first: &SourceId) -> Option<SourceId> {
        let renamed = self.sources.iter().find(|(_, known)| *known == first);
        match renamed {
            Some((source, _)) => Some(source.clone()),
            // It bears that name itself, unless it is known as another.
            None => (!self.sources.contains_key(first)).then(|| first.clone()),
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
        let source = self.source(&object.source)?;
        if let Some(name) = self.from.name(object) {
            return self.to.object(&source, name).cloned();
        }
        let there = ObjectId {
            source,
            local_id: object.local_id.clone(),
        };
        let known = self.to.names.get(&there);
        // Told of before and not now: it is gone.
        let gone = known.is_none() && self.from.names.contains_key(object);
        (!gone && known.is_none_or(Option::is_none)).then_some(there)
    }

    /// What `source` is called in the other revision: the source known as the
    /// same there, or itself. `None` where that name is another source's.
    #[must_use]
    pub fn source(&self, source: &SourceId) -> Option<SourceId> {
        if self.from.sources.is_empty() && self.to.sources.is_empty() {
            return Some(source.clone());
        }
        self.to.source_known_as(self.from.known_as(source))
    }

    /// Whether `text` names no model that is called otherwise in the other
    /// revision. The old name within the new one is the new one's.
    #[must_use]
    pub fn keeps_sources(&self, text: &str) -> bool {
        let sources = self.from.sources.keys().chain(self.to.sources.values());
        sources.into_iter().all(|source| {
            let new = self.source(source);
            if new.as_ref() == Some(source) {
                return true;
            }
            let new = new.map(|new| new.document).unwrap_or_default();
            let within: Vec<(usize, usize)> = if new.is_empty() {
                Vec::new()
            } else {
                let at = text.match_indices(new.as_str());
                at.map(|(at, _)| (at, at + new.len())).collect()
            };
            let old = source.document.as_str();
            text.match_indices(old).all(|(at, _)| {
                within
                    .iter()
                    .any(|(low, high)| *low <= at && at + old.len() <= *high)
            })
        })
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
        self.keeps_sources(text)
            && cut(text)
                .all(|run| same(run) && (!run.starts_with('#') || same(&run[..digits(run)])))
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

/// A source shows itself as what it is known as, where objects are shown by
/// name.
impl fmt::Debug for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known = NAMING.with(|current| {
            let current = current.borrow();
            current.as_ref()?.identities.sources.get(self).cloned()
        });
        let Self { system, document } = known.as_ref().unwrap_or(self);
        f.debug_struct("SourceId")
            .field("system", system)
            .field("document", document)
            .finish()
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
            ("#8", None),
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
        // One without a name that is gone, and one nobody told of.
        assert_eq!(to.object(&id("#8")), None);
        assert_eq!(to.object(&id("#99")), Some(id("#99")));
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

    /// A model whose file has another name holds the same objects (#710).
    #[test]
    fn a_source_called_otherwise_is_known_as_what_it_was() {
        let of = |document: &str| SourceId::new("cad", document).unwrap();
        let at = |document: &str, local: &str| ObjectId::new(of(document), local).unwrap();
        let names = |document: &str, local: &str| {
            Identities::new([
                (at(document, local), Some("wall".to_owned())),
                (at(document, "#9"), None),
            ])
        };
        let first = Arc::new(names("house.ifc", "#1"));
        let second = names("house-2.ifc", "#7");
        let second = Arc::new(second.with_source_known_as(of("house-2.ifc"), of("house.ifc")));
        assert_ne!(first, second);
        let to = Renumbering::new(Arc::clone(&first), Arc::clone(&second));
        assert_eq!(
            to.object(&at("house.ifc", "#1")),
            Some(at("house-2.ifc", "#7"))
        );
        assert_eq!(
            to.object(&at("house.ifc", "#9")),
            Some(at("house-2.ifc", "#9"))
        );
        assert_eq!(to.source(&of("house.ifc")), Some(of("house-2.ifc")));
        assert!(!to.keeps("seen in house.ifc") && to.keeps("seen in house-2.ifc"));
        // And back, where the new name holds the old one or the other way.
        let back = Renumbering::new(Arc::clone(&second), Arc::clone(&first));
        assert_eq!(
            back.object(&at("house-2.ifc", "#7")),
            Some(at("house.ifc", "#1"))
        );
        assert!(!back.keeps("seen in house-2.ifc") && back.keeps("seen in house.ifc"));
        // A source of that name that is known as another is not it.
        let other = names("house.ifc", "#1");
        let other = Arc::new(other.with_source_known_as(of("house.ifc"), of("shed.ifc")));
        let to = Renumbering::new(Arc::clone(&first), other);
        assert_eq!(to.object(&at("house.ifc", "#1")), None);
        // Both show alike what they are called by.
        let show = |names: &Arc<Identities>, object: &ObjectId| {
            let _shown = naming(Arc::clone(names));
            format!("{object:?} {:?}", object.source)
        };
        assert_eq!(
            show(&first, &at("house.ifc", "#1")),
            show(&second, &at("house-2.ifc", "#7"))
        );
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
