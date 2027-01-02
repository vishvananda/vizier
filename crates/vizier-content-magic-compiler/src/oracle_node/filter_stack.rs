//! Facts of a spell or ability on the stack: what it targets (rules 115.1 and
//! 601.2c) and where it was cast from (rules 601.2a and 707.10).
//!
//! The candidates must be spells or abilities. A permanent keeps no record of
//! the targets or of the cast, so these atoms are refused for it.
//!
//! Work: one atom for each recipient that the filter names.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CardProperty, CastZone, CastZoneOwner, KeywordFamilyFact, ObjectPredicate, ObjectStateFact,
    StackFact, StackManaAmount, TargetedPlayers,
};

use super::{Inputs, keywords};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

fn refuse<T>(lowering: &mut Lowering, filter: &ir::ObjectFilter, gap: &'static str) -> Lowered<T> {
    Err(lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))
}

/// "Targets only ..." reads as "with a single target" beside "targets ..." in
/// one conjunction. Whether `member` is that first half: every target is one.
/// "With a single target" alone counts the targets and stays refused.
pub(super) fn targets_only(all: &[ir::ObjectFilter], member: &ir::ObjectFilter) -> bool {
    matches!(
        member,
        ir::ObjectFilter::OnStack(ir::StackTrait::SingleTarget)
    ) && all.iter().any(names_targets)
}

fn names_targets(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::TargetsAny(_) = filter {
        true
    } else if let ir::ObjectFilter::AnyOf(members) = filter {
        !members.is_empty() && members.iter().all(names_targets)
    } else {
        false
    }
}

/// "That targets ...": some target of the candidate is one of the recipients.
pub(super) fn targets(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    recipients: &ir::Recipients,
) -> Lowered<ObjectPredicate> {
    if !inputs.reads.stack {
        return refuse(
            lowering,
            filter,
            "targets of an object that is not on the stack",
        );
    }
    lowering.field("TargetsAny", |lowering| {
        recipient(lowering, scope, inputs, filter, recipients)
    })
}

fn recipient(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    recipients: &ir::Recipients,
) -> Lowered<ObjectPredicate> {
    use ir::Recipients as R;
    match recipients {
        R::Objects(ir::ObjectSet::One(object)) => {
            if !inputs.reads.source {
                return refuse(lowering, filter, "targeted object that no input names");
            }
            let input = super::object_input(lowering, scope, inputs.reads.computed, object)?;
            let same = ObjectPredicate::SameObject(inputs.index(input));
            Ok(ObjectPredicate::TargetsPermanent(Box::new(same)))
        }
        R::Objects(ir::ObjectSet::Zone {
            scope: zone,
            kind: ir::ObjectKind::Permanent | ir::ObjectKind::Any,
            filter: member,
        }) => permanent(lowering, scope, inputs, zone, member),
        R::Players(players) => {
            let targeted = match players {
                ir::PlayerSet::All => TargetedPlayers::Any,
                ir::PlayerSet::One(player) => {
                    TargetedPlayers::Player(inputs.player(lowering, scope, player)?)
                }
                ir::PlayerSet::OpponentsOf(player) => {
                    TargetedPlayers::OpponentOf(inputs.player(lowering, scope, player)?)
                }
                ir::PlayerSet::OthersThan(..)
                | ir::PlayerSet::DamageRecipients
                | ir::PlayerSet::Intersection(..)
                | ir::PlayerSet::Matching { .. }
                | ir::PlayerSet::AtAnnouncement(..)
                | ir::PlayerSet::Union(..)
                | ir::PlayerSet::Targets(..)
                | ir::PlayerSet::DamagedBy(..)
                | ir::PlayerSet::Scoped
                | ir::PlayerSet::OpponentsAttackedBy { .. }
                | ir::PlayerSet::GainedLifeBy(..)
                | ir::PlayerSet::PlaneAffiliation { .. }
                | ir::PlayerSet::SuggestedIn(..)
                | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
                    return refuse(lowering, filter, "computed set of targeted players");
                }
            };
            Ok(ObjectPredicate::TargetsPlayer(targeted))
        }
        R::Union(parts) => {
            let members = lowering.each("Union", parts, |lowering, part| {
                recipient(lowering, scope, inputs, filter, part)
            })?;
            Ok(ObjectPredicate::Any(members.into_iter().gather()))
        }
        R::Objects(..)
        | R::Targets(..)
        | R::AttackedBy(..)
        | R::Target { .. }
        | R::Chosen
        | R::DamagedByEvent => refuse(lowering, filter, "recipients that a filter cannot name"),
    }
}

