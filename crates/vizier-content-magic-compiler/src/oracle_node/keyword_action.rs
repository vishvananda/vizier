//! Owner of `ir::KeywordAction` and `ir::ObjectKeywordAction`: the
//! rules-defined actions of rule 701 that a body performs.

mod fateseal;

#[path = "conjure.rs"]
mod conjure;
pub(super) use conjure::general as conjure_cards;
pub(super) use conjure::note_result as note_card_result;

#[path = "duplicate_counters.rs"]
mod duplicate_counters;
pub(super) use duplicate_counters::lower as lower_duplicate_counters;
pub(super) use duplicate_counters::put_retained;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CapturedRuleKind, DurationKind, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::operation::apply;
use super::phase_in::one as phase_in;
use super::{game_action, objects, planar_deck, players, vocabulary};

/// The damage removal belongs to the event subject, not the source.
pub(super) fn destruction_replacement_fact(
    action: &ir::KeywordAction,
) -> Option<super::bindings::DestructionReplacementFact> {
    if matches!(
        action,
        ir::KeywordAction::RemoveAllDamage {
            object: ir::ObjectRef::EventSubject
        }
    ) {
        Some(super::bindings::DestructionReplacementFact::RemoveDamageFromEventSubject)
    } else {
        None
    }
}

/// The recipient cursor replays only the public legal-target prefix and the
/// two deployed decision actions. Check their connected operands at admission.
pub(super) fn connive_subset_program(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{QueryKind, SelectorKind};
    matches!(program.operations.as_slice(), [
        Operation::Select { out: targets, selector: SelectorKind::LegalTargets, inputs: selection, maximum },
        Operation::ConstInt { out: one, value: 1 },
        Operation::ForEach { collection, item, maximum: loop_maximum, authority: IterationAuthority::FiniteCollection, operations },
        Operation::ApplyAction { kind: ActionKind::SubsetPhaseOut, inputs: subset, continuation_slot: Some(1), item_bound: subset_bound },
        Operation::Return,
    ] if selection.as_slice() == program.parameters.as_slice()
        && program.parameters.len() == 1
        && program.parameters[0].value_type == ValueType::Ability
        && targets == collection && subset.as_slice() == [*targets]
        && maximum == loop_maximum && maximum == subset_bound
        && matches!(operations.as_slice(), [
            Operation::Query { out: player, kind: QueryKind::TargetController, inputs: query },
            Operation::ApplyAction { kind: ActionKind::Connive, inputs, continuation_slot: Some(0), item_bound },
        ] if query.as_slice() == [*item] && inputs.as_slice() == [*item, *player, *one] && item_bound == maximum))
}

fn prepare_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
    prepare: bool,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    let target = permanent_operand(lowering, scope, object, "prepare creature")?;
    if prepare {
        apply(scope, ActionKind::PrepareObject, vec![target], 1);
    } else {
        let status = scope
            .emitter
            .constant(vizier_rules::ObjectStatusRemoval::Prepared.operand());
        apply(
            scope,
            ActionKind::ClearObjectStatus,
            vec![target, status],
            1,
        );
    }
    Ok(())
}

/// A permanent for an action that does nothing to an object that left (rules
/// 400.7 and 608.2b): the source, an announced permanent or the source's host.
pub(super) fn permanent_operand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    reader: &'static str,
) -> Lowered<Register> {
    let resolving_ability = matches!(
        scope.resolution,
        super::bindings::Resolution::Activated | super::bindings::Resolution::Triggered
    );
    if resolving_ability && objects::is_source(scope, object) {
        if let Some(target) = scope.source_information_target() {
            return Ok(target);
        }
        // An ability with targets reads its source as an object.
        if let Some(source) = scope.source_object() {
            return Ok(objects::as_target(scope, source));
        }
    }
    if let ir::ObjectRef::Target { slot, index } = object
        && let Some(binding) = scope.bindings.target(slot.0, *index)
        && binding.permanent
    {
        return Ok(binding.register);
    }
    if matches!(
        object,
        ir::ObjectRef::AttachedTo(..) | ir::ObjectRef::AttachedToCurrentOrLastKnown(..)
    ) {
        return objects::lower_object(lowering, scope, object);
    }
    Err(lowering.refuse("ObjectRef", object, NodeCapability::Binding(reader)))
}

/// The conditional entry program changes the game's designation. It
/// cannot represent a player's later instruction to change night to day.
pub(super) fn initialize_day(
    action: &ir::KeywordAction,
    actor: &ir::PlayerSet,
) -> Option<vizier_rules::Program> {
    (matches!(action, ir::KeywordAction::BecomeDay)
        && matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)))
    .then(crate::compiler_day_entry::program)
}

/// The tap-state continuation itself carries the choice to decline, so an
/// optional keyword action needs no second resolution decision.
pub(super) fn lower_optional_keyword(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
) -> Option<Lowered<()>> {
    if let ir::KeywordAction::CollectEvidence { amount } = action {
        return Some((|| {
            controller_acts(lowering, operation, actor)?;
            let ir::Expr::Constant(amount) = amount else {
                return Err(lowering.refuse(
                    "Expr",
                    amount,
                    NodeCapability::Engine("evidence threshold chosen on resolution"),
                ));
            };
            let minimum_mana_value =
                u16::try_from(*amount)
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| {
                        lowering.refuse("Expr", amount, NodeCapability::Slot("evidence threshold"))
                    })?;
            if scope.resolution != super::bindings::Resolution::Triggered
                || scope.payment.is_some()
                || !(scope.emitter.body_is_empty()
                    || (scope.optional_payment_context && scope.emitter.empty_optional_body()))
                || scope.scheduled.is_some()
                || scope.bindings.announces()
            {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Slot("evidence payment"),
                ));
            }
            scope.source_object().ok_or_else(|| {
                lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Binding("evidence source"),
                )
            })?;
            scope.payment = Some(crate::ResolutionPaymentSpec {
                cost: crate::ResolutionPaymentCostSpec::CollectEvidence {
                    exile_event_card: false,
                    minimum_mana_value,
                    reflexive: None,
                },
                payer: crate::TriggerPlayer::AbilityController,
                effect_on: crate::ResolutionPaymentOutcome::Paid,
                repetition: crate::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            });
            scope.keyword_actions.insert("Collect evidence");
            Ok(())
        })());
    }
    let ir::KeywordAction::TapOrUntap { object } = action else {
        return None;
    };
    if let Err(error) = controller_acts(lowering, operation, actor) {
        return Some(Err(error));
    }
    Some({
        if let Some(target) = announced_permanent(scope, object) {
            apply(scope, ActionKind::ChooseTappedState, vec![target], 1);
            Ok(())
        } else {
            Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("a tap or untap choice beside another target"),
            ))
        }
    })
}

/// The register of the one permanent that the ability announces, when
/// `object` names it.
pub(super) fn announced_permanent(scope: &Scope, object: &ir::ObjectRef) -> Option<Register> {
    let ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    } = object
    else {
        return None;
    };
    scope
        .bindings
        .single_permanent_target()
        .then(|| scope.bindings.target(0, 0))
        .flatten()
        .map(|binding| binding.register)
}

/// Lower an optional tap-state action to the two scalar decisions used by the
/// staged resolution cursor. Declining both decisions changes nothing. The
/// program boundary verifies that every wait and its retained operands can be
/// rebuilt before this instruction is admitted.
pub(super) fn lower_staged_optional_tap_state(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    let target = permanent_operand(lowering, scope, object, "tap-state target")?;
    let player = if matches!(decider, ir::PlayerRef::AbilityController) {
        scope.controller()
    } else {
        lowering.field("decider", |lowering| {
            super::players::lower_player(lowering, scope, decider)
        })?
    };
    let tapped = scope.emitter.register(ValueType::Bool);
    let untapped = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: tapped,
        value: true,
    });
    scope.emitter.push(Operation::ConstBool {
        out: untapped,
        value: false,
    });
    let tap = tap_state_answer(scope, player);
    scope.emitter.open_block();
    apply(scope, ActionKind::SetObjectTapped, vec![target, tapped], 1);
    let then_operations = scope.emitter.close_block();
    scope.emitter.open_block();
    let untap = tap_state_answer(scope, player);
    scope.emitter.open_block();
    apply(
        scope,
        ActionKind::SetObjectTapped,
        vec![target, untapped],
        1,
    );
    let untap_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: untap,
        then_operations: untap_operations,
        else_operations: Vec::new(),
    });
    let else_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: tap,
        then_operations,
        else_operations,
    });
    Ok(())
}

fn tap_state_answer(scope: &mut Scope, player: Register) -> Register {
    use vizier_rules::{DecisionKind, SelectorKind};
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let answer = scope.emitter.register(ValueType::Bool);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::BooleanOptions,
        inputs: Vec::new(),
        maximum: 2,
    });
    scope.emitter.push(Operation::Choose {
        out: answer,
        player,
        options,
        kind: DecisionKind::Boolean,
        continuation_slot,
        maximum: 1,
    });
    answer
}

/// Rule 702.131a. The resolving event runs the catalog's Ascend
/// action for the controller before the first live read. Emitting
/// another action here would perform the check twice.
fn ascend(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    if scope.resolution != super::bindings::Resolution::Spell
        || scope.optional_resolution
        || scope.payment.is_some()
        || scope.bindings.has_groups()
        || !scope.emitter.target_validation_only()
        || scope.extent == super::bindings::Extent::Branch
        || scope.resolution_keyword.is_some()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("spell resolution start"),
        ));
    }
    scope.resolution_keyword = Some(super::keyword::NodeKeyword { name: "Ascend" });
    Ok(())
}

fn unattach(lowering: &mut Lowering, scope: &mut Scope, object: &ir::ObjectRef) -> Lowered<()> {
    // The entry trigger that unattaches the enchanted permanent and does
    // nothing else keeps its own action.
    if scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == super::bindings::Extent::Whole
        && scope.source_entry
        && scope.final_step
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source)
                    if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        apply(scope, ActionKind::DetachAttachedObject, vec![], 1);
        return Ok(());
    }
    let object = super::object_refs::known(lowering, scope, object)?;
    let objects = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: objects,
        input: object,
    });
    apply(scope, ActionKind::UnattachObjects, vec![objects], 1);
    Ok(())
}

fn unattach_selected(scope: &mut Scope, selected: &objects::Objects) {
    let (set, maximum) = match *selected {
        objects::Objects::One(object) => {
            let set = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.push(Operation::AsObjectSet {
                out: set,
                input: object,
            });
            (set, 1)
        }
        objects::Objects::Set(set, maximum) => (set, maximum),
    };
    apply(scope, ActionKind::UnattachObjects, vec![set], maximum);
}

fn play_subgame(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("subgame result"),
        ));
    };
    if scope.resolution != super::bindings::Resolution::Spell
        || !scope.emitter.body_is_empty()
        || scope.subgame.is_some()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("subgame suspension"),
        ));
    }
    scope.subgame = Some((result, None, false));
    Ok(())
}

