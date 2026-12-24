use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::{CapturedRuleKind, Operation};

use super::command::faulted;
use super::evaluator::ProgramEffect;
use super::in_flight::{InFlightAction, InFlightStage};
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ConditionalZoneMovePlan, Duration, EffectId, EffectKind, EffectState, MagicEventKind,
    ManaCastRestriction, ManaKind, ManaUnit, ObjectReference, ObjectRole, RegionPlacement,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, StackAbilityState, TypedValue,
    ZoneChangeRequest, ZoneKind,
};

pub(super) const CAST_PERMISSION: RuleTag = RuleTag(702_028);
pub(super) const PAYMENT_NOTE: RuleTag = RuleTag(702_029);
type ManaNotes = Vec<(ManaKind, i64)>;
type LinkedExileNotes = (Option<ObjectReference>, ManaNotes);

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> Option<MagicOutcome> {
    if !is_ability(engine.rules_query(), ability) {
        return None;
    }
    let (_, candidates) = current_choice(engine.rules_query(), object)?;
    Some(if candidates.is_empty() {
        engine.resolve_stack_ability_linked_exile_mana_outcome(meta, object, None)
    } else {
        engine.suspend_resolution_for_object_choice(meta, object, ability.controller, candidates)
    })
}

pub(super) fn is_ability(engine: RulesQuery<'_>, ability: &StackAbilityState) -> bool {
    engine
        .pack
        .catalog()
        .program(ability.program)
        .is_some_and(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ConstCapturedRule {
                        value: CapturedRuleKind::RememberLinkedExilePayment,
                        ..
                    }
                )
            })
        })
}

pub(super) fn current_choice(
    engine: RulesQuery<'_>,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let stack = &engine.active_flow().stack;
    if !engine.is_resolving_object(stack_object)
        && (stack.resolving.is_some() || engine.stack_objects().last() != Some(&stack_object))
    {
        return None;
    }
    let ability = engine.resolution_ability(stack_object)?;
    if !is_ability(engine, &ability) {
        return None;
    }
    let hand = engine.location(ZoneKind::Hand, Some(ability.controller));
    let mut candidates = engine
        .objects_in(hand)
        .iter()
        .copied()
        .filter(|object| {
            engine
                .card_definition(*object)
                .is_some_and(|definition| !engine.pack.is_land(definition))
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    Some((ability.controller, candidates))
}

pub(super) fn cursor_matches(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    stack_object: ObjectId,
) -> bool {
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return false;
    };
    chosen.is_empty()
        && !candidates.is_empty()
        && current_choice(engine.rules_query(), stack_object).is_some_and(|(player, expected)| {
            player == cursor.decision_player
                && super::object_choice::same_candidate_set(&expected, candidates)
        })
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    chosen: Option<ObjectId>,
    continued: &mut InFlightAction,
) -> MagicOutcome {
    if !cursor_matches(engine, continued, stack_object) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    engine.resolve_stack_ability_linked_exile_mana_outcome(meta, stack_object, chosen)
}

pub(super) fn plan(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    mutations: &mut Vec<MagicEventKind>,
    moves: &mut Vec<ConditionalZoneMovePlan>,
) -> Result<(), EngineFault> {
    match effect {
        ProgramEffect::CreateRuleEffect {
            rule: CapturedRuleKind::RememberLinkedExilePayment,
            subject: super::rule_query_effect::Subject::Object(card),
            ..
        } => plan_exile(
            engine,
            ability,
            &ability.source,
            &card,
            ability.controller,
            ExileOutputs {
                effect_ids,
                mutations,
                moves,
            },
        ),
        ProgramEffect::CreateRuleEffect {
            rule: CapturedRuleKind::RestoreLinkedExilePayment,
            subject: super::rule_query_effect::Subject::Object(source),
            ..
        } => plan_noted_mana(engine, &source, ability.controller, mutations),
        _ => Err(EngineFault::UnsupportedTriggerEffect),
    }
}

struct ExileOutputs<'a> {
    effect_ids: &'a mut std::vec::IntoIter<EffectId>,
    mutations: &'a mut Vec<MagicEventKind>,
    moves: &'a mut Vec<ConditionalZoneMovePlan>,
}

