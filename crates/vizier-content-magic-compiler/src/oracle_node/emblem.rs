//! The recipient creates the emblem in their command zone (rule 114).
//! Its abilities have a new controller and no access to the creator's targets.
//! Each one is lowered as the ability of a recipient, and an emblem is no
//! object that its ability can read (rule 114.5).
use super::attachment::StaticGrant;
use super::bindings::Scope;
use super::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility, NodeActivated, NodeBody, NodeTriggered};
use super::group::NodeGroup;
use super::players;
use super::static_ability::{NodeStatic, NodeStaticContribution};
use super::trigger::NodeTrigger;
use crate::ActivationSourceDisposition;
use crate::gather::Gather as _;
use crate::{
    AbilityZone, SourceDisplay, SourceTapCondition, SourceToken, StaticControllerScope,
    StaticObjectRelation, StaticPermanentSelector, TargetSpec, TargetSpecPredicate,
    TargetSpecPredicateInput, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerObservationCondition,
    TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    RulesTextToken, StaticOperation, StaticPlayerReference, StaticRestriction,
};
use vizier_rules::{ActionKind, Capability, Operation};

pub(super) fn creation(program: &ir::Program) -> Option<&ir::Operation> {
    let [
        ir::Instruction::Effect {
            operation: operation @ ir::Operation::CreateEmblem { .. },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    Some(operation)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    targets: Vec<TargetSpec>,
    operation: &ir::Operation,
) -> Lowered<NodeBody> {
    let ir::Operation::CreateEmblem { actor, abilities } = operation else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("emblem creation"),
        ));
    };
    // One emblem for one player: the controller, or one targeted player.
    let program = if matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        && targets.is_empty()
    {
        crate::compiler_emblem::controller_program()
    } else if let ir::PlayerSet::One(ir::PlayerRef::Target { slot, index: 0 }) = actor
        && slot.0 == 0
        && (targets == [crate::ability_spec::one(TargetSpecPredicate::Player)]
            || targets
                == [crate::ability_spec::one(
                    TargetSpecPredicate::OpponentPlayer,
                )])
    {
        crate::compiler_emblem::program()
    } else {
        return Err(lowering.refuse(
            "PlayerSet",
            actor,
            NodeCapability::Engine("emblem recipient"),
        ));
    };
    if abilities.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("emblem without an ability"),
        ));
    }
    let emblem = lowering.each("abilities", abilities, embedded)?;
    Ok(NodeBody {
        emblem,
        targets,
        ..NodeBody::from_program(program)
    })
}

/// Emblem creation as one step of a resolution. The catalog links one
/// template to the creating ability, so a second creation is refused.
pub(super) fn step(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::CreateEmblem { actor, abilities } = operation else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("emblem creation"),
        ));
    };
    if lowering.origin == AbilityOrigin::Emblem || !scope.emblem.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("second emblem template of one ability"),
        ));
    }
    if abilities.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("emblem without an ability"),
        ));
    }
    let recipients = lowering.field("actor", |lowering| {
        players::visited_players(lowering, scope, actor)
    });
    let emblem = lowering.each("abilities", abilities, embedded);
    let (recipients, emblem) = (recipients?, emblem?);
    players::each_player(
        scope,
        recipients,
        players::Timing::TurnOrder,
        |scope, player| {
            let ability = scope.bindings.ability(&mut scope.emitter);
            scope
                .emitter
                .require(Capability::CoreAction(ActionKind::EmblemCreation));
            scope.emitter.push(Operation::ApplyAction {
                kind: ActionKind::EmblemCreation,
                inputs: vec![player, ability],
                continuation_slot: None,
                item_bound: 1,
            });
        },
    );
    scope.emblem = emblem;
    Ok(())
}

/// An emblem has no characteristics, so the frame of its trigger binds no
/// value of the source (rule 114.3).
pub(super) fn detach_source(origin: AbilityOrigin, trigger: &mut Lowered<NodeTrigger>) {
    if origin == AbilityOrigin::Emblem
        && let Ok(trigger) = trigger
    {
        trigger.reads_source = false;
    }
}

