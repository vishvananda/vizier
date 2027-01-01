//! Leaf operations shared by draining and resumable evaluation.

use super::{
    CoreActionEffect, EvaluationError, EvaluationState, ObjectReference, Operation, PredicateInput,
    ProgramEffect, RegisterFile, Ruleset, RuntimeQueries, RuntimeValue, TargetRef, ability_value,
    action, constant, evaluate_capture, evaluate_integer_operation, evaluate_native,
    evaluate_proposal, evaluate_query, evaluate_resolve_region, evaluate_result_proposal,
    evaluate_select, evaluate_select_matching, has_invalid_register, int_value, is_runtime_query,
    object_set_value, object_value, payment, player_value, require, subtype_value,
    target_reference,
};
use crate::payloads::{SpellChangeRequested as Requested, SpellChangeSubject as Subject};
use vizier_rules::{GrantCost, NextSpell, PlayPermissionCards, Register, SpellChange, ValueType};

pub(super) fn evaluate_operation(
    queries: &dyn RuntimeQueries,
    ruleset: &Ruleset,
    operation: &Operation,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
    effects: &mut Vec<ProgramEffect>,
) -> Result<bool, EvaluationError> {
    match operation {
        operation @ (Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }) => {
            constant::evaluate(operation, registers, &mut state.invalid_registers)?;
        }
        operation @ Operation::Capture { .. } => {
            evaluate_capture(operation, registers, state)?;
        }
        Operation::ValidateTarget {
            target,
            target_spec,
        } => {
            state.validated_targets.insert(target.index);
            let value = target_reference(registers, target.index)?;
            if !queries.target_is_legal(*target_spec, &value) {
                state.invalid_registers.insert(target.index);
            }
        }
        Operation::ProposeEvent { kind, inputs } => {
            let absent_source = *kind == vizier_rules::ProposalKind::Damage
                && state
                    .invalid_captures
                    .contains(&vizier_rules::DAMAGE_SOURCE_CAPTURE);
            // A token still enters when only the creature that it would
            // block has left (rule 509.4a).
            let inputs = if unblocked_entry(*kind, inputs, state) {
                &inputs[..4]
            } else {
                inputs.as_slice()
            };
            if !absent_source && !has_invalid_register(inputs, &state.invalid_registers) {
                evaluate_proposal(queries, *kind, inputs, registers, effects)?;
            }
        }
        Operation::ProposeEventWithResult { out, kind, inputs } => {
            evaluate_result_proposal(*out, *kind, inputs, registers, state, effects)?;
        }
        Operation::NativeCall {
            operation_id,
            inputs,
            output: None,
            item_bound,
        } => {
            if !has_invalid_register(inputs, &state.invalid_registers) {
                evaluate_native(
                    *operation_id,
                    inputs,
                    *item_bound,
                    ruleset,
                    registers,
                    effects,
                )?;
            }
        }
        Operation::ApplyAction {
            kind,
            inputs,
            item_bound,
            ..
        } => {
            let lost = action::lost_rider_target(*kind, inputs, registers, state)?;
            if undefined_host(*kind, inputs, state) {
                // The cards still enter (rules 301.5e and 303.4i).
                action::relocation::attached_entry(inputs, registers, *item_bound, effects, true)?;
            } else if lost || !has_invalid_register(inputs, &state.invalid_registers) {
                action::continuous_capture::dispatch(
                    queries,
                    *kind,
                    inputs,
                    registers,
                    state,
                    *item_bound,
                    effects,
                )?;
                if lost && let Some(ProgramEffect::CreateDamageEffect(request)) = effects.last_mut()
                {
                    request.rider_target = None;
                }
                if *kind == vizier_rules::ActionKind::ReorderRegionTop {
                    count_scry(queries, effects)?;
                }
                if *kind == vizier_rules::ActionKind::Proliferate {
                    count_proliferation(queries, effects);
                }
            } else if *kind == vizier_rules::ActionKind::BindLibrarySelection {
                // A skipped search finds no objects (rule 609.3).
                state.captures.insert(
                    vizier_rules::SELECTED_OBJECTS_CAPTURE,
                    RuntimeValue::ObjectSet(Vec::new()),
                );
            } else if *kind == vizier_rules::ActionKind::PlayersObjectSelection {
                // A player who is no legal target chooses nothing (rule
                // 608.2b). The later instructions read empty choices.
                for tag in [
                    vizier_rules::SELECTED_OBJECTS_CAPTURE,
                    vizier_rules::UNSELECTED_OBJECTS_CAPTURE,
                ] {
                    state
                        .captures
                        .insert(tag, RuntimeValue::ObjectSet(Vec::new()));
                }
            }
        }
        Operation::Return => return Ok(true),
        Operation::Fail { code } => return Err(EvaluationError::ExplicitFailure(*code)),
        Operation::LoadCapture { out, capture_tag } => {
            let value = state
                .captures
                .get(capture_tag)
                .cloned()
                .or_else(|| no_discard(*capture_tag, out.value_type))
                .ok_or(EvaluationError::MissingRegister(out.index))?;
            if out.value_type != value.value_type() {
                return Err(EvaluationError::RegisterType {
                    register: out.index,
                    expected: out.value_type,
                    actual: value.value_type(),
                });
            }
            registers.insert(out.index, value);
            if state.invalid_captures.contains(capture_tag) {
                state.invalid_registers.insert(out.index);
            }
        }
        Operation::Query { out, kind, inputs } if is_runtime_query(*kind) => {
            evaluate_query(queries, *out, *kind, inputs, registers, state)?;
        }
        Operation::Query { .. } => {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        }
        operation @ Operation::ResolveRegion { .. } => {
            evaluate_resolve_region(queries, operation, registers, state)?;
        }
        operation @ Operation::Select { .. } => {
            evaluate_select(queries, operation, registers, state)?;
        }
        operation @ Operation::SelectEntering { .. } => {
            evaluate_entering_selection(queries, operation, registers, state)?;
        }
        operation @ Operation::SelectMatching { .. } => {
            evaluate_select_matching(queries, operation, registers, state)?;
        }
        Operation::CountMoves {
            out,
            moves,
            predicate,
            inputs,
        } => {
            if has_invalid_register(inputs, &state.invalid_registers) {
                state.invalid_registers.insert(out.index);
            } else {
                let values = inputs
                    .iter()
                    .map(|register| predicate_input(registers, *register))
                    .collect::<Result<Vec<_>, _>>()?;
                let count = queries
                    .moves_this_turn(
                        *moves,
                        predicate.as_ref(),
                        &values,
                        &queries.source_text_substitutions(),
                    )
                    .ok_or(EvaluationError::MissingPredicateQuery)?;
                registers.insert(out.index, RuntimeValue::Int(count));
            }
        }
        Operation::AggregateObjects {
            out,
            objects,
            measure,
            reduction,
            maximum,
        } => {
            if state.invalid_registers.contains(&objects.index) {
                state.invalid_registers.insert(out.index);
            } else {
                let items = super::object_set_value(registers, objects.index)?;
                let result =
                    super::predicate::aggregate(queries, items, *measure, *reduction, *maximum)?;
                registers.insert(out.index, result);
            }
        }
        Operation::CalculateCost { .. } => {
            return Err(EvaluationError::UnsupportedOperation("CalculateCost"));
        }
        operation @ Operation::ChooseOutsideCard { .. } => {
            evaluate_outside_choice(queries, operation, registers, state, effects)?;
        }
        Operation::PayCost { out, cost, payer } => {
            payment::evaluate(queries, *out, cost, *payer, registers, state, effects)?;
        }
        Operation::Choose { .. } => {
            evaluate_choice(operation, registers, effects, state)?;
        }
        Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. } => {
            evaluate_integer_operation(operation, registers, state)?;
        }
        Operation::AsTarget { out, input } if state.invalid_registers.contains(&input.index) => {
            state.invalid_registers.insert(out.index);
        }
        Operation::AsTarget { out, input } => {
            let target = match require(registers, input.index, input.value_type)? {
                RuntimeValue::Player(player) => TargetRef::Player(*player),
                RuntimeValue::Object(ObjectReference::Live(object)) => TargetRef::Object(*object),
                RuntimeValue::Object(object @ ObjectReference::LastKnown(_)) => {
                    if let Some(target) = queries.departed_target(object) {
                        target
                    } else {
                        state.invalid_registers.insert(out.index);
                        return Ok(false);
                    }
                }
                value => {
                    return Err(EvaluationError::RegisterType {
                        register: input.index,
                        expected: input.value_type,
                        actual: value.value_type(),
                    });
                }
            };
            // A fresh target supersedes a missing item from a previous iteration.
            state.invalid_registers.remove(&out.index);
            registers.insert(out.index, RuntimeValue::Target(target));
        }
        Operation::ReplaceDamage { .. } => {
            return Err(EvaluationError::UnsupportedOperation("ReplaceDamage"));
        }
        Operation::NativeCall {
            operation_id,
            output: Some(_),
            ..
        } => return Err(EvaluationError::UnsupportedNative(*operation_id)),
        Operation::If { .. }
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::ProposeZoneMoveThen { .. } => {
            unreachable!("control flow belongs to the sequence cursor");
        }
        Operation::EmitContribution { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitContribution"));
        }
        Operation::EmitSpellCostAdjustment { .. } => {
            return Err(EvaluationError::UnsupportedOperation(
                "EmitSpellCostAdjustment",
            ));
        }
        Operation::EmitGraveyardExile { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitGraveyardExile"));
        }
        Operation::EmitDamageRule { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitDamageRule"));
        }
        Operation::EmitProhibition { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitProhibition"));
        }
        Operation::ChangeSpell {
            inputs,
            next,
            changes,
        } => {
            if !has_invalid_register(inputs, &state.invalid_registers) {
                effects.extend(change_spell(registers, inputs, next.as_ref(), changes)?);
            }
        }
        Operation::EmitPlayPermission {
            permission,
            predicate,
            inputs,
        } => match permission.cards {
            PlayPermissionCards::Granted => {
                if !has_invalid_register(inputs, &state.invalid_registers) {
                    effects.push(grant_play(
                        registers,
                        *permission,
                        predicate.as_ref(),
                        inputs,
                    )?);
                }
            }
            PlayPermissionCards::OwnCard
            | PlayPermissionCards::ZoneCards
            | PlayPermissionCards::ExiledWith(_)
            | PlayPermissionCards::Marked(_) => {
                return Err(EvaluationError::UnsupportedOperation("EmitPlayPermission"));
            }
        },
        Operation::EmitProtection { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitProtection"));
        }
        Operation::EmitRestriction { .. } => {
            return Err(EvaluationError::UnsupportedOperation("EmitRestriction"));
        }
    }
    Ok(false)
}

