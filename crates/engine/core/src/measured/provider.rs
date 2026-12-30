//! Trusted built-in code measuring registered values the engine core does
//! not measure itself: values that reuse a capability's own measurement
//! (a distance in a mode, a clear width with its deductions, a coverage
//! share), so a measured value and the capability never disagree.
//!
//! A provider is registered beside the capabilities, in the
//! [`CapabilityRegistry`](crate::CapabilityRegistry), never by a package.
//! Each name it measures must be in the registry of measured values
//! ([`axioval_ir::measured`]) and measured by nothing else.

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Date, Evidence, ObjectId, Project, QuantityDimension, SourceId};

use crate::derivation::{DerivationStore, Keyed};
use crate::expression::budget::{self, Cost};
use crate::properties::PropertyResolutionError;
use crate::{RuleContext, ServiceRegistry, progress};

/// What a provider measured.
///
/// A provider states the exactness of a value by the variant it answers;
/// none is ever inferred from a point, since a tessellation measures points
/// too. [`Measurement::Value`] is never exact, [`Measurement::Rounded`]
/// always, [`Measurement::Cited`] as its `exact` says. A provider measuring
/// from evidence answers exact only when every evidence it measured from is
/// exact (`crate::Evidence::exact`), and rounds any arithmetic of its own
/// outward.
#[derive(Clone, Debug, PartialEq)]
pub enum Measurement {
    /// A value sure to lie in `[lower, upper]` whose evidence is never
    /// exact, a point included: an approximation, or a value whose
    /// exactness the provider does not state. As a member's field it is
    /// exact as the member states ([`MeasuredMember::exact`]).
    Value {
        /// The least value it may have.
        lower: f64,
        /// The greatest value it may have.
        upper: f64,
        /// The value's dimension; `None` for a plain number, such as a
        /// count.
        dimension: Option<QuantityDimension>,
        /// Where the measurement came from, for its evidence.
        locator: String,
    },
    /// A value measured exactly, sure to lie in `[lower, upper]`: the
    /// interval holds only the rounding of exact arithmetic on exact
    /// positions, so its evidence is exact, as the measurement's own is.
    Rounded {
        /// The least value it may have.
        lower: f64,
        /// The greatest value it may have.
        upper: f64,
        /// The value's dimension; `None` for a plain number.
        dimension: Option<QuantityDimension>,
        /// Where the measurement came from, for its evidence.
        locator: String,
    },
    /// A value whose evidence is exact exactly when `exact` says so, as
    /// the capability measuring it cites its own: a count of what a search
    /// found, say, or a share whose interval holds an undecided cover
    /// measured on exact evidence. A member's field cited inexact is
    /// inexact whatever the member states.
    Cited {
        /// The least value it may have.
        lower: f64,
        /// The greatest value it may have.
        upper: f64,
        /// The value's dimension; `None` for a plain number.
        dimension: Option<QuantityDimension>,
        /// Where the measurement came from, for its evidence.
        locator: String,
        /// Whether the measurement is exact.
        exact: bool,
    },
    /// A value and how far the rounding of the coordinates it was measured
    /// from may move it, in its own unit, where the value does not tell: a
    /// share of two areas or an angle of a face, whose lengths only the
    /// measurement knows. A comparison allows that much in place of what the
    /// value's dimension does; the value itself stays as computed, exact as
    /// it was ([`Measurement::within`]).
    Within {
        /// The value.
        measured: Box<Measurement>,
        /// The most it may be off.
        rounding: f64,
    },
    /// No value, known exactly: a path reaching nothing, a space with no
    /// obstacle above.
    Absent {
        /// Why there is none, for its evidence.
        locator: String,
    },
}

impl Measurement {
    /// This measurement, its value moved by no more than `rounding` by the
    /// rounding of the coordinates it was measured from
    /// ([`Measurement::Within`]). An absence, and a rounding that is no
    /// number, state nothing.
    #[must_use]
    pub fn within(self, rounding: f64) -> Self {
        match self {
            Self::Absent { .. } => self,
            _ if !(rounding.is_finite() && rounding >= 0.0) => self,
            Self::Within { measured, .. } => Self::Within { measured, rounding },
            measured => Self::Within {
                measured: Box::new(measured),
                rounding,
            },
        }
    }

    /// This measurement, its locator what `locate` makes of its own.
    #[must_use]
    pub fn located(mut self, locate: impl FnOnce(&str) -> String) -> Self {
        let mut measured = &mut self;
        while let Self::Within { measured: own, .. } = measured {
            measured = own;
        }
        if let Self::Value { locator, .. }
        | Self::Rounded { locator, .. }
        | Self::Cited { locator, .. }
        | Self::Absent { locator } = measured
        {
            *locator = locate(locator);
        }
        self
    }

    /// The value without a stated rounding, and that rounding.
    #[must_use]
    pub fn parts(&self) -> (&Self, Option<f64>) {
        match self {
            Self::Within { measured, rounding } => (measured.parts().0, Some(*rounding)),
            other => (other, None),
        }
    }
}

