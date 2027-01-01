//! Writing a kept answer again for a revision that numbers its objects anew
//! (#566): every object it names gets the id it has there, and every text
//! naming one is written again from its note.
//!
//! Each type an answer is made of states its fields to `named!`, which takes
//! it apart field by field: a field added later does not compile until it is
//! listed. A type without an object or a text is `Copy` and is listed by
//! `nameless!`, which compiles for no other.

use std::any::Any;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axioval_ir::renumbering::Renumbering;
use axioval_ir::{Evidence, ObjectId, SourceId};

/// One answer being written again.
pub(crate) struct Renaming<'a> {
    /// The ids of the other revision and what each noted text reads there;
    /// `None` where only the texts are looked for ([`texts_of`]).
    by: Option<(&'a Renumbering, &'a HashMap<String, String>)>,
    /// The objects renamed, by the ids they had and have.
    pub(crate) objects: Vec<(ObjectId, ObjectId)>,
    /// The texts met, where they are looked for.
    held: Vec<String>,
    /// The shared lists written again, by where they were, each held so that
    /// no other can take its place, with what it reads now.
    shared: HashMap<*const (), (Shared, Shared)>,
    /// Something could not be told.
    pub(crate) failed: bool,
}

impl<'a> Renaming<'a> {
    pub(crate) fn new(to: &'a Renumbering, texts: &'a HashMap<String, String>) -> Self {
        Self {
            by: Some((to, texts)),
            objects: Vec::new(),
            held: Vec::new(),
            shared: HashMap::new(),
            failed: false,
        }
    }
}

type Shared = Arc<dyn Any + Send + Sync>;

/// Every text `answer` holds.
pub(crate) fn texts_of(answer: &(impl Renamed + Clone)) -> Vec<String> {
    let mut names = Renaming {
        by: None,
        objects: Vec::new(),
        held: Vec::new(),
        shared: HashMap::new(),
        failed: false,
    };
    answer.clone().rename(&mut names);
    names.held
}

/// What names objects and can name them by their ids in another revision.
pub(crate) trait Renamed {
    /// Names each object by the id `names` gives it.
    fn rename(&mut self, names: &mut Renaming<'_>);
}

impl Renamed for ObjectId {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        let Some((to, _)) = names.by else {
            return;
        };
        match to.object(self) {
            Some(new) => {
                names.objects.push((self.clone(), new.clone()));
                *self = new;
            }
            None => names.failed = true,
        }
    }
}

impl Renamed for String {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        match names.by {
            None => names.held.push(self.clone()),
            Some((to, texts)) => {
                if let Some(new) = texts.get(self) {
                    self.clone_from(new);
                } else if !to.keeps(self) {
                    names.failed = true;
                }
            }
        }
    }
}

impl Renamed for Evidence {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        let Self {
            source,
            locator,
            exact: _,
            // Points and boxes of the two bodies the evidence cites.
            witness: _,
            place,
        } = self;
        source.rename(names);
        locator.rename(names);
        for object in place.iter_mut().flat_map(|place| place.objects_mut()) {
            object.rename(names);
        }
    }
}

impl Renamed for SourceId {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        let Some((to, _)) = names.by else {
            return;
        };
        match to.source(self) {
            Some(new) => *self = new,
            None => names.failed = true,
        }
    }
}

impl<T: Renamed> Renamed for Vec<T> {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        for item in self {
            item.rename(names);
        }
    }
}

/// A list many parts of an answer share is written again once, and shared as
/// before.
impl<T: Renamed + Clone + Send + Sync + 'static> Renamed for Arc<[T]> {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        let at = Arc::as_ptr(self).cast::<()>();
        if let Some((_, new)) = names.shared.get(&at) {
            if let Some(new) = new.downcast_ref::<Self>() {
                *self = Arc::clone(new);
            }
            return;
        }
        let mut list = self.to_vec();
        list.rename(names);
        let new: Self = list.into();
        let old = std::mem::replace(self, Arc::clone(&new));
        names.shared.insert(at, (Arc::new(old), Arc::new(new)));
    }
}