fn evaluate_choice(
    operation: &Operation,
    registers: &mut RegisterFile,
    effects: &mut Vec<ProgramEffect>,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    let Operation::Choose {
        out,
        player,
        options,
        kind,
        maximum,
        ..
    } = operation
    else {
        unreachable!("scalar choice operation")
    };
    if has_invalid_register(&[*player, *options], &state.invalid_registers) {
        state.invalid_registers.insert(out.index);
    } else {
        let (domain, counter_source) = match require(
            registers,
            options.index,
            vizier_rules::ValueType::DecisionOptionSet,
        )? {
            RuntimeValue::DecisionOptions(domain) => (*domain, None),
            RuntimeValue::CounterKindOptions(Some(source)) => {
                (vizier_rules::ScalarChoiceKind::CounterKind, Some(*source))
            }
            RuntimeValue::CounterKindOptions(None)
                if *kind == vizier_rules::DecisionKind::CounterKind =>
            {
                state.invalid_registers.insert(out.index);
                return Ok(());
            }
            _ => return Err(EvaluationError::UnsupportedOperation("Choose")),
        };
        let domain = domain.drawn_as(*kind);
        if domain.decision_kind() != *kind || *maximum != 1 || out.value_type != domain.value_type()
        {
            return Err(EvaluationError::UnsupportedOperation("Choose"));
        }
        // No instruction of the list can be carried out, so nothing is asked
        // and no branch has this number (rule 608.2d).
        if domain == vizier_rules::ScalarChoiceKind::BranchSubset(0) {
            registers.insert(out.index, RuntimeValue::Int(-1));
            return Ok(());
        }
        // No player matches the choice, so nothing is asked (rule 609.3).
        if domain == vizier_rules::ScalarChoiceKind::PlayerSubset(0) {
            state.invalid_registers.insert(out.index);
            return Ok(());
        }
        let player = super::player_value(registers, player.index)?;
        registers.insert(out.index, RuntimeValue::PendingChoice(domain));
        effects.push(ProgramEffect::ValueChoice {
            player,
            domain,
            result: out.index,
            counter_source,
        });
    }
    Ok(())
}