/// "That targets a creature you control". The member reads the targeted
/// permanent, so no fact of the candidate can come through it.
fn permanent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    zone: &ir::ZoneScope,
    member: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    let reads = inputs.reads;
    let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
    inputs.reads.stack = false;
    inputs.reads.arrivals = false;
    inputs.reads.card_subtypes = false;
    let test = super::described_host(lowering, scope, inputs, zone, member);
    inputs.reads = reads;
    inputs.conjunctive = conjunctive;
    // Every permanent has one of these types.
    let test = test?.unwrap_or_else(|| {
        ObjectPredicate::CardTypes(
            crate::PermanentType::ALL
                .into_iter()
                .fold(0, |mask, kind| mask | kind.runtime_bit()),
        )
    });
    Ok(ObjectPredicate::TargetsPermanent(Box::new(test)))
}

/// "That you cast", "cast from a graveyard": where the spell was cast from
/// and by whom. A copy of a spell was not cast.
pub(super) fn cast(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    by: Option<&ir::PlayerSet>,
    from: Option<&ir::ZoneScope>,
) -> Lowered<ObjectPredicate> {
    // A reader that admits only the source controller's spells already states
    // "you cast".
    let you = inputs.reads.caster_is_controller;
    let by = match by {
        None => None,
        Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)) if you => None,
        Some(ir::PlayerSet::One(player)) => Some(inputs.player(lowering, scope, player)?),
        Some(
            ir::PlayerSet::All
            | ir::PlayerSet::OpponentsOf(..)
            | ir::PlayerSet::OthersThan(..)
            | ir::PlayerSet::DamageRecipients
            | ir::PlayerSet::Intersection(..)
            | ir::PlayerSet::Matching { .. }
            | ir::PlayerSet::AtAnnouncement(..)
            | ir::PlayerSet::Union(..)
            | ir::PlayerSet::Targets(..)
            | ir::PlayerSet::DamagedBy(..)
            | ir::PlayerSet::Scoped
            | ir::PlayerSet::OpponentsAttackedBy { .. }
            | ir::PlayerSet::GainedLifeBy(..)
            | ir::PlayerSet::PlaneAffiliation { .. }
            | ir::PlayerSet::SuggestedIn(..)
            | ir::PlayerSet::RelatedPlaneAffiliation { .. },
        ) => return refuse(lowering, filter, "set of casting players"),
    };
    let (zone, owner) = match from {
        None => (CastZone::Any, CastZoneOwner::Any),
        Some(ir::ZoneScope::Shared(ir::EventZone::Exile)) => (CastZone::Exile, CastZoneOwner::Any),
        Some(ir::ZoneScope::Shared(..)) => {
            return refuse(lowering, filter, "zone that a spell is not cast from");
        }
        // A hand is private. A reading that names neither its owner nor the
        // caster has lost the printed "your".
        Some(ir::ZoneScope::Players {
            zone: ir::EventZone::Hand,
            players: ir::PlayerSet::All,
        }) if by.is_none() => {
            return refuse(lowering, filter, "owner of the hand a spell was cast from");
        }
        Some(ir::ZoneScope::Players { zone, players }) => {
            let zone = match zone {
                ir::EventZone::Hand => CastZone::Hand,
                ir::EventZone::Graveyard => CastZone::Graveyard,
                ir::EventZone::Exile => CastZone::Exile,
                ir::EventZone::Library => CastZone::Library,
                ir::EventZone::Battlefield
                | ir::EventZone::Stack
                | ir::EventZone::Command
                | ir::EventZone::Ante
                | ir::EventZone::Outside
                | ir::EventZone::PlanarDeck => {
                    return refuse(lowering, filter, "zone that a spell is not cast from");
                }
            };
            let owner = match players {
                ir::PlayerSet::All => CastZoneOwner::Any,
                ir::PlayerSet::One(ir::PlayerRef::CasterOf(spell))
                    if matches!(spell.as_ref(), ir::ObjectRef::Candidate) =>
                {
                    CastZoneOwner::Caster
                }
                ir::PlayerSet::One(ir::PlayerRef::AbilityController) if you => {
                    CastZoneOwner::Caster
                }
                ir::PlayerSet::One(player) => {
                    CastZoneOwner::Player(inputs.player(lowering, scope, player)?)
                }
                ir::PlayerSet::OpponentsOf(..)
                | ir::PlayerSet::OthersThan(..)
                | ir::PlayerSet::DamageRecipients
                | ir::PlayerSet::Intersection(..)
                | ir::PlayerSet::Matching { .. }
                | ir::PlayerSet::AtAnnouncement(..)
                | ir::PlayerSet::Union(..)
                | ir::PlayerSet::Targets(..)
                | ir::PlayerSet::DamagedBy(..)
                | ir::PlayerSet::Scoped
                | ir::PlayerSet::OpponentsAttackedBy { .. }
                | ir::PlayerSet::GainedLifeBy(..)
                | ir::PlayerSet::PlaneAffiliation { .. }
                | ir::PlayerSet::SuggestedIn(..)
                | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
                    return refuse(lowering, filter, "set of owners of a cast zone");
                }
            };
            (zone, owner)
        }
    };
    Ok(ObjectPredicate::CastFrom { zone, owner, by })
}

