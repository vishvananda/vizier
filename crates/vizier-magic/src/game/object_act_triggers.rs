//! Observe each act of one object on another once, at its commit (rule
//! 603.2): crew, saddle, enlist, attach and unattach.
//!
//! The act names a first and a second object. The trigger's subject and
//! object filter describe the first one, and its observation condition the
//! second one. A program that reads an object takes the second object, or the
//! first one when the source is the second.
//!
//! An object that leaves the battlefield unattaches what it is attached to in
//! the same change. A permanent that left so observes it from its last known
//! information (rule 603.10c).
//!
//! Work for each committed event: one classification of the event, then one
//! pass over the battlefield's abilities for the K acts of the event, only
//! when an ability of the pack watches an act.

use smallvec::SmallVec;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, ObjectAct, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ValueType;

use super::evaluator::RuntimeQueries;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use super::{EngineFault, MagicEngine};
use crate::CardPack;
use crate::state::{
    CommittedEvent, DesignationState, LastKnownState, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, PerformedKeywordAction, RENOWNED_DESIGNATION, RelationEndpoint, RelationKind,
    RelationState, RulesSource, SADDLED_DESIGNATION, TypedValue, ZoneChangeBatch, ZoneKind,
};

/// One act that the committed event completes.
#[derive(Clone)]
struct Act<'a> {
    kind: ObjectAct,
    first: ObjectId,
    second: ObjectId,
    /// The first object as it was, if it left the battlefield with this act.
    departed: Option<&'a LastKnownState>,
    /// The second object as a program reads it.
    second_reference: ObjectReference,
}

impl Act<'_> {
    fn new(act: ObjectAct, first: ObjectId, second: ObjectId) -> Self {
        Self {
            kind: act,
            first,
            second,
            departed: None,
            second_reference: ObjectReference::Live(second),
        }
    }
}

pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    pack: &CardPack,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
    writes: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    // A position setup is not an act of the game.
    if !pack.watches_object_acts()
        || event.provenance.source == RulesSource::Rule(super::puzzle::SETUP_RULE)
    {
        return Ok(());
    }
    let acts = acts(&event.kind);
    if acts.is_empty() {
        return Ok(());
    }
    let query = queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for act in &acts {
            for ability in super::combat_trigger_definitions::current_instances(
                query,
                *source,
                TriggerEventKind::ObjectAct(act.kind),
                &current.abilities,
            )? {
                if !ability
                    .active_zones
                    .zones
                    .contains(&AbilityZone::Battlefield)
                    || !matches(query, ability, *source, controller, act)?
                {
                    continue;
                }
                let observer = (ability, ObjectReference::Live(*source), *source, controller);
                push(query, observer, act, event, (output, writes))?;
            }
        }
    }
    // A permanent that left observes its own unattachment as it was.
    for act in &acts {
        let Some(departed) = act.departed else {
            continue;
        };
        let characteristics = &departed.characteristics;
        let Some(controller) = characteristics.controller else {
            continue;
        };
        let kind = TriggerEventKind::ObjectAct(act.kind);
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|id| pack.catalog().ability(*id))
        {
            let watches = ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability.programs.resolution.is_some()
                && ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.observes(kind)
                        && trigger.subject == TriggerSubject::Source
                        && trigger.observation_condition.is_none()
                });
            if !watches {
                continue;
            }
            let source = ObjectReference::LastKnown(departed.id);
            let observer = (ability, source, act.first, controller);
            push(query, observer, act, event, (output, writes))?;
        }
    }
    Ok(())
}

fn push(
    query: RulesQuery<'_>,
    (ability, source, object, controller): (
        &AbilityDefinition,
        ObjectReference,
        ObjectId,
        PlayerId,
    ),
    act: &Act<'_>,
    event: &CommittedEvent,
    (output, writes): (&mut Vec<ObservedTrigger>, &mut Vec<MagicEventKind>),
) -> Result<(), EngineFault> {
    if !super::trigger_once_each_turn::event_holds(query, &source, controller, ability)? {
        return Ok(());
    }
    let second_is_source = ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.observation_condition == Some(TriggerObservationCondition::ActsOn(None))
    });
    let captured = if reads_object(query.pack, ability) {
        vec![TypedValue::Object(if second_is_source {
            last_known(query, ObjectReference::Live(act.first))
        } else {
            last_known(query, act.second_reference.clone())
        })]
    } else {
        Vec::new()
    };
    for _ in 0..super::trigger_once_each_turn::admit(query, object, ability, writes)? {
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by: event.sequence,
            captured: captured.clone(),
        });
    }
    Ok(())
}