/// One ability of the emblem, functioning in the command zone (rule 113.6).
fn embedded(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    let lowered = lowering.on_recipient(|lowering| {
        lowering.origin = AbilityOrigin::Emblem;
        frame::lower_ability(lowering, ability)
    })?;
    let zones = Some(vec![AbilityZone::Command]);
    let (lowered, unsupported) = match lowered {
        NodeAbility::Triggered(mut triggered) => {
            let unsupported = unsupported_trigger(&triggered);
            triggered.zones = zones;
            (NodeAbility::Triggered(triggered), unsupported)
        }
        NodeAbility::Static(mut node) => {
            let unsupported = unsupported_static(&node);
            node.zones = zones;
            (NodeAbility::Static(node), unsupported)
        }
        NodeAbility::Activated(mut activated) => {
            let unsupported = unsupported_activation(&activated);
            activated.activation.zones = zones;
            (NodeAbility::Activated(activated), unsupported)
        }
        other @ (NodeAbility::Spell(_)
        | NodeAbility::Keyword(_)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Replacement(_)) => (other, Some("emblem ability kind")),
        NodeAbility::Group(mut group) => {
            let unsupported = command_rules(&mut group);
            (NodeAbility::Group(group), unsupported)
        }
    };
    match unsupported {
        Some(reason) => Err(lowering.refuse("Ability", ability, NodeCapability::Engine(reason))),
        None => Ok(lowered),
    }
}

/// Several rules of one sentence, each a static ability of the emblem.
fn command_rules(group: &mut NodeGroup) -> Option<&'static str> {
    let mut unsupported = None;
    for part in &mut group.parts {
        if part.preparation.is_some() || !part.effects.is_empty() {
            return Some("emblem ability kind");
        }
        let NodeAbility::Static(node) = &mut part.ability else {
            return Some("emblem ability kind");
        };
        if let Some(guard) = &part.condition
            && (node.contribution.is_some()
                || node.grant.is_some()
                || !vizier_content_magic::guarded_emblem_rule_supported(guard, &node.program))
        {
            return Some("emblem guard requires a controller-only player rule");
        }
        unsupported = unsupported.or_else(|| unsupported_static(node));
        node.zones = Some(vec![AbilityZone::Command]);
    }
    unsupported
}

/// The reason the emblem cannot have this activated ability, or none. The
/// emblem is no permanent, so its cost taps, moves and counts nothing of it.
fn unsupported_activation(activated: &NodeActivated) -> Option<&'static str> {
    let NodeActivated {
        activation,
        body: _,
        mana_ability,
        keyword,
        equip,
    } = activated;
    if *mana_ability || keyword.is_some() || *equip {
        return Some("emblem ability kind");
    }
    let reads_source = activation.taps_source
        || activation.untaps_source
        || activation.source_disposition != ActivationSourceDisposition::None
        || activation.source_counter_cost.is_some()
        || activation.variable_mana_cost_counter.is_some()
        || activation.loyalty_cost.is_some()
        || activation.zones.is_some();
    reads_source.then_some("emblem activation cost of the source")
}

/// Whether the intervening "if" asks only about the one player that a damage
/// watch keeps. The watch of an emblem tests it as the watch of a permanent
/// does, and it reads nothing of the emblem.
fn about_damaged_player(
    trigger: &super::trigger::NodeTrigger,
    condition: &vizier_rules::Program,
) -> bool {
    matches!(trigger.spec.subject, TriggerSubject::MatchingDamage(watch) if watch.stores_player())
        && trigger.alternatives.is_empty()
        && vizier_content_magic::reads_event_player_only(condition)
        && condition
            .parameters
            .iter()
            .all(|parameter| parameter.value_type == vizier_rules::ValueType::Player)
}

