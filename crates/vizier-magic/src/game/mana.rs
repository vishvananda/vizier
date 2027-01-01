use std::collections::{BTreeMap, BTreeSet};

use crate::state::{
    Color, FormatRuleId, ManaKind, ManaRequirement, ManaRiderId, ManaUnit, ObjectReference,
    Payment, PaymentRecord, RulesSource,
};

/// Stable integer representation for mana kinds captured in rule effects.
/// This matches the artifact codec in `vizier-content-magic`.
pub(super) const fn mana_kind_tag(kind: ManaKind) -> i64 {
    match kind {
        ManaKind::White => 1,
        ManaKind::Blue => 2,
        ManaKind::Black => 3,
        ManaKind::Red => 4,
        ManaKind::Green => 5,
        ManaKind::Colorless => 6,
    }
}

pub(super) const fn mana_kind_from_tag(tag: i64) -> Option<ManaKind> {
    match tag {
        1 => Some(ManaKind::White),
        2 => Some(ManaKind::Blue),
        3 => Some(ManaKind::Black),
        4 => Some(ManaKind::Red),
        5 => Some(ManaKind::Green),
        6 => Some(ManaKind::Colorless),
        _ => None,
    }
}

pub(super) const UNCOUNTERABLE_SPELL_RIDER: ManaRiderId = ManaRiderId(1);
/// The rule that a haste designation from spent mana comes from.
pub(crate) const MANA_HASTE_RULE: crate::state::RuleTag = crate::state::RuleTag(1_066);
pub(super) const UNLIMITED_MANA_RULE: FormatRuleId = FormatRuleId(1);
/// Pays what a search has shown the player can produce without bound.
pub(super) const UNBOUNDED_MANA_RULE: FormatRuleId = FormatRuleId(2);

/// A set of mana kinds, one bit each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ManaKindSet(u8);

impl From<ManaKind> for ManaKindSet {
    fn from(kind: ManaKind) -> Self {
        Self::singleton(kind)
    }
}

impl ManaKindSet {
    const fn bit(kind: ManaKind) -> u8 {
        1 << match kind {
            ManaKind::White => 0,
            ManaKind::Blue => 1,
            ManaKind::Black => 2,
            ManaKind::Red => 3,
            ManaKind::Green => 4,
            ManaKind::Colorless => 5,
        }
    }

    pub(crate) const fn contains(self, kind: ManaKind) -> bool {
        self.0 & Self::bit(kind) != 0
    }

    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn bits(self) -> u8 {
        self.0
    }

    pub(crate) const fn singleton(kind: ManaKind) -> Self {
        Self(Self::bit(kind))
    }

    pub(crate) fn from_kinds(kinds: &[ManaKind]) -> Self {
        kinds
            .iter()
            .fold(Self::default(), |set, kind| Self(set.0 | Self::bit(*kind)))
    }

    pub(crate) fn kinds(self) -> Vec<ManaKind> {
        [
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
            ManaKind::Colorless,
        ]
        .into_iter()
        .filter(|kind| self.contains(*kind))
        .collect()
    }
}

/// Mana a player may take as given: every kind, as a test or a puzzle
/// allows, or the kinds a search has shown the player can produce without
/// bound, so that a line needing any amount of them can be read without
/// producing it first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct UnlimitedMana {
    pub(crate) every_kind: bool,
    pub(crate) kinds: ManaKindSet,
}

impl UnlimitedMana {
    fn covers(self, required: RequiredKind) -> bool {
        match required {
            RequiredKind::Snow => false,
            RequiredKind::Any => self.every_kind || !self.kinds.is_empty(),
            RequiredKind::Exact(kind) => self.every_kind || self.kinds.contains(kind),
            RequiredKind::OneOf(first, second) => {
                self.every_kind || self.kinds.contains(first) || self.kinds.contains(second)
            }
        }
    }

    fn payment(self, required: RequiredKind) -> (FormatRuleId, ManaKind) {
        let kind = match required {
            RequiredKind::Exact(kind) => kind,
            RequiredKind::OneOf(first, _) if self.every_kind => first,
            RequiredKind::OneOf(first, second) => {
                if self.kinds.contains(first) {
                    first
                } else {
                    second
                }
            }
            RequiredKind::Any if self.every_kind => ManaKind::Colorless,
            RequiredKind::Any => self
                .kinds
                .kinds()
                .first()
                .copied()
                .unwrap_or(ManaKind::Colorless),
            RequiredKind::Snow => ManaKind::Colorless,
        };
        let rule = if self.every_kind {
            UNLIMITED_MANA_RULE
        } else {
            UNBOUNDED_MANA_RULE
        };
        (rule, kind)
    }
}

