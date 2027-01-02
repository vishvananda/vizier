//! The objects a trigger's event is about: the filter they satisfy and
//! who controls them.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

use vizier_rules::{AttackedKind, ObjectPredicate, ObjectStateFact};

use super::{any_owner, is_source, scope_of};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{filter, targets, vocabulary};
use crate::{
    PermanentType, TargetSpecControllerRelation, TargetSpecOwnerRelation, TargetSpecPredicate,
    TriggerControllerScope,
};

/// What another object's event is about: the filter the object satisfies
/// and who controls it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SubjectView {
    Live,
    Departure,
    Death,
}

pub(super) struct Subject {
    pub(super) to_controllers_graveyard: bool,
    pub(super) predicate: Option<TargetSpecPredicate>,
    pub(super) scope: TriggerControllerScope,
    pub(super) exclude_source: bool,
    /// The source also matches ("this creature or another Human").
    pub(super) includes_source: bool,
}

/// Match one permanent per event, even when it has several of the named
/// types (rules 205.2b and 603.2c). The event's collector tests only the
/// fixed forms.
pub(super) fn subject(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    view: SubjectView,
) -> Lowered<Subject> {
    named_subject(lowering, objects, view)?.ok_or_else(|| refuse_subject(lowering, objects))
}

/// The permanent of a zone change. The collector also evaluates the shared
/// object predicate: against the permanent as it enters, or against its
/// last-known information as it leaves (rules 603.6a and 603.10a).
pub(super) fn zone_subject(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    view: SubjectView,
) -> Lowered<Subject> {
    if let Some(named) = named_subject(lowering, objects, view)? {
        return Ok(named);
    }
    let (includes_source, rest) = source_or(objects);
    let mut scope = TriggerControllerScope::Any;
    let mut another = false;
    let mut rest = lift_relations(rest, &mut scope, &mut another);
    // Only an ability on the battlefield is attached to a player.
    if scope == TriggerControllerScope::Any && lowering.battlefield_only() {
        rest = lift_attached_controller(&rest, &mut scope);
    }
    // "A permanent you control" leaves nothing to test after the relations.
    if every_permanent(&rest) {
        return Ok(Subject {
            to_controllers_graveyard: false,
            predicate: None,
            scope,
            exclude_source: another && !includes_source,
            includes_source,
        });
    }
    // An observer reads the player that a permanent is attached to only for
    // some player events.
    if controlled_by_enchanted_player(&rest) {
        return Err(lowering.refuse(
            "ObjectFilter",
            objects,
            NodeCapability::Engine(
                "no trigger subscription for the permanents of the enchanted player",
            ),
        ));
    }
    let filter = filter::lower_reading(
        lowering,
        &mut Scope::default(),
        filter::Reads {
            source: true,
            names: true,
            ..filter::Reads::default()
        },
        &rest,
    )?;
    if view != SubjectView::Live
        && let Some(fact) = filter.predicate.as_ref().and_then(unretained)
    {
        return Err(lowering.refuse("ObjectFilter", objects, NodeCapability::Engine(fact)));
    }
    let Some((_, predicate)) =
        targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, filter)
    else {
        return Err(refuse_subject(lowering, objects));
    };
    Ok(Subject {
        to_controllers_graveyard: false,
        predicate: Some(predicate),
        scope,
        exclude_source: another && !includes_source,
        includes_source,
    })
}

/// "This creature or another Human you control": the source or the rest.
pub(super) fn source_or(objects: &ir::ObjectFilter) -> (bool, &ir::ObjectFilter) {
    if let ir::ObjectFilter::AnyOf(alternatives) = objects
        && let [first, rest] = alternatives.as_slice()
        && is_source(first)
    {
        (true, rest)
    } else {
        (false, objects)
    }
}

fn controlled_by_enchanted_player(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(controlled_by_enchanted_player)
    } else {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(_)))
        )
    }
}

fn every_permanent(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::Any)
        || any_owner(filter)
        || matches!(filter, ir::ObjectFilter::AllOf(parts) if parts.iter().all(every_permanent))
}