fn unsupported_trigger(triggered: &NodeTriggered) -> Option<&'static str> {
    let NodeTriggered {
        condition,
        trigger,
        body,
        zones,
    } = triggered;
    if zones.is_some() {
        return Some("emblem ability zones");
    }
    if condition
        .as_ref()
        .is_some_and(|condition| !about_damaged_player(trigger, condition))
    {
        return Some("emblem trigger condition");
    }
    if let Some(reason) = std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .find_map(unsupported_event)
    {
        return Some(reason);
    }
    // Each of these reads the event, never the source of the ability.
    if !trigger.captures.iter().flatten().all(|capture| {
        matches!(
            capture,
            TriggerCapture::ZoneChangeSuccessor
                | TriggerCapture::ZoneChangePredecessor
                | TriggerCapture::BattlefieldEntryActor
                | TriggerCapture::BattlefieldEntryController
                | TriggerCapture::SpellCaster
                | TriggerCapture::DrawingPlayer
                | TriggerCapture::DiscardCauseController
                | TriggerCapture::DiscardingPlayer
                | TriggerCapture::LifeGained
                | TriggerCapture::LifeLost
                | TriggerCapture::ActivatedStackAbility
                | TriggerCapture::EventMembers
        )
    }) {
        return Some("emblem trigger capture");
    }
    // The parts of a body that the ordinary placement and resolution of a
    // triggered ability supply without reading its source. Every other part
    // keeps its empty value, so a new one is refused until it is admitted.
    let admitted = NodeBody {
        targets: body.targets.clone(),
        tokens: body.tokens.clone(),
        keywords: body.keywords.clone(),
        keyword_actions: body.keyword_actions.clone(),
        optional_resolution: body.optional_resolution,
        continuous: body.continuous.clone(),
        object_choice: body.object_choice.clone(),
        preselected_library: body.preselected_library,
        single_library_search: body.single_library_search,
        instruction_library_search: body.instruction_library_search,
        revealed_hand_library: body.revealed_hand_library,
        event_player: body.event_player,
        observed_permanent: body.observed_permanent,
        // "That much life" and "copy it" read the event.
        event_amount_read: body.event_amount_read,
        activated_stack_read: body.activated_stack_read,
        // "Return that card" and "it gains haste" read the event's object.
        event_successor_read: body.event_successor_read,
        cast_spell: body.cast_spell,
        event_spell: body.event_spell,
        payment: body.payment.clone(),
        // A delayed trigger of this ability takes the controller and the
        // captured object from the creation.
        scheduled: body.scheduled.clone(),
        ..NodeBody::from_program(body.program.clone())
    };
    (*body != admitted).then_some("emblem trigger body")
}