/// The object as it is, or as it last existed if it has left its zone, as a
/// permanent can before it explores (rule 701.44c).
fn last_known(query: RulesQuery<'_>, mut reference: ObjectReference) -> ObjectReference {
    let found = query.resume_information_reference(&mut reference);
    debug_assert!(found.is_some() || matches!(reference, ObjectReference::Live(_)));
    reference
}

/// Whether the resolution takes an object. The capture contract of the stored
/// trigger asks the same question.
pub(super) fn reads_object(pack: &CardPack, ability: &AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .and_then(|program| pack.catalog().program(program))
        .is_some_and(|program| {
            program
                .parameters
                .iter()
                .any(|parameter| parameter.value_type == ValueType::Object)
        })
}

fn matches(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    source: ObjectId,
    controller: PlayerId,
    act: &Act<'_>,
) -> Result<bool, EngineFault> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    let subject = match trigger.subject {
        // The merge of one change keeps one trigger of the grouped observer.
        TriggerSubject::Any | TriggerSubject::SimultaneousMatching => true,
        TriggerSubject::Source => act.first == source,
        TriggerSubject::AttachedObject => query.attached_object(source) == Some(act.first),
        TriggerSubject::MatchingDamage(_)
        | TriggerSubject::ControlledCreatureCombatDamage
        | TriggerSubject::ControlledCreatureTokensCombatDamage
        | TriggerSubject::ControlledEnchantedCreatureCombatDamage
        | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
        | TriggerSubject::EnteredTappedPermanent
        | TriggerSubject::OtherPlayerStep
        | TriggerSubject::TargetedPlayer
        | TriggerSubject::SourceOrMatching
        | TriggerSubject::SourceCombatDamage
        | TriggerSubject::TokenCreatedBySource
        | TriggerSubject::DamageRecipientAttachedObject
        | TriggerSubject::AttachedObjectMatching
        | TriggerSubject::AttachedObjectCombatDamage
        | TriggerSubject::AttachedCreatureCombatDamage
        | TriggerSubject::AttachedCreatureDamage
        | TriggerSubject::AttachedCombatDamageRecipient
        | TriggerSubject::DamagedAttachedObject
        | TriggerSubject::AttachedDamageRecipientObject
        | TriggerSubject::DamagedBySourceThisTurn
        | TriggerSubject::DamagedByAttachedSourceThisTurn
        | TriggerSubject::EnchantedCreatureCombatDamage
        | TriggerSubject::DamageRecipientSource
        | TriggerSubject::DamageRecipientController
        | TriggerSubject::LoneAttacker
        | TriggerSubject::SourceWithTwoOtherAttackers
        | TriggerSubject::SourceWithGreaterPowerAttacker
        | TriggerSubject::SourceAttackingMostLifePlayer
        | TriggerSubject::SourceAttackingAlone
        | TriggerSubject::AttackerAgainstController
        | TriggerSubject::AttacksAttachedPlayer
        | TriggerSubject::AttacksAttachedOrSourcePlayer
        | TriggerSubject::PlayerAttacksSourceController
        | TriggerSubject::CombatAttacker
        | TriggerSubject::CombatBlocker
        | TriggerSubject::EachBlockedAttacker { .. }
        | TriggerSubject::EachBlockingCreature { .. }
        | TriggerSubject::AttachedAttacker => {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
    };
    if !subject {
        return Ok(false);
    }
    let holds = |filter, object: &ObjectReference| {
        super::player_action_triggers::object_matches(
            query,
            (ability.id, source, controller),
            filter,
            object,
        )
    };
    if let Some(filter) = trigger.object_filter.as_ref()
        && !holds(filter, &last_known(query, ObjectReference::Live(act.first)))?
    {
        return Ok(false);
    }
    match &trigger.observation_condition {
        None => Ok(true),
        Some(TriggerObservationCondition::ActsOn(None)) => Ok(act.second == source),
        Some(TriggerObservationCondition::ActsOn(Some(filter))) => {
            holds(filter, &act.second_reference)
        }
        Some(_) => Err(EngineFault::TriggerConditionProgramUnhandled),
    }
}