/// Lift the controller and "another" out of a conjunction. The trigger
/// tests both itself, against the observer's identity across the event.
/// Each lifted conjunct leaves a placeholder, so refusal paths stay exact.
pub(super) fn lift_relations(
    filter: &ir::ObjectFilter,
    scope: &mut TriggerControllerScope,
    another: &mut bool,
) -> ir::ObjectFilter {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return ir::ObjectFilter::AllOf(
            parts
                .iter()
                .map(|part| lift_relations(part, scope, another))
                .collect(),
        );
    }
    if let ir::ObjectFilter::ControlledBy(players) = filter
        && *scope == TriggerControllerScope::Any
        && let Some(named) = scope_of(players)
    {
        *scope = named;
        return ir::ObjectFilter::Any;
    }
    if let ir::ObjectFilter::Not(inner) = filter
        && is_source(inner)
    {
        *another = true;
        return ir::ObjectFilter::Any;
    }
    filter.clone()
}

/// "A creature enchanted player controls": the observer compares the
/// controller with the player that its source is attached to (rule 303.4).
fn lift_attached_controller(
    filter: &ir::ObjectFilter,
    scope: &mut TriggerControllerScope,
) -> ir::ObjectFilter {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return ir::ObjectFilter::AllOf(
            parts
                .iter()
                .map(|part| lift_attached_controller(part, scope))
                .gather(),
        );
    }
    if let ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(aura))) =
        filter
        && matches!(aura.as_ref(), ir::ObjectRef::Source)
    {
        *scope = TriggerControllerScope::AttachedController;
        return ir::ObjectFilter::Any;
    }
    filter.clone()
}

/// The gap of a state that last-known information does not hold.
fn state_gap(fact: ObjectStateFact) -> &'static str {
    match fact {
        ObjectStateFact::Enchanted | ObjectStateFact::Equipped => "last known attachment",
        ObjectStateFact::Blocked | ObjectStateFact::Unblocked => "last known block",
        ObjectStateFact::AttackingAlone => "last known attack",
        ObjectStateFact::Suspended => "last known suspension",
        ObjectStateFact::PutIntoGraveyardThisTurn
        | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        | ObjectStateFact::MilledThisTurn
        | ObjectStateFact::DiscardedThisTurn
        | ObjectStateFact::OnBattlefield
        | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn => "last known graveyard arrival",
        ObjectStateFact::ControlledSinceTurnBegan => "last known control",
        ObjectStateFact::Damaged => "last known damage",
        ObjectStateFact::Goaded => "last known goad",
        ObjectStateFact::LandCouldProduceColorless => "last known mana production",
        ObjectStateFact::NoAbilities => "last known abilities",
        ObjectStateFact::Commander
        | ObjectStateFact::FaceDown
        | ObjectStateFact::PowerBelowToughness
        | ObjectStateFact::PowerEqualsToughness
        | ObjectStateFact::PowerAboveBase
        | ObjectStateFact::PowerDiffersFromBase
        | ObjectStateFact::Suspected
        | ObjectStateFact::Harnessed
        | ObjectStateFact::Prepared
        | ObjectStateFact::Renowned
        | ObjectStateFact::Monstrous
        | ObjectStateFact::Saddled
        | ObjectStateFact::EnteredThisTurn
        | ObjectStateFact::AttackedThisTurn
        | ObjectStateFact::TurnedFaceUpThisTurn
        | ObjectStateFact::WasDealtDamageThisTurn
        | ObjectStateFact::WasDealtNoncombatDamageThisTurn
        | ObjectStateFact::DealtDamageThisTurn
        | ObjectStateFact::HasDealtDamage
        | ObjectStateFact::Kicked
        | ObjectStateFact::KickedTwice
        | ObjectStateFact::Warped
        | ObjectStateFact::Bargained
        | ObjectStateFact::SpectaclePaid
        | ObjectStateFact::TeamworkPaid
        | ObjectStateFact::SurgePaid
        | ObjectStateFact::SneakPaid
        | ObjectStateFact::EmergePaid
        | ObjectStateFact::MadnessPaid
        | ObjectStateFact::ProwlPaid
        | ObjectStateFact::WebSlingingPaid
        | ObjectStateFact::AlternativeCostPaid
        | ObjectStateFact::Foretold
        | ObjectStateFact::KickedWithFirst
        | ObjectStateFact::KickedWithSecond
        | ObjectStateFact::Escaped
        | ObjectStateFact::RingBearer
        | ObjectStateFact::OneTarget
        | ObjectStateFact::Nameless
        | ObjectStateFact::HasAdventure => "last known state",
    }
}