fn manifest_dread(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    if let Some(cards) = players::linked_owners(lowering, scope, actor) {
        use super::receipt::{GATHERED_SETS_SPENT, gathered_set, load};
        use vizier_rules::{GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE};

        let cards = cards?;
        let Some((participants, selections)) =
            gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet).zip(gathered_set(
                scope,
                GATHERED_OBJECTS_CAPTURE,
                ValueType::ObjectSet,
            ))
        else {
            return refuse_each(lowering, operation, GATHERED_SETS_SPENT);
        };
        // Rules 607.3 and 608.2f. One visit per affected player, then
        // one simultaneous manifest after all private choices.
        super::zone_groups::each_owner(scope, cards, MAXIMUM_BOUNDED_ITEMS, |scope, actor| {
            super::staged_actions::manifest_visit(scope, actor, participants, selections);
        });
        let players = load(scope, participants, ValueType::PlayerSet);
        let chosen = load(scope, selections, ValueType::ObjectSet);
        apply(
            scope,
            ActionKind::CompleteManifestDread,
            vec![players, chosen],
            MAXIMUM_BOUNDED_ITEMS,
        );
    } else {
        let player = single_actor(lowering, scope, actor)?;
        apply(
            scope,
            ActionKind::ManifestFromInspectedLibraryTop,
            vec![player],
            2,
        );
    }
    scope.keyword_actions.insert("Manifest dread");
    scope.keyword_actions.insert("Manifest");
    Ok(())
}

fn shuffle_graveyard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    let player = lowering.field("actor", |lowering| {
        players::lower_single_player(lowering, scope, actor)
    })?;
    apply(
        scope,
        ActionKind::ShuffleGraveyard,
        vec![player],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// One player performs one keyword action.
pub fn lower_keyword(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
) -> Lowered<()> {
    if scope.counter_mana_conversion.is_some() {
        return convert_after_payment(lowering, scope, operation, actor, action);
    }
    match action {
        ir::KeywordAction::ChooseProtection => {
            super::protection_choice::choose_action(lowering, scope, operation, actor)
        }
        ir::KeywordAction::Paradigm {
            object: ir::ObjectRef::Source,
        } => super::paradigm::lower(lowering, scope, operation, actor),
        ir::KeywordAction::Epic => super::epic::lower(lowering, scope, operation, actor),
        ir::KeywordAction::CollectEvidence { .. } if scope.optional_payment_context => {
            collect_evidence_receipt(lowering, scope, operation, actor, action)
        }
        ir::KeywordAction::PlaySubgame => play_subgame(lowering, scope, operation, actor),
        ir::KeywordAction::Ascend => ascend(lowering, scope, operation, actor),
        ir::KeywordAction::Intensify { object, times } => {
            controller_acts(lowering, operation, actor)?;
            super::intensity::one_card(lowering, scope, operation, object, times.as_ref())
        }
        ir::KeywordAction::Unattach { object } => {
            controller_acts(lowering, operation, actor)?;
            unattach(lowering, scope, object)
        }
        ir::KeywordAction::Assimilate { object } => {
            controller_acts(lowering, operation, actor)?;
            super::assimilate::lower(lowering, scope, object)
        }
        ir::KeywordAction::ShuffleGraveyard => shuffle_graveyard(lowering, scope, actor),
        ir::KeywordAction::LoseGame => lose_game(lowering, scope, actor),
        ir::KeywordAction::LockOrUnlockDoor { object } => {
            super::door_choice::lock_or_unlock(lowering, scope, operation, actor, object)
        }
        ir::KeywordAction::EndTheTurn => {
            end_the_turn(scope, ActionKind::EndTheTurn);
            Ok(())
        }
        ir::KeywordAction::EndCombat => controller_acts(lowering, operation, actor)
            .map(|()| end_the_turn(scope, ActionKind::EndCombatPhase)),
        ir::KeywordAction::RemoveFromCombat { object } => {
            controller_acts(lowering, operation, actor)?;
            remove_from_combat(lowering, scope, object)
        }
        ir::KeywordAction::RemoveFromCombatUnblocking { object } => {
            controller_acts(lowering, operation, actor)?;
            if scope.attached_combat_payment
                && scope.attached_combat_tap
                && matches!(object, ir::ObjectRef::EventSubject)
                && scope.emitter.install_unbound_sole_program(
                    vizier_content_magic::attached_trigger_programs::remove_attached_combatant(),
                )
            {
                scope.attached_combat_tap = false;
                return Ok(());
            }
            if matches!(object, ir::ObjectRef::Source) {
                return super::combat_objects::remove_source_unblocking(lowering, scope, object);
            }
            super::combat_objects::remove_blocker(lowering, scope, object)
        }
        ir::KeywordAction::Endure {
            object: ir::ObjectRef::Source,
            amount: ir::Expr::Constant(n),
        } => endure(lowering, scope, operation, actor, action, *n),
        ir::KeywordAction::Airbend { object } => {
            airbend_target(lowering, scope, operation, actor, object)
        }
        ir::KeywordAction::Earthbend { .. } => {
            controller_acts(lowering, operation, actor)?;
            super::earthbend::lower(lowering, scope, action)
        }
        ir::KeywordAction::PhaseOut { object } => phase_out(lowering, scope, action, actor, object),
        ir::KeywordAction::PhaseIn { object } => phase_in(lowering, scope, action, actor, object),
        // Energy is a counter on the player (rule 107.14).
        ir::KeywordAction::GainEnergy { amount } => gain_energy(lowering, scope, actor, amount),
        // Learn has its own decision sequence: a Lesson from outside
        // the game, discard and draw, or neither (rule 701.48).
        ir::KeywordAction::Learn => learn(lowering, scope, operation, actor),
        // The recipient root reconstructs this exact standalone trigger
        // through the shared blight continuation (rule 701.68).
        ir::KeywordAction::Blight { amount } => blight(lowering, scope, operation, actor, amount),
        // Rule 701.16a: create a Clue token.
        ir::KeywordAction::Investigate { times } => {
            investigate(lowering, scope, actor, times.as_ref())
        }
        // Rule 701.34a: the player chooses which permanents and players with
        // counters receive another counter. The engine action suspends for
        // that decision.
        ir::KeywordAction::Proliferate { times } => {
            counted_decision(
                lowering,
                scope,
                actor,
                ActionKind::Proliferate,
                times.as_ref(),
            )?;
            scope.keyword_actions.insert("Proliferate");
            Ok(())
        }
        // Rule 701.36a: the player chooses a creature token they control
        // and creates a token that is a copy of it.
        ir::KeywordAction::Populate { times } => {
            counted_decision(lowering, scope, actor, ActionKind::Populate, times.as_ref())?;
            scope.keyword_actions.insert("Populate");
            Ok(())
        }
        // Rule 701.44a: a permanent explores.
        ir::KeywordAction::Explore {
            object,
            times: None,
        } => explore(lowering, scope, actor, object),
        // Rule 107.3m: use the X of the casting that made the permanent.
        ir::KeywordAction::Explore {
            object,
            times: Some(times @ ir::Expr::CastX(ir::ObjectRef::Source)),
        } => super::repeat_process::counted_action(lowering, scope, times, |lowering, scope| {
            explore(lowering, scope, actor, object)
        }),
        // Rule 731.1: the game gains the designation. No player takes it.
        ir::KeywordAction::BecomeDay => set_day_night(lowering, scope, operation, actor, false),
        ir::KeywordAction::BecomeNight => set_day_night(lowering, scope, operation, actor, true),
        // Rule 509.1h: the creature is blocked and no creature blocks it.
        ir::KeywordAction::BecomeBlocked { object } => become_blocked(lowering, scope, object),
        // Rule 702.171b: the permanent gains the designation until end of turn.
        ir::KeywordAction::Saddle { object } => {
            controller_acts(lowering, operation, actor)?;
            saddle(lowering, scope, object)
        }
        // Rules 311.7 and 701.31: the planar controller planeswalks, or chaos
        // ensues.
        ir::KeywordAction::Planeswalk => planar_action(lowering, scope, actor, PLANESWALK),
        ir::KeywordAction::ChaosEnsues => planar_action(lowering, scope, actor, CHAOS),
        // Rule 901.9: an effect rolls the planar die.
        ir::KeywordAction::RollPlanarDie => planar_action(lowering, scope, actor, ROLL),
        // Rules 701.20a and 901.3: the top card of a planar deck.
        ir::KeywordAction::RevealTopOfPlanarDeck => {
            planar_action(lowering, scope, actor, REVEAL_TOP)
        }
        ir::KeywordAction::TopOfPlanarDeckToBottom => {
            planar_action(lowering, scope, actor, TOP_TO_BOTTOM)
        }
        // Rules 701.31 and 901.3: planeswalk to planes of the own deck.
        ir::KeywordAction::PlanarDeckPlaneswalkToEach { amount } => {
            planar_deck::planeswalk_to_revealed(lowering, scope, actor, amount, false)
        }
        ir::KeywordAction::PlanarDeckPickPlane { amount } => {
            planar_deck::put_a_plane_on_top(lowering, scope, actor, amount)
        }
        ir::KeywordAction::PlanarDeckPlaneswalkWithoutLeaving => {
            let one = ir::Expr::Constant(1);
            planar_deck::planeswalk_to_revealed(lowering, scope, actor, &one, true)
        }
        // Rule 725.1 and 725.3: the monarch is a designation of one player,
        // taken from the player who has it.
        ir::KeywordAction::BecomeMonarch => become_monarch(lowering, scope, actor),
        // Rule 726.1 and 726.3: the initiative is a designation of one
        // player. The action takes the designation (tag 1) for the player.
        ir::KeywordAction::TakeInitiative => {
            let player = single_actor(lowering, scope, actor)?;
            let designation = scope.emitter.constant(1);
            apply(
                scope,
                ActionKind::TakeExclusiveDesignation,
                vec![player, designation],
                1,
            );
            Ok(())
        }
        // Rule 701.14a: each creature deals damage equal to its power to the
        // other. Rule 701.14b: when one is no longer a legal creature on the
        // battlefield, neither fights; the engine action checks both.
        ir::KeywordAction::Fight { first, second } => fight(lowering, scope, first, second),
        // Rule 701.28a: a permanent transforms, which the source does as
        // "transform this creature" (rule 701.28b: only a double-faced
        // permanent can).
        ir::KeywordAction::Transform { object } => {
            controller_acts(lowering, operation, actor)?;
            let object = lowering.field("object", |lowering| {
                objects::lower_object(lowering, scope, object)
            })?;
            apply(scope, ActionKind::TransformObject, vec![object], 1);
            Ok(())
        }
        ir::KeywordAction::Convert { object } => {
            controller_acts(lowering, operation, actor)?;
            let source = matches!(object, ir::ObjectRef::Source)
                .then(|| scope.source_information_target())
                .flatten();
            let object = if let Some(source) = source {
                source
            } else {
                lowering.field("object", |lowering| {
                    objects::lower_object(lowering, scope, object)
                })?
            };
            apply(scope, ActionKind::TransformObject, vec![object], 1);
            scope.converted_source = source;
            scope.keyword_actions.insert("Convert");
            Ok(())
        }
        ir::KeywordAction::Amass {
            amount,
            creature_type,
        } => amass(lowering, scope, actor, amount, creature_type),
        ir::KeywordAction::Explore {
            times: Some(..), ..
        }
        | ir::KeywordAction::ManifestDread { times: Some(..) } => Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("repeated exploration"),
        )),
        // Rule 701.57a: exile cards until a nonland card with a suitable
        // mana value is found, then let the player cast it or put it in hand.
        ir::KeywordAction::Discover { amount } => discover(lowering, scope, actor, amount),
        // Rule 701.39a: choose a creature with least toughness and put
        // the stated number of +1/+1 counters on it.
        ir::KeywordAction::Bolster { amount } => {
            controller_acts(lowering, operation, actor)?;
            let player = single_actor(lowering, scope, actor)?;
            let amount = lowering.field("amount", |lowering| {
                super::values::nonnegative(lowering, scope, amount)
            })?;
            if scope.object_choice.is_some() {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Slot("resolution object choice"),
                ));
            }
            scope.object_choice = Some(crate::compiler_bolster::resolution_choice());
            apply(
                scope,
                ActionKind::Bolster,
                vec![player, amount],
                MAXIMUM_BOUNDED_ITEMS,
            );
            scope.keyword_actions.insert("Bolster");
            Ok(())
        }
        // Rule 701.49a: venture advances the player through a dungeon.
        ir::KeywordAction::Venture => {
            let player = single_actor(lowering, scope, actor)?;
            apply(
                scope,
                ActionKind::VentureIntoDungeon,
                vec![player],
                MAXIMUM_BOUNDED_ITEMS,
            );
            scope.keyword_actions.insert("Venture into the dungeon");
            Ok(())
        }
        // Rule 701.53a: create an Incubator token with the given counters.
        ir::KeywordAction::Incubate { amount } => incubate(lowering, scope, actor, amount, 1),
        ir::KeywordAction::Recruit => recruit(lowering, scope, actor),
        // Rule 701.62a: inspect the top two cards, manifest one, and put
        // the rest into the graveyard. The action owns the private choice.
        ir::KeywordAction::ManifestDread { times: None } => {
            manifest_dread(lowering, scope, operation, actor)
        }
        ir::KeywordAction::Monstrosity { .. } | ir::KeywordAction::Adapt { .. } => {
            grow_source(lowering, scope, operation, actor, action)
        }
        ir::KeywordAction::Connive { object, amount } => {
            connive(lowering, scope, operation, actor, object, amount.as_ref())
        }
        ir::KeywordAction::TakeExtraTurn { times } => {
            extra_turns(lowering, scope, actor, times.as_ref())
        }
        ir::KeywordAction::TakeExtraTurnAfterNext => {
            let player = single_actor(lowering, scope, actor)?;
            apply(scope, ActionKind::GrantExtraTurnAfterNext, vec![player], 1);
            Ok(())
        }
        ir::KeywordAction::Harness { object } => {
            controller_acts(lowering, operation, actor)?;
            let target = permanent_operand(lowering, scope, object, "harness permanent")?;
            apply(scope, ActionKind::HarnessObject, vec![target], 1);
            Ok(())
        }
        ir::KeywordAction::Prepare { object } | ir::KeywordAction::Unprepare { object } => {
            let prepare = matches!(action, ir::KeywordAction::Prepare { .. });
            prepare_object(lowering, scope, operation, actor, object, prepare)
        }
        ir::KeywordAction::Detain { object } => {
            detain_object(lowering, scope, operation, actor, object)
        }
        ir::KeywordAction::Goad { object } => goad(lowering, scope, operation, actor, object),
        ir::KeywordAction::Flip { object } => {
            flip_source(lowering, scope, operation, actor, object)
        }
        // Rules 708.2a and 708.2b. The engine refuses nothing: a permanent
        // that can't be turned face down stays as it is.
        ir::KeywordAction::TurnFaceDown { object } => {
            controller_acts(lowering, operation, actor)?;
            let target = permanent_operand(lowering, scope, object, "face-down object")?;
            apply(scope, ActionKind::TurnFaceDown, vec![target], 1);
            Ok(())
        }
        ir::KeywordAction::TurnFaceUp { object } => {
            if !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                || !(matches!(object, ir::ObjectRef::Target { slot, index }
                    if scope.bindings.target(slot.0, *index).is_some_and(|binding| binding.permanent))
                    || matches!(
                        object,
                        ir::ObjectRef::EventSubject | ir::ObjectRef::Result { .. }
                    ))
            {
                return Err(lowering.refuse(
                    "KeywordAction",
                    action,
                    NodeCapability::Engine(
                        "turn face up of a permanent that is not a target of the ability",
                    ),
                ));
            }
            let target = objects::lower_object(lowering, scope, object)?;
            apply(scope, ActionKind::TurnSourceFaceUp, vec![target], 1);
            Ok(())
        }
        // Rule 706: the later instructions read the result.
        ir::KeywordAction::RollDie { sides, times } => {
            super::die_roll::roll(lowering, scope, action, actor, *sides, times.as_ref())
        }
        // Rule 706.5: the roller also puts the two results in order.
        ir::KeywordAction::RollTwoInOrder { sides } => {
            super::die_roll::roll_two_in_order(lowering, scope, action, actor, *sides)
        }
        ir::KeywordAction::RollKeepHighest { sides, amount } => {
            super::die_roll::keep_highest(lowering, scope, action, actor, *sides, amount)
        }
        ir::KeywordAction::RerollStoredDice | ir::KeywordAction::RollAndStoreD6 { .. } => {
            Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("stored die results"),
            ))
        }
        ir::KeywordAction::WinGame
        | ir::KeywordAction::ExchangeControl { .. }
        | ir::KeywordAction::Skip { .. }
        | ir::KeywordAction::AdditionalPhase { .. } => {
            game_action::lower(lowering, scope, operation, actor, action)
        }
        ir::KeywordAction::RingTempts => super::ring::tempt(lowering, scope, operation, actor),
        ir::KeywordAction::OpenAttraction { times } => {
            super::attraction::open(lowering, scope, action, actor, times.as_ref())
        }
        ir::KeywordAction::EmpowerJace { amount } => {
            super::empower::empower(lowering, scope, operation, actor, amount)
        }
        ir::KeywordAction::Fateseal { amount } => {
            fateseal::lower(lowering, scope, operation, actor, amount)
        }
        ir::KeywordAction::TapOrUntap { .. }
        | ir::KeywordAction::GetTickets { .. }
        | ir::KeywordAction::Awaken { .. }
        | ir::KeywordAction::Suspect { .. }
        | ir::KeywordAction::Endure { .. }
        | ir::KeywordAction::TimeTravel { .. }
        | ir::KeywordAction::Forage
        | ir::KeywordAction::Cipher { .. }
        | ir::KeywordAction::Unsuspect { .. }
        | ir::KeywordAction::Paradigm { .. }
        | ir::KeywordAction::CollectEvidence { .. }
        | ir::KeywordAction::Ungoad { .. }
        | ir::KeywordAction::UnlockDoor { .. }
        | ir::KeywordAction::ReverseTurnOrder
        | ir::KeywordAction::LoseUnspentMana
        | ir::KeywordAction::DoubleUnspentMana
        | ir::KeywordAction::DrawGame
        | ir::KeywordAction::VisitAttractions
        | ir::KeywordAction::TakeExtraTurnSkippingUntap
        | ir::KeywordAction::ChooseDamageNumber
        | ir::KeywordAction::ChooseSector
        | ir::KeywordAction::ClaimPrize
        | ir::KeywordAction::SetStake { .. }
        | ir::KeywordAction::DoubleStake
        | ir::KeywordAction::ChooseCopy
        | ir::KeywordAction::PlanarDeckChaos
        | ir::KeywordAction::PlanarDeckChaosEach { .. }
        | ir::KeywordAction::ShuffleIfSearched
        | ir::KeywordAction::SetRepeatablePlayers
        | ir::KeywordAction::SetSchemeInMotion { .. }
        | ir::KeywordAction::ReorderGraveyard
        | ir::KeywordAction::DiscardAnyNumberAtRandom
        | ir::KeywordAction::RemainingToBottomAtRandom
        | ir::KeywordAction::ActivateManaAbility { .. }
        | ir::KeywordAction::TurnPileFaceUp
        | ir::KeywordAction::RemoveAllDamage { .. } => {
            Err(lowering.refuse("Operation", operation, super::keyword_gaps::gap(action)))
        }
    }
}