/// The reason the engine cannot collect this event for a command-zone source
/// without reading that source, or none.
fn unsupported_event(spec: &TriggerSpec) -> Option<&'static str> {
    let TriggerSpec {
        observation_condition,
        event,
        additional_events,
        step,
        source_tap_condition,
        activation_cost_filter,
        activation_kind_filter,
        intervening_condition,
        from_zone,
        to_zone,
        zone_change_reason,
        object_filter,
        controller_scope,
        exclude_source,
        subject,
        resolution_payment,
        // A sacrifice at resolution reads the player of the event only.
        resolution_sacrifice: _,
    } = spec;
    // The emblem collector of damage runs the watches of dealers, not those
    // that follow an attachment or a remembered object.
    let watched = matches!(
        subject,
        TriggerSubject::MatchingDamage(watch)
            if *event == TriggerEventKind::Damage
                && watch.dealer != vizier_content_magic::DamageDealer::AttachedHost
                && watch.recorded == vizier_content_magic::DamageRecorded::Nothing
    );
    // The attack collector reads an emblem for each described attacker.
    let described_attack = *event == TriggerEventKind::AttackersDeclared
        && *subject == TriggerSubject::Any
        && matches!(
            object_filter,
            Some(TargetSpecPredicate::ObjectMatching { .. })
        )
        && *controller_scope == TriggerControllerScope::Any
        && observation_condition.is_none();
    if let Some(reason) = uncollected(*event).filter(|_| !watched && !described_attack) {
        return Some(reason);
    }
    if !additional_events.is_empty() {
        return Some("emblem joined trigger events");
    }
    if intervening_condition.is_some() {
        return Some("emblem trigger condition");
    }
    if resolution_payment.is_some() {
        return Some("emblem trigger payment");
    }
    if !(*subject == TriggerSubject::Any || watched)
        || *exclude_source
        || *source_tap_condition != SourceTapCondition::Any
        || matches!(object_filter, Some(TargetSpecPredicate::ObjectMatching { inputs, .. })
            if inputs.contains(&TargetSpecPredicateInput::Source))
    {
        return Some("emblem trigger source");
    }
    if (*event != TriggerEventKind::AbilityActivated
        && (*activation_cost_filter != TriggerActivationCostFilter::Any
            || *activation_kind_filter != TriggerActivationKindFilter::Any))
        || !matches!(
            zone_change_reason,
            ZoneChangeReasonFilter::Any
                | ZoneChangeReasonFilter::Sacrifice
                | ZoneChangeReasonFilter::NotSacrifice
                | ZoneChangeReasonFilter::Discard
                | ZoneChangeReasonFilter::Cycling
        )
    {
        return Some("emblem trigger filter");
    }
    if !matches!(
        controller_scope,
        TriggerControllerScope::Any
            | TriggerControllerScope::SourceController
            | TriggerControllerScope::OpponentOfSourceController
    ) {
        return Some("emblem trigger player");
    }
    // The step and draw collectors read no zone and no object.
    let shape = match event {
        TriggerEventKind::StepOrPhase => {
            step.is_some() && from_zone.is_none() && to_zone.is_none() && object_filter.is_none()
        }
        TriggerEventKind::ZoneChange | TriggerEventKind::SpellCast => step.is_none(),
        TriggerEventKind::DrawCard
        | TriggerEventKind::LifeGain
        | TriggerEventKind::LifeChange
        | TriggerEventKind::AbilityActivated => {
            step.is_none() && from_zone.is_none() && to_zone.is_none() && object_filter.is_none()
        }
        TriggerEventKind::AttackersDeclared => {
            described_attack && step.is_none() && from_zone.is_none() && to_zone.is_none()
        }
        TriggerEventKind::Damage => {
            watched && step.is_none() && from_zone.is_none() && to_zone.is_none()
        }
        TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::Reflexive
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_)
        | TriggerEventKind::PlayerAction(_)
        | TriggerEventKind::ObjectAct(_) => false,
    };
    if !shape {
        return Some("emblem trigger filter");
    }
    let observed = observation_condition
        .as_ref()
        .is_none_or(|condition| match condition {
            TriggerObservationCondition::DrawOrdinal(_)
            | TriggerObservationCondition::ExceptFirstDrawOfDrawStep => {
                *event == TriggerEventKind::DrawCard
            }
            TriggerObservationCondition::SpellCastOutsideHand
            | TriggerObservationCondition::SpellCastFromHand
            | TriggerObservationCondition::SpellManaValueParity { .. }
            | TriggerObservationCondition::SpellManaValueAtMost(_)
            | TriggerObservationCondition::SpellManaValueAtLeast(_)
            | TriggerObservationCondition::SpellCardProperty(_)
            | TriggerObservationCondition::SpellCastOrdinal(_)
            | TriggerObservationCondition::TurnSpellOrdinal { .. }
            | TriggerObservationCondition::QualifiedSpellCastOrdinal { .. }
            | TriggerObservationCondition::SpellTargetsPermanentTypes(_) => {
                *event == TriggerEventKind::SpellCast
            }
            TriggerObservationCondition::DamagedPermanent(_)
            | TriggerObservationCondition::RecipientDamageEquals(_)
            | TriggerObservationCondition::DamageEqualsToughness(_) => *event == TriggerEventKind::Damage,
            // The step collector tests the program of its event.
            TriggerObservationCondition::AtEvent {
                observation: None, ..
            } => *event == TriggerEventKind::StepOrPhase,
            TriggerObservationCondition::FromSourceControllersZone
            | TriggerObservationCondition::ToSourceControllersZone => {
                *event == TriggerEventKind::ZoneChange
            }
            TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_)
            | TriggerObservationCondition::SpellNameInCasterGraveyard
            | TriggerObservationCondition::HauntedCreatureDies
            | TriggerObservationCondition::PermanentSet(_)
            | TriggerObservationCondition::FriendlyTargetOrdinal(_)
            | TriggerObservationCondition::SourceSaddled
            | TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(_)
            | TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_)
            | TriggerObservationCondition::DeclaredAttackers { .. }
            | TriggerObservationCondition::DeclaredAttackersBeside { .. }
            | TriggerObservationCondition::AttackGroup { .. }
            | TriggerObservationCondition::SourceHasKeyword(_)
            | TriggerObservationCondition::OnlyOnceEachTurn
            | TriggerObservationCondition::OnceEachTurn(_)
            | TriggerObservationCondition::UseLimit(..)
            | TriggerObservationCondition::AtEvent { .. }
            // The card play also observes land plays, which no emblem does.
            | TriggerObservationCondition::CardPlayed
            | TriggerObservationCondition::CardPlayedFromExile
            | TriggerObservationCondition::CardPlayedOutsideHand
            | TriggerObservationCondition::ManaSpentReaches(_)
            | TriggerObservationCondition::CounterTotalReaches(_)
            | TriggerObservationCondition::LifeLostExactly(_)
            | TriggerObservationCondition::LeavesWithoutDying
            | TriggerObservationCondition::OriginNotBattlefield
            | TriggerObservationCondition::CausedByOpponent
            | TriggerObservationCondition::CausedByOpponentToOwnZone
            | TriggerObservationCondition::FirstAttackThisTurn
                    | TriggerObservationCondition::FirstForObjectThisTurn
            | TriggerObservationCondition::CountersBy(_)
            | TriggerObservationCondition::Exploited
            | TriggerObservationCondition::NotDeclaredAsAttacker
            | TriggerObservationCondition::ActsOn(_)
            | TriggerObservationCondition::StackCause { .. } => false,
        });
    (!observed).then_some("emblem trigger observation")
}