/// Name the gap of a fact that must be read of a departed object. A predicate
/// that last-known information answers has no gap here.
pub(in crate::oracle_node) fn retention_gap(predicate: &ObjectPredicate) -> &'static str {
    unretained(predicate).unwrap_or("last known information of this fact")
}

/// Whether a permanent's last-known information answers every atom.
pub(in crate::oracle_node) fn last_known(predicate: &ObjectPredicate) -> bool {
    unretained(predicate).is_none()
}

/// The first fact that the predicate reads and last-known information does
/// not hold. A combat role that the snapshot does not keep is one.
fn unretained(predicate: &ObjectPredicate) -> Option<&'static str> {
    match predicate {
        ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) => {
            parts.iter().find_map(unretained)
        }
        ObjectPredicate::Not(inner)
        // A departed host keeps what was attached to it (rule 608.2h).
        | ObjectPredicate::HasAttached(inner) => unretained(inner),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Modified
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::ManaSpentFrom { .. }
        // Last known information keeps the card that represented the object,
        // and the record of the spell that it was (rule 400.7d).
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::Tapped
        // Last known information keeps the identity of the object.
        | ObjectPredicate::SameObject(_)
        // The history follows an object that left.
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. } => None,
        // The reader of a departed object finds no present objects.
        ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. } => {
            Some("last known comparison with present objects")
        }
        ObjectPredicate::State(fact) => (!fact.last_known()).then(|| state_gap(*fact)),
        ObjectPredicate::HasCardNameInput(_) => Some("last known chosen card name"),
        // A departed creature keeps the player that it attacked and its
        // defending player, and no planeswalker or battle.
        ObjectPredicate::AttackingPlayer { defender, .. } => match defender {
            AttackedKind::Player
            | AttackedKind::DefendingPlayer
            | AttackedKind::OpponentPlayer
            | AttackedKind::AnyPlayer => None,
            AttackedKind::PlayerOrPlaneswalker
            | AttackedKind::OpponentPlayerOrPlaneswalker
            | AttackedKind::Battle => Some("last known attack"),
        },
        ObjectPredicate::BlockRelation { .. } => Some("last known block"),
        // A departed object keeps its host (rule 608.2h).
        ObjectPredicate::AttachedTo(host) => unretained(host),
        ObjectPredicate::AttachedToPlayer { .. } => Some("last known attachment"),
        ObjectPredicate::InBlockWith { .. } => Some("last known block partners"),
        ObjectPredicate::PairedWith(_) => Some("last known pairing"),
        ObjectPredicate::HasColorInput(_) => Some("last known chosen color"),
        ObjectPredicate::HasCardTypeInput(_) => Some("last known chosen card type"),
        ObjectPredicate::KeywordFamily(_) => Some("last known keyword family"),
        ObjectPredicate::NonManaActivatedAbility => Some("last known abilities"),
        ObjectPredicate::HasBasicLandType => Some("last known basic land types"),
        ObjectPredicate::InSet { .. } => Some("last known set membership"),
        ObjectPredicate::Shares { .. } => Some("last known shared characteristic"),
        ObjectPredicate::CardName(_) | ObjectPredicate::CountsAsNamed(_) => Some("last known name"),
        ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_) => Some("last known stack record"),
        ObjectPredicate::ConvokedSource(_) => Some("convoke record of a departed object"),
        ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::DamagedPlayerThisTurn(_) => {
            Some("damage record of a departed object")
        }
    }
}