/// Discover takes a printed limit, the announced X, or a computed value.
fn discover(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    let player = single_actor(lowering, scope, actor)?;
    let printed = amount;
    let amount = if let ir::Expr::Constant(value @ 0..) = amount {
        scope.emitter.constant(*value)
    } else {
        lowering.field("amount", |lowering| {
            super::values::lower_int(lowering, scope, amount)
        })?
    };
    // A discover records its exiled cards where the choices of the ability
    // keep the object of a cost, so a later read of that object finds
    // another card.
    if scope.paid_object.is_some() {
        return Err(lowering.refuse(
            "Expr",
            printed,
            NodeCapability::Engine("discover beside a read of a cost object"),
        ));
    }
    // The grammar can assign a result even at the end of the ability.
    // Only a later instruction can read it. Keep the ordinary discover
    // continuation when the program ends here.
    let result = scope
        .result
        .filter(|id| !scope.final_step && *id != u32::MAX);
    let action = if let Some(result) = result {
        // The pause keeps a single public exile sequence. The answer supplies
        // both the existence of the card and its mana value (rule 701.57c).
        if !scope.emitter.at_root() || scope.keyword_actions.contains("Discover") {
            return Err(lowering.refuse(
                "Expr",
                printed,
                NodeCapability::Engine("nested or repeated discover result"),
            ));
        }
        scope.discovered = Some(result);
        let action = ActionKind::DiscoverWithResult;
        if let vizier_rules::ActionSuspension::TypedContinuationWithCaptures(outputs) =
            action.contract().suspension
        {
            for output in outputs {
                scope.emitter.capture(*output);
            }
        }
        action
    } else {
        ActionKind::Discover
    };
    apply(scope, action, vec![player, amount], MAXIMUM_BOUNDED_ITEMS);
    scope.keyword_actions.insert("Discover");
    Ok(())
}