/// An emblem is in no index of the battlefield. These collectors read it:
/// `trigger_step_sources` for steps, `class_level` for draws,
/// `triggers_zone` for zone changes and casts, and `emblem_watchers` for life,
/// activations and described attackers. Each other collector walks
/// permanents only, so its trigger would never fire.
fn uncollected(event: TriggerEventKind) -> Option<&'static str> {
    match event {
        TriggerEventKind::StepOrPhase
        | TriggerEventKind::DrawCard
        | TriggerEventKind::ZoneChange
        | TriggerEventKind::SpellCast
        | TriggerEventKind::LifeChange
        | TriggerEventKind::LifeGain
        | TriggerEventKind::AbilityActivated => None,
        TriggerEventKind::Damage => Some("emblem damage trigger"),
        TriggerEventKind::CombatBlock
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ExertedAsAttacker => Some("emblem combat trigger"),
        TriggerEventKind::PermanentTapped | TriggerEventKind::BecomesUntapped => {
            Some("emblem tap trigger")
        }
        TriggerEventKind::PlayerAction(_) => Some("emblem player action trigger"),
        TriggerEventKind::ObjectAct(_) => Some("emblem object act trigger"),
        TriggerEventKind::SpellCopied => Some("emblem spell copy trigger"),
        TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::Reflexive
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_) => Some("emblem trigger event"),
    }
}