/// A subject that one of the trigger vocabulary's fixed forms states.
fn named_subject(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    view: SubjectView,
) -> Lowered<Option<Subject>> {
    let (includes_source, rest) = source_or(objects);
    let mut parts = Parts::default();
    if !parts.collect(rest) {
        return Ok(None);
    }
    let Parts {
        types,
        subtypes,
        scope,
        another,
        nontoken,
        alternatives,
        owner,
        color,
        keyword,
        property,
    } = parts;
    // The death observer can test the departing creature's snapshot.
    // It cannot use the live characteristics of its graveyard successor.
    let numeric_death = view == SubjectView::Death
        && types.as_slice() == [PermanentType::Creature]
        && subtypes.is_empty();
    let to_controllers_graveyard = owner.is_some() && view == SubjectView::Death;
    if view != SubjectView::Live
        && (keyword.is_some()
            || (property.is_some() && !numeric_death)
            || (owner.is_some() && (!to_controllers_graveyard || includes_source))
            || (nontoken && (types.len() + subtypes.len() > 1 || color.is_some()))
            || (color.is_some() && !subtypes.is_empty()))
    {
        return Ok(None);
    }
    // A card moves to its owner's graveyard (rule 400.3). Check the
    // destination, independently of its previous controller.
    let owner = owner.filter(|_| !to_controllers_graveyard);
    let characteristics = nontoken || owner.is_some() || color.is_some() || keyword.is_some();
    // An OR predicate cannot test additional requirements on the permanent.
    if alternatives.is_some()
        && (!types.is_empty() || !subtypes.is_empty() || characteristics || property.is_some())
    {
        return Ok(None);
    }
    let predicate = match (
        types.as_slice(),
        subtypes.as_slice(),
        characteristics,
        property,
    ) {
        (types, [], true, None) if view != SubjectView::Live && color.is_some() => {
            Some(TargetSpecPredicate::PermanentTypeColors {
                card_types: types.to_vec(),
                colors: color.into_iter().gather(),
            })
        }
        ([_], [], false, Some(property)) => {
            let predicate = if numeric_death {
                vocabulary::death_numeric_predicate(property)
            } else {
                vocabulary::permanent_numeric_predicate(types, property)
            };
            let Some(predicate) = predicate else {
                return Ok(None);
            };
            Some(predicate)
        }
        ([], [], false, None) => alternatives,
        ([kind], [], false, None) => Some(TargetSpecPredicate::PermanentTypes(vec![*kind])),
        ([], [name], false, None) => {
            Some(TargetSpecPredicate::PermanentSubtype((*name).to_owned()))
        }
        (types, subtypes, true, None) => Some(TargetSpecPredicate::PermanentCharacteristics {
            required_types: types.to_vec(),
            required_supertypes: Vec::new(),
            required_subtypes: subtypes.iter().map(|name| (*name).to_owned()).collect(),
            required_keywords: keyword
                .map(|k| crate::oracle_node::keyword::granted(lowering, k))
                .transpose()?
                .into_iter()
                .gather(),
            required_colors: color.into_iter().gather(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: TargetSpecControllerRelation::Any,
            owner: owner.unwrap_or(TargetSpecOwnerRelation::Any),
            nontoken,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        }),
        (.., Some(_)) | (_, _, false, None) => return Ok(None),
    };
    if predicate.is_none() && !another && !includes_source {
        // "A permanent you control" has a trigger form of its own.
        return Ok(None);
    }
    Ok(Some(Subject {
        to_controllers_graveyard,
        predicate,
        scope,
        exclude_source: another && !includes_source,
        includes_source,
    }))
}

pub(super) fn refuse_subject(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
) -> crate::oracle_node::context::Refused {
    lowering.refuse(
        "ObjectFilter",
        objects,
        NodeCapability::Engine("trigger subscription that tests its subject with a predicate"),
    )
}

/// The conjuncts of a trigger subject filter.
struct Parts<'a> {
    property: Option<&'a ir::ObjectFilter>,
    keyword: Option<&'a ir::Keyword>,
    owner: Option<TargetSpecOwnerRelation>,
    color: Option<crate::ManaColor>,
    types: Vec<PermanentType>,
    subtypes: Vec<&'static str>,
    alternatives: Option<TargetSpecPredicate>,
    scope: TriggerControllerScope,
    another: bool,
    nontoken: bool,
}