#[path = "mana_spend_terms.rs"]
mod spend_terms;
#[path = "mana_spend_traits.rs"]
mod spend_traits;
pub(super) use spend_traits::{SpellFacts, SpendTraits};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ManaSpendKind {
    Spell(SpendTraits),
    SpellWithObject(SpendTraits, vizier_core::ObjectId),
    EquipmentSpellWithObject(SpendTraits, vizier_core::ObjectId),
    ActivatedAbility(SpendTraits),
    EquipAbility(SpendTraits),
    CumulativeUpkeep,
    /// The special action that unlocks a Room's door (CR 709.5e).
    UnlockDoor,
    /// Turning the permanent that the traits describe face up (CR 116.2b).
    TurnFaceUp(SpendTraits),
    /// The special action that foretells a card (CR 702.143a).
    Foretell,
    Other,
    /// A payment during a resolution whose cost contains {X}.
    OtherWithX,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ManaSpendPermissions {
    pub(super) waterbend_maximum: u32,
    spend_as: BTreeSet<(ManaKind, ManaKind)>,
    actual_kind_by_requirement: BTreeMap<usize, ManaKindSet>,
}

impl ManaSpendPermissions {
    pub(super) fn allow(&mut self, actual: ManaKind, allowed_as: ManaKind) {
        self.spend_as.insert((actual, allowed_as));
    }

    pub(super) fn require_spendable_kind(&mut self, requirement: usize, kinds: ManaKindSet) {
        let actual_kinds = self
            .spend_as
            .iter()
            .fold(kinds, |accepted, (actual, as_kind)| {
                if kinds.contains(*as_kind) {
                    accepted.union((*actual).into())
                } else {
                    accepted
                }
            });
        self.require_actual_kind(requirement, actual_kinds);
    }

    pub(super) fn require_actual_kind(
        &mut self,
        requirement: usize,
        kinds: impl Into<ManaKindSet>,
    ) {
        self.actual_kind_by_requirement
            .insert(requirement, kinds.into());
    }

    pub(super) fn unique_substitute(
        &self,
        actual: ManaKind,
        kinds: ManaKindSet,
    ) -> Option<ManaKind> {
        if kinds.contains(actual) {
            return None;
        }
        let mut choices = self.spend_as.iter().filter_map(|(source, as_kind)| {
            (*source == actual && kinds.contains(*as_kind)).then_some(*as_kind)
        });
        let choice = choices.next()?;
        choices.next().is_none().then_some(choice)
    }

    fn permits(&self, actual: ManaKind, required: ManaKind) -> bool {
        self.spend_as.contains(&(actual, required))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ManaPayment {
    pub remaining: Vec<ManaUnit>,
    pub record: PaymentRecord,
}

pub(super) fn spend_mana(
    pool: &[ManaUnit],
    requirements: &[ManaRequirement],
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    unlimited: UnlimitedMana,
) -> Option<ManaPayment> {
    spend_mana_with_assignments(pool, requirements, spend_kind, permissions, unlimited, &[])
}

pub(super) fn spend_mana_with_assignments(
    pool: &[ManaUnit],
    requirements: &[ManaRequirement],
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    unlimited: UnlimitedMana,
    assignments: &[(usize, usize)],
) -> Option<ManaPayment> {
    let spent = vizier_engine::payment_plan::payment_with_fixed(
        pool,
        requirements,
        &ManaSpendRules {
            spend_kind,
            requirements,
            permissions,
            unlimited,
        },
        assignments,
    )?;
    let mut remaining = spent.pool;
    remaining.retain(|unit| unit.amount.get() != 0);
    Some(ManaPayment {
        remaining,
        record: spent.record,
    })
}

struct ManaSpendRules<'a> {
    spend_kind: &'a ManaSpendKind,
    requirements: &'a [ManaRequirement],
    permissions: &'a ManaSpendPermissions,
    unlimited: UnlimitedMana,
}
impl vizier_engine::payment_spend::SpendRules<ManaUnit> for ManaSpendRules<'_> {
    type Payment = Payment;
    fn requirement_order(&self) -> Vec<usize> {
        payment_order(self.requirements, self.permissions)
    }
    fn unit_order(&self, requirement: usize, pool: &[ManaUnit]) -> Vec<usize> {
        let (_, kind) = requirement_parts(self.requirements[requirement]);
        let mut order = (0..pool.len()).collect::<Vec<_>>();
        order.sort_by_key(|unit| {
            let unit = &pool[*unit];
            (
                kind_match_rank(requirement, kind, unit, self.permissions),
                unit.cast_only.is_none(),
            )
        });
        order
    }
    fn covered_payment(&self, requirement: crate::state::CostComponentId) -> Option<Payment> {
        let (needed, kind) = requirement_parts(
            self.requirements[usize::try_from(requirement.0).expect("bounded requirement index")],
        );
        if !self.unlimited.covers(kind) || needed <= 0 {
            return None;
        }
        let (rule, kind) = self.unlimited.payment(kind);
        Some(Payment {
            requirement,
            source: RulesSource::Format(rule),
            produced_by: vizier_core::EventSeq(0),
            amount: needed.into(),
            riders: Vec::new(),
            kind,
            snow: false,
            restrictions: Vec::new(),
        })
    }
    fn payment(
        &self,
        requirement: crate::state::CostComponentId,
        unit: &ManaUnit,
        amount: vizier_core::CheckedI64,
    ) -> Payment {
        Payment {
            requirement,
            source: RulesSource::Object(unit.source.clone()),
            produced_by: unit.produced_by,
            amount,
            riders: spend_terms::riders_paid(&unit.riders, self.spend_kind),
            kind: unit.kind,
            snow: unit.snow,
            restrictions: unit.restrictions.clone(),
        }
    }
}

/// Capacitated bipartite flow. One vertex per requirement and pool entry;
/// amounts remain capacities, never expanded into individual mana units.
pub(super) use vizier_engine::payment::Allocation as ManaAllocation;

pub(super) fn allocate_mana(
    pool: &[ManaUnit],
    requirements: &[ManaRequirement],
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    unlimited: UnlimitedMana,
) -> Option<ManaAllocation> {
    vizier_engine::payment_plan::allocation(
        pool,
        requirements,
        &ManaSpendRules {
            spend_kind,
            requirements,
            permissions,
            unlimited,
        },
    )
}

impl vizier_engine::payment_plan::AllocationRules<ManaUnit> for ManaSpendRules<'_> {
    fn constrain_available(&self, pool: &[ManaUnit], available: &mut [i64]) {
        super::payment::waterbend::bound_units(pool, available, self.permissions.waterbend_maximum);
    }
    fn eligible_units(&self, requirement: usize, pool: &[ManaUnit]) -> Vec<usize> {
        let kind = requirement_parts(self.requirements[requirement]).1;
        let mut usable = (0..=1)
            .flat_map(|rank| {
                pool.iter().enumerate().filter_map(move |(index, unit)| {
                    (kind_match_rank(requirement, kind, unit, self.permissions) == Some(rank)
                        && restrictions_allow(
                            unit,
                            self.spend_kind,
                            self.permissions,
                            has_colorless(self.requirements),
                        ))
                    .then_some(index)
                })
            })
            .collect::<Vec<_>>();
        if pool.iter().any(|unit| unit.cast_only.is_some()) {
            // Prefer spending the exact spell's constrained sources, while
            // retaining the normal colored-matching order.
            usable.sort_by_key(|index| {
                let unit = &pool[*index];
                (
                    kind_match_rank(requirement, kind, unit, self.permissions),
                    unit.cast_only.is_none(),
                )
            });
        }
        usable
    }
    fn covered(&self, requirement: usize) -> bool {
        self.unlimited
            .covers(requirement_parts(self.requirements[requirement]).1)
    }
}