/// Power, toughness and keywords of the permanents a player group controls.
/// The characteristic pass reads these from a command-zone source; the pack
/// loader admits the same operations.
fn unsupported_static(node: &NodeStatic) -> Option<&'static str> {
    let NodeStatic {
        contribution,
        effects: _,
        program,
        zones,
        grant,
        additional_costs,
        event_body,
    } = node;
    if event_body.is_some() {
        return Some("emblem event body");
    }
    if !additional_costs.is_empty() {
        return Some("emblem added cost");
    }
    if zones.is_some() {
        return Some("emblem ability zones");
    }
    if let Some(grant) = grant {
        // The characteristic pass reads a grant from a command-zone source
        // as it reads one of a permanent (rule 113.6).
        let StaticGrant {
            selector,
            preceding,
            granted: _,
            condition: grant_condition,
        } = &**grant;
        // A keyword before the quotation is a grant of its own, and it supplies
        // its own text. An earlier quotation would have none here.
        if grant_condition.is_some() || !preceding.iter().all(|earlier| earlier.keyword) {
            return Some("emblem granted ability beside another change");
        }
        if !emblem_selector(selector) {
            return Some("emblem static selector");
        }
        // A change of power, toughness or keywords beside the grant is read
        // as one without it.
        if contribution.is_none() {
            return None;
        }
    }
    // A maximum hand size or an untap limit changes no permanent, and the
    // readers of play permissions and static cost modifiers find an emblem's
    // rule themselves.
    if contribution.is_none()
        && (matches!(
            vizier_content_magic::decode_static_restriction(program),
            Ok(StaticRestriction::MaximumHandSize {
                player: StaticPlayerReference::SourceController
                    | StaticPlayerReference::Opponents
                    | StaticPlayerReference::EachPlayer,
                ..
            })
        ) || matches!(
            vizier_content_magic::decode_static_restriction(program),
            Ok(StaticRestriction::UntapMaximum { .. })
        ) || vizier_content_magic::has_static_play_permission(program)
            || vizier_content_magic::decode_spell_cost_offer(program).is_some()
            || vizier_content_magic::emblem_cost_modifier_supported(program))
    {
        return None;
    }
    // A rule that changes damage reads its "you" from the emblem's player.
    if contribution.is_none()
        && matches!(
            vizier_content_magic::decode_static_restriction(program),
            Ok(StaticRestriction::DamageRule(_))
        )
    {
        return None;
    }
    // The reader of live restrictions returns an emblem's rule with its
    // player, as it does a rule that an effect fixed for a player.
    if contribution.is_none() && vizier_content_magic::is_fixed_player_restriction(program) {
        return None;
    }
    let Some(NodeStaticContribution {
        selector,
        condition,
        keywords: _,
        keyword_only: _,
        material,
        value: _,
    }) = contribution
    else {
        return Some("emblem static rule");
    };
    // A value is counted for the emblem's controller as it is for the
    // controller of a permanent.
    if condition.is_some() || material.is_some() {
        return Some("emblem static value or condition");
    }
    if !emblem_selector(selector) {
        return Some("emblem static selector");
    }
    let admitted =
        vizier_content_magic::decode_static_operations(program).is_ok_and(|operations| {
            operations.iter().all(|operation| {
                matches!(
                    operation,
                    StaticOperation::ModifyPowerToughness { .. }
                        | StaticOperation::ModifyPowerToughnessByValue { .. }
                        | StaticOperation::GrantSelectedKeyword(_)
                )
            })
        });
    (!admitted).then_some("emblem static operation")
}

/// The permanents that a command-zone source describes by their controller,
/// types and token state, the cards of a zone and the spells that its
/// controller casts.
fn emblem_selector(selector: &StaticPermanentSelector) -> bool {
    let StaticPermanentSelector {
        controller,
        source_tapped,
        object_filter,
        object_relation,
        ..
    } = selector;
    let relation = matches!(
        object_relation,
        StaticObjectRelation::Any | StaticObjectRelation::Token | StaticObjectRelation::Nontoken
    ) || object_relation.zone_domain().is_some()
        && !object_relation.describes_source_alone()
        || matches!(
            object_relation,
            StaticObjectRelation::SpellsCastBySourceController(_)
        );
    source_tapped.is_none()
        && object_filter.is_none()
        && relation
        && matches!(
            controller,
            StaticControllerScope::Any
                | StaticControllerScope::SourceController
                | StaticControllerScope::OpponentOfSourceController
        )
}