/// The record that `object` did the keyword action `action`, for its watchers.
/// Its controller is the player, also as it last existed (CR 608.2h).
pub(super) fn performed(
    engine: &MagicEngine,
    action: PerformedKeywordAction,
    object: ObjectId,
) -> Option<MagicEventKind> {
    let query = engine.rules_query();
    let mut reference = ObjectReference::Live(object);
    query.resume_information_reference(&mut reference)?;
    Some(MagicEventKind::KeywordActionPerformed {
        game: engine.state.active_game_id(),
        player: query.object_controller(&reference)?,
        action,
        amount: 0,
        object: Some(object),
        other: None,
    })
}

/// The `amount` of an explore record: what the explorer revealed.
pub(super) const EXPLORED_LAND: u64 = 1;
pub(super) const EXPLORED_NONLAND: u64 = 2;

/// The act of one permanent that a performed keyword action names.
fn sole_act(action: PerformedKeywordAction) -> Option<ObjectAct> {
    match action {
        // A crew record with no second object is the resolution of a crew
        // ability.
        PerformedKeywordAction::Crew => Some(ObjectAct::BecomesCrewed),
        PerformedKeywordAction::Train => Some(ObjectAct::Trains),
        PerformedKeywordAction::PayEcho => Some(ObjectAct::EchoPaid),
        PerformedKeywordAction::Teamwork => Some(ObjectAct::TappedForTeamwork),
        PerformedKeywordAction::Explore => Some(ObjectAct::Explores),
        PerformedKeywordAction::Connive => Some(ObjectAct::Connives),
        PerformedKeywordAction::Fight => Some(ObjectAct::Fights),
        PerformedKeywordAction::Evolve => Some(ObjectAct::Evolves),
        PerformedKeywordAction::Scry
        | PerformedKeywordAction::Proliferate
        | PerformedKeywordAction::RollDie
        | PerformedKeywordAction::RollHighestNatural
        | PerformedKeywordAction::RingTempts
        | PerformedKeywordAction::SearchLibrary
        | PerformedKeywordAction::ManifestDread
        | PerformedKeywordAction::Clash
        | PerformedKeywordAction::WinClash
        | PerformedKeywordAction::PayCumulativeUpkeep
        | PerformedKeywordAction::DeclineCumulativeUpkeep
        | PerformedKeywordAction::BottomWhileScry
        | PerformedKeywordAction::Saddle
        | PerformedKeywordAction::Enlist
        | PerformedKeywordAction::ChaosEnsues
        | PerformedKeywordAction::GiveGift
        | PerformedKeywordAction::Discover
        | PerformedKeywordAction::VisitAttraction
        | PerformedKeywordAction::Counter
        | PerformedKeywordAction::PlayLandFromExile
        | PerformedKeywordAction::PlayLandElsewhere
        | PerformedKeywordAction::TurnPermanentFaceUp
        | PerformedKeywordAction::LoseNoncreatureToOpponent
        | PerformedKeywordAction::LoseCreatureSpellToOpponent
        | PerformedKeywordAction::UsePlayPermission
        | PerformedKeywordAction::RollPlanarDie => None,
    }
}