/// The one permanent that phases out, with everything attached to it, until
/// the untap step of its controller (rules 702.26a and 702.26g).
/// The engine does nothing for an object that is no longer a permanent. The
/// host of a resolving Aura is looked up through it and is never an
/// additional target.
fn phase_out(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::KeywordAction,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    if matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) {
        if let ir::ObjectRef::Target { slot, index } = object
            && let Some(target) = scope.bindings.target(slot.0, *index)
            && target.permanent
        {
            apply(scope, ActionKind::Phasing, vec![target.register], 1);
            return Ok(());
        }
        if let ir::ObjectRef::AttachedToCurrentOrLastKnown(source) = object
            && matches!(source.as_ref(), ir::ObjectRef::Source)
            && lowering.host == Some(super::context::Host::Typed(crate::PermanentType::Creature))
            && scope.resolution == super::bindings::Resolution::Activated
            && scope.extent == super::bindings::Extent::Whole
            && !scope.bindings.announces()
        {
            apply(
                scope,
                ActionKind::PhaseOutAttachedObjectUntilNextUntap,
                vec![],
                1,
            );
            return Ok(());
        }
        // Each of these names one object by identity.
        let named = if let ir::ObjectRef::Target { slot, .. } = object {
            scope
                .bindings
                .group(slot.0)
                .is_some_and(|group| group.permanent)
        } else {
            matches!(
                object,
                ir::ObjectRef::Source
                    | ir::ObjectRef::EventSubject
                    | ir::ObjectRef::AttachedToCurrentOrLastKnown(_)
            )
        };
        if named {
            let subject = lowering.field("object", |lowering| {
                super::objects::lower_object(lowering, scope, object)
            })?;
            let subject = super::objects::as_target(scope, subject);
            apply(scope, ActionKind::Phasing, vec![subject], 1);
            return Ok(());
        }
    }
    Err(lowering.refuse(
        "KeywordAction",
        action,
        NodeCapability::Engine("phase out of this subject"),
    ))
}

/// Goad captures the acting controller until that player's next turn
/// (rule 701.15). The rule effect keeps the targeted incarnation.
fn goad(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    // "Goad it" names the source or the object of the event, which no
    // announcement targets.
    let target = match super::object_refs::permanent_target(scope, object) {
        Some(target) => Some(target),
        None if matches!(object, ir::ObjectRef::Source | ir::ObjectRef::EventSubject)
            && scope.resolution != super::bindings::Resolution::Spell =>
        {
            let named = super::object_refs::lower_object(lowering, scope, object)?;
            Some(if named.value_type == ValueType::Target {
                named
            } else {
                objects::as_target(scope, named)
            })
        }
        None => None,
    };
    if let Some(target) = target {
        scope.ability();
        scope.goad_action = true;
        scope.keyword_actions.insert("Goad");
        super::continuous::apply_rule(
            scope,
            CapturedRuleKind::Goad,
            target,
            DurationKind::Permanent,
        );
        Ok(())
    } else {
        Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("no operand for this permanent target"),
        ))
    }
}

fn blight(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    let ir::Expr::Constant(constant) = amount else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("blight amount"),
        ));
    };
    let Some(count) = u16::try_from(*constant).ok().filter(|count| *count > 0) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("blight amount"),
        ));
    };
    if scope.optional_resolution || scope.payment.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("blight continuation"),
        ));
    }
    let ir::PlayerSet::One(player) = actor else {
        return Err(lowering.refuse(
            "PlayerSet",
            actor,
            NodeCapability::Engine("blight by several players"),
        ));
    };
    // The one-instruction program has its own continuation.
    let standalone = matches!(
        scope.resolution,
        super::bindings::Resolution::Triggered | super::bindings::Resolution::Spell
    ) && !scope.bindings.announces()
        && matches!(player, ir::PlayerRef::AbilityController);
    if standalone {
        let controller = scope.controller();
        if scope.resolution == super::bindings::Resolution::Triggered
            && scope.extent == super::bindings::Extent::Step
            && scope.final_step
            && scope.emitter.append_blight_after_draw(count, controller)
        {
            scope.keyword_actions.insert("Blight");
            return Ok(());
        }
        if scope.extent == super::bindings::Extent::Whole && scope.emitter.blight_site_empty() {
            let amount = scope.emitter.constant(i64::from(count));
            apply(
                scope,
                ActionKind::PerformBlight,
                vec![controller, amount],
                MAXIMUM_BOUNDED_ITEMS,
            );
            scope.keyword_actions.insert("Blight");
            return Ok(());
        }
    }
    // Rule 701.68a: to blight N is to put N -1/-1 counters on a creature that
    // the player controls. The general choice holds its wait.
    super::operation::lower_operation(lowering, scope, &blight_placement(player, amount))?;
    scope.keyword_actions.insert("Blight");
    Ok(())
}

/// The counters of a blight, on a creature that `player` chooses.
fn blight_placement(player: &ir::PlayerRef, amount: &ir::Expr) -> ir::Operation {
    ir::Operation::PutCounters {
        placements: vec![ir::CounterPlacement {
            recipients: ir::Recipients::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::AllOf(vec![
                    ir::ObjectFilter::CardType(
                        oracle_ir_grammar::model::mtg_types::CardType::Creature,
                    ),
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player.clone())),
                ]),
            }),
            kind: oracle_ir::counter::CounterKind::PowerToughness(-1, -1),
            amount: amount.clone(),
            selection: Some(ir::SelectionChoice {
                player: player.clone(),
                count: ir::Count::Exactly(ir::Expr::Constant(1)),
            }),
        }],
    }
}

/// One creature of a fight, as the target value the action reads. The
/// ability's own source is read as the object, which a source that left the
/// battlefield still names.
fn fighter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    field: &'static str,
    object: &ir::ObjectRef,
) -> Lowered<vizier_rules::Register> {
    lowering
        .field(field, |lowering| {
            objects::lower_object(lowering, scope, object)
        })
        .map(|register| objects::as_target(scope, register))
}

/// The actions occur in order (rule 608.2c). Only a body whose operands may
/// be shared across the invocations is admitted, a printed number of times.
/// The work is that number.
pub(super) fn repeat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    times: &ir::Expr,
    body: &ir::Operation,
) -> Lowered<()> {
    let count = if let ir::Expr::Constant(count) = times {
        usize::try_from(*count)
            .ok()
            .filter(|n| (1..=16).contains(n))
    } else {
        None
    };
    if count.is_none()
        && let Some(lowered) = lowering.field("body", |lowering| {
            super::repeat_pump::lower(lowering, scope, times, body)
        })
    {
        return lowered;
    }
    let gap = if count.is_none() {
        "a repeat of an instruction by a computed number"
    } else {
        "a repeat of this instruction"
    };
    if let Some(count) = count
        && let ir::Operation::Keyword {
            actor,
            action: ir::KeywordAction::Incubate { amount },
        } = body
    {
        return lowering.field("body", |lowering| {
            incubate(lowering, scope, actor, amount, count)
        });
    }
    Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)))
}

/// Rule 701.47a: the player puts +1/+1 counters on an Army they control,
/// after creating a 0/0 black Army token if they control none.
fn amass(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    amount: &ir::Expr,
    creature_type: &oracle_ir_grammar::model::mtg_types::CreatureType,
) -> Lowered<()> {
    // A later instruction's prefix is rebuilt with a printed amount only. A
    // computed amount after another instruction is read by the instruction
    // cursor, after that instruction (rule 608.2c).
    let first = scope.emitter.body_is_empty();
    let player = single_actor(lowering, scope, actor)?;
    // A printed amount is at least one counter.
    let counters = matches!(amount, ir::Expr::Constant(_));
    let amount = lowering.field("amount", |lowering| {
        if let ir::Expr::Constant(value) = amount {
            if *value > 0 {
                Ok(scope.emitter.constant(*value))
            } else {
                Err(lowering.refuse("Expr", amount, NodeCapability::Slot("action amount")))
            }
        } else {
            super::values::nonnegative(lowering, scope, amount)
        }
    })?;
    let subtype = lowering
        .field("creature_type", |lowering| {
            let named = serde_json::to_value(creature_type)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .and_then(|name| vocabulary::registered_creature_type(&name));
            named.ok_or_else(|| {
                lowering.refuse(
                    "CreatureType",
                    creature_type,
                    NodeCapability::Slot("creature type"),
                )
            })
        })?
        .to_owned();
    let kind = scope.emitter.register(ValueType::Subtype);
    scope.emitter.push(Operation::ConstSubtype {
        out: kind,
        value: subtype.clone(),
    });
    // The Army token the action makes when its controller has none
    // is one of the ability's token definitions, which the program
    // does not take as a parameter.
    if let crate::EffectSpec::Amass { token, .. } = crate::compiler_amass::amass(&subtype, 1) {
        scope.tokens.push(token);
    }
    scope.keyword_actions.insert("Amass");
    let read = scope.amass_read;
    // A listed keyword binds its answer inside the program. Keep the
    // following Army selection on that same cursor, after the grant.
    let after_keyword = scope.resolution == super::bindings::Resolution::Spell
        && scope.listed_keywords.is_some()
        && scope.unread_choice.is_none()
        && scope.placed_choices == 1;
    let late = !first && (!counters || after_keyword);
    // The cursor reads the player after the earlier instructions, and the
    // controller of an object that they removed is no longer read there.
    if late && !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) {
        return Err(lowering.refuse(
            "PlayerSet",
            actor,
            NodeCapability::Engine("computed amass by another player after another instruction"),
        ));
    }
    if read.is_some() || late {
        if super::amass_result::emit(scope, read, (player, amount, kind), counters) {
            return Ok(());
        }
        // The other form reads the count before the earlier instructions.
        if late {
            return Err(lowering.refuse(
                "PlayerSet",
                actor,
                NodeCapability::Slot("second chosen set beside a computed amass"),
            ));
        }
    }
    apply(scope, ActionKind::Amass, vec![player, amount, kind], 1);
    scope.object_choice = Some(crate::compiler_amass::resolution_choice());
    Ok(())
}

/// Rule 701.53a. Resolve X once for the instruction, including when
/// the two Incubators share the same definition and counter count.
fn incubate(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    amount: &ir::Expr,
    times: usize,
) -> Lowered<()> {
    let definition = scope.emitter.parameter(ValueType::Definition);
    let player = single_actor(lowering, scope, actor)?;
    let amount = lowering.field("amount", |lowering| {
        super::values::nonnegative(lowering, scope, amount)
    })?;
    scope.tokens.push(crate::compiler_incubate::token());
    for _ in 0..times {
        apply(
            scope,
            ActionKind::Incubate,
            vec![definition, player, amount],
            1,
        );
    }
    scope.keyword_actions.insert("Incubate");
    // The token has an activated transform ability (rule 111.10i).
    scope.keyword_actions.insert("Transform");
    Ok(())
}