/// The ability that an emblem's rule quotes inside its own quotation, with
/// single quotation marks (rule 113.3).
pub(super) fn inner_quotation(display: &SourceDisplay) -> Option<SourceDisplay> {
    let mut marks = 0_usize;
    let mut tokens = Vec::new();
    for token in &display.tokens {
        if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
            // An apostrophe between two letters is no quotation mark. A
            // plural possessive counts as one, which refuses the line.
            let mut part = String::new();
            let mut previous = ' ';
            let mut characters = text.chars().peekable();
            while let Some(character) = characters.next() {
                let apostrophe = previous.is_alphanumeric()
                    && characters.peek().is_some_and(|next| next.is_alphanumeric());
                previous = character;
                if character == '\'' && !apostrophe {
                    if marks == 1 && !part.is_empty() {
                        tokens.push(SourceToken::Fixed(RulesTextToken::Text(std::mem::take(
                            &mut part,
                        ))));
                    }
                    marks += 1;
                } else if marks == 1 {
                    part.push(character);
                }
            }
            if marks == 1 && !part.is_empty() {
                tokens.push(SourceToken::Fixed(RulesTextToken::Text(part)));
            }
        } else if marks == 1 {
            tokens.push(token.clone());
        }
    }
    (marks == 2 && !tokens.is_empty()).then_some(SourceDisplay { tokens })
}

pub(crate) fn compile(
    ability: &NodeAbility,
    display: &SourceDisplay,
    ruleset: &vizier_rules::Ruleset,
) -> Result<Option<Vec<crate::CompiledAbility>>, String> {
    template(ability, quoted(display), ruleset)
}

/// The abilities that a static ability grants and that create an emblem, each
/// with its place among the grants of the line.
pub(crate) fn granted_creators(ability: &NodeAbility) -> Vec<(usize, NodeAbility)> {
    let NodeAbility::Static(node) = ability else {
        return Vec::new();
    };
    grants(node)
        .enumerate()
        .filter(|(_, granted)| creates(granted))
        .map(|(offset, granted)| (offset, granted.clone()))
        .collect()
}

fn grants(node: &NodeStatic) -> impl Iterator<Item = &NodeAbility> {
    node.grant.iter().flat_map(|grant| {
        grant
            .preceding
            .iter()
            .chain(std::iter::once(&grant.granted))
            .map(|granted| &granted.ability)
    })
}

/// Link each template to the granted ability, which is the creator (rule
/// 113.3). The emblem's ability is quoted inside the granted quotation.
pub(crate) fn bind_granted(
    definitions: &mut crate::compiler_emblem::Definitions,
    compiled: &[crate::CompiledAbility],
    line: usize,
    creators: Vec<(usize, NodeAbility)>,
    ruleset: &vizier_rules::Ruleset,
) -> Result<(), String> {
    for (offset, ability) in creators {
        let ordinal = super::attachment::companion_ordinal(line + offset);
        let creator = compiled
            .iter()
            .find(|compiled| compiled.ordinal == ordinal)
            .ok_or("granted emblem creator without its ability")?;
        let quote = creator
            .display
            .as_ref()
            .and_then(inner_quotation)
            .map(|quote| vec![quote]);
        let template = template(&ability, quote, ruleset)?
            .ok_or("emblem creation in a granted ability that is no creator")?;
        if !bind(definitions, std::slice::from_ref(creator), Some(template)) {
            return Err("ambiguous emblem creator".to_owned());
        }
    }
    Ok(())
}