/// One field of a measured member.
#[derive(Clone, Debug, PartialEq)]
pub enum MemberValue {
    /// A number, or `null` ([`Measurement::Absent`]).
    Measured(Measurement),
    /// A truth, stated exactly.
    Truth {
        /// The truth.
        value: bool,
        /// Where it came from, for its evidence.
        locator: String,
    },
    /// A calendar date, stated exactly.
    Date {
        /// The date.
        value: Date,
        /// Where it came from, for its evidence.
        locator: String,
    },
    /// A field the measurement could not decide; reading it leaves the
    /// expression not evaluated.
    Undecided {
        /// Why, in plain words.
        why: String,
    },
    /// Words naming what the member is, as messages name it (`the bottom
    /// of run 1 of 2`).
    Text {
        /// The words.
        text: String,
    },
    /// Objects the member was measured against or found (the obstacles
    /// governing a clearance, the doors standing on a landing), sorted by
    /// source-qualified identity; a finding on the member relates them.
    Objects {
        /// The objects.
        objects: Vec<ObjectId>,
    },
}

/// The fields of a measured member, by name, in the names' order.
///
/// A list may have a thousand members of a dozen fields each (the edges of a
/// slab), and a tree of them takes three times what they hold; so they are one
/// sorted run, read as a map is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemberFields(Box<[(&'static str, MemberValue)]>);

impl MemberFields {
    fn place(&self, name: &str) -> Result<usize, usize> {
        self.0.binary_search_by(|(held, _)| (*held).cmp(name))
    }

    /// The field `name`, if the member has it.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&MemberValue> {
        self.place(name).ok().map(|place| &self.0[place].1)
    }

    /// The field `name` to change, if the member has it.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut MemberValue> {
        self.place(name).ok().map(|place| &mut self.0[place].1)
    }

    /// Whether the member has the field `name`.
    #[must_use]
    pub fn contains_key(&self, name: &str) -> bool {
        self.place(name).is_ok()
    }

    /// Sets the field `name`; what it held before.
    pub fn insert(&mut self, name: &'static str, value: MemberValue) -> Option<MemberValue> {
        match self.place(name) {
            Ok(place) => Some(std::mem::replace(&mut self.0[place].1, value)),
            Err(place) => {
                let mut fields = std::mem::take(&mut self.0).into_vec();
                fields.reserve_exact(1);
                fields.insert(place, (name, value));
                self.0 = fields.into_boxed_slice();
                None
            }
        }
    }

    /// The names of the fields, in order.
    pub fn keys(&self) -> impl Iterator<Item = &&'static str> {
        self.0.iter().map(|(name, _)| name)
    }

    /// What the fields hold, in their names' order.
    pub fn values(&self) -> impl Iterator<Item = &MemberValue> {
        self.0.iter().map(|(_, value)| value)
    }

    /// Every field with its name, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&&'static str, &MemberValue)> {
        self.0.iter().map(|(name, value)| (name, value))
    }

    /// Every field with its name, in order, to change.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&&'static str, &mut MemberValue)> {
        self.0.iter_mut().map(|(name, value)| (&*name, value))
    }

    /// How many fields it has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether it has none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl FromIterator<(&'static str, MemberValue)> for MemberFields {
    /// Of two fields of one name the later holds, as in a map.
    fn from_iter<I: IntoIterator<Item = (&'static str, MemberValue)>>(fields: I) -> Self {
        let mut fields: Vec<_> = fields.into_iter().collect();
        // Stable, so the later of two alike stays the later.
        fields.sort_by_key(|(a, _)| *a);
        fields.reverse();
        fields.dedup_by(|(a, _), (b, _)| a == b);
        fields.reverse();
        Self(fields.into_boxed_slice())
    }
}

impl Extend<(&'static str, MemberValue)> for MemberFields {
    fn extend<I: IntoIterator<Item = (&'static str, MemberValue)>>(&mut self, fields: I) {
        *self = std::mem::take(self).into_iter().chain(fields).collect();
    }
}