/// Allocate explicitly declared historical mana without inventing mana-source
/// objects or adding resources to a live pool. Uses the production flow solver.
pub(super) fn allocate_declared_mana(
    pool: &[(ManaKind, i64, bool)],
    requirements: &[ManaRequirement],
) -> Option<ManaAllocation> {
    let permissions = ManaSpendPermissions::default();
    let allocation = ManaAllocation {
        paid: vec![vec![0; pool.len()]; requirements.len()],
        unpaid: requirements
            .iter()
            .map(|value| requirement_parts(*value).0)
            .collect(),
    };
    let available = pool.iter().map(|unit| unit.1).collect::<Vec<_>>();
    if available
        .iter()
        .chain(&allocation.unpaid)
        .any(|amount| *amount < 0)
    {
        return None;
    }
    let eligible = requirements
        .iter()
        .map(|requirement| {
            let required = requirement_parts(*requirement).1;
            (0..=1)
                .flat_map(|rank| {
                    let permissions = &permissions;
                    pool.iter().enumerate().filter_map(move |(index, unit)| {
                        (ordinary_match_rank(required, unit.0, unit.2, permissions) == Some(rank))
                            .then_some(index)
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    vizier_engine::payment::allocate(
        &available,
        &allocation.unpaid,
        &eligible,
        &payment_order(requirements, &permissions),
        &vec![false; requirements.len()],
    )
}

// Allocation and event emission share the established cost-component ordering.
fn payment_order(
    requirements: &[ManaRequirement],
    permissions: &ManaSpendPermissions,
) -> Vec<usize> {
    let mut order = (0..requirements.len()).collect::<Vec<_>>();
    order.sort_by_key(|index| {
        (
            !permissions.actual_kind_by_requirement.contains_key(index),
            !permissions.actual_kind_by_requirement.contains_key(index)
                && matches!(requirements[*index], ManaRequirement::Generic(_)),
            *index,
        )
    });
    order
}

pub(super) fn remaining_requirements(
    pool: &[ManaUnit],
    requirements: &[ManaRequirement],
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    unlimited: UnlimitedMana,
) -> Vec<ManaRequirement> {
    let Some(allocation) = allocate_mana(pool, requirements, spend_kind, permissions, unlimited)
    else {
        return requirements.to_vec();
    };
    requirements
        .iter()
        .zip(allocation.unpaid)
        .filter(|(_, amount)| *amount > 0)
        .map(|(requirement, amount)| requirement_with_amount(*requirement, amount))
        .collect()
}

pub(super) fn floating_assignment_kinds(
    unit: &ManaUnit,
    requirement: ManaRequirement,
    component: usize,
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    constraint: Option<(usize, ManaKindSet)>,
    colorless_in_cost: bool,
) -> Vec<ManaKind> {
    let (amount, kind) = requirement_parts(requirement);
    if amount <= 0
        || !restrictions_allow(unit, spend_kind, permissions, colorless_in_cost)
        || kind_match_rank(component, kind, unit, permissions).is_none()
    {
        return Vec::new();
    }
    let kinds = match kind {
        RequiredKind::Any => constraint
            .filter(|(index, _)| *index == component)
            .map_or_else(|| unit.kind.into(), |(_, kinds)| kinds),
        RequiredKind::Snow => unit.kind.into(),
        RequiredKind::Exact(kind) => kind.into(),
        RequiredKind::OneOf(first, second) => ManaKindSet::singleton(first).union(second.into()),
    };
    if kinds.contains(unit.kind) {
        return vec![unit.kind];
    }
    kinds
        .kinds()
        .into_iter()
        .filter(|kind| permissions.permits(unit.kind, *kind))
        .collect()
}

pub(super) fn can_contribute(
    units: &[ManaUnit],
    requirements: &[ManaRequirement],
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
) -> bool {
    requirements.iter().enumerate().any(|(index, requirement)| {
        let (amount, kind) = requirement_parts(*requirement);
        amount > 0
            && units.iter().any(|unit| {
                unit.amount.get() > 0
                    && kind_match_rank(index, kind, unit, permissions).is_some()
                    && restrictions_allow(
                        unit,
                        spend_kind,
                        permissions,
                        has_colorless(requirements),
                    )
            })
    })
}

fn requirement_with_amount(value: ManaRequirement, amount: i64) -> ManaRequirement {
    match value {
        ManaRequirement::Generic(_) => ManaRequirement::Generic(amount.into()),
        ManaRequirement::Colored(color, _) => ManaRequirement::Colored(color, amount.into()),
        ManaRequirement::Hybrid(first, second, _) => {
            ManaRequirement::Hybrid(first, second, amount.into())
        }
        ManaRequirement::Colorless(_) => ManaRequirement::Colorless(amount.into()),
        ManaRequirement::Snow(_) => ManaRequirement::Snow(amount.into()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RequiredKind {
    Any,
    Exact(ManaKind),
    OneOf(ManaKind, ManaKind),
    Snow,
}

fn requirement_parts(requirement: ManaRequirement) -> (i64, RequiredKind) {
    match requirement {
        ManaRequirement::Generic(amount) => (amount.get(), RequiredKind::Any),
        ManaRequirement::Colored(color, amount) => {
            (amount.get(), RequiredKind::Exact(color_kind(color)))
        }
        ManaRequirement::Hybrid(first, second, amount) => (
            amount.get(),
            RequiredKind::OneOf(color_kind(first), color_kind(second)),
        ),
        ManaRequirement::Colorless(amount) => {
            (amount.get(), RequiredKind::Exact(ManaKind::Colorless))
        }
        ManaRequirement::Snow(amount) => (amount.get(), RequiredKind::Snow),
    }
}

pub(super) const fn color_kind(color: Color) -> ManaKind {
    match color {
        Color::White => ManaKind::White,
        Color::Blue => ManaKind::Blue,
        Color::Black => ManaKind::Black,
        Color::Red => ManaKind::Red,
        Color::Green => ManaKind::Green,
    }
}

fn kind_match_rank(
    requirement: usize,
    required: RequiredKind,
    actual: &ManaUnit,
    permissions: &ManaSpendPermissions,
) -> Option<u8> {
    if matches!(required, RequiredKind::Any)
        && actual.restrictions.iter().any(|restriction| {
            restriction.definition()
                == Some(vizier_content_magic::ManaSpendRestrictionDefinition::NotForGenericCosts)
        })
    {
        return None;
    }
    if super::payment::improvise::is_improvise_unit(actual)
        || super::payment::delve::is_delve_unit(actual)
        || super::payment::waterbend::is_waterbend_unit(actual)
    {
        return matches!(required, RequiredKind::Any).then_some(0);
    }
    if super::payment::convoke::is_convoke_unit(actual) {
        return match (required, actual.kind) {
            (RequiredKind::Any, _) => Some(0),
            (RequiredKind::Exact(kind), actual)
                if kind == actual && actual != ManaKind::Colorless =>
            {
                Some(0)
            }
            (RequiredKind::OneOf(first, second), actual) if first == actual || second == actual => {
                Some(0)
            }
            _ => None,
        };
    }
    if let Some(exact) = permissions.actual_kind_by_requirement.get(&requirement)
        && !exact.contains(actual.kind)
    {
        return None;
    }
    ordinary_match_rank(required, actual.kind, actual.snow, permissions)
}

fn ordinary_match_rank(
    required: RequiredKind,
    actual_kind: ManaKind,
    snow: bool,
    permissions: &ManaSpendPermissions,
) -> Option<u8> {
    match required {
        RequiredKind::Any if actual_kind == ManaKind::Colorless => Some(0),
        RequiredKind::Any => Some(1),
        RequiredKind::Exact(kind) if kind == actual_kind => Some(0),
        RequiredKind::Exact(kind) if permissions.permits(actual_kind, kind) => Some(1),
        RequiredKind::OneOf(first, second) if first == actual_kind || second == actual_kind => {
            Some(0)
        }
        RequiredKind::OneOf(first, second)
            if permissions.permits(actual_kind, first)
                || permissions.permits(actual_kind, second) =>
        {
            Some(1)
        }
        RequiredKind::Snow if snow => Some(0),
        RequiredKind::Exact(_) | RequiredKind::OneOf(_, _) | RequiredKind::Snow => None,
    }
}

/// Whether the cost contains {C} (rule 107.4c).
pub(super) fn has_colorless(requirements: &[ManaRequirement]) -> bool {
    requirements.iter().any(
        |requirement| matches!(requirement, ManaRequirement::Colorless(amount) if amount.get() > 0),
    )
}

fn restrictions_allow(
    unit: &ManaUnit,
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    colorless_in_cost: bool,
) -> bool {
    if super::payment::waterbend::is_waterbend_unit(unit) {
        return permissions.waterbend_maximum > 0;
    }
    if super::payment::improvise::is_improvise_unit(unit)
        || super::payment::convoke::is_convoke_unit(unit)
        || super::payment::delve::is_delve_unit(unit)
    {
        return matches!(
            spend_kind,
            ManaSpendKind::Spell(_)
                | ManaSpendKind::SpellWithObject(_, _)
                | ManaSpendKind::EquipmentSpellWithObject(_, _)
        );
    }
    let cast_only_allows = unit.cast_only.as_ref().is_none_or(|restriction| {
        matches!(
            (spend_kind, restriction.spell.as_ref()),
            (
                ManaSpendKind::SpellWithObject(_, spell)
                | ManaSpendKind::EquipmentSpellWithObject(_, spell),
                Some(ObjectReference::Live(permitted)),
            ) if spell == permitted
        )
    });
    cast_only_allows
        && spend_terms::producer_allows(unit, spend_kind)
        && spend_terms::allow(unit, spend_kind, colorless_in_cost)
}

pub(super) fn restriction_label(
    catalog: &vizier_content_magic::DefinitionCatalog,
    restrictions: &[vizier_content_magic::ManaSpendRestrictionDefinition],
) -> String {
    use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
    let mut labels = Vec::new();
    let mut terms = Vec::new();
    for restriction in restrictions {
        match restriction {
            Restriction::NotForGenericCosts => {
                labels.push(Some("cannot pay generic mana costs".to_owned()));
            }
            Restriction::Term(term) => terms.push(*term),
            // Neither limits the mana, so neither is part of this label.
            Restriction::Rider(_) | Restriction::ProducedBy(_) => {}
        }
    }
    if terms.iter().all(|term| {
        term.negated
            && term.atom
                == vizier_content_magic::ManaSpendAtom::Quality(
                    vizier_content_magic::ManaSpendQuality::Any,
                )
    }) && !terms.is_empty()
    {
        return "This mana can't be spent".to_owned();
    }
    if !terms.is_empty() {
        labels.push(vizier_content_magic::mana_spend_label(
            &terms,
            &catalog.registries,
        ));
    }
    labels.into_iter().collect::<Option<Vec<_>>>().map_or_else(
        || "Unsupported mana restriction".to_owned(),
        |labels| {
            if labels.is_empty() {
                String::new()
            } else {
                format!("Spend only to {}", labels.join(" and "))
            }
        },
    )
}

#[cfg(test)]
#[path = "mana_colored_spell_tests.rs"]
mod colored_spell_tests;

#[cfg(test)]
mod tests {
    use vizier_core::EventSeq;

    use super::{
        ManaKindSet, ManaSpendKind, ManaSpendPermissions, UNBOUNDED_MANA_RULE,
        UNCOUNTERABLE_SPELL_RIDER, UNLIMITED_MANA_RULE, UnlimitedMana, mana_kind_from_tag,
        mana_kind_tag, remaining_requirements, spend_mana,
    };
    use crate::state::{
        Color, ManaExpiry, ManaKind, ManaRequirement, ManaRestrictionId, ManaUnit, ObjectReference,
    };

    fn unit(kind: ManaKind, amount: i64) -> ManaUnit {
        ManaUnit {
            kind,
            amount: amount.into(),
            source: ObjectReference::Live(vizier_core::ObjectId::from_parts(0, 1)),
            produced_by: EventSeq(1),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        }
    }

    #[test]
    fn tap_permission_intersects_existing_mana_restrictions() {
        use vizier_content_magic::{
            CardTypeId, ManaPayments, ManaSpendRestrictionDefinition as Restriction,
        };
        let creature = CardTypeId::from_index(1);
        let restrict = |original: &[Restriction]| {
            let mut mana = unit(ManaKind::Green, 1);
            mana.restrictions = original
                .iter()
                .map(|item| ManaRestrictionId::from_definition(*item).unwrap())
                .collect();
            crate::game::mana_unit_restrictions::restrict_payments(&mut mana, ManaPayments::CAST)
                .unwrap();
            mana
        };
        let spell = ManaSpendKind::Spell(vec![creature].into());
        let other = ManaSpendKind::Spell(Vec::new().into());
        let activation = ManaSpendKind::ActivatedAbility(vec![creature].into());
        let allows = |mana: &ManaUnit, kind: &ManaSpendKind| {
            super::restrictions_allow(mana, kind, &ManaSpendPermissions::default(), false)
        };
        let ordinary = restrict(&[]);
        assert!(allows(&ordinary, &spell) && allows(&ordinary, &other));
        assert!(!allows(&ordinary, &activation));
        let either = restrict(&Restriction::cast_card_type_or_non_spell_costs(creature));
        assert!(allows(&either, &spell));
        assert!(!allows(&either, &other) && !allows(&either, &activation));
        let neither = restrict(&[Restriction::activate_any()]);
        assert!(!allows(&neither, &spell) && !allows(&neither, &activation));
        let mixed_group = restrict(&[Restriction::cast_any(), Restriction::activate_any()]);
        assert!(!allows(&mixed_group, &spell) && !allows(&mixed_group, &activation));
    }

    #[test]
    fn spending_unions_round_trip_and_keep_spell_and_activation_contexts_distinct() {
        use vizier_content_magic::{CardTypeId, ManaSpendRestrictionDefinition as Restriction};
        let a = CardTypeId::from_index(0);
        let b = CardTypeId::from_index(1);
        let c = CardTypeId::from_index(2);
        let term = |group, payments, card_type| {
            Restriction::Term(vizier_content_magic::ManaSpendTerm {
                group,
                payments,
                negated: false,
                atom: vizier_content_magic::ManaSpendAtom::Quality(
                    vizier_content_magic::ManaSpendQuality::CardType(card_type),
                ),
            })
        };
        let cast = vizier_content_magic::ManaPayments::CAST;
        let pair = [term(0, cast, a), term(1, cast, b)];
        let both = [term(
            0,
            cast | vizier_content_magic::ManaPayments::ACTIVATE_PERMANENT,
            a,
        )];
        let allows = |definitions: &[Restriction], kind| {
            let mut mana = unit(ManaKind::Colorless, 1);
            for definition in definitions {
                let id = ManaRestrictionId::from_definition(*definition).unwrap();
                assert_eq!(id.definition(), Some(*definition));
                mana.restrictions.push(id);
            }
            super::restrictions_allow(&mana, &kind, &ManaSpendPermissions::default(), false)
        };
        for (kind, pair_allowed, both_allowed) in [
            (ManaSpendKind::Spell(vec![a].into()), true, true),
            (ManaSpendKind::Spell(vec![b, c].into()), true, false),
            (ManaSpendKind::Spell(vec![c].into()), false, false),
            (ManaSpendKind::ActivatedAbility(vec![a].into()), false, true),
            (
                ManaSpendKind::ActivatedAbility(vec![b].into()),
                false,
                false,
            ),
            (
                ManaSpendKind::ActivatedAbility(Vec::new().into()),
                false,
                false,
            ),
            (ManaSpendKind::EquipAbility(vec![a].into()), false, true),
            (ManaSpendKind::Other, false, false),
        ] {
            assert_eq!(allows(&pair, kind.clone()), pair_allowed, "{kind:?}");
            assert_eq!(allows(&both, kind), both_allowed);
        }
        // A term has eleven bits for an identity.
        assert_eq!(
            ManaRestrictionId::cast_spell_with_card_type(CardTypeId::from_index(1 << 11)),
            None
        );
        // Retired ID ranges decode to nothing.
        for retired in [
            0x4000_0001,
            0x8000_0001,
            0xc000_0003,
            0xc000_0004,
            0xd000_0001,
            0xe000_0001,
            0xf000_0000,
        ] {
            assert_eq!(ManaRestrictionId(retired).definition(), None);
        }
    }

    fn powerstone_restriction_contract() {
        use vizier_content_magic::{CardTypeId, ManaSpendRestrictionDefinition as Restriction};
        let artifact = CardTypeId::from_index(0);
        let creature = CardTypeId::from_index(1);
        let mut mana = unit(ManaKind::Colorless, 1);
        for definition in Restriction::cast_card_type_or_non_spell_costs(artifact) {
            let restriction = crate::state::ManaRestrictionId::from_definition(definition).unwrap();
            assert_eq!(restriction.definition(), Some(definition));
            mana.restrictions.push(restriction);
        }
        assert_eq!(crate::state::ManaRestrictionId(0).definition(), None);
        for (kind, allowed) in [
            (ManaSpendKind::Spell(vec![artifact].into()), true),
            (ManaSpendKind::Spell(vec![creature].into()), false),
            (
                ManaSpendKind::SpellWithObject(
                    vec![artifact].into(),
                    vizier_core::ObjectId::from_parts(0, 1),
                ),
                true,
            ),
            (
                ManaSpendKind::SpellWithObject(
                    vec![creature].into(),
                    vizier_core::ObjectId::from_parts(0, 1),
                ),
                false,
            ),
            (ManaSpendKind::ActivatedAbility(vec![creature].into()), true),
            (ManaSpendKind::CumulativeUpkeep, true),
            (ManaSpendKind::Other, true),
        ] {
            let allocation = super::allocate_mana(
                std::slice::from_ref(&mana),
                &[ManaRequirement::Generic(1.into())],
                &kind,
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            )
            .unwrap();
            assert_eq!(allocation.unpaid == [0], allowed, "{kind:?}");
        }
    }

    #[test]
    fn declared_payment_matches_unrestricted_production_allocation() {
        use super::{allocate_declared_mana, allocate_mana};
        powerstone_restriction_contract();
        let kinds = [
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
            ManaKind::Colorless,
        ];
        let costs = [
            vec![ManaRequirement::Generic(2_i64.into())],
            vec![
                ManaRequirement::Colored(Color::Red, 1_i64.into()),
                ManaRequirement::Generic(1_i64.into()),
            ],
            vec![
                ManaRequirement::Hybrid(Color::Red, Color::Blue, 1_i64.into()),
                ManaRequirement::Hybrid(Color::Blue, Color::Green, 1_i64.into()),
            ],
            vec![
                ManaRequirement::Snow(1_i64.into()),
                ManaRequirement::Colored(Color::Red, 1_i64.into()),
            ],
            vec![
                ManaRequirement::Colorless(1_i64.into()),
                ManaRequirement::Generic(1_i64.into()),
            ],
        ];
        for first in kinds {
            for second in kinds {
                for snow in [false, true] {
                    let declared = [(first, 1, snow), (second, 1, false)];
                    let mut pool = [unit(first, 1), unit(second, 1)];
                    pool[0].snow = snow;
                    for requirements in &costs {
                        let historical = allocate_declared_mana(&declared, requirements).unwrap();
                        let ordinary = allocate_mana(
                            &pool,
                            requirements,
                            &ManaSpendKind::Other,
                            &ManaSpendPermissions::default(),
                            UnlimitedMana::default(),
                        )
                        .unwrap();
                        assert_eq!(historical.paid, ordinary.paid);
                        assert_eq!(historical.unpaid, ordinary.unpaid);
                    }
                }
            }
        }
        // Allocating blue to the first hybrid must be reassigned to red to
        // leave blue for the second hybrid. Snow is independent of color.
        let allocation = allocate_declared_mana(
            &[(ManaKind::Blue, 1, false), (ManaKind::Red, 1, true)],
            &costs[2],
        )
        .unwrap();
        assert_eq!(allocation.unpaid, vec![0, 0]);
        assert_eq!(allocation.paid, vec![vec![0, 1], vec![1, 0]]);
        assert!(allocate_declared_mana(&[(ManaKind::Red, -1, false)], &costs[0]).is_none());
        let maximum = allocate_declared_mana(
            &[(ManaKind::Colorless, i64::MAX, false)],
            &[ManaRequirement::Generic(i64::MAX.into())],
        )
        .unwrap();
        assert_eq!(maximum.unpaid, vec![0]);
        assert_eq!(maximum.paid, vec![vec![i64::MAX]]);
    }

    #[test]
    fn captured_mana_tags_match_the_artifact_codec() {
        for (kind, tag) in [
            (ManaKind::White, 1),
            (ManaKind::Blue, 2),
            (ManaKind::Black, 3),
            (ManaKind::Red, 4),
            (ManaKind::Green, 5),
            (ManaKind::Colorless, 6),
        ] {
            assert_eq!(mana_kind_tag(kind), tag);
            assert_eq!(mana_kind_from_tag(tag), Some(kind));
        }
        assert_eq!(mana_kind_from_tag(0), None);
        assert_eq!(mana_kind_from_tag(7), None);
    }

    #[test]
    fn assumed_kinds_pay_what_they_match_and_nothing_else() {
        // Colorless without bound pays generic, not red; red and colorless
        // together pay a red spell's whole cost from the assumption.
        let cost = [
            ManaRequirement::Colored(Color::Red, 1_i64.into()),
            ManaRequirement::Generic(2_i64.into()),
        ];
        let colorless = UnlimitedMana {
            every_kind: false,
            kinds: ManaKindSet::from_kinds(&[ManaKind::Colorless]),
        };
        assert!(
            spend_mana(
                &[],
                &cost,
                &ManaSpendKind::Other,
                &ManaSpendPermissions::default(),
                colorless
            )
            .is_none()
        );
        let both = UnlimitedMana {
            every_kind: false,
            kinds: ManaKindSet::from_kinds(&[ManaKind::Red, ManaKind::Colorless]),
        };
        let payment = spend_mana(
            &[],
            &cost,
            &ManaSpendKind::Other,
            &ManaSpendPermissions::default(),
            both,
        )
        .expect("assumed kinds pay");
        assert!(payment.remaining.is_empty());
        assert_eq!(payment.record.payments.len(), 2);
        assert!(payment.record.payments.iter().all(|paid| matches!(
            paid.source,
            crate::state::RulesSource::Format(UNBOUNDED_MANA_RULE)
        )));
        assert_eq!(
            remaining_requirements(
                &[unit(ManaKind::Red, 1)],
                &cost,
                &ManaSpendKind::Other,
                &ManaSpendPermissions::default(),
                colorless,
            ),
            Vec::new()
        );
    }

    #[test]
    fn colored_is_paid_before_generic() {
        let result = spend_mana(
            &[unit(ManaKind::Green, 1), unit(ManaKind::Colorless, 2)],
            &[
                ManaRequirement::Colored(Color::Green, 1_i64.into()),
                ManaRequirement::Generic(2_i64.into()),
            ],
            &ManaSpendKind::Spell(Vec::new().into()),
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        )
        .expect("payment");

        assert!(result.remaining.is_empty());
        assert_eq!(result.record.payments.len(), 2);

        let payment = spend_mana(
            &[unit(ManaKind::White, 2), unit(ManaKind::Colorless, 1)],
            &[ManaRequirement::Generic(1_i64.into())],
            &ManaSpendKind::ActivatedAbility(Vec::new().into()),
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        )
        .expect("colorless mana pays the generic activation cost");

        assert_eq!(payment.remaining, vec![unit(ManaKind::White, 2)]);
        assert_eq!(payment.record.payments.len(), 1);
        assert_eq!(payment.record.payments[0].kind, ManaKind::Colorless);
    }

    #[test]
    fn generic_mana_accepts_matching_or_different_colors() {
        crate::game::payment::waterbend::tests::helpers_only_pay_generic_within_the_waterbend_component();
        let cost = [
            ManaRequirement::Colored(Color::Green, 1_i64.into()),
            ManaRequirement::Generic(1_i64.into()),
        ];

        for pool in [
            [unit(ManaKind::Green, 1), unit(ManaKind::Red, 1)],
            [unit(ManaKind::Green, 1), unit(ManaKind::Green, 1)],
        ] {
            let payment = spend_mana(
                &pool,
                &cost,
                &ManaSpendKind::Spell(Vec::new().into()),
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            )
            .expect("colored mana can pay a generic requirement");
            assert!(payment.remaining.is_empty());
            assert_eq!(payment.record.payments.len(), 2);
        }

        let hybrid_cost = [ManaRequirement::Hybrid(
            Color::Black,
            Color::Red,
            1_i64.into(),
        )];
        for kind in [ManaKind::Black, ManaKind::Red] {
            let payment = spend_mana(
                &[unit(kind, 1)],
                &hybrid_cost,
                &ManaSpendKind::Other,
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            )
            .expect("either hybrid color pays");
            assert!(payment.remaining.is_empty());
            assert_eq!(payment.record.payments[0].kind, kind);
        }
        for kind in [ManaKind::Green, ManaKind::Colorless] {
            assert!(
                spend_mana(
                    &[unit(kind, 1)],
                    &hybrid_cost,
                    &ManaSpendKind::Other,
                    &ManaSpendPermissions::default(),
                    UnlimitedMana::default(),
                )
                .is_none()
            );
        }

        let preserved = spend_mana(
            &[unit(ManaKind::Red, 1), unit(ManaKind::Black, 1)],
            &[
                ManaRequirement::Hybrid(Color::Black, Color::Red, 1_i64.into()),
                ManaRequirement::Colored(Color::Red, 1_i64.into()),
            ],
            &ManaSpendKind::Other,
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        )
        .expect("black pays hybrid while red pays fixed red");
        assert!(preserved.remaining.is_empty());
        assert_eq!(preserved.record.payments.len(), 2);
        assert!(
            preserved
                .record
                .payments
                .iter()
                .any(|payment| payment.kind == ManaKind::Black)
        );
        assert!(
            preserved
                .record
                .payments
                .iter()
                .any(|payment| payment.kind == ManaKind::Red)
        );

        let pack = crate::cardpack::CardPack::from_json_lines(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000974","name":"Hybrid Cost Bear","layout":"normal","mana_cost":"{B/R}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#,
        )
        .expect("compile hybrid mana cost");
        let id = pack.id_for_name("Hybrid Cost Bear").expect("hybrid card");
        assert_eq!(
            pack.locked_mana_cost_with_variables(id, &std::collections::BTreeMap::new()),
            Some(vec![ManaRequirement::Hybrid(
                Color::Black,
                Color::Red,
                1_i64.into(),
            )])
        );
    }

    #[test]
    fn remaining_cost_accounts_for_floating_mana() {
        let requirements = [
            ManaRequirement::Colored(Color::Green, 2_i64.into()),
            ManaRequirement::Generic(2_i64.into()),
        ];
        assert_eq!(
            remaining_requirements(
                &[unit(ManaKind::Green, 1), unit(ManaKind::Colorless, 1)],
                &requirements,
                &ManaSpendKind::Spell(Vec::new().into()),
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            ),
            vec![
                ManaRequirement::Colored(Color::Green, 1_i64.into()),
                ManaRequirement::Generic(1_i64.into()),
            ]
        );
    }

    #[test]
    fn restrictions_snow_and_riders_are_typed_payment_facts() {
        let mut restricted = unit(ManaKind::Green, 1);
        let creature_type = vizier_content_magic::CardTypeId::from_index(1);
        let creature_restriction =
            ManaRestrictionId::cast_spell_with_card_type(creature_type).expect("bounded card type");
        restricted.restrictions = vec![creature_restriction];
        restricted.riders = vec![UNCOUNTERABLE_SPELL_RIDER];
        restricted.snow = true;
        let cost = [
            ManaRequirement::Colored(Color::Green, 1_i64.into()),
            ManaRequirement::Snow(1_i64.into()),
        ];
        assert!(
            spend_mana(
                &[restricted.clone()],
                &cost,
                &ManaSpendKind::Spell(Vec::new().into()),
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            )
            .is_none()
        );
        assert!(
            spend_mana(
                &[restricted.clone()],
                &cost,
                &ManaSpendKind::ActivatedAbility(Vec::new().into()),
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            )
            .is_none()
        );

        restricted.amount = 2_i64.into();
        let payment = spend_mana(
            &[restricted.clone()],
            &cost,
            &ManaSpendKind::Spell(vec![creature_type].into()),
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        )
        .expect("restricted snow payment");
        assert_eq!(payment.record.payments.len(), 2);
        assert!(
            payment
                .record
                .payments
                .iter()
                .all(|payment| { payment.riders == vec![UNCOUNTERABLE_SPELL_RIDER] })
        );
        assert!(
            payment
                .record
                .payments
                .iter()
                .all(|payment| { payment.restrictions == vec![creature_restriction] })
        );
        let artifact_type = vizier_content_magic::CardTypeId::from_index(2);
        let restriction = ManaRestrictionId::from_definition(
            vizier_content_magic::ManaSpendRestrictionDefinition::activate_permanent_card_type(
                artifact_type,
            ),
        )
        .expect("bounded card type");
        let mut artifact_mana = unit(ManaKind::Colorless, 1);
        artifact_mana.restrictions = vec![restriction];
        let cost = [ManaRequirement::Generic(1_i64.into())];
        assert!(
            spend_mana(
                &[artifact_mana.clone()],
                &cost,
                &ManaSpendKind::ActivatedAbility(vec![artifact_type].into()),
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            )
            .is_some()
        );
        assert!(
            spend_mana(
                &[artifact_mana],
                &cost,
                &ManaSpendKind::ActivatedAbility(Vec::new().into()),
                &ManaSpendPermissions::default(),
                UnlimitedMana::default(),
            )
            .is_none()
        );

        let mut linked = unit(ManaKind::Red, 2);
        linked.restrictions = vec![creature_restriction];
        let old_spell_id = vizier_core::ObjectId::from_parts(2, 1);
        let moved_spell = vizier_core::ObjectId::from_parts(2, 2);
        let permissions = ManaSpendPermissions::default();
        linked.cast_only = Some(crate::state::ManaCastRestriction {
            spell: Some(ObjectReference::Live(old_spell_id)),
        });
        let hybrid = [ManaRequirement::Hybrid(
            Color::Black,
            Color::Red,
            1_i64.into(),
        )];
        let first = spend_mana(
            &[linked],
            &hybrid,
            &ManaSpendKind::SpellWithObject(vec![creature_type].into(), old_spell_id),
            &permissions,
            UnlimitedMana::default(),
        )
        .expect("one restricted hybrid payment");
        assert_eq!(first.remaining.len(), 1);
        assert_eq!(first.remaining[0].amount.get(), 1);
        assert_eq!(first.remaining[0].restrictions, vec![creature_restriction]);
        assert!(
            spend_mana(
                &first.remaining,
                &hybrid,
                &ManaSpendKind::SpellWithObject(vec![creature_type].into(), moved_spell),
                &permissions,
                UnlimitedMana::default(),
            )
            .is_none()
        );
        assert!(
            spend_mana(
                &first.remaining,
                &hybrid,
                &ManaSpendKind::SpellWithObject(
                    vec![creature_type].into(),
                    vizier_core::ObjectId::from_parts(2, 1)
                ),
                &permissions,
                UnlimitedMana::default(),
            )
            .is_some()
        );
    }

    #[test]
    fn alternative_uses_form_one_union_and_round_trip() {
        use super::SpendTraits;
        use vizier_content_magic::{
            CardTypeId, ColorSet, ManaColor, ManaPayments, ManaSpendAlternative, ManaSpendAtom,
            ManaSpendLiteral, ManaSpendQuality, ManaSpendRestrictionDefinition as Restriction,
            SubtypeId, mana_spend_terms,
        };
        let creature = CardTypeId::from_index(1);
        let elemental = SubtypeId::from_index(400);
        let alternative = |payments, qualities: &[ManaSpendQuality]| ManaSpendAlternative {
            payments,
            literals: qualities
                .iter()
                .map(|quality| ManaSpendLiteral {
                    atom: ManaSpendAtom::Quality(*quality),
                    negated: false,
                })
                .collect(),
        };
        let terms = mana_spend_terms(
            vec![
                alternative(
                    ManaPayments::CAST,
                    &[
                        ManaSpendQuality::Subtype(elemental),
                        ManaSpendQuality::CardType(creature),
                    ],
                ),
                alternative(
                    ManaPayments::ACTIVATE_PERMANENT,
                    &[ManaSpendQuality::Colorless],
                ),
            ],
            ManaSpendQuality::Any,
        )
        .expect("distinct alternatives");
        let mut mana = unit(ManaKind::Colorless, 1);
        mana.restrictions = terms
            .into_iter()
            .map(|term| {
                let definition = Restriction::Term(term);
                let id = ManaRestrictionId::from_definition(definition).expect("bounded term");
                assert_eq!(id.definition(), Some(definition));
                id
            })
            .collect();
        let allows = |kind: ManaSpendKind| {
            super::restrictions_allow(&mana, &kind, &ManaSpendPermissions::default(), false)
        };
        let mut traits = SpendTraits::from(vec![creature]);
        traits.subtypes = vec![elemental].into();
        traits.colors = Some(ColorSet::default());
        assert!(allows(ManaSpendKind::Spell(traits.clone())));
        assert!(allows(ManaSpendKind::ActivatedAbility(traits.clone())));
        traits.permanent = false;
        assert!(!allows(ManaSpendKind::ActivatedAbility(traits.clone())));
        let mut red = ColorSet::default();
        red.insert(ManaColor::Red);
        traits.colors = Some(red);
        traits.permanent = true;
        assert!(allows(ManaSpendKind::Spell(traits.clone())));
        assert!(!allows(ManaSpendKind::ActivatedAbility(traits.clone())));
        traits.card_types = Vec::new().into();
        assert!(!allows(ManaSpendKind::Spell(traits)));
        // An object with no readable characteristics is not colorless.
        assert!(!allows(ManaSpendKind::ActivatedAbility(Vec::new().into())));
        assert!(!allows(ManaSpendKind::Other));
    }

    #[test]
    fn activation_mana_restrictions_preserve_action_kind() {
        use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;

        crate::game::equipment_mana_tests::equipment_mana_permits_only_equipment_spells_or_equip_abilities();

        let artifact = vizier_content_magic::CardTypeId::from_index(2);
        let other_type = vizier_content_magic::CardTypeId::from_index(3);
        let cost = [ManaRequirement::Generic(1_i64.into())];
        for (definition, allowed, forbidden) in [
            (
                Restriction::activate_permanent_card_type(artifact),
                ManaSpendKind::ActivatedAbility(vec![artifact].into()),
                ManaSpendKind::Spell(vec![artifact].into()),
            ),
            (
                Restriction::cast_card_type(artifact),
                ManaSpendKind::Spell(vec![artifact].into()),
                ManaSpendKind::ActivatedAbility(vec![artifact].into()),
            ),
        ] {
            let restriction =
                ManaRestrictionId::from_definition(definition).expect("valid restriction");
            assert_eq!(restriction.definition(), Some(definition));
            let mut mana = unit(ManaKind::Colorless, 1);
            mana.restrictions.push(restriction);
            for (kind, succeeds) in [
                (allowed, true),
                (forbidden, false),
                (ManaSpendKind::Other, false),
                (ManaSpendKind::Spell(vec![other_type].into()), false),
                (
                    ManaSpendKind::ActivatedAbility(vec![other_type].into()),
                    false,
                ),
            ] {
                assert_eq!(
                    spend_mana(
                        std::slice::from_ref(&mana),
                        &cost,
                        &kind,
                        &ManaSpendPermissions::default(),
                        UnlimitedMana::default()
                    )
                    .is_some(),
                    succeeds
                );
            }
        }
        let restriction = ManaRestrictionId::from_definition(Restriction::cast_any()).unwrap();
        assert_eq!(restriction.definition(), Some(Restriction::cast_any()));
        let mut mana = unit(ManaKind::Colorless, 1);
        mana.restrictions.push(restriction);
        let object = vizier_core::ObjectId::from_parts(7, 1);
        for (kind, allowed) in [
            (ManaSpendKind::Spell(Vec::new().into()), true),
            (
                ManaSpendKind::SpellWithObject(vec![artifact].into(), object),
                true,
            ),
            (
                ManaSpendKind::EquipmentSpellWithObject(vec![artifact].into(), object),
                true,
            ),
            (
                ManaSpendKind::ActivatedAbility(vec![artifact].into()),
                false,
            ),
            (ManaSpendKind::EquipAbility(vec![artifact].into()), false),
            (ManaSpendKind::CumulativeUpkeep, false),
            (ManaSpendKind::Other, false),
        ] {
            assert_eq!(
                spend_mana(
                    std::slice::from_ref(&mana),
                    &cost,
                    &kind,
                    &ManaSpendPermissions::default(),
                    UnlimitedMana::default()
                )
                .is_some(),
                allowed
            );
        }
        assert_eq!(ManaRestrictionId(0xc000_0006).definition(), None);
    }

    #[test]
    fn unlimited_mana_pays_without_a_pool_or_consumption() {
        let cost = [
            ManaRequirement::Colored(Color::Blue, 2_i64.into()),
            ManaRequirement::Generic(7_i64.into()),
        ];
        let payment = spend_mana(
            &[],
            &cost,
            &ManaSpendKind::Spell(Vec::new().into()),
            &ManaSpendPermissions::default(),
            UnlimitedMana {
                every_kind: true,
                kinds: ManaKindSet::default(),
            },
        )
        .expect("unlimited payment");
        assert!(payment.remaining.is_empty());
        assert_eq!(payment.record.payments.len(), 2);
        assert!(payment.record.payments.iter().all(|entry| {
            entry.source == crate::state::RulesSource::Format(UNLIMITED_MANA_RULE)
        }));
    }

    #[test]
    fn spend_as_permission_preserves_exact_mana_for_exact_cost() {
        let mut permissions = ManaSpendPermissions::default();
        permissions.allow(ManaKind::White, ManaKind::Red);
        let payment = spend_mana(
            &[unit(ManaKind::White, 1), unit(ManaKind::Red, 1)],
            &[
                ManaRequirement::Colored(Color::Red, 1_i64.into()),
                ManaRequirement::Colored(Color::White, 1_i64.into()),
            ],
            &ManaSpendKind::Spell(Vec::new().into()),
            &permissions,
            UnlimitedMana::default(),
        )
        .expect("exact red mana is preserved for the red requirement");

        assert!(payment.remaining.is_empty());
    }

    #[test]
    fn spend_as_permission_only_matches_the_allowed_color() {
        let mut permissions = ManaSpendPermissions::default();
        permissions.allow(ManaKind::White, ManaKind::Red);

        assert!(
            spend_mana(
                &[unit(ManaKind::White, 1)],
                &[ManaRequirement::Colored(Color::Blue, 1_i64.into())],
                &ManaSpendKind::Spell(Vec::new().into()),
                &permissions,
                UnlimitedMana::default(),
            )
            .is_none()
        );
    }

    #[test]
    fn actual_kind_requirement_does_not_accept_spend_as_permission() {
        let requirements = [
            ManaRequirement::Generic(1_i64.into()),
            ManaRequirement::Colored(Color::Black, 1_i64.into()),
        ];
        let mut permissions = ManaSpendPermissions::default();
        permissions.allow(ManaKind::White, ManaKind::Black);
        permissions.require_actual_kind(0, ManaKind::Black);

        assert!(
            spend_mana(
                &[unit(ManaKind::White, 2)],
                &requirements,
                &ManaSpendKind::Spell(Vec::new().into()),
                &permissions,
                UnlimitedMana::default(),
            )
            .is_none()
        );
        assert!(
            spend_mana(
                &[unit(ManaKind::Black, 1), unit(ManaKind::White, 1)],
                &requirements,
                &ManaSpendKind::Spell(Vec::new().into()),
                &permissions,
                UnlimitedMana::default(),
            )
            .is_some()
        );
    }
}