/// The candidates are fixed as the instruction is followed. The engine asks
/// the chooser, and nothing is asked when there is no card (rule 609.3).
fn evaluate_entering_selection(
    queries: &dyn RuntimeQueries,
    operation: &Operation,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    let Operation::SelectEntering {
        out,
        objects,
        predicate,
        inputs,
        maximum,
        owners_control,
    } = operation
    else {
        unreachable!("entering selection dispatcher only accepts SelectEntering")
    };
    if state.invalid_registers.contains(&objects.index)
        || has_invalid_register(inputs, &state.invalid_registers)
    {
        state.invalid_registers.insert(out.index);
        return Ok(());
    }
    let members = object_set_value(registers, objects.index)?;
    if members.len() > usize::from(*maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: members.len(),
            maximum: *maximum,
        });
    }
    let values = inputs
        .iter()
        .map(|register| predicate_input(registers, *register))
        .collect::<Result<Vec<_>, _>>()?;
    let selected = queries
        .entering_matches(
            members,
            *owners_control,
            predicate,
            &values,
            &queries.source_text_substitutions(),
        )
        .ok_or(EvaluationError::MissingPredicateQuery)?;
    registers.insert(out.index, RuntimeValue::ObjectSet(selected));
    Ok(())
}

fn evaluate_outside_choice(
    queries: &dyn RuntimeQueries,
    operation: &Operation,
    registers: &RegisterFile,
    state: &EvaluationState,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let Operation::ChooseOutsideCard {
        player,
        predicate,
        inputs,
        also,
        top_of_library,
        reveal,
        continuation_slot: _,
    } = operation
    else {
        unreachable!("outside card dispatcher only accepts ChooseOutsideCard")
    };
    if has_invalid_register(&[*player], &state.invalid_registers)
        || has_invalid_register(inputs, &state.invalid_registers)
    {
        return Ok(());
    }
    let player = player_value(registers, player.index)?;
    let values = inputs
        .iter()
        .map(|register| predicate_input(registers, *register))
        .collect::<Result<Vec<_>, _>>()?;
    let exiled = match also {
        Some(set) if !state.invalid_registers.contains(&set.index) => {
            object_set_value(registers, set.index)?
        }
        Some(_) | None => &[],
    };
    let candidates = queries
        .outside_game_choices(
            player,
            predicate,
            &values,
            &queries.source_text_substitutions(),
            exiled,
        )
        .ok_or(EvaluationError::MissingPredicateQuery)?;
    if candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: candidates.len(),
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        });
    }
    effects.push(ProgramEffect::CoreAction(
        super::CoreActionEffect::ChooseOutsideCard(crate::state::OutsideCardInstruction {
            player,
            candidates,
            reveal: *reveal,
            top_of_library: *top_of_library,
        }),
    ));
    Ok(())
}