/// An object many parts of an answer share is named again once.
impl Renamed for Arc<ObjectId> {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        if names.by.is_none() {
            return;
        }
        let at = Arc::as_ptr(self).cast::<()>();
        if let Some((_, new)) = names.shared.get(&at) {
            if let Some(new) = new.downcast_ref::<Self>() {
                *self = Arc::clone(new);
            }
            return;
        }
        let mut object = (**self).clone();
        object.rename(names);
        let new = Arc::new(object);
        let old = std::mem::replace(self, Arc::clone(&new));
        names.shared.insert(at, (Arc::new(old), Arc::new(new)));
    }
}

impl<T: Renamed, const N: usize> Renamed for [T; N] {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        for item in self {
            item.rename(names);
        }
    }
}

impl<T: Renamed> Renamed for Option<T> {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        if let Some(item) = self {
            item.rename(names);
        }
    }
}

impl<T: Renamed> Renamed for Box<T> {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        (**self).rename(names);
    }
}

impl<T: Renamed, E: Renamed> Renamed for Result<T, E> {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        match self {
            Ok(value) => value.rename(names),
            Err(error) => error.rename(names),
        }
    }
}

impl<K: Renamed + Ord, V: Renamed> Renamed for BTreeMap<K, V> {
    fn rename(&mut self, names: &mut Renaming<'_>) {
        *self = std::mem::take(self)
            .into_iter()
            .map(|(mut key, mut value)| {
                key.rename(names);
                value.rename(names);
                (key, value)
            })
            .collect();
    }
}

macro_rules! tuples {
    ($(($($name:ident),*))*) => {$(
        impl<$($name: Renamed),*> Renamed for ($($name,)*) {
            fn rename(&mut self, names: &mut Renaming<'_>) {
                #[allow(non_snake_case)]
                let ($($name,)*) = self;
                $($name.rename(names);)*
            }
        }
    )*};
}
tuples!((A, B)(A, B, C)(A, B, C, D));

/// Implements [`Renamed`] and [`Written`](crate::written::Written) for types
/// stated by all their fields, or variants.
macro_rules! named {
    ($($all:tt)*) => {
        $crate::renamed::renamed!($($all)*);
        $crate::written::written!($($all)*);
    };
}
pub(crate) use named;

macro_rules! renamed {
    () => {};
    (struct $name:ident { $($field:ident),* $(,)? } $($rest:tt)*) => {
        impl $crate::renamed::Renamed for $name {
            fn rename(&mut self, names: &mut $crate::renamed::Renaming<'_>) {
                let Self { $($field),* } = self;
                $($crate::renamed::Renamed::rename($field, names);)*
            }
        }
        $crate::renamed::renamed!($($rest)*);
    };
    (struct $name:ident ( $($field:ident),* ) $($rest:tt)*) => {
        impl $crate::renamed::Renamed for $name {
            fn rename(&mut self, names: &mut $crate::renamed::Renaming<'_>) {
                let Self($($field),*) = self;
                $($crate::renamed::Renamed::rename($field, names);)*
            }
        }
        $crate::renamed::renamed!($($rest)*);
    };
    (enum $name:ident {
        $($variant:ident $(($($item:ident),*))? $({ $($field:ident),* $(,)? })?),* $(,)?
    } $($rest:tt)*) => {
        impl $crate::renamed::Renamed for $name {
            #[allow(unused_variables)]
            fn rename(&mut self, names: &mut $crate::renamed::Renaming<'_>) {
                match self {
                    $(Self::$variant $(($($item),*))? $({ $($field),* })? => {
                        $($($crate::renamed::Renamed::rename($item, names);)*)?
                        $($($crate::renamed::Renamed::rename($field, names);)*)?
                    })*
                }
            }
        }
        $crate::renamed::renamed!($($rest)*);
    };
}
pub(crate) use renamed;

/// Implements [`Renamed`] and [`Written`](crate::written::Written) for types
/// that name nothing, stated as for [`named!`]: a `Copy` type holds neither an
/// object nor a text of its own.
macro_rules! nameless {
    ($($kind:ident $name:ident $fields:tt)*) => {
        $(
            impl $crate::renamed::Renamed for $name
            where
                $name: Copy,
            {
                fn rename(&mut self, _: &mut $crate::renamed::Renaming<'_>) {}
            }
        )*
        $($crate::written::written! { $kind $name $fields })*
    };
}
pub(crate) use nameless;

macro_rules! plain {
    ($($name:ty),*) => {$(
        impl Renamed for $name {
            fn rename(&mut self, _: &mut Renaming<'_>) {}
        }
    )*};
}
plain!((), bool, u8, u32, u64, usize, f64, &'static str);