fn plan_exile(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
    source: &ObjectReference,
    card: &ObjectReference,
    player: PlayerId,
    outputs: ExileOutputs<'_>,
) -> Result<(), EngineFault> {
    let ExileOutputs {
        effect_ids,
        mutations,
        moves,
    } = outputs;
    let selected = live_hand_nonland(engine, card, player);
    let mut previous = engine
        .effects()
        .filter(|(_, effect)| is_note_for_source(effect, source))
        .map(|(id, effect)| (id, effect.clone()))
        .collect::<Vec<_>>();
    let retained_index = previous
        .iter()
        .enumerate()
        .max_by_key(|(_, (_, effect))| effect.created_at)
        .map(|(index, _)| index);
    let retained = retained_index.map(|index| previous.swap_remove(index));
    for (id, effect) in previous {
        mutations.push(MagicEventKind::EffectRemoved {
            effect: id,
            before: Box::new(effect),
        });
    }
    let exile = selected
        .map(|selected| {
            let permission = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            let request = ZoneChangeRequest::move_to(
                selected,
                engine.address().game,
                engine.location(ZoneKind::Exile, None),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            );
            Ok::<_, EngineFault>((request, permission))
        })
        .transpose()?;
    let id = if let Some((id, _)) = retained {
        id
    } else {
        effect_ids.next().ok_or(EngineFault::EffectIdentity)?
    };
    moves.push(ConditionalZoneMovePlan::NoteLinkedExilePayment {
        note: Box::new(payment_note_effect(
            engine,
            id,
            ability,
            source.clone(),
            player,
        )),
        exile,
    });
    Ok(())
}

pub(super) fn finish_note(
    engine: RulesQuery<'_>,
    mut note: EffectState,
    arrived: Option<(ObjectId, EffectId)>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let RulesSource::Object(source) = note.source.clone() else {
        return Err(EngineFault::ProgramEvaluation);
    };
    if !is_note_for_source(&note, &source) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let previous = engine.effect(note.id).cloned();
    let (None, values) = captured_note_values(&note).ok_or(EngineFault::ProgramEvaluation)? else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut mutations = Vec::new();
    let card = if let Some((card, permission)) = arrived {
        let card = ObjectReference::Live(card);
        let mut effect = note.clone();
        effect.id = permission;
        effect.created_at = engine.next_timestamp();
        let EffectKind::Query(query) = &mut effect.kind else {
            return Err(EngineFault::ProgramEvaluation);
        };
        query.query = CAST_PERMISSION;
        effect.captured = vec![TypedValue::Bool(true), TypedValue::Object(card.clone())];
        mutations.push(MagicEventKind::EffectCreated(Box::new(effect)));
        Some(card)
    } else {
        previous.as_ref().and_then(permission_card).cloned()
    };
    super::source_counter::change(
        engine,
        &source,
        vizier_content_magic::CounterKind::Charge.runtime_tag(),
        1,
        &mut mutations,
    )?;
    let mut captured = vec![TypedValue::Bool(card.is_some())];
    captured.extend(card.map(TypedValue::Object));
    captured.extend_from_slice(values);
    note.captured = captured;
    note.created_at = engine.next_timestamp();
    mutations.push(if let Some(before) = previous {
        if !is_note_for_source(&before, &source) {
            return Err(EngineFault::EffectIdentity);
        }
        MagicEventKind::EffectChanged {
            effect: note.id,
            before: Box::new(before),
            after: Box::new(note),
        }
    } else {
        MagicEventKind::EffectCreated(Box::new(note))
    });
    Ok(mutations)
}

fn plan_noted_mana(
    engine: RulesQuery<'_>,
    source: &ObjectReference,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let units = noted_mana(engine, source)?;
    if units.is_empty() {
        return Ok(());
    }
    let Some(before) = engine.player(player).map(|state| state.mana.clone()) else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut after = before.clone();
    after.extend(units);
    mutations.push(MagicEventKind::ManaChanged {
        game: engine.address().game,
        player,
        before,
        after,
    });
    Ok(())
}

pub(super) fn restores_payment(effects: &[ProgramEffect], source: &ObjectReference) -> bool {
    matches!(effects, [ProgramEffect::CreateRuleEffect {
        rule: CapturedRuleKind::RestoreLinkedExilePayment,
        subject: super::rule_query_effect::Subject::Object(subject),
        duration: vizier_rules::DurationKind::Permanent,
    }] if subject == source)
}

pub(super) fn noted_mana(
    engine: RulesQuery<'_>,
    source: &ObjectReference,
) -> Result<Vec<ManaUnit>, EngineFault> {
    let Some((card, notes)) = latest_notes(engine, source) else {
        return Ok(Vec::new());
    };
    let spell = card.and_then(|card| current_exiled_card(engine, &card));
    let mut units = Vec::new();
    let snow = engine.source_is_snow(source)?;
    for (kind, amount) in notes {
        if amount <= 0 {
            continue;
        }
        units.push(ManaUnit {
            kind,
            amount: amount.into(),
            source: source.clone(),
            produced_by: engine.next_event(),
            restrictions: Vec::new(),
            cast_only: Some(ManaCastRestriction {
                spell: spell.clone(),
            }),
            riders: Vec::new(),
            snow,
            expires: crate::state::ManaExpiry::Step,
        });
    }
    Ok(units)
}