/// The value of one input of a counted move's predicate, by its declared type.
fn predicate_input(
    registers: &RegisterFile,
    register: vizier_rules::Register,
) -> Result<PredicateInput<'_>, EvaluationError> {
    if register.value_type == ValueType::Object {
        return object_value(registers, register.index).map(PredicateInput::Object);
    }
    if register.value_type == ValueType::Player {
        return player_value(registers, register.index).map(PredicateInput::Player);
    }
    let value = require(registers, register.index, ValueType::Subtype)?;
    if let RuntimeValue::Subtype(name) = value {
        return Ok(PredicateInput::SubtypeName(name));
    }
    if let RuntimeValue::CreatureTypes(ids) = value {
        return Ok(PredicateInput::Subtypes(ids));
    }
    if let RuntimeValue::CreatureType(id) = value {
        return Ok(PredicateInput::Subtype(*id));
    }
    Err(EvaluationError::MissingPredicateQuery)
}

/// The grant of a play permission. The operands are the predicate's words,
/// then the cards, the player and the duration, and the ability of the effect
/// of each use. A cost change of the grant stands before that ability.
fn grant_play(
    registers: &RegisterFile,
    permission: vizier_rules::PlayPermission,
    predicate: Option<&vizier_rules::ObjectPredicate>,
    inputs: &[Register],
) -> Result<ProgramEffect, EvaluationError> {
    let (mut inputs, mut on_use) = (inputs, None);
    if let [rest @ .., ability] = inputs
        && ability.value_type == ValueType::Ability
    {
        (inputs, on_use) = (rest, Some(ability_value(registers, ability.index)?));
    }
    let mut cost = None;
    if let [rest @ .., code] = inputs
        && code.value_type == ValueType::Int
    {
        let stated = GrantCost::from_code(int_value(registers, code.index)?)
            .ok_or(EvaluationError::UnsupportedOperation("EmitPlayPermission"))?;
        (inputs, cost) = (rest, Some(stated));
    }
    let [words @ .., cards, player, duration] = inputs else {
        return Err(EvaluationError::UnsupportedOperation("EmitPlayPermission"));
    };
    Ok(ProgramEffect::GrantPlay(Box::new(
        crate::payloads::PlayGrantRequested {
            cards: object_set_value(registers, cards.index)?.to_vec(),
            player: player_value(registers, player.index)?,
            duration: crate::payloads::play_grant_duration_value(require(
                registers,
                duration.index,
                vizier_rules::ValueType::Duration,
            )?)?,
            used: on_use,
            cost,
            zone: permission.zone,
            actions: permission.actions,
            terms: permission.terms,
            // A gated permission asks its predicate as it is read, not of
            // the cards as it is granted.
            predicate: predicate.filter(|_| !permission.window.is_gated()).cloned(),
            uses: match permission.frequency {
                vizier_rules::PlayFrequency::Total(uses) => Some(uses),
                vizier_rules::PlayFrequency::Unlimited
                | vizier_rules::PlayFrequency::OnceEachTurn => None,
            },
            words: words
                .iter()
                .map(|word| subtype_value(registers, word.index).map(str::to_owned))
                .collect::<Result<Vec<_>, _>>()?,
        },
    )))
}