fn non_mana(filter: &ir::ActivationFilter) -> bool {
    use ir::ActivationFilter as A;
    matches!(filter, A::Not(kind) if matches!(kind.as_ref(), A::Mana))
}

/// "An activated ability that isn't a mana ability" also arrives as two
/// members of one conjunction. "Any activated ability" then asks nothing
/// that the other member does not (rule 605.1a).
pub(super) fn implied_activated_ability(
    members: &[ir::ObjectFilter],
    member: &ir::ObjectFilter,
) -> bool {
    matches!(
        member,
        ir::ObjectFilter::HasActivatedAbility(ir::ActivationFilter::Any)
    ) && members
        .iter()
        .any(|other| matches!(other, ir::ObjectFilter::HasActivatedAbility(kind) if non_mana(kind)))
}

/// "With cycling" asks a keyword of the card. The engine reads no other
/// property of the activated abilities that an object has.
pub(super) fn activated_ability(
    lowering: &mut Lowering,
    inputs: &Inputs,
    filter: &ir::ObjectFilter,
    abilities: &ir::ActivationFilter,
) -> Lowered<ObjectPredicate> {
    use ir::ActivationFilter as A;
    // "An activated ability that isn't a mana ability" is one test of one
    // ability, which the composed form states beside "any".
    if non_mana(abilities)
        || matches!(abilities, A::All(parts)
            if parts.iter().any(non_mana)
                && parts.iter().all(|part| non_mana(part) || matches!(part, A::Any)))
    {
        return Ok(ObjectPredicate::NonManaActivatedAbility);
    }
    let gap = match abilities {
        A::Cycling => return keywords::family(lowering, inputs, &ir::KeywordFamily::Cycling),
        A::Any => "whether an object has an activated ability",
        A::Mana => "whether an object has a mana ability",
        A::Not(..) | A::All(..) | A::Either(..) => "composed test of the abilities of an object",
        A::Of(..) => "activated abilities by their source",
        A::Is(..) => "kind of the activated abilities of an object",
        A::HasReminderText => "reminder text of an ability",
    };
    refuse(lowering, filter, gap)
}

/// Whether a spell on the stack has every property the predicate tests.
/// Permanent state, combat roles and counters are not among them.
pub(in crate::oracle_node) fn spell_quality(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) => {
            parts.iter().all(spell_quality)
        }
        ObjectPredicate::Not(inner) => spell_quality(inner),
        // A spell keeps its payment (rule 601.2h). Its members read the
        // sources and not the spell.
        ObjectPredicate::ManaSpentFrom {
            activation: false, ..
        }
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_) | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::Compare { .. }
        // The reader that admits an input supplies it.
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::CardName(_) | ObjectPredicate::CountsAsNamed(_)
        // The member of this atom reads a permanent, not the spell.
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        // The candidate's own values are the spell's.
        | ObjectPredicate::SharesWithPresent { .. } => true,
        ObjectPredicate::State(fact) => fact.on_spell(),
        // A rule gives only a spell these two (rules 702.51 and 702.85).
        ObjectPredicate::KeywordFamily(family) => matches!(
            family,
            KeywordFamilyFact::Convoke | KeywordFamilyFact::Cascade
        ),
        // Only a permanent is transformed (rule 701.27g).
        ObjectPredicate::CardProperty(property) => *property != CardProperty::Transformed,
        ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::ManaSpentFrom {
            activation: true, ..
        }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. } => false,
    }
}

/// Whether the predicate asks for an Adventure. A targeted spell can be a
/// copy, and the engine keeps no Adventure for a copy, so a reader of a
/// targeted spell refuses the atom.
pub(in crate::oracle_node) fn reads_adventure(predicate: &ObjectPredicate) -> bool {
    let mut adventure = false;
    predicate.visit(&mut |node| {
        adventure |= *node == ObjectPredicate::State(ObjectStateFact::HasAdventure);
    });
    adventure
}