/// Adapt checks the current counters (rule 701.46), while monstrosity
/// checks the object's designation (rule 701.37). Only the whole activation
/// may do nothing when its source has already left the battlefield.
fn grow_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
) -> Lowered<()> {
    let (ir::KeywordAction::Monstrosity { subject, amount }
    | ir::KeywordAction::Adapt { subject, amount }) = action
    else {
        unreachable!("source counter dispatch")
    };
    controller_acts(lowering, operation, actor)?;
    if !matches!(subject, None | Some(ir::ObjectRef::Source)) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("action subject"),
        ));
    }
    source_counters(
        lowering,
        scope,
        operation,
        amount,
        matches!(action, ir::KeywordAction::Adapt { .. }),
    )
}
fn source_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    amount: &ir::Expr,
    adapt: bool,
) -> Lowered<()> {
    use super::bindings::{Extent, Resolution};
    let converted = scope.converted_source;
    if scope.resolution != Resolution::Activated {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("action source binding"),
        ));
    }
    let source = scope.source_information_target().ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("the source as an object in this frame"),
        )
    })?;
    if adapt
        && let ir::Expr::Constant(count @ 0..) = amount
        && scope.whole_step
        && scope.final_step
        && converted == Some(source)
        && scope.emitter.convert_then_adapt(source, *count)
    {
        scope.converted_source = None;
        scope.keyword_actions.insert("Adapt");
        return Ok(());
    }
    if scope.extent != Extent::Whole || !lowering.source_creature {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("action source binding"),
        ));
    }
    if adapt {
        let ir::Expr::Constant(count @ 0..) = amount else {
            return Err(lowering.refuse(
                "Expr",
                amount,
                NodeCapability::Engine("computed adapt count"),
            ));
        };
        let program =
            vizier_content_magic::adapt_program::program(*count).expect("nonnegative count");
        if !scope.emitter.emit_sole_program(program) {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("adapt source"),
            ));
        }
        scope.keyword_actions.insert("Adapt");
    } else {
        let amount = lowering.field("amount", |lowering| {
            super::values::nonnegative(lowering, scope, amount)
        })?;
        apply(scope, ActionKind::Monstrosity, vec![source, amount], 1);
        scope.keyword_actions.insert("Monstrosity");
    }
    Ok(())
}

/// The controller draws and discards even if the conniving creature left.
/// Only the original object may get counters for discarded nonlands.
fn connive(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
    amount: Option<&ir::Expr>,
) -> Lowered<()> {
    use super::bindings::Resolution;
    use vizier_rules::QueryKind;
    // Connive is one instruction of the resolution: the instruction cursor
    // draws, asks for the discard and counts before the next one (608.2c).
    if scope.optional_resolution || scope.payment.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("connive that a resolution offers or a payment gates"),
        ));
    }
    let count = if let Some(expr) = amount {
        let ir::Expr::Constant(value) = expr else {
            // The pending discard is rebuilt without replaying any count.
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("computed connive count"),
            ));
        };
        if !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value) {
            return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("connive amount")));
        }
        *value
    } else {
        1
    };
    let ir::PlayerSet::One(ir::PlayerRef::ControllerOf(subject)) = actor else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("connive actor"),
        ));
    };
    let resolving_ability = matches!(
        scope.resolution,
        Resolution::Triggered | Resolution::Activated
    );
    let (creature, player) = if matches!(object, ir::ObjectRef::Source)
        && matches!(subject.as_ref(), ir::ObjectRef::Source)
        && lowering.source_creature
        && resolving_ability
        && let Some(target) = scope.source_information_target()
        && let Some(source) = scope.source_object()
    {
        // Read the current controller or the last known controller (rule
        // 608.2h). The target value holds the original object's identity.
        (
            target,
            players::query_player(
                scope,
                QueryKind::Controller,
                Capability::ControllerQuery,
                source,
            ),
        )
    } else if let ir::ObjectRef::Target { slot, index } = object
        && matches!(subject.as_ref(),ir::ObjectRef::Target {slot: who, index: i} if who.0 == slot.0 && i == index)
        && (resolving_ability || scope.resolution == Resolution::Spell)
        && connive_target(scope, slot.0, *index)
    {
        // The resolution validates each announced target, and the action on an
        // illegal one is skipped whole (rule 608.2b). So is the action on the
        // member of an "up to one target" group that has none.
        let target = objects::lower_object(lowering, scope, object)?;
        (
            target,
            players::query_player(
                scope,
                QueryKind::TargetController,
                Capability::StateQuery,
                target,
            ),
        )
    } else if matches!(object, ir::ObjectRef::EventSubject)
        && matches!(subject.as_ref(), ir::ObjectRef::EventSubject)
        && resolving_ability
        && let Some((creature, observed)) = super::event_subject::acting_permanent(scope, object)
    {
        // The controller as it is, or as it last was (rule 701.50b).
        (
            creature,
            players::query_player(
                scope,
                QueryKind::Controller,
                Capability::ControllerQuery,
                observed,
            ),
        )
    } else if lowering.replaced_actor
        && matches!(object, ir::ObjectRef::EventSubject)
        && matches!(subject.as_ref(), ir::ObjectRef::EventSubject)
    {
        // A replaced connive is of a creature that "you" control.
        (
            objects::lower_object(lowering, scope, object)?,
            scope.controller(),
        )
    } else {
        // The event's creature has no operand here: a target value of one
        // that left would skip the draw and the discard (rule 701.50b).
        let capability = NodeCapability::Engine(if matches!(object, ir::ObjectRef::EventSubject) {
            "connive of a creature that the event named"
        } else if matches!(object, ir::ObjectRef::Target { .. }) {
            // A group of targets has no one register, and a connive in a loop
            // cannot resume after a step that is not a target read.
            "connive of an optional target or of each target of a group"
        } else {
            "connive of a permanent without a last known controller here"
        });
        return Err(lowering.refuse("ObjectRef", object, capability));
    };
    let amount = scope.emitter.constant(count);
    apply(
        scope,
        ActionKind::Connive,
        vec![creature, player, amount],
        MAXIMUM_BOUNDED_ITEMS,
    );
    scope.keyword_actions.insert("Connive");
    Ok(())
}

/// One announced permanent, also as the only member of "up to one target".
fn connive_target(scope: &Scope, slot: u16, index: u16) -> bool {
    scope.bindings.target(slot, index).map_or_else(
        || {
            index == 0
                && scope
                    .bindings
                    .group(slot)
                    .is_some_and(|group| group.permanent && group.maximum == 1)
        },
        |target| target.permanent,
    )
}

/// Learn ends a resolution. Its questions follow those of the earlier
/// instructions.
fn learn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    use super::bindings::{Extent, Resolution};
    // One mode of a modal spell resolves as that spell.
    let spell = scope.resolution == Resolution::Spell || scope.spell_mode;
    let final_step = scope.extent == Extent::Step && scope.final_step && spell;
    if !(scope.extent == Extent::Whole || final_step)
        || !(spell
            || matches!(
                scope.resolution,
                Resolution::Triggered | Resolution::Activated
            ))
        || !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        || scope.optional_resolution
        || scope.payment.is_some()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("Learn decision"),
        ));
    }
    let installed = if final_step {
        scope.emitter.append_learn()
    } else {
        scope.controller();
        let program = vizier_content_magic::learn_program(vizier_rules::ProgramKind::Resolution)
            .expect("shared Learn resolution");
        scope.emitter.emit_sole_program(program)
    };
    if !installed {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("Learn after a decision or a branch of its resolution"),
        ));
    }
    scope.keyword_actions.insert("Learn");
    Ok(())
}

#[cfg(test)]
#[path = "keyword_action_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "computed_repetition_tests.rs"]
mod computed_repetition_tests;

/// The player who performs an action: one player.
pub(super) fn single_actor(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
) -> Lowered<vizier_rules::Register> {
    lowering.field("actor", |lowering| {
        players::lower_single_player(lowering, scope, actor)
    })
}

/// A finite public set bounds this number. Its members can change during
/// the decisions, so retain the value rather than the set (rule 608.2h).
fn public_count(scope: &Scope, expr: &ir::Expr) -> bool {
    let ir::Expr::CountObjects(objects) = expr else {
        return false;
    };
    if let ir::ObjectSet::Matching { objects, .. } = objects.as_ref()
        && let ir::ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::After,
        } = objects.as_ref()
    {
        return super::performed::entered(scope, result.0, false)
            && !scope.outer_moves.contains(&result.0);
    }
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        }
    )
}

fn bounded_repetitions(scope: &Scope, expr: &ir::Expr) -> bool {
    if let ir::Expr::Subtract(left, right) = expr {
        return matches!(left.as_ref(), ir::Expr::Constant(n)
            if (0..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(n))
            && public_count(scope, right);
    }
    public_count(scope, expr)
}

/// Each repetition is a separate decision by the performing player.
/// An announced X comes from this activation or spell, never a constant.
fn counted_decision(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    kind: ActionKind,
    times: Option<&ir::Expr>,
) -> Lowered<()> {
    let player = single_actor(lowering, scope, actor)?;
    let count = match times {
        None => scope.emitter.constant(1),
        Some(expr @ ir::Expr::AnnouncedX) => scope.announced_x().ok_or_else(|| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("an X that this program does not hold"),
            )
        })?,
        Some(ir::Expr::Constant(n)) if (0..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(n) => {
            scope.emitter.constant(*n)
        }
        Some(expr @ ir::Expr::Constant(_)) => {
            return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("action count")));
        }
        Some(expr) if kind == ActionKind::Proliferate && bounded_repetitions(scope, expr) => {
            let value = super::values::nonnegative(lowering, scope, expr)?;
            scope.emitter.capture(vizier_rules::CaptureSpec {
                tag: vizier_rules::PROLIFERATE_TOTAL_CAPTURE,
                kind: vizier_rules::CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: vizier_rules::PROLIFERATE_TOTAL_CAPTURE,
                value,
            });
            value
        }
        Some(expr) => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("computed repetition of a decision"),
            ));
        }
    };
    apply(scope, kind, vec![player, count], MAXIMUM_BOUNDED_ITEMS);
    Ok(())
}

/// Rule 500.7. Each grant is a separate entry on the turn stack.
fn extra_turns(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    times: Option<&ir::Expr>,
) -> Lowered<()> {
    let player = single_actor(lowering, scope, actor)?;
    let count = match times {
        None => 1,
        Some(ir::Expr::Constant(n)) if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(n) => *n,
        Some(times @ ir::Expr::Constant(_)) => {
            return Err(lowering.refuse("Expr", times, NodeCapability::Slot("extra turns")));
        }
        Some(times) => {
            let count = super::values::lower_int(lowering, scope, times)?;
            apply(scope, ActionKind::GrantExtraTurns, vec![player, count], 1);
            return Ok(());
        }
    };
    for _ in 0..count {
        apply(scope, ActionKind::GrantExtraTurn, vec![player], 1);
    }
    Ok(())
}