/// The effect of `ChangeSpell`, with its subject and words read. A target that
/// is not an object names no spell.
fn change_spell(
    registers: &RegisterFile,
    inputs: &[Register],
    next: Option<&NextSpell>,
    changes: &[SpellChange],
) -> Result<Option<ProgramEffect>, EvaluationError> {
    let (subject, words, amount) = vizier_rules::spell_change_operands(inputs, changes)
        .ok_or(EvaluationError::UnsupportedOperation("ChangeSpell"))?;
    let subject = if next.is_some() {
        Subject::Next(player_value(registers, subject.index)?)
    } else if subject.value_type == vizier_rules::ValueType::Object {
        Subject::Spell(object_value(registers, subject.index)?.clone())
    } else if let TargetRef::Object(spell) = target_reference(registers, subject.index)? {
        Subject::Spell(ObjectReference::Live(spell))
    } else {
        return Ok(None);
    };
    let words = words
        .iter()
        .map(|word| subtype_value(registers, word.index).map(str::to_owned))
        .collect::<Result<Vec<_>, _>>()?;
    let amount = amount
        .map(|amount| int_value(registers, amount.index))
        .transpose()?;
    Ok(Some(ProgramEffect::ChangeSpell(Box::new(Requested {
        subject,
        inputs: inputs.to_vec(),
        words,
        amount,
        next: next.cloned(),
        changes: changes.to_vec(),
    }))))
}