fn template(
    ability: &NodeAbility,
    quotes: Option<Vec<SourceDisplay>>,
    ruleset: &vizier_rules::Ruleset,
) -> Result<Option<Vec<crate::CompiledAbility>>, String> {
    let body = match ability {
        NodeAbility::Spell(body) => body,
        NodeAbility::Activated(activation) => &activation.body,
        NodeAbility::Triggered(triggered) => &triggered.body,
        NodeAbility::Group(group) => {
            if group.parts.iter().any(|part| creates(&part.ability)) {
                return Err("emblem creation inside a group of abilities".to_owned());
            }
            return Ok(None);
        }
        NodeAbility::Keyword(_)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Static(_)
        | NodeAbility::Replacement(_) => return Ok(None),
    };
    // A template links to the creating ability alone. A mode or a linked
    // step that creates an emblem would lose its template.
    if nested_creation(body) {
        return Err("emblem creation inside a mode or a linked step".to_owned());
    }
    let emblem = &body.emblem;
    if emblem.is_empty() {
        if runs_creation(&body.program) {
            return Err("emblem creation without its template".to_owned());
        }
        return Ok(None);
    }
    let quotes = quotes
        .filter(|quotes| quotes.len() == emblem.len())
        .ok_or("missing attributed emblem ability")?;
    let mut programs = Vec::new();
    for (ordinal, (ability, quote)) in (0_u32..).zip(emblem.iter().zip(quotes)) {
        let mut ability = ability.clone();
        if let NodeAbility::Static(node) = &mut ability
            && let Some(grant) = &mut node.grant
            && grant.granted.display.is_none()
        {
            grant.granted.display = inner_quotation(&quote);
            if grant.granted.needs_quotation() {
                return Err("emblem granted ability without its quotation".to_owned());
            }
        }
        programs.extend(
            super::compiled::compiled_ability(
                0,
                usize::try_from(ordinal).map_err(|_| "emblem ability ordinal")?,
                ordinal,
                String::new(),
                quote,
                ability,
                ruleset,
            )
            .map_err(|error| format!("invalid emblem ability: {error}"))?,
        );
    }
    Ok(Some(programs))
}

fn runs_creation(program: &vizier_rules::Program) -> bool {
    vizier_content_magic::any_operation(&program.operations, &|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::EmblemCreation,
                ..
            }
        )
    })
}

fn nested_creation(body: &NodeBody) -> bool {
    body.scheduled
        .iter()
        .map(|part| &**part)
        .chain(&body.continuous_grants)
        .any(|part| creates(&part.ability))
        || body.modes.as_ref().is_some_and(|modes| {
            modes.modes.len() > 1 && modes.modes.iter().any(|mode| runs_creation(&mode.program))
        })
}

/// Whether the ability, or an ability that it owns, creates an emblem.
fn creates(ability: &NodeAbility) -> bool {
    let body = match ability {
        NodeAbility::Spell(body) => body,
        NodeAbility::Activated(activation) => &activation.body,
        NodeAbility::Triggered(triggered) => &triggered.body,
        NodeAbility::Group(group) => return group.parts.iter().any(|part| creates(&part.ability)),
        NodeAbility::Keyword(_)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Replacement(_) => return false,
        NodeAbility::Static(node) => return grants(node).any(creates),
    };
    !body.emblem.is_empty() || runs_creation(&body.program) || nested_creation(body)
}

/// Copy only the attributed contents of each quotation, in printed order.
/// Registry words and symbols keep their token types when the creator is
/// absent.
pub(super) fn quoted(display: &SourceDisplay) -> Option<Vec<SourceDisplay>> {
    let mut inside = false;
    let mut quotes: Vec<Vec<SourceToken>> = Vec::new();
    for token in &display.tokens {
        if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
            for (index, part) in text.split('"').enumerate() {
                if index != 0 {
                    inside = !inside;
                    if inside {
                        quotes.push(Vec::new());
                    }
                }
                if inside && !part.is_empty() {
                    quotes
                        .last_mut()?
                        .push(SourceToken::Fixed(RulesTextToken::Text(part.to_owned())));
                }
            }
        } else if inside {
            quotes.last_mut()?.push(token.clone());
        }
    }
    (!inside && !quotes.is_empty() && quotes.iter().all(|quote| !quote.is_empty())).then(|| {
        quotes
            .into_iter()
            .map(|tokens| SourceDisplay { tokens })
            .gather()
    })
}

pub(crate) fn bind(
    definitions: &mut crate::compiler_emblem::Definitions,
    creators: &[crate::CompiledAbility],
    template: Option<Vec<crate::CompiledAbility>>,
) -> bool {
    let Some(template) = template else {
        return true;
    };
    let [creator] = creators else { return false };
    definitions
        .insert((creator.face_index, creator.ordinal), template)
        .is_none()
}