fn live_hand_nonland(
    engine: RulesQuery<'_>,
    card: &ObjectReference,
    player: PlayerId,
) -> Option<ObjectId> {
    let ObjectReference::Live(card) = engine.current_reference(card)? else {
        return None;
    };
    let state = engine.object(card)?;
    (state.location == engine.location(ZoneKind::Hand, Some(player)))
        .then_some(card)
        .filter(|card| {
            engine
                .card_definition(*card)
                .is_some_and(|definition| !engine.pack.is_land(definition))
        })
}

fn payment_note_effect(
    engine: RulesQuery<'_>,
    id: EffectId,
    ability: &StackAbilityState,
    source: ObjectReference,
    player: PlayerId,
) -> EffectState {
    let mut captured = vec![TypedValue::Bool(false)];
    for payment in &ability.payment.payments {
        captured.push(TypedValue::Integer(CheckedI64::new(
            super::mana::mana_kind_tag(payment.kind),
        )));
        captured.push(TypedValue::Integer(payment.amount));
    }
    EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source),
        controller: Some(player),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: ability.program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: PAYMENT_NOTE,
            predicate: None,
            priority: 0,
        }),
        captured,
    }
}

pub(super) fn latest_notes(
    engine: RulesQuery<'_>,
    source: &ObjectReference,
) -> Option<LinkedExileNotes> {
    engine
        .effects()
        .filter_map(|(_, effect)| {
            if !is_note_for_source(effect, source) {
                return None;
            }
            let (card, values) = captured_note_values(effect)?;
            let notes = mana_notes(values)?;
            Some((effect.created_at, card.cloned(), notes))
        })
        .max_by_key(|(created_at, _, _)| *created_at)
        .map(|(_, card, notes)| (card, notes))
}

pub(super) fn permission_card(effect: &EffectState) -> Option<&ObjectReference> {
    captured_note_values(effect)?.0
}

/// Returns the exact exile incarnation created immediately after `captured`.
/// A later card in the same physical lineage must not inherit this permission.
pub(super) fn current_exiled_card(
    engine: RulesQuery<'_>,
    captured: &ObjectReference,
) -> Option<ObjectReference> {
    let exile = engine.location(ZoneKind::Exile, None);
    if let ObjectReference::Live(object) = captured
        && engine
            .object(*object)
            .is_some_and(|object| object.location == exile)
    {
        return Some(captured.clone());
    }
    let previous = engine.reference_object(captured)?;
    // A capture already in exile denotes that exact incarnation. Only a
    // pre-exile capture can grant its first move's successor permission.
    if previous.location == exile {
        return None;
    }
    engine
        .objects_in(exile)
        .iter()
        .copied()
        .find(|object| {
            engine
                .object(*object)
                .is_some_and(|object| object.provenance.prior_object == Some(previous.id))
        })
        .map(ObjectReference::Live)
}

type NoteValues<'a, O, C = crate::state::CardComponentId> = (Option<&'a O>, &'a [TypedValue<O, C>]);

fn captured_note_values(effect: &EffectState) -> Option<NoteValues<'_, ObjectReference>> {
    note_values(&effect.captured)
}

fn note_values<O, C>(captured: &[TypedValue<O, C>]) -> Option<NoteValues<'_, O, C>> {
    match captured {
        [TypedValue::Bool(false), values @ ..] => Some((None, values)),
        [
            TypedValue::Bool(true),
            TypedValue::Object(card),
            values @ ..,
        ] => Some((Some(card), values)),
        _ => None,
    }
}

/// A note records the optional linked card and the public activation payment.
/// Neither an unexplained scalar nor an inconsistent optional-card flag is a note.
pub(super) fn note_captures_match<O, C>(captured: &[TypedValue<O, C>]) -> bool {
    note_values(captured).is_some_and(|(_, values)| mana_notes(values).is_some())
}

fn mana_notes<O, C>(values: &[TypedValue<O, C>]) -> Option<ManaNotes> {
    let (pairs, remainder) = values.as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|[kind, amount]| {
            let (TypedValue::Integer(kind), TypedValue::Integer(amount)) = (kind, amount) else {
                return None;
            };
            (amount.get() >= 0)
                .then(|| Some((super::mana::mana_kind_from_tag(kind.get())?, amount.get())))
                .flatten()
        })
        .collect()
}

fn is_note_for_source(effect: &EffectState, source: &ObjectReference) -> bool {
    let EffectKind::Query(rule) = &effect.kind else {
        return false;
    };
    rule.kind == RuleQueryKind::Permission
        && rule.query == PAYMENT_NOTE
        && matches!(&effect.source, RulesSource::Object(effect_source) if effect_source == source)
}