fn acts(kind: &MagicEventKind) -> SmallVec<[Act<'_>; 2]> {
    let mut acts = SmallVec::new();
    match kind {
        MagicEventKind::RelationCreated(relation) => {
            acts.extend(
                attachment(relation)
                    .map(|(first, second)| Act::new(ObjectAct::BecomesAttached, first, second)),
            );
        }
        MagicEventKind::RelationRemoved { before, .. } => {
            acts.extend(
                attachment(before)
                    .map(|(first, second)| Act::new(ObjectAct::BecomesUnattached, first, second)),
            );
        }
        MagicEventKind::ZoneChanged(batch) => moved(batch, &mut acts),
        MagicEventKind::KeywordActionPerformed {
            action,
            amount,
            object: Some(actor),
            other: None,
            ..
        } => {
            acts.extend(sole_act(*action).map(|act| Act::new(act, *actor, *actor)));
            if *action == PerformedKeywordAction::Explore {
                let revealed = match *amount {
                    EXPLORED_LAND => Some(ObjectAct::ExploresLand),
                    EXPLORED_NONLAND => Some(ObjectAct::ExploresNonland),
                    _ => None,
                };
                acts.extend(revealed.map(|act| Act::new(act, *actor, *actor)));
            }
        }
        MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        } => {
            let renowned = |designations: &[DesignationState]| {
                designations
                    .iter()
                    .any(|designation| designation.kind == RENOWNED_DESIGNATION)
            };
            if renowned(after) && !renowned(before) {
                acts.push(Act::new(ObjectAct::BecomesRenowned, *object, *object));
            }
            let saddled = |designations: &[DesignationState]| {
                designations
                    .iter()
                    .any(|designation| designation.kind == SADDLED_DESIGNATION)
            };
            if saddled(after) && !saddled(before) {
                acts.push(Act::new(ObjectAct::BecomesSaddled, *object, *object));
            }
        }
        MagicEventKind::KeywordActionPerformed {
            action,
            object: Some(first),
            other: Some(second),
            ..
        } => {
            let act = match action {
                PerformedKeywordAction::Crew => Some(ObjectAct::Crews),
                PerformedKeywordAction::Saddle => Some(ObjectAct::Saddles),
                PerformedKeywordAction::Enlist => Some(ObjectAct::Enlists),
                PerformedKeywordAction::Connive
                | PerformedKeywordAction::Fight
                | PerformedKeywordAction::Evolve
                | PerformedKeywordAction::Teamwork
                | PerformedKeywordAction::Train
                | PerformedKeywordAction::PayEcho
                | PerformedKeywordAction::Scry
                | PerformedKeywordAction::Proliferate
                | PerformedKeywordAction::RollDie
                | PerformedKeywordAction::RollHighestNatural
                | PerformedKeywordAction::RingTempts
                | PerformedKeywordAction::SearchLibrary
                | PerformedKeywordAction::ManifestDread
                | PerformedKeywordAction::Clash
                | PerformedKeywordAction::WinClash
                | PerformedKeywordAction::PayCumulativeUpkeep
                | PerformedKeywordAction::DeclineCumulativeUpkeep
                | PerformedKeywordAction::BottomWhileScry
                | PerformedKeywordAction::Explore
                | PerformedKeywordAction::ChaosEnsues
                | PerformedKeywordAction::GiveGift
                | PerformedKeywordAction::Discover
                | PerformedKeywordAction::VisitAttraction
                | PerformedKeywordAction::Counter
                | PerformedKeywordAction::PlayLandFromExile
                | PerformedKeywordAction::PlayLandElsewhere
                | PerformedKeywordAction::TurnPermanentFaceUp
                | PerformedKeywordAction::LoseNoncreatureToOpponent
                | PerformedKeywordAction::LoseCreatureSpellToOpponent
                | PerformedKeywordAction::UsePlayPermission
                | PerformedKeywordAction::RollPlanarDie => None,
            };
            acts.extend(act.map(|act| Act::new(act, *first, *second)));
        }
        _ => {}
    }
    acts
}

/// A move attaches what enters attached, and unattaches each end of an
/// attachment whose object left (rule 701.3d). Work: the relations of the
/// batch times its members.
fn moved<'a>(batch: &'a ZoneChangeBatch, acts: &mut SmallVec<[Act<'a>; 2]>) {
    acts.extend(
        batch
            .entry_attachment
            .as_deref()
            .into_iter()
            .filter_map(attachment)
            .map(|(first, second)| Act::new(ObjectAct::BecomesAttached, first, second)),
    );
    let departed = |object: ObjectId| {
        batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == object)
            .map(|transition| &transition.last_known)
    };
    for change in &batch.relations {
        let Some((first, second)) = attachment(&change.before) else {
            continue;
        };
        if change.new_relation.is_some() {
            continue;
        }
        let mut act = Act::new(ObjectAct::BecomesUnattached, first, second);
        act.departed = departed(first);
        if let Some(last_known) = departed(second) {
            act.second_reference = ObjectReference::LastKnown(last_known.id);
        }
        acts.push(act);
    }
}

fn attachment(relation: &RelationState) -> Option<(ObjectId, ObjectId)> {
    match (relation.kind, relation.from, relation.to) {
        (
            RelationKind::Attachment,
            RelationEndpoint::Object(first),
            RelationEndpoint::Object(second),
        ) => Some((first, second)),
        (
            RelationKind::Attachment
            | RelationKind::Paired
            | RelationKind::Protector
            | RelationKind::Goad
            | RelationKind::Creator
            | RelationKind::CombatOpponent
            | RelationKind::CombatBandmate
            | RelationKind::CombatAttacking
            | RelationKind::CombatBlocking
            | RelationKind::RingBearer
            | RelationKind::AttackingPlayer
            | RelationKind::Goaded,
            _,
            _,
        ) => None,
    }
}