impl<const N: usize> From<[(&'static str, MemberValue); N]> for MemberFields {
    fn from(fields: [(&'static str, MemberValue); N]) -> Self {
        fields.into_iter().collect()
    }
}

impl From<BTreeMap<&'static str, MemberValue>> for MemberFields {
    fn from(fields: BTreeMap<&'static str, MemberValue>) -> Self {
        fields.into_iter().collect()
    }
}

impl IntoIterator for MemberFields {
    type Item = (&'static str, MemberValue);
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_vec().into_iter()
    }
}

impl std::ops::Index<&str> for MemberFields {
    type Output = MemberValue;

    /// The field `name`.
    ///
    /// # Panics
    ///
    /// Where the member has no such field.
    fn index(&self, name: &str) -> &MemberValue {
        self.get(name)
            .unwrap_or_else(|| panic!("the member has no field `{name}`"))
    }
}

/// One measured member: a flight's step, a ramp's run.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasuredMember {
    /// Whether it surely is a member; `false` when the measurement could
    /// not decide it.
    pub certain: bool,
    /// Whether the measurement it comes from is exact: its fields' evidence
    /// is then exact, an interval holding only the rounding of exact
    /// arithmetic, unless a field is cited inexact itself. Stated by the
    /// provider from the evidence it measured from, never from its values.
    pub exact: bool,
    /// Every field its list declares, by name.
    pub fields: MemberFields,
    /// What the member itself was measured from, beside what the whole
    /// list was (a window's sill height above one floor: that floor's
    /// extent): an outcome on the member cites it, an outcome on another
    /// member never does.
    pub evidence: Vec<Evidence>,
}

/// What a measurement was made against, beside its value: the objects a
/// finding on it relates (the doors a shelf length kept clear, the
/// counterparts a distance was measured to), sorted by source-qualified
/// identity, and the evidence that reached them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Citation {
    /// The objects measured against.
    pub related: Vec<ObjectId>,
    /// The evidence that reached them, beside the value's own.
    pub evidence: Vec<Evidence>,
    /// What the measurement found that its value does not say, each a
    /// clause a message may quote: why it may be larger or smaller than
    /// measured (a counterpart whose extent cannot be read), in the order
    /// found.
    pub notes: Vec<String>,
    /// The sources measured against, sorted by identity: the reference
    /// source a source is compared with. A message names them.
    pub sources: Vec<SourceId>,
}

/// Trusted code measuring registered values.
pub trait MeasuredProvider: Send + Sync + 'static {
    /// The registered names it measures.
    fn names(&self) -> &'static [&'static str];

    /// The registered member lists it measures.
    fn member_lists(&self) -> &'static [&'static str] {
        &[]
    }

    /// Measures the members `call` (one of [`Self::member_lists`]) lists
    /// of `object`, in the list's order.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        let _ = (object, context);
        Err(PropertyResolutionError::MissingService(message!(
            "no built-in code measures `{call}`",
            call = call.name()
        )))
    }

    /// [`Self::members`], with the evidence of the measurement the list
    /// comes from, cited even when it lists none; without it, none.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn members_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        self.members(call, object, context)
            .map(|members| (members, Vec::new()))
    }

    /// [`Self::members_cited`] for a reader that never reads the fields
    /// `unread`: a list of many members may leave them out, and states every
    /// other as ever. A reader naming any judges numbers and cites the list as
    /// a whole, so where each number came from may be left empty as well.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn members_without(
        &self,
        unread: &[&'static str],
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        let _ = unread;
        self.members_cited(call, object, context)
    }

    /// [`Self::measure`], with what the measurement was made against; by
    /// default nothing.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn measure_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Measurement, Citation), PropertyResolutionError> {
        self.measure(call, object, context)
            .map(|measurement| (measurement, Citation::default()))
    }

    /// Measures `call` (one of [`Self::names`]) of `object`.
    ///
    /// # Errors
    ///
    /// As a property resolution: a missing service, an unreadable object, a
    /// measurement that cannot be made.
    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError>;

    /// Measures `call`, a value whose subject is a source
    /// ([`MeasuredSubject::Source`](axioval_ir::measured::MeasuredSubject::Source)),
    /// of `source`, with what it was measured against: what every object
    /// of the source reads, and what a template judging the source reads
    /// where it holds no object. By default it measures none.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn measure_source(
        &self,
        call: &MeasuredCall,
        source: &SourceId,
        context: &RuleContext<'_>,
    ) -> Result<(Measurement, Citation), PropertyResolutionError> {
        let _ = (source, context);
        Err(PropertyResolutionError::MissingService(message!(
            "no built-in code measures `{call}` of a source",
            call = call.name()
        )))
    }

    /// Measures `call`, a value of the whole project
    /// ([`MeasuredSubject::Project`](axioval_ir::measured::MeasuredSubject::Project)),
    /// with what it was measured against: what every object reads, and
    /// what a template reads once per rule. By default it measures none.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn measure_project(
        &self,
        call: &MeasuredCall,
        context: &RuleContext<'_>,
    ) -> Result<(Measurement, Citation), PropertyResolutionError> {
        let _ = context;
        Err(PropertyResolutionError::MissingService(message!(
            "no built-in code measures `{call}` of the project",
            call = call.name()
        )))
    }

    /// The members `call`, a list whose subject is a source, lists of
    /// `source`, with the evidence of the measurement they come from. By
    /// default it lists none.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn members_of_source(
        &self,
        call: &MeasuredCall,
        source: &SourceId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        let _ = (source, context);
        Err(PropertyResolutionError::MissingService(message!(
            "no built-in code measures `{call}` of a source",
            call = call.name()
        )))
    }

    /// The members `call`, a list whose subject is the project
    /// ([`MeasuredSubject::Project`](axioval_ir::measured::MeasuredSubject::Project)),
    /// lists, with the evidence of the measurement they come from: what a
    /// template's checks of the project read. By default it lists none.
    ///
    /// # Errors
    ///
    /// As [`Self::measure`].
    fn members_of_project(
        &self,
        call: &MeasuredCall,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        let _ = context;
        Err(PropertyResolutionError::MissingService(message!(
            "no built-in code measures `{call}` of the project",
            call = call.name()
        )))
    }

    /// Measures `call` of each of `objects`, one answer per object in
    /// order, each exactly what [`Self::measure`] answers for it: the batch
    /// entry point a run's resolver calls when a template reads one value of
    /// many objects. The default measures one object at a time; a provider
    /// overrides it to read its services and the call's parameters once, or
    /// to ask a service about every object together.
    fn measure_batch(
        &self,
        call: &MeasuredCall,
        objects: &[&ObjectId],
        context: &RuleContext<'_>,
    ) -> Vec<Result<Measurement, PropertyResolutionError>> {
        objects
            .iter()
            .map(|object| {
                let _on = progress::subject(object);
                self.measure(call, object, context)
            })
            .collect()
    }

    /// Whether the provider keeps what it measured for the run itself
    /// ([`MeasuredMemo`]), each value of it a cheap reading of that: a
    /// value read with bound arguments is then not kept a second time. By
    /// default it is kept.
    fn memoizes(&self) -> bool {
        false
    }
}