/// Rule 701.35. The engine records the detaining player from the
/// resolving ability and expires the rule as that player's next turn begins.
fn detain_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    if let Some(target) = super::object_refs::permanent_target(scope, object) {
        detain(scope, target);
        Ok(())
    } else {
        Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("no operand for this permanent target"),
        ))
    }
}
fn flip_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    if !objects::is_source(scope, object) {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("no record of the flip source of this ability"),
        ));
    }
    // An ability with targets has no parameter for its source; it reads the
    // source's own identity, which names no permanent once it left.
    let source = scope.source_information_target().or_else(|| {
        let source = scope.source_object()?;
        Some(super::objects::as_target(scope, source))
    });
    let source = source.ok_or_else(|| {
        lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("no record of the flip source of this ability"),
        )
    })?;
    apply(scope, ActionKind::FlipObject, vec![source], 1);
    Ok(())
}
fn detain(scope: &mut Scope, target: Register) {
    scope.ability();
    scope.keyword_actions.insert("Detain");
    super::continuous::apply_rule(
        scope,
        CapturedRuleKind::Detain,
        target,
        DurationKind::Permanent,
    );
}

fn connive_group(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    let ir::ObjectSet::Targets(slot) = objects else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("connive of each creature of a set that no target group names"),
        ));
    };
    let group = scope
        .bindings
        .group(slot.0)
        .filter(|group| group.permanent)
        .filter(|_| scope.bindings.controlled_creature_x == Some(slot.0))
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Binding("controlled creature target group"),
            )
        })?;
    if scope.resolution != super::bindings::Resolution::Spell
        || scope.extent == super::bindings::Extent::Branch
        || scope.connive_group.is_some()
        || !scope
            .emitter
            .discard_unused_target_projection(group.targets, group.objects)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("connive of a group inside another sequence"),
        ));
    }
    let amount = scope.emitter.constant(1);
    let target = scope.emitter.register(ValueType::Target);
    scope.emitter.open_block();
    let player = players::query_player(
        scope,
        vizier_rules::QueryKind::TargetController,
        Capability::StateQuery,
        target,
    );
    apply(
        scope,
        ActionKind::Connive,
        vec![target, player, amount],
        group.maximum,
    );
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: group.targets,
        item: target,
        maximum: group.maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    scope.keyword_actions.insert("Connive");
    scope.connive_group = Some(slot.0);
    Ok(())
}

/// Rule 702.26. The engine reads the phased-out permanents itself, which no
/// selection of a program sees.
fn phase_in_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    if !matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::CardType(
                oracle_ir_grammar::model::mtg_types::CardType::Creature
            ),
        }
    ) {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("phasing in this set"),
        ));
    }
    apply(scope, ActionKind::PhaseInCreatures, Vec::new(), 1);
    Ok(())
}

/// One keyword action on each of a set of objects.
pub fn lower_keyword_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    objects: &ir::ObjectSet,
    action: &ir::ObjectKeywordAction,
) -> Lowered<()> {
    match action {
        ir::ObjectKeywordAction::PhaseIn => {
            controller_acts(lowering, operation, actor)?;
            phase_in_each(lowering, scope, objects)
        }
        ir::ObjectKeywordAction::PhaseOut { until: None } => {
            controller_acts(lowering, operation, actor)?;
            if matches!(
                objects,
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                        ir::PlayerRef::AbilityController
                    )),
                }
            ) {
                let controller = scope.controller();
                apply(
                    scope,
                    ActionKind::PhaseOutControlledPermanents,
                    vec![controller],
                    MAXIMUM_BOUNDED_ITEMS,
                );
                return Ok(());
            }
            if let ir::ObjectSet::Prepared(prepared) = objects
                && let Some((binding, slot)) = scope.prepared_target_subset
                && binding == prepared.0
                && scope.connive_group == Some(slot)
                && let Some(group) = scope.bindings.group(slot)
                && scope.emitter.connive_group_prefix(group.targets)
            {
                apply(
                    scope,
                    ActionKind::SubsetPhaseOut,
                    vec![group.targets],
                    group.maximum,
                );
                scope.prepared_target_subset = None;
                scope.connive_group = None;
                Ok(())
            } else if matches!(objects, ir::ObjectSet::Prepared(_)) {
                Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Binding("target subset"),
                ))
            } else {
                // Each permanent of the set phases out as one group.
                let lowered = lowering.field("objects", |lowering| {
                    super::zone_groups::lower_objects(lowering, scope, objects)
                })?;
                let super::objects::Objects::Set(set, _) = lowered else {
                    return Err(lowering.refuse(
                        "ObjectSet",
                        objects,
                        NodeCapability::Binding("target subset"),
                    ));
                };
                objects::record_affected(scope, &lowered);
                // Attachments phase out with their hosts, so the work
                // bound is the bound of the board.
                apply(
                    scope,
                    ActionKind::PhaseOutObjects,
                    vec![set],
                    MAXIMUM_BOUNDED_ITEMS,
                );
                Ok(())
            }
        }
        ir::ObjectKeywordAction::Connive => {
            connive_group(lowering, scope, operation, actor, objects)
        }
        ir::ObjectKeywordAction::Cipher => {
            controller_acts(lowering, operation, actor)?;
            if scope.resolution != super::bindings::Resolution::Spell
                || !scope.final_step
                || !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
                || scope.keyword_actions.contains("Cipher")
            {
                return refuse_each(
                    lowering,
                    operation,
                    "cipher other than once as the last step of its spell",
                );
            }
            scope.keyword_actions.insert("Cipher");
            apply(scope, ActionKind::CipherEncode, Vec::new(), 1);
            Ok(())
        }
        ir::ObjectKeywordAction::Suspect
        | ir::ObjectKeywordAction::Unsuspect
        | ir::ObjectKeywordAction::Goad { .. } => {
            controller_acts(lowering, operation, actor)?;
            // A goad that states its end lasts so long; another lasts until
            // the controller's next turn (rule 701.15a).
            let goad = if let ir::ObjectKeywordAction::Goad { until: Some(until) } = action {
                let duration = lowering.field("duration", |lowering| {
                    super::continuous::lower_duration(lowering, until, Some(scope.resolution))
                })?;
                (CapturedRuleKind::LastingGoad, duration)
            } else {
                (CapturedRuleKind::Goad, DurationKind::Permanent)
            };
            if matches!(action, ir::ObjectKeywordAction::Suspect)
                && let ir::ObjectSet::One(ir::ObjectRef::Result {
                    result,
                    index: 0,
                    phase: ir::ObjectPhase::After,
                }) = objects
                && let Some(target) = scope
                    .battlefield_transition_producers
                    .get(&result.0)
                    .copied()
                && let Some(inputs) = scope.emitter.take_last_move_operands(result.0, target)
            {
                scope.battlefield_transition_producers.remove(&result.0);
                scope.keyword_actions.insert("Suspect");
                apply(scope, ActionKind::ReanimateSuspectedObject, inputs, 1);
                return Ok(());
            }
            if !battlefield_permanents(lowering, scope, objects) {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine(
                        "no operand for the battlefield permanents of this instruction",
                    ),
                ));
            }
            let selected = lowering.field("objects", |lowering| {
                objects::lower_objects(lowering, scope, objects)
            })?;
            objects::record_affected(scope, &selected);
            if matches!(action, ir::ObjectKeywordAction::Goad { .. }) {
                scope.ability();
                scope.goad_action = true;
                scope.keyword_actions.insert("Goad");
            } else {
                scope.keyword_actions.insert("Suspect");
            }
            let (item, collection) = match selected {
                objects::Objects::One(target) => (target, None),
                objects::Objects::Set(set, maximum) => {
                    let item = scope.emitter.register(ValueType::Object);
                    scope.emitter.open_block();
                    (objects::as_target(scope, item), Some((set, item, maximum)))
                }
            };
            if matches!(action, ir::ObjectKeywordAction::Goad { .. }) {
                super::continuous::apply_rule(scope, goad.0, item, goad.1);
            } else {
                let kind = if matches!(action, ir::ObjectKeywordAction::Suspect) {
                    ActionKind::SuspectObject
                } else {
                    ActionKind::RemoveSuspectedObject
                };
                apply(scope, kind, vec![item], 1);
            }
            if let Some((collection, item, maximum)) = collection {
                let operations = scope.emitter.close_block();
                scope.emitter.push(Operation::ForEach {
                    collection,
                    item,
                    maximum,
                    authority: IterationAuthority::FiniteCollection,
                    operations,
                });
            }
            Ok(())
        }
        // A status change makes no choice, so each permanent takes it in
        // turn. One that can't transform or be prepared stays as it is
        // (rule 701.27c).
        ir::ObjectKeywordAction::Transform
        | ir::ObjectKeywordAction::Prepare
        | ir::ObjectKeywordAction::Harness
        | ir::ObjectKeywordAction::TurnFaceDown => {
            controller_acts(lowering, operation, actor)?;
            if !battlefield_permanents(lowering, scope, objects) {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine("a status change outside the battlefield"),
                ));
            }
            let kind = if matches!(action, ir::ObjectKeywordAction::Transform) {
                ActionKind::TransformObject
            } else if matches!(action, ir::ObjectKeywordAction::Harness) {
                ActionKind::HarnessObject
            } else if matches!(action, ir::ObjectKeywordAction::Prepare) {
                ActionKind::PrepareObject
            } else {
                ActionKind::TurnFaceDown
            };
            let selected = lowering.field("objects", |lowering| {
                objects::lower_objects(lowering, scope, objects)
            })?;
            match selected {
                objects::Objects::One(target) => {
                    apply(scope, kind, vec![target], 1);
                    Ok(())
                }
                objects::Objects::Set(set, maximum) => {
                    objects::for_each_selected(lowering, scope, set, maximum, |_, scope, target| {
                        apply(scope, kind, vec![target], 1);
                        Ok(())
                    })
                }
            }
        }
        ir::ObjectKeywordAction::Detain | ir::ObjectKeywordAction::Airbend => {
            controller_acts(lowering, operation, actor)?;
            if let ir::ObjectSet::Targets(slot) = objects
                && let Some(group) = scope.bindings.group(slot.0)
                && group.permanent
            {
                let item = scope.emitter.register(ValueType::Target);
                scope.emitter.open_block();
                if matches!(action, ir::ObjectKeywordAction::Airbend) {
                    airbend(scope, item);
                } else {
                    detain(scope, item);
                }
                let operations = scope.emitter.close_block();
                scope.emitter.push(Operation::ForEach {
                    collection: group.targets,
                    item,
                    maximum: group.maximum,
                    authority: IterationAuthority::FiniteCollection,
                    operations,
                });
                Ok(())
            } else if matches!(objects, ir::ObjectSet::Targets(..)) {
                Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine("group of permanent targets for a keyword action"),
                ))
            } else {
                // "Detain each nonland permanent …": the set is read once.
                let change = if matches!(action, ir::ObjectKeywordAction::Airbend) {
                    airbend
                } else {
                    detain
                };
                let selected = lowering.field("objects", |lowering| {
                    objects::lower_objects(lowering, scope, objects)
                })?;
                match selected {
                    objects::Objects::One(target) => {
                        change(scope, target);
                        Ok(())
                    }
                    objects::Objects::Set(set, maximum) => objects::for_each_selected(
                        lowering,
                        scope,
                        set,
                        maximum,
                        |_, scope, target| {
                            change(scope, target);
                            Ok(())
                        },
                    ),
                }
            }
        }
        // One change takes every attacker of the set (rule 509.1h).
        ir::ObjectKeywordAction::BecomeBlocked => {
            controller_acts(lowering, operation, actor)?;
            if !battlefield_permanents(lowering, scope, objects) {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine(
                        "no operand for the battlefield permanents of this instruction",
                    ),
                ));
            }
            let selected = lowering.field("objects", |lowering| {
                objects::lower_objects(lowering, scope, objects)
            })?;
            match selected {
                objects::Objects::One(attacker) => block_attacker(scope, attacker),
                objects::Objects::Set(set, maximum) => block_attackers(scope, set, maximum),
            }
            Ok(())
        }
        // An explore can ask for a choice, and the engine cannot wait in a
        // loop (rule 701.44a).
        ir::ObjectKeywordAction::Explore => Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("decision inside a loop over objects"),
        )),
        // The permanents of the set come off in one event (rule 701.3d).
        ir::ObjectKeywordAction::Unattach => {
            controller_acts(lowering, operation, actor)?;
            let battlefield = if let ir::ObjectSet::Matching { objects, .. } = objects {
                objects
            } else {
                objects
            };
            if !battlefield_permanents(lowering, scope, battlefield) {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine("unattaching outside the battlefield"),
                ));
            }
            let selected = lowering.field("objects", |lowering| {
                objects::lower_objects(lowering, scope, objects)
            })?;
            unattach_selected(scope, &selected);
            Ok(())
        }
        ir::ObjectKeywordAction::PhaseOut { .. } => {
            refuse_each(lowering, operation, "phase out until a stated event")
        }
        ir::ObjectKeywordAction::TapOrUntap => {
            refuse_each(lowering, operation, "tap or untap chosen for each object")
        }
        ir::ObjectKeywordAction::RemoveFromCombat
        | ir::ObjectKeywordAction::RemoveFromCombatUnblocking => {
            refuse_each(lowering, operation, "removal of a set from combat")
        }
        ir::ObjectKeywordAction::Flip => refuse_each(lowering, operation, "flip a flip card"),
        ir::ObjectKeywordAction::Convert => refuse_each(lowering, operation, "convert by effect"),
        ir::ObjectKeywordAction::TurnFaceUp if super::exile_record::names(objects) => {
            turn_exiled_face_up(lowering, scope, operation, objects)
        }
        ir::ObjectKeywordAction::TurnFaceUp => {
            refuse_each(lowering, operation, "turning a set of objects face up")
        }
        ir::ObjectKeywordAction::Ungoad => {
            refuse_each(lowering, operation, "the end of a goad by effect")
        }
        ir::ObjectKeywordAction::Unprepare => {
            refuse_each(lowering, operation, "unprepare by effect")
        }
        ir::ObjectKeywordAction::Intensify
        | ir::ObjectKeywordAction::Saddle
        | ir::ObjectKeywordAction::Paradigm
        | ir::ObjectKeywordAction::UnlockDoor
        | ir::ObjectKeywordAction::LockOrUnlockDoor
        | ir::ObjectKeywordAction::Assimilate
        | ir::ObjectKeywordAction::SetSchemeInMotion
        | ir::ObjectKeywordAction::ActivateManaAbility
        | ir::ObjectKeywordAction::RemoveAllDamage => refuse_each(
            lowering,
            operation,
            "this keyword action on a set of objects",
        ),
    }
}