impl Default for Parts<'_> {
    fn default() -> Self {
        Self {
            types: Vec::new(),
            subtypes: Vec::new(),
            property: None,
            keyword: None,
            owner: None,
            color: None,
            alternatives: None,
            scope: TriggerControllerScope::Any,
            another: false,
            nontoken: false,
        }
    }
}

impl<'a> Parts<'a> {
    /// Collect the conjuncts of `filter`, or report that one is not a
    /// form the trigger vocabulary names.
    fn collect(&mut self, filter: &'a ir::ObjectFilter) -> bool {
        if any_owner(filter) {
            true
        } else if let ir::ObjectFilter::AllOf(items) = filter {
            items.iter().all(|item| self.collect(item))
        } else if let ir::ObjectFilter::AnyOf(choices) = filter {
            if self.alternatives.is_some() {
                return false;
            }
            self.alternatives = subject_alternatives(choices);
            self.alternatives.is_some()
        } else if let ir::ObjectFilter::CardType(card_type) = filter {
            vocabulary::permanent_type(card_type).is_some_and(|kind| {
                self.types.push(kind);
                true
            })
        } else if let ir::ObjectFilter::Subtype(kind) = filter {
            vocabulary::permanent_subtype_name(kind).is_some_and(|name| {
                self.subtypes.push(name);
                true
            })
        } else if matches!(
            filter,
            ir::ObjectFilter::Property { .. } | ir::ObjectFilter::Counters { .. }
        ) {
            self.property.replace(filter).is_none()
        } else if let ir::ObjectFilter::HasKeyword(keyword) = filter {
            self.keyword.replace(keyword).is_none()
        } else if let ir::ObjectFilter::Color(color) = filter {
            vocabulary::fixed_color(color).is_some_and(|color| self.color.replace(color).is_none())
        } else if matches!(
            filter,
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) {
            self.owner
                .replace(TargetSpecOwnerRelation::SourceController)
                .is_none()
        } else if let ir::ObjectFilter::ControlledBy(players) = filter {
            match scope_of(players) {
                Some(scope) if scope != TriggerControllerScope::Any => {
                    let free = self.scope == TriggerControllerScope::Any;
                    self.scope = scope;
                    free
                }
                Some(_) | None => false,
            }
        } else if let ir::ObjectFilter::Not(inner) = filter {
            if is_source(inner) {
                self.another = true;
                true
            } else if matches!(inner.as_ref(), ir::ObjectFilter::Token) {
                self.nontoken = true;
                true
            } else {
                false
            }
        } else {
            false
        }
    }
}

/// The event uses one predicate for the whole union. The controller and
/// source exclusion apply to every alternative.
fn subject_alternatives(choices: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    let mut card_types = Vec::new();
    let mut subtypes = Vec::new();
    for choice in choices {
        if let ir::ObjectFilter::CardType(kind) = choice {
            card_types.push(vocabulary::permanent_type(kind)?);
        } else if let ir::ObjectFilter::Subtype(kind) = choice {
            subtypes.push(vocabulary::permanent_subtype_name(kind)?.to_owned());
        } else {
            return None;
        }
    }
    match (card_types.is_empty(), subtypes.is_empty()) {
        (true, true) => None,
        (false, true) => Some(TargetSpecPredicate::PermanentTypes(card_types)),
        (true, false) => Some(TargetSpecPredicate::PermanentSubtypes(subtypes)),
        (false, false) => Some(TargetSpecPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        }),
    }
}