/// What a discard record holds before a step writes it. An instruction that
/// discards no card emits no effect, so no step need record it (rule 701.9a).
/// The engine steps each program that reads these records.
fn no_discard(capture_tag: u16, wanted: ValueType) -> Option<RuntimeValue> {
    // No visit named an object or a player for this set.
    if (vizier_rules::GATHERED_STEP_CAPTURE
        ..vizier_rules::GATHERED_STEP_CAPTURE + vizier_rules::GATHERED_STEP_CAPTURES)
        .contains(&capture_tag)
    {
        return Some(if wanted == ValueType::PlayerSet {
            RuntimeValue::PlayerSet(Vec::new())
        } else {
            RuntimeValue::ObjectSet(Vec::new())
        });
    }
    // The move or destruction was offered, and no one made it.
    if vizier_rules::holds_graveyard_departures(capture_tag) && wanted == ValueType::ObjectSet {
        return Some(RuntimeValue::ObjectSet(Vec::new()));
    }
    // Nothing has moved, or the player declined the exile.
    if (vizier_rules::performed_move_capture(capture_tag)
        || capture_tag == vizier_rules::OFFERED_ARRIVALS_CAPTURE)
        && wanted == ValueType::ObjectSet
    {
        return Some(RuntimeValue::ObjectSet(Vec::new()));
    }
    match capture_tag {
        vizier_rules::DISCARDED_CARDS_CAPTURE
        | vizier_rules::GATHERED_OBJECTS_CAPTURE
        | vizier_rules::GATHERED_DISCARDS_CAPTURE
        | vizier_rules::PERFORMED_ENTRIES_CAPTURE
        | vizier_rules::PERFORMED_DAMAGED_CAPTURE
        | vizier_rules::PERFORMED_COUNTERED_CAPTURE => Some(RuntimeValue::ObjectSet(Vec::new())),
        // No payment of the loop spent mana.
        // No instruction has done anything of this kind.
        vizier_rules::DISCARDED_COUNT_CAPTURE
        | vizier_rules::GATHERED_AMOUNT_CAPTURE
        | vizier_rules::PERFORMED_DAMAGE_CAPTURE
        | vizier_rules::PERFORMED_LIFE_LOSS_CAPTURE
        | vizier_rules::PERFORMED_LIFE_GAIN_CAPTURE
        | vizier_rules::PERFORMED_COUNTERS_PUT_CAPTURE
        | vizier_rules::PERFORMED_COUNTERS_TAKEN_CAPTURE
        | vizier_rules::PERFORMED_DRAWS_CAPTURE
        | vizier_rules::PERFORMED_LIBRARY_ARRIVALS_CAPTURE
        | vizier_rules::PERFORMED_HAND_ARRIVALS_CAPTURE => Some(RuntimeValue::Int(0)),
        // No visit of the loop named a player or an object.
        vizier_rules::GATHERED_PLAYERS_CAPTURE
        | vizier_rules::TALLIED_PLAYERS_CAPTURE
        | vizier_rules::PERFORMED_DAMAGED_PLAYERS_CAPTURE
        | vizier_rules::PERFORMED_GAINERS_CAPTURE => Some(RuntimeValue::PlayerSet(Vec::new())),
        _ => None,
    }
}

/// Whether only the blocked creature of a blocking token entry is absent.
fn unblocked_entry(
    kind: vizier_rules::ProposalKind,
    inputs: &[Register],
    state: &EvaluationState,
) -> bool {
    kind == vizier_rules::ProposalKind::CreateToken
        && inputs.len() == 5
        && inputs[4].value_type == vizier_rules::ValueType::Target
        && state.invalid_registers.contains(&inputs[4].index)
        && !has_invalid_register(&inputs[..4], &state.invalid_registers)
}

/// Whether only the host of an attached entry is absent.
fn undefined_host(
    kind: vizier_rules::ActionKind,
    inputs: &[Register],
    state: &EvaluationState,
) -> bool {
    matches!(inputs, [objects, host, owners]
        if kind == vizier_rules::ActionKind::AttachedEntry
            && state.invalid_registers.contains(&host.index)
            && !has_invalid_register(&[*objects, *owners], &state.invalid_registers))
}

/// A scry is a look whose other cards stay in the library (rule 701.22a). The
/// rules that replace its number, or draw its cards instead, apply before the
/// cards are seen.
fn count_scry(
    queries: &dyn RuntimeQueries,
    effects: &mut [ProgramEffect],
) -> Result<(), EvaluationError> {
    let Some(effect) = effects.last_mut() else {
        return Ok(());
    };
    let ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
        player,
        region,
        count,
        destination: Some(destination),
    }) = effect
    else {
        return Ok(());
    };
    // Fateseal also leaves the entire window in one library, but the
    // chooser is looking at an opponent's cards. It is never a scry.
    if destination != region
        || queries.region(vizier_rules::RegionKind::Library, Some(*player)) != Some(*region)
    {
        return Ok(());
    }
    let player = *player;
    let number = queries
        .scried_number(player, i64::from(*count))
        .unwrap_or(i64::from(*count));
    let number = u16::try_from(number.min(i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)))
        .map_err(|_| EvaluationError::InvalidActionCount(number))?;
    if number > 0 && queries.scry_is_drawn(player) == Some(true) {
        *effect = ProgramEffect::Proposal(super::EvaluatedProposal::Draw {
            player,
            count: number.into(),
        });
    } else {
        *count = number;
    }
    Ok(())
}

/// The rules that replace how often a player proliferates apply when the
/// instruction is performed (rules 614.1a and 701.34a).
fn count_proliferation(queries: &dyn RuntimeQueries, effects: &mut [ProgramEffect]) {
    if let Some(ProgramEffect::CoreAction(CoreActionEffect::Proliferate { controller, times })) =
        effects.last_mut()
    {
        *times = queries
            .proliferated_number(*controller, *times)
            .unwrap_or(*times);
    }
}