/// The cards of the exile record turn face up where they are (rule 406.3).
fn turn_exiled_face_up(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    let lowered = lowering.field("objects", |lowering| {
        super::zone_groups::lower_objects(lowering, scope, objects)
    })?;
    let set = match lowered {
        super::objects::Objects::Set(set, _) => Some(set),
        super::objects::Objects::One(object) => super::objects::singleton(scope, object),
    };
    let Some(set) = set else {
        return refuse_each(lowering, operation, "turning this exiled card face up");
    };
    apply(
        scope,
        ActionKind::TurnExiledCardsFaceUp,
        vec![set],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

fn refuse_each(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    gap: &'static str,
) -> Lowered<()> {
    Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)))
}

/// Whether every object that the set names is a permanent, never a card in
/// another zone or an untyped set of players. Each action here does nothing
/// to an object that left (rules 400.7 and 608.2b).
fn battlefield_permanents(lowering: &Lowering, scope: &mut Scope, objects: &ir::ObjectSet) -> bool {
    if matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        }
    ) || objects::source_attachment(objects).is_some()
    {
        return true;
    }
    if let ir::ObjectSet::Targets(slot) = objects
        && (scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| group.permanent)
            || scope
                .bindings
                .sole_target(slot.0)
                .is_some_and(|target| target.permanent))
    {
        return true;
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = objects
        && scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|target| target.permanent)
    {
        return true;
    }
    if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        return scope.source().is_some();
    }
    if let ir::ObjectSet::Prepared(binding) = objects {
        return scope
            .prepared_set
            .is_some_and(|prepared| prepared.binding == binding.0 && prepared.permanents);
    }
    // "That creature" of a combat or damage event.
    if let ir::ObjectSet::One(object @ (ir::ObjectRef::EventSubject | ir::ObjectRef::Damage(..))) =
        objects
        && super::event_subject::names_permanent(scope, object)
    {
        return true;
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = objects
        && super::receipt::entered_battlefield(scope, result.0)
    {
        return true;
    }
    if let ir::ObjectSet::Selected(result) = objects {
        return scope.chosen_results.contains(&result.0)
            || scope
                .joint_choices
                .get(&result.0)
                .is_some_and(|choice| choice.permanents.is_some());
    }
    super::continuous::permanent_set(lowering, scope, objects)
}

/// An action of the source, which the ability's controller performs.
pub(super) fn controller_acts(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    if matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) {
        Ok(())
    } else {
        Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a keyword action that this player cannot perform here"),
        ))
    }
}

/// The numbers of `ActionKind::PlanarAction`.
const PLANESWALK: i64 = 1;
const CHAOS: i64 = 2;
const ROLL: i64 = 3;
const REVEAL_TOP: i64 = 4;
const TOP_TO_BOTTOM: i64 = 5;

fn planar_action(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    action: i64,
) -> Lowered<()> {
    let player = single_actor(lowering, scope, actor)?;
    let action = scope.emitter.constant(action);
    apply(scope, ActionKind::PlanarAction, vec![player, action], 1);
    Ok(())
}

fn set_day_night(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    night: bool,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    let out = scope.emitter.register(vizier_rules::ValueType::Bool);
    scope
        .emitter
        .push(vizier_rules::Operation::ConstBool { out, value: night });
    apply(scope, ActionKind::MakeDayOrNight, vec![out], 1);
    Ok(())
}

/// The Spirit's characteristics and number of counters use the same N.
fn endure(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
    n: i64,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    let amount = u16::try_from(n).map_err(|_| {
        lowering.refuse(
            "KeywordAction",
            action,
            NodeCapability::Slot("endure amount"),
        )
    })?;
    let program = vizier_content_magic::endure_program::program(
        amount,
        vizier_rules::ProgramKind::Resolution,
    )
    .ok_or_else(|| {
        lowering.refuse(
            "KeywordAction",
            action,
            NodeCapability::Slot("endure amount"),
        )
    })?;
    let Some(source) = scope.source_object() else {
        return Err(lowering.refuse(
            "KeywordAction",
            action,
            NodeCapability::Binding("enduring permanent"),
        ));
    };
    let definition = scope.emitter.parameter(ValueType::Definition);
    if !scope.emitter.emit_sole_program(program) {
        append_endure(scope, source, definition, amount);
    }
    scope
        .tokens
        .push(crate::compiler_endure::spirit_token(amount));
    scope.keyword_actions.insert("Endure");
    Ok(())
}

/// Endure among other instructions of its ability (701.63a): the same reads,
/// choice and proposals as the sole program, with registers of this program.
fn append_endure(scope: &mut Scope, source: Register, definition: Register, amount: u16) {
    use vizier_rules::{QueryKind, RegionKind};
    if amount == 0 {
        return;
    }
    let controller = players::query_player(
        scope,
        QueryKind::Controller,
        Capability::ControllerQuery,
        source,
    );
    for capability in [
        Capability::CandidateSelection,
        Capability::RegionQuery,
        Capability::StateQuery,
        Capability::PlayerDecision,
        Capability::CounterChangeProposal,
        Capability::CreateTokenProposal,
    ] {
        scope.emitter.require(capability);
    }
    let battlefield = scope.emitter.register(ValueType::Region);
    scope.emitter.push(Operation::ResolveRegion {
        out: battlefield,
        kind: RegionKind::Battlefield,
        owner: None,
    });
    let available = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::Query {
        out: available,
        kind: QueryKind::ObjectInRegion,
        inputs: vec![source, battlefield],
    });
    let subject = objects::as_target(scope, source);
    let first = scope.emitter.register(ValueType::Int);
    for value_type in [
        ValueType::Int,
        ValueType::Int,
        ValueType::DecisionOptionSet,
        ValueType::Bool,
    ] {
        scope.emitter.register(value_type);
    }
    let slot = scope.emitter.continuation();
    let mut operations: Vec<Operation> = vizier_content_text::counter_or_token::operations(
        vizier_content_text::counter_or_token::Bindings {
            subject,
            controller,
            token: definition,
            available,
        },
        first.index,
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        amount,
    );
    for operation in &mut operations {
        if let Operation::If {
            then_operations, ..
        } = operation
        {
            for inner in then_operations {
                if let Operation::Choose {
                    continuation_slot, ..
                } = inner
                {
                    *continuation_slot = slot;
                }
            }
        }
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
}

/// Rule 701.70a. Create the Soldier only for a discarded nonland.
fn recruit(lowering: &mut Lowering, scope: &mut Scope, actor: &ir::PlayerSet) -> Lowered<()> {
    let definition = scope.emitter.parameter(ValueType::Definition);
    let player = single_actor(lowering, scope, actor)?;
    scope.tokens.push(crate::compiler_token::creature_token(
        "Human Soldier Token",
        vec![crate::ManaColor::White],
        &["Human", "Soldier"],
        1,
        1,
    ));
    apply(scope, ActionKind::Recruit, vec![definition, player], 1);
    scope.keyword_actions.insert("Recruit");
    Ok(())
}

fn airbend(scope: &mut Scope, target: Register) {
    scope.emitter.require(Capability::ZoneMoveProposal);
    apply(scope, ActionKind::Airbend, vec![target], 1);
    scope.keyword_actions.insert("Airbend");
}