/// "Activated ability", "triggered ability", "with a single target": what
/// kind of stack object the candidate is.
pub(super) fn kind(
    lowering: &mut Lowering,
    inputs: &Inputs,
    filter: &ir::ObjectFilter,
    kind: ir::StackTrait,
) -> Lowered<ObjectPredicate> {
    use ir::StackTrait as T;
    if !inputs.reads.on_stack {
        return refuse(
            lowering,
            filter,
            "kind of a spell or ability on the stack as a filter",
        );
    }
    let fact = match kind {
        T::Spell => StackFact::Spell,
        T::Triggered => StackFact::Triggered,
        T::Activated => StackFact::Activated,
        T::Mana => StackFact::Mana,
        T::Loyalty => StackFact::Loyalty,
        T::SingleTarget => StackFact::SingleTarget,
        T::XInCost => return refuse(lowering, filter, "{X} in the cost of a stack object"),
        T::TapSymbolInCost => {
            return refuse(
                lowering,
                filter,
                "{T} in the cost of an ability on the stack",
            );
        }
        T::Keyword(..) => return refuse(lowering, filter, "keyword of an ability on the stack"),
        T::DungeonRoom => return refuse(lowering, filter, "room ability of a dungeon"),
        T::OfEmblem => return refuse(lowering, filter, "ability of an emblem"),
        T::ThisAbility => return refuse(lowering, filter, "identity of the reading ability"),
    };
    Ok(ObjectPredicate::OnStack(fact))
}

/// "By spending four or more mana": the payment that a spell or an ability on
/// the stack keeps (rules 601.2h and 602.2b). Without the numbers that a fact
/// keeps, or with a color, a source or a payer, the description is refused.
pub(super) fn mana_spent(
    lowering: &mut Lowering,
    inputs: &Inputs,
    filter: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    if let ir::ObjectFilter::ManaSpent {
        color: None,
        sources: None,
        payers: None,
        comparison: ir::Comparison::GreaterOrEqual,
        value: ir::Expr::Constant(amount),
    } = filter
        && inputs.reads.on_stack
        && let Some(amount) = u8::try_from(*amount).ok().and_then(StackManaAmount::new)
    {
        return Ok(ObjectPredicate::OnStack(StackFact::ManaSpentAtLeast(
            amount,
        )));
    }
    refuse(lowering, filter, "record of the mana spent on an object")
}

/// "From an artifact, creature, enchantment or land": the source is one of
/// those permanents, which the grammar states as a zone of the source. A card
/// of another zone has the same types and is no permanent (rule 110.1).
fn from_a_permanent(source: &ir::ObjectFilter) -> (std::borrow::Cow<'_, ir::ObjectFilter>, bool) {
    let battlefield = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        )
    };
    if let ir::ObjectFilter::AllOf(filters) = source
        && filters.iter().any(battlefield)
    {
        let rest = filters
            .iter()
            .filter(|f| !battlefield(f))
            .cloned()
            .collect();
        return (std::borrow::Cow::Owned(ir::ObjectFilter::AllOf(rest)), true);
    }
    (std::borrow::Cow::Borrowed(source), false)
}

/// "From an artifact source": an ability whose source the member describes.
/// The member reads the source, so no fact of the candidate comes through it.
pub(super) fn ability_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    source: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    if !inputs.reads.on_stack {
        return refuse(
            lowering,
            filter,
            "source of an ability on the stack as a filter",
        );
    }
    let reads = inputs.reads;
    let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
    inputs.reads.stack = false;
    inputs.reads.on_stack = false;
    inputs.reads.spell_or_permanent = false;
    inputs.reads.arrivals = false;
    inputs.reads.card_subtypes = false;
    let (source, permanent) = from_a_permanent(source);
    let member = lowering.field("AbilityOf", |lowering| {
        super::lower(lowering, scope, inputs, &source)
    });
    inputs.reads = reads;
    inputs.conjunctive = conjunctive;
    let permanent = permanent.then_some(ObjectPredicate::State(
        vizier_rules::ObjectStateFact::OnBattlefield,
    ));
    // An ability with a source of any kind.
    Ok(super::all([permanent, member?])
        .map_or(ObjectPredicate::OnStack(StackFact::Ability), |member| {
            ObjectPredicate::AbilityOf(Box::new(member))
        }))
}