/// Each measured name's provider, by its position among a registry's
/// providers: built as they are registered, so a read finds its provider
/// by one lookup rather than asking every provider for its names.
pub(crate) type ProviderIndex =
    Arc<std::collections::HashMap<&'static str, usize, foldhash::fast::FixedState>>;

/// The providers of a run, by name, with the run's project and services.
#[derive(Clone)]
pub(crate) struct Providers {
    pub(crate) registered: Arc<Vec<Arc<dyn MeasuredProvider>>>,
    pub(crate) index: ProviderIndex,
    pub(crate) project: Arc<Project>,
}

impl Providers {
    /// The provider measuring `name`.
    pub(crate) fn of(&self, name: &str) -> Option<&Arc<dyn MeasuredProvider>> {
        self.index
            .get(name)
            .and_then(|position| self.registered.get(*position))
    }
}

/// The members of `object` the measured member list `name` lists, as a run
/// measures them.
///
/// # Errors
///
/// An unknown or malformed list, a list no registered code measures, or a
/// measurement that cannot be made.
pub fn measured_members(
    services: &ServiceRegistry,
    object: &ObjectId,
    name: &str,
) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
    measured_members_cited(services, object, name).map(|(members, _)| members)
}

/// [`measured_members`], with the evidence of the measurement the list
/// comes from.
///
/// # Errors
///
/// As [`measured_members`].
pub fn measured_members_cited(
    services: &ServiceRegistry,
    object: &ObjectId,
    name: &str,
) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
    let call = axioval_ir::measured::parse_members(name)
        .map_err(|error| PropertyResolutionError::Unavailable(error.to_string()))?;
    measured_members_bound(services, object, &call)
}

/// [`measured_members_cited`] of a list already parsed, its references
/// bound (`@name` to the rule's parameters, `@anchor` to the checked
/// object): what a template reads of a list naming the rule's parameters.
///
/// # Errors
///
/// As [`measured_members`].
pub fn measured_members_bound(
    services: &ServiceRegistry,
    object: &ObjectId,
    call: &axioval_ir::measured::MeasuredCall,
) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
    measured_members_without(services, object, call, &[])
}

/// [`measured_members_bound`] for a reader that never reads the fields
/// `unread`, which the list may leave out.
///
/// # Errors
///
/// As [`measured_members`].
pub fn measured_members_without(
    services: &ServiceRegistry,
    object: &ObjectId,
    call: &axioval_ir::measured::MeasuredCall,
    unread: &[&'static str],
) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
    call.check_parameters()
        .map_err(|error| PropertyResolutionError::InvalidArgument(error.to_string()))?;
    let providers = services.get::<Providers>().ok_or_else(|| {
        PropertyResolutionError::MissingService(message!(
            "no built-in code measures `{call}` outside a run",
            call = call.name()
        ))
    })?;
    let provider = providers
        .registered
        .iter()
        .find(|provider| provider.member_lists().contains(&call.name()))
        .ok_or_else(|| {
            PropertyResolutionError::MissingService(message!(
                "no built-in code measures `{call}`",
                call = call.name()
            ))
        })?;
    let context = RuleContext {
        project: &providers.project,
        services,
    };
    // A source's list is the list of each of its objects.
    match call.descriptor.subject {
        axioval_ir::measured::MeasuredSubject::Source => {
            return provider.members_of_source(call, &object.source, &context);
        }
        // The project's list, whatever object it is read of.
        axioval_ir::measured::MeasuredSubject::Project => {
            return provider.members_of_project(call, &context);
        }
        axioval_ir::measured::MeasuredSubject::Object => {}
    }
    super::domain::check(
        call.defined_for(),
        call.name(),
        object,
        providers
            .project
            .object(object)
            .map(axioval_ir::Object::kind),
        (
            services.get::<crate::TypeHierarchyServiceHandle>(),
            services
                .peek::<std::sync::Arc<crate::Roles>>()
                .map(AsRef::as_ref),
        ),
    )?;
    let _on = progress::subject(object);
    provider.members_without(unread, call, object, &context)
}