/// Each repetition asks for its own choices. A subsequent draw waits for
/// all of the decisions, including those for cards in exile.
pub(super) fn time_travel(
    program: &ir::Program,
    kind: vizier_rules::ProgramKind,
) -> Option<super::NodeBody> {
    use ir::{Instruction::Effect, Operation, PlayerRef::AbilityController, PlayerSet::One};
    let (
        Effect {
            operation:
                Operation::Keyword {
                    actor: One(AbilityController),
                    action: ir::KeywordAction::TimeTravel { times },
                },
            ..
        },
        rest,
    ) = program.instructions.split_first()?
    else {
        return None;
    };
    let times = match times {
        None => 1,
        Some(ir::Expr::Constant(n)) => u16::try_from(*n)
            .ok()
            .filter(|n| (1..=u16::MAX / 4).contains(n))?,
        Some(_) => return None,
    };
    let mut code = vizier_content_magic::time_travel::program(times, kind);
    if !rest.is_empty() {
        let [
            Effect {
                operation:
                    Operation::Draw {
                        players: One(AbilityController),
                        amount: ir::Expr::Constant(n @ 1..),
                    },
                ..
            },
        ] = rest
        else {
            return None;
        };
        u16::try_from(*n).ok()?;
        code = crate::compiler::spell_cantrip::append_draw(code, &[], *n)?;
    }
    let mut body = super::NodeBody::from_program(code);
    body.keyword_actions.insert("Time travel");
    Some(body)
}

fn airbend_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    if let ir::ObjectRef::Target { slot, index: 0 } = object {
        if scope.bindings.group(slot.0).is_some_and(|g| g.maximum == 1) {
            return lower_keyword_each(
                lowering,
                scope,
                operation,
                actor,
                &ir::ObjectSet::Targets(ir::TargetSlot(slot.0)),
                &ir::ObjectKeywordAction::Airbend,
            );
        }
        if let Some(target) = scope.bindings.target(slot.0, 0)
            && target.register.value_type == ValueType::Target
        {
            airbend(scope, target.register);
            return Ok(());
        }
    }
    Err(lowering.refuse(
        "ObjectRef",
        object,
        NodeCapability::Binding("airbend target"),
    ))
}

#[cfg(test)]
#[path = "keyword_each_tests.rs"]
mod each_tests;

fn remove_from_combat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    let source = match scope.unblocked_attacker {
        // The spell's combat observer supplies the attacker, and the spell
        // itself never attacks.
        Some(attacker) if matches!(object, ir::ObjectRef::EventSubject) => attacker,
        Some(_) if matches!(object, ir::ObjectRef::Source) => {
            return Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Binding("combat source"),
            ));
        }
        Some(_) | None => super::object_refs::known(lowering, scope, object)?,
    };
    let objects = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: objects,
        input: source,
    });
    let change = scope.emitter.register(ValueType::CombatMembership);
    scope.emitter.push(Operation::ConstCombatMembership {
        out: change,
        value: vizier_rules::CombatMembershipKind::Remove,
    });
    let kind = ActionKind::ChangeCombatMembership;
    scope.emitter.require(Capability::CoreAction(kind));
    scope.emitter.push(Operation::ApplyAction {
        kind,
        inputs: vec![change, objects],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(())
}

fn become_blocked(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    let attacker = super::object_refs::known(lowering, scope, object)?;
    block_attacker(scope, attacker);
    Ok(())
}

fn block_attacker(scope: &mut Scope, attacker: Register) {
    let objects = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: objects,
        input: attacker,
    });
    block_attackers(scope, objects, 1);
}

fn block_attackers(scope: &mut Scope, attackers: Register, maximum: u16) {
    let change = scope.emitter.register(ValueType::CombatMembership);
    scope.emitter.push(Operation::ConstCombatMembership {
        out: change,
        value: vizier_rules::CombatMembershipKind::BecomeBlocked,
    });
    apply(
        scope,
        ActionKind::ChangeCombatMembership,
        vec![change, attackers],
        maximum,
    );
}

fn saddle(lowering: &mut Lowering, scope: &mut Scope, object: &ir::ObjectRef) -> Lowered<()> {
    let permanent = lowering.field("object", |lowering| {
        objects::lower_object(lowering, scope, object)
    })?;
    let target = if permanent.value_type == ValueType::Target {
        permanent
    } else {
        objects::as_target(scope, permanent)
    };
    apply(scope, ActionKind::BecomeSaddled, vec![target], 1);
    Ok(())
}

fn gain_energy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    if matches!(amount, ir::Expr::Constant(n) if *n <= 0 || u32::try_from(*n).is_err()) {
        return Err(lowering.refuse("Expr", amount, NodeCapability::Slot("energy amount")));
    }
    let player = single_actor(lowering, scope, actor)?;
    let recipient = objects::as_target(scope, player);
    let kind = scope
        .emitter
        .constant(vizier_rules::CounterKind::Energy.runtime_tag());
    let amount = lowering.field("amount", |lowering| {
        super::values::nonnegative(lowering, scope, amount)
    })?;
    super::operation::propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[recipient, kind, amount],
    );
    Ok(())
}

fn become_monarch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    let player = single_actor(lowering, scope, actor)?;
    apply(scope, ActionKind::BecomeMonarch, vec![player], 1);
    Ok(())
}

/// Rules 724.1 and 724.2. The engine drops the abilities that triggered before the
/// process, also those that an earlier instruction of this resolution caused.
/// The process exiles the resolving spell. A whole program says so to the
/// exit of the spell; a branch moves the spell itself, so that another branch
/// leaves it to its normal exit.
fn end_the_turn(scope: &mut Scope, kind: ActionKind) {
    if scope.resolution == super::bindings::Resolution::Spell
        && scope.extent == super::bindings::Extent::Branch
    {
        let exile = scope
            .emitter
            .constant(vizier_rules::SpellExitZone::Exile.tag());
        scope.emitter.require(Capability::ZoneMoveProposal);
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::MoveResolvingSpell));
        apply(scope, ActionKind::MoveResolvingSpell, vec![exile], 1);
    }
    apply(scope, kind, Vec::new(), 1);
}

fn lose_game(lowering: &mut Lowering, scope: &mut Scope, actor: &ir::PlayerSet) -> Lowered<()> {
    // Any resolving instruction can make a player lose (rule 104.3e).
    let player = lowering.field("actor", |lowering| {
        players::lower_single_player(lowering, scope, actor)
    })?;
    apply(scope, ActionKind::LoseGame, vec![player], 1);
    Ok(())
}

/// Read the independently printed energy counter amount.
pub(super) fn energy_cast_fact(
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
) -> Option<super::bindings::EnergyCastFact> {
    if let (
        ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        ir::KeywordAction::GainEnergy {
            amount: ir::Expr::Constant(amount),
        },
    ) = (actor, action)
    {
        return u32::try_from(*amount)
            .ok()
            .filter(|n| *n > 0)
            .map(super::bindings::EnergyCastFact::Gain);
    }
    None
}

fn collect_evidence_receipt(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
) -> Lowered<()> {
    let result = scope.result.filter(|id| *id != u32::MAX).ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("evidence receipt"),
        )
    })?;
    lower_optional_keyword(lowering, scope, operation, actor, action)
        .expect("collect evidence is handled")?;
    scope.evidence_receipt = Some(result);
    Ok(())
}

fn explore(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    // A permanent that has left still explores (rule 701.44c), and the
    // action reads a target value, which only a permanent on the
    // battlefield gives.
    let observed = (!objects::is_source(scope, object))
        .then(|| super::event_subject::acting_permanent(scope, object))
        .flatten();
    let explorer = lowering.field("object", |lowering| {
        if let Some((explorer, _)) = observed {
            Ok(explorer)
        } else if matches!(object, ir::ObjectRef::Source)
            && let Some(source) = scope.source_information_target()
        {
            Ok(source)
        } else {
            objects::lower_object(lowering, scope, object)
        }
    });
    let player = single_actor(lowering, scope, actor);
    let (explorer, player) = (explorer?, player?);
    apply(scope, ActionKind::Explore, vec![explorer, player], 1);
    scope.keyword_actions.insert("Explore");
    Ok(())
}

fn investigate(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    times: Option<&ir::Expr>,
) -> Lowered<()> {
    let printed = match times {
        None => Some(1),
        Some(ir::Expr::Constant(n)) if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(n) => {
            Some(*n)
        }
        Some(expr @ ir::Expr::Constant(_)) => {
            return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("action count")));
        }
        Some(_) => None,
    };
    // A computed number is read once, before the first investigation.
    let computed = match times.filter(|_| printed.is_none()) {
        Some(expr) => Some(lowering.field("amount", |lowering| {
            super::values::nonnegative(lowering, scope, expr)
        })?),
        None => None,
    };
    let definition = scope.emitter.parameter(vizier_rules::ValueType::Definition);
    let player = single_actor(lowering, scope, actor)?;
    scope.tokens.push(crate::compiler_investigate::clue());
    // Each investigation creates one Clue. Keeping separate proposals
    // preserves the number of creation events for replacements and triggers.
    if let Some(computed) = computed {
        apply(
            scope,
            ActionKind::CreateTokensSeparately,
            vec![definition, player, computed],
            MAXIMUM_BOUNDED_ITEMS,
        );
    } else {
        let count = scope.emitter.constant(1);
        scope.emitter.require(Capability::CreateTokenProposal);
        for _ in 0..printed.unwrap_or(1) {
            scope.emitter.push(Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, player, count],
            });
        }
    }
    scope.keyword_actions.insert("Investigate");
    Ok(())
}

fn convert_after_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
) -> Lowered<()> {
    if scope.final_step
        && matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        && matches!(
            action,
            ir::KeywordAction::Convert {
                object: ir::ObjectRef::Source
            }
        )
        && let Some((_, _, complete)) = scope.counter_mana_conversion.as_mut()
        && !*complete
    {
        *complete = true;
        scope.keyword_actions.insert("Convert");
        Ok(())
    } else {
        Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("counter mana conversion"),
        ))
    }
}

fn fight(
    lowering: &mut Lowering,
    scope: &mut Scope,
    first: &ir::ObjectRef,
    second: &ir::ObjectRef,
) -> Lowered<()> {
    // An optional second creature is a group of zero or one.
    // Recheck it in its own slot even when the first is targeted.
    if let ir::ObjectRef::Target { slot, index: 0 } = second
        && let Some(group) = scope.bindings.group(slot.0)
        && group.maximum == 1
    {
        if !group.permanent {
            return Err(lowering.refuse(
                "ObjectRef",
                second,
                NodeCapability::Engine("a fight with a target that is no permanent"),
            ));
        }
        let first = fighter(lowering, scope, "first", first)?;
        let item = scope.emitter.register(ValueType::Target);
        scope.emitter.open_block();
        apply(scope, ActionKind::Fight, vec![first, item], 2);
        let operations = scope.emitter.close_block();
        scope.emitter.push(Operation::ForEach {
            collection: group.targets,
            item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations,
        });
        scope.keyword_actions.insert("Fight");
        return Ok(());
    }
    let first = fighter(lowering, scope, "first", first);
    let second = fighter(lowering, scope, "second", second);
    let (first, second) = (first?, second?);
    apply(scope, ActionKind::Fight, vec![first, second], 2);
    scope.keyword_actions.insert("Fight");
    Ok(())
}