/// What `provider` measures of `call` for `object`: of the object itself,
/// of its source or of the project, as the value's subject is declared,
/// with what it was measured against.
///
/// # Errors
///
/// As [`MeasuredProvider::measure`].
pub(crate) fn measure_subject(
    provider: &dyn MeasuredProvider,
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<(Measurement, Citation), PropertyResolutionError> {
    use axioval_ir::measured::MeasuredSubject;
    match call.descriptor.subject {
        MeasuredSubject::Object => {
            let _on = progress::subject(object);
            provider.measure_cited(call, object, context)
        }
        MeasuredSubject::Source => provider.measure_source(call, &object.source, context),
        MeasuredSubject::Project => provider.measure_project(call, context),
    }
}

/// One per-rule table of the run's memo: its entries by key, hashed by a
/// fast keyed hasher (each table seeded apart).
type Table<K, V> = HashMap<K, V, foldhash::fast::RandomState>;

/// The marker of the memo's shared tables in the run's
/// [`DerivationStore`], apart from any derivation kind.
struct Shared;

/// What providers measured in one run, shared by every rule and template
/// of it.
///
/// A provider answering several values from one measurement (a body's
/// directional extent, read as its length and as the positions of its two
/// ends) memoizes that measurement here, keyed by everything it depends on
/// (the object and the call's parameters, never a rule's), so the run takes
/// it once per object and parameter set however many rules and values read
/// it. Each run installs an empty one ([`crate::Runtime`] replaces any host
/// copy), so nothing measured in one run answers another; outside a run
/// there is none and a provider measures every time.
///
/// Its shared tables are a view of the run's [`DerivationStore`]: each key
/// and value type is a derivation kind whose build is the measurement a
/// caller passes, measured at most once at a time (single flight; see
/// [`crate::derivation`]). Entries are kept by key and value type: two
/// providers using distinct key types never share entries.
///
/// What only one rule reads (a rule's own table or patterns, prepared from
/// its arguments) is kept for that rule alone ([`MeasuredMemo::of_rule`]):
/// the runtime drops it once the rule is evaluated
/// ([`MeasuredMemo::end_rule`]), so a run of many rules does not hold every
/// rule's preparation at once. Rules evaluated at once (#406) each keep
/// their own: the runtime enters a rule's table on the thread evaluating
/// it, and [`crate::Parallelism::map_ordered`] on the workers its subjects
/// are judged on (`RuleTable`); outside a rule, the memo keeps one of
/// its own.
#[derive(Clone, Default)]
pub struct MeasuredMemo {
    store: DerivationStore,
    rule: RuleEntries,
}

/// What [`MeasuredMemo::of_rule`] keeps for one rule, by table type.
type RuleEntries = Arc<Mutex<HashMap<TypeId, Box<dyn Any + Send>>>>;

thread_local! {
    /// The table of the rule this thread evaluates ([`RuleTable::enter`]).
    static RULE: std::cell::RefCell<Option<RuleEntries>> = const { std::cell::RefCell::new(None) };
}

/// The per-rule table of the rule a thread evaluates (#406): rules run at
/// once never read or drop each other's.
pub(crate) struct RuleTable {
    outer: Option<RuleEntries>,
}

impl RuleTable {
    /// Makes an empty table the calling thread's until the guard is
    /// dropped: the table of the rule it is about to evaluate.
    pub(crate) fn enter() -> Self {
        Self::enter_entries(Some(RuleEntries::default()))
    }

    /// The table of the rule the calling thread evaluates, for a worker
    /// it starts to judge that rule's subjects ([`Self::enter_entries`]).
    pub(crate) fn current() -> Option<RuleEntries> {
        RULE.with(|rule| rule.borrow().clone())
    }

    /// Makes `entries` the calling thread's table until the guard is
    /// dropped; `None` makes it have none.
    pub(crate) fn enter_entries(entries: Option<RuleEntries>) -> Self {
        let outer = RULE.with(|rule| std::mem::replace(&mut *rule.borrow_mut(), entries));
        Self { outer }
    }
}

impl Drop for RuleTable {
    fn drop(&mut self) {
        let outer = self.outer.take();
        RULE.with(|rule| *rule.borrow_mut() = outer);
    }
}

impl MeasuredMemo {
    /// A memo whose shared tables are kept in `store`.
    #[must_use]
    pub fn on(store: DerivationStore) -> Self {
        Self {
            store,
            rule: Arc::default(),
        }
    }

    /// The derivation store its shared tables are kept in.
    #[must_use]
    pub fn store(&self) -> &DerivationStore {
        &self.store
    }

    /// The value kept for `key` while the rule being evaluated runs, or
    /// `measure`'s, kept: what only that rule reads. Over a store that
    /// keeps nothing ([`DerivationStore::forgetful`]), measured every time.
    ///
    /// The expression nodes `measure` evaluates are charged to every
    /// caller as if it measured the value itself
    /// ([`crate::expression::budget::built`]), so which subject of the rule
    /// measured it first changes nothing (#447).
    pub fn get_or_measure_for_rule<K, V>(&self, key: K, measure: impl FnOnce() -> V) -> V
    where
        K: Hash + Eq + Send + 'static,
        V: Clone + Send + 'static,
    {
        if !self.store.keeps() {
            return measure();
        }
        let table = TypeId::of::<Table<K, (V, Cost)>>();
        let rule = RuleTable::current().unwrap_or_else(|| Arc::clone(&self.rule));
        if let Ok(entries) = rule.lock()
            && let Some((value, cost)) = entries
                .get(&table)
                .and_then(|entries| entries.downcast_ref::<Table<K, (V, Cost)>>())
                .and_then(|entries| entries.get(&key))
        {
            return budget::read_built(value.clone(), *cost);
        }
        let (value, cost) = budget::built(measure);
        if let Ok(mut entries) = rule.lock()
            && let Some(entries) = entries
                .entry(table)
                .or_insert_with(|| Box::new(Table::<K, (V, Cost)>::default()))
                .downcast_mut::<Table<K, (V, Cost)>>()
        {
            entries.entry(key).or_insert_with(|| (value.clone(), cost));
        }
        budget::read_built(value, cost)
    }

    /// `measure` of `key` kept for the rule being evaluated in `services`'
    /// memo when a run installed one, else measured.
    pub fn of_rule<K, V>(services: &ServiceRegistry, key: K, measure: impl FnOnce() -> V) -> V
    where
        K: Hash + Eq + Send + 'static,
        V: Clone + Send + 'static,
    {
        match services.get::<Self>() {
            Some(memo) => memo.get_or_measure_for_rule(key, measure),
            None => measure(),
        }
    }

    /// Drops what was kept for the rule just evaluated on this thread.
    pub fn end_rule(&self) {
        let rule = RuleTable::current().unwrap_or_else(|| Arc::clone(&self.rule));
        if let Ok(mut entries) = rule.lock() {
            entries.clear();
        }
    }

    /// The value memoized for `key`, or `measure`'s, memoized.
    ///
    /// `measure` runs without the memo locked, so it may read the memo
    /// itself. A key is measured at most once at a time: a caller asking
    /// for a key another thread is measuring waits for it and gets its
    /// value. A measurement that panics memoizes nothing, and whoever waited
    /// for it measures the key itself.
    ///
    /// # Panics
    ///
    /// When measuring `key` needs `key` itself (a cycle,
    /// [`crate::DerivationError::Cycle`]), rather than waiting forever; and when
    /// `measure` panics.
    ///
    /// The expression nodes `measure` evaluates are charged to every
    /// caller as if it measured the value itself
    /// ([`crate::expression::budget::built`]): a caller whose budget cannot
    /// afford them has nothing left (#447).
    pub fn get_or_measure<K, V>(&self, key: K, measure: impl FnOnce() -> V) -> V
    where
        K: Hash + Eq + Send + Sync + 'static,
        V: Clone + Send + 'static,
    {
        match self.store.get_or_build::<Shared, K, (V, Cost), (V, Cost)>(
            crate::derivation::Policy::unplanned(std::any::type_name::<(K, V)>()),
            Keyed::Owned(key),
            || Ok((budget::built(measure), 0)),
            |(value, cost)| (value.clone(), *cost),
        ) {
            Ok((value, cost)) => budget::read_built(value, cost),
            Err(error) => panic!("{error}"),
        }
    }

    /// The value memoized for `key`, if any.
    pub fn get<K, V>(&self, key: &K) -> Option<V>
    where
        K: Hash + Eq + Send + Sync + 'static,
        V: Clone + Send + 'static,
    {
        self.get_with(key, V::clone)
    }

    /// What `read` reads of the value memoized for `key`, if any, without
    /// copying the whole value; a key being measured has none yet. `read`
    /// runs with the memo locked, so it must not read the memo itself.
    pub fn get_with<K, V, R>(&self, key: &K, read: impl FnOnce(&V) -> R) -> Option<R>
    where
        K: Hash + Eq + Send + Sync + 'static,
        V: Send + 'static,
    {
        self.store.read_held::<Shared, K, V, R>(key, read)
    }

    /// Memoizes `value` for `key`, replacing what was memoized: for a
    /// provider adding to what it measured of a key, such as one more axis
    /// of a body whose frame it measured already.
    pub fn insert<K, V>(&self, key: K, value: V)
    where
        K: Hash + Eq + Send + Sync + 'static,
        V: Clone + Send + 'static,
    {
        self.store
            .put::<Shared, K, V>(std::any::type_name::<(K, V)>(), key, value);
    }

    /// Changes what is memoized for `key` (starting from the default) by
    /// `change`, in place: for a provider adding to what it measured of a
    /// key without copying it out and back. `change` runs with the memo
    /// locked, so it must not read the memo itself.
    pub fn update<K, V>(&self, key: K, change: impl FnOnce(&mut V))
    where
        K: Hash + Eq + Send + Sync + 'static,
        V: Default + Send + 'static,
    {
        self.store
            .change::<Shared, K, V>(std::any::type_name::<(K, V)>(), key, change);
    }

    /// `measure` of `key` memoized in `services`' memo when a run installed
    /// one, else measured.
    ///
    /// # Panics
    ///
    /// As [`Self::get_or_measure`].
    pub fn of<K, V>(services: &ServiceRegistry, key: K, measure: impl FnOnce() -> V) -> V
    where
        K: Hash + Eq + Send + Sync + 'static,
        V: Clone + Send + 'static,
    {
        match services.get::<Self>() {
            Some(memo) => memo.get_or_measure(key, measure),
            None => measure(),
        }
    }
}

/// A measured call's bound arguments as a [`MeasuredMemo`] keys them:
/// every argument named (stated, defaulted or absent) with its value, in
/// the order named. Two keys are equal exactly when every argument is,
/// numbers by their bits and selections by their parameter and objects.
///
/// Its hash is computed once, when it is built, and it is cloned by
/// reference; it never formats the arguments, so a selection of many
/// objects costs its size and first object to hash.
#[derive(Clone, Debug)]
pub struct ArgumentsKey {
    hash: u64,
    arguments: Arc<[(&'static str, Option<MeasuredArgument>)]>,
}

impl ArgumentsKey {
    /// Every argument of `call`, by key.
    #[must_use]
    pub fn of(call: &MeasuredCall) -> Self {
        Self::from_parts(
            call.arguments
                .iter()
                .map(|(key, argument)| (*key, Some(argument.clone())))
                .collect(),
        )
    }

    /// The arguments `keys` of `call`, each `None` where the call has none.
    #[must_use]
    pub fn of_keys(call: &MeasuredCall, keys: &[&'static str]) -> Self {
        Self::from_parts(
            keys.iter()
                .map(|key| (*key, call.argument(key).cloned()))
                .collect(),
        )
    }

    fn from_parts(arguments: Arc<[(&'static str, Option<MeasuredArgument>)]>) -> Self {
        use std::hash::Hasher as _;
        // A fixed hasher: keys built apart hash alike.
        let mut hasher =
            std::hash::BuildHasher::build_hasher(&foldhash::fast::FixedState::default());
        for (key, argument) in arguments.iter() {
            key.hash(&mut hasher);
            match argument {
                Some(argument) => {
                    hasher.write_u8(1);
                    hash_argument(argument, &mut hasher);
                }
                None => hasher.write_u8(0),
            }
        }
        Self {
            hash: hasher.finish(),
            arguments,
        }
    }
}

/// `argument` hashed consistently with [`same_argument`].
fn hash_argument(argument: &MeasuredArgument, hasher: &mut impl std::hash::Hasher) {
    std::mem::discriminant(argument).hash(hasher);
    match argument {
        MeasuredArgument::Path(steps) => steps.hash(hasher),
        MeasuredArgument::SourceKind(text)
        | MeasuredArgument::Text(text)
        | MeasuredArgument::Parameter(text) => text.hash(hasher),
        MeasuredArgument::Length(value) | MeasuredArgument::Number(value) => {
            hasher.write_u64(value.to_bits());
        }
        MeasuredArgument::Choice(option) => option.hash(hasher),
        MeasuredArgument::Choices(options) => options.hash(hasher),
        MeasuredArgument::Vector(components) => {
            for component in components {
                hasher.write_u64(component.to_bits());
            }
        }
        MeasuredArgument::Property { set, name } => {
            set.hash(hasher);
            name.hash(hasher);
        }
        MeasuredArgument::Polygon(vertices) => {
            hasher.write_usize(vertices.len());
            for [lateral, up] in vertices {
                hasher.write_u64(lateral.to_bits());
                hasher.write_u64(up.to_bits());
            }
        }
        MeasuredArgument::Anchor => {}
        // A selection hashes by its parameter, its sizes and its first
        // object; equality compares every object.
        MeasuredArgument::Objects(selection) => {
            selection.parameter.hash(hasher);
            hasher.write_usize(selection.matched.len());
            selection.matched.first().hash(hasher);
            hasher.write_usize(selection.undecided.len());
            selection.undecided.first().hash(hasher);
        }
        // Rows hash by their count; equality compares them.
        MeasuredArgument::Table(rows) => hasher.write_usize(rows.len()),
        MeasuredArgument::Truth(value) => value.hash(hasher),
    }
}

/// Whether `a` and `b` are the same argument, numbers compared by their
/// bits so an argument is always the same as itself.
fn same_argument(a: &MeasuredArgument, b: &MeasuredArgument) -> bool {
    let same = |a: f64, b: f64| a.to_bits() == b.to_bits();
    match (a, b) {
        (MeasuredArgument::Length(a), MeasuredArgument::Length(b))
        | (MeasuredArgument::Number(a), MeasuredArgument::Number(b)) => same(*a, *b),
        (MeasuredArgument::Vector(a), MeasuredArgument::Vector(b)) => {
            a.iter().zip(b).all(|(a, b)| same(*a, *b))
        }
        (MeasuredArgument::Polygon(a), MeasuredArgument::Polygon(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|([a0, a1], [b0, b1])| same(*a0, *b0) && same(*a1, *b1))
        }
        (a, b) => a == b,
    }
}

impl PartialEq for ArgumentsKey {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
            && (Arc::ptr_eq(&self.arguments, &other.arguments)
                || (self.arguments.len() == other.arguments.len()
                    && self.arguments.iter().zip(other.arguments.iter()).all(
                        |((key, a), (other_key, b))| {
                            key == other_key
                                && match (a, b) {
                                    (Some(a), Some(b)) => same_argument(a, b),
                                    (None, None) => true,
                                    _ => false,
                                }
                        },
                    )))
    }
}

impl Eq for ArgumentsKey {}

impl Hash for ArgumentsKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

/// Installs `providers` over `project` outside a run, if there are any,
/// with an empty [`MeasuredMemo`] over an empty [`DerivationStore`],
/// installed too: one keeping nothing where the services hold such a store
/// ([`DerivationStore::forgetful`]).
pub(crate) fn install(
    services: &mut ServiceRegistry,
    providers: &[Arc<dyn MeasuredProvider>],
    index: &ProviderIndex,
    project: &Project,
) {
    if providers.is_empty() {
        return;
    }
    let store = if services
        .get::<DerivationStore>()
        .is_some_and(|store| !store.keeps())
    {
        DerivationStore::forgetful()
    } else {
        DerivationStore::new()
    };
    services.replace(store.clone());
    install_on(services, providers, index, project, store);
}

/// Installs `providers` for a run over `project`, if there are any, with
/// an empty [`MeasuredMemo`] over `store`, the run's own (#451): the
/// memo's tables are then bounded, budgeted and reported with every
/// other kind the run keeps.
pub(crate) fn install_on(
    services: &mut ServiceRegistry,
    providers: &[Arc<dyn MeasuredProvider>],
    index: &ProviderIndex,
    project: &Project,
    store: DerivationStore,
) {
    if providers.is_empty() {
        return;
    }
    services.replace(MeasuredMemo::on(store));
    services.replace(Providers {
        registered: Arc::new(providers.to_vec()),
        index: Arc::clone(index),
        project: Arc::new(project.clone()),
    });
}

#[cfg(test)]
mod tests {
    use super::Measurement;

    fn share() -> Measurement {
        Measurement::Rounded {
            lower: 0.5,
            upper: 0.5,
            dimension: None,
            locator: "share".to_owned(),
        }
    }

    #[test]
    fn a_rounding_is_stated_beside_the_value_once() {
        assert_eq!(share().parts(), (&share(), None));
        let stated = share().within(1e-7).within(2e-7);
        assert_eq!(stated.parts(), (&share(), Some(2e-7)));
        let absent = Measurement::Absent {
            locator: "none".to_owned(),
        };
        assert_eq!(absent.clone().within(1e-7), absent);
        for nonsense in [f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(share().within(nonsense), share());
        }
    }

    #[test]
    fn a_locator_changes_beneath_a_stated_rounding() {
        let located = share().within(1e-7).located(|own| format!("a: {own}"));
        assert_eq!(
            located,
            share().located(|own| format!("a: {own}")).within(1e-7)
        );
    }
}

#[cfg(test)]
mod member_fields_tests {
    use std::collections::BTreeMap;

    use super::{MemberFields, MemberValue};

    fn text(text: &str) -> MemberValue {
        MemberValue::Text { text: text.into() }
    }

    /// The fields read, change and order as the map of the same steps does.
    #[test]
    fn member_fields_are_read_as_a_map_is() {
        let steps = [
            ("m", "1"),
            ("a", "2"),
            ("z", "3"),
            ("a", "4"),
            ("k", "5"),
            ("m", "6"),
        ];
        let mut map = BTreeMap::new();
        let mut fields = MemberFields::default();
        for (name, value) in steps {
            assert_eq!(
                fields.insert(name, text(value)),
                map.insert(name, text(value))
            );
            assert!(fields.iter().eq(map.iter()));
            assert!(fields.keys().eq(map.keys()) && fields.values().eq(map.values()));
            assert_eq!(fields.len(), map.len());
        }
        let steps = steps.map(|(name, value)| (name, text(value)));
        assert_eq!(MemberFields::from(steps.clone()), fields);
        let (first, rest) = steps.split_at(3);
        let mut extended: MemberFields = first.iter().cloned().collect();
        extended.extend(rest.iter().cloned());
        assert_eq!(extended, fields);
        assert_eq!(MemberFields::from(map.clone()), fields);
        for name in ["", "a", "b", "k", "m", "z", "zz"] {
            assert_eq!(fields.get(name), map.get(name), "{name}");
            assert_eq!(fields.contains_key(name), map.contains_key(name));
        }
        *fields.get_mut("k").unwrap() = text("7");
        assert_eq!(fields["k"], text("7"));
        assert!(fields.into_iter().map(|(name, _)| name).eq(map.into_keys()));
    }
}
