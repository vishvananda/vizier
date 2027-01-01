//! CR 702.35: a card with madness is discarded into exile instead of its graveyard.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::command::{BoundaryPlan, faulted, rejected};
use super::query::RulesQuery;
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, MagicState, ObjectReference, ObjectRole, RegionPlacement, RulesSource,
    StackAbilityState, TypedValue, ZoneChangeRequest, ZoneDestination, ZoneKind, ZoneMoveReason,
};
use vizier_core::ObjectId;
use vizier_rules::ActionKind;

pub(super) const MADNESS_CAST: crate::state::RuleTag = crate::state::RuleTag(70_235);

/// Bind an exact alternate-count program to the spell's authenticated face
/// marker and announced X. Copies retain that marker even though they were not
/// themselves cast. Other variable-cost programs are not accepted here.
pub(super) fn counted_token_life_inputs(
    engine: &MagicEngine,
    object: ObjectId,
    spell: &crate::state::SpellState,
    ability: &vizier_content_magic::AbilityDefinition,
) -> Option<Vec<super::evaluator::RuntimeValue>> {
    use super::evaluator::RuntimeValue;
    if !ability.targets.is_empty() {
        return None;
    }
    let (paid, x) = paid_x(engine, object, spell)?;
    let definition = match ability.token_definitions.as_slice() {
        [definition] => *definition,
        [first, second] if first == second => *first,
        _ => return None,
    };
    Some(vec![
        RuntimeValue::Player(spell.controller),
        RuntimeValue::TokenDefinition(definition),
        RuntimeValue::Bool(paid),
        RuntimeValue::Int(x),
    ])
}

/// Bind the paid form to a real madness cast, or to the inherited public
/// marker of a copy. The marker distinguishes a paid zero from no X.
fn paid_x(
    engine: &MagicEngine,
    object: ObjectId,
    spell: &crate::state::SpellState,
) -> Option<(bool, i64)> {
    use crate::state::CastMethod;
    let state = engine.state.objects().get(object)?;
    if !matches!(&state.role, ObjectRole::Spell(_)) {
        return None;
    }
    let card = state.representation.card_like()?;
    let cost = engine.pack.catalog().face(card.face.face)?.madness_cost?;
    if !engine.pack.cost_contains_x(cost) {
        return None;
    }
    let marked = card.face.cast_method == Some(MADNESS_CAST);
    let paid = match spell.cast_via {
        CastMethod::Alternative(MADNESS_CAST) => marked.then_some(true)?,
        CastMethod::Copy => marked,
        CastMethod::Normal | CastMethod::Alternative(_) if !marked => false,
        CastMethod::Normal | CastMethod::Alternative(_) => return None,
    };
    let x = if paid {
        spell
            .choices
            .variables
            .get(&crate::state::VariableId(0))?
            .get()
    } else {
        0
    };
    if x < 0 {
        return None;
    }
    Some((paid, x))
}

/// Both independent-root admission and resolution must agree with the
/// announcement, including its mode-local program and locked variable.
pub(super) fn valid_branch(
    engine: &MagicEngine,
    object: ObjectId,
    spell: &crate::state::SpellState,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    let Some(choice) = ability
        .mode_choice
        .as_ref()
        .filter(|choice| choice.branch == Some(vizier_content_magic::CastingBranch::Madness))
    else {
        return true;
    };
    let Some((paid, _)) = paid_x(engine, object, spell) else {
        return false;
    };
    let ordinal = if paid { 2 } else { 1 };
    spell.choices.modes.as_slice() == [crate::state::ModeId(ordinal)]
        && spell.choices.variables.len() == usize::from(paid)
        && spell.cost.chosen_variables == spell.choices.variables
        && choice
            .modes
            .iter()
            .any(|mode| mode.ordinal == ordinal && spell.program == mode.program)
}

pub(super) fn replace_discard_requests<'a>(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    mut requests: std::borrow::Cow<'a, [ZoneChangeRequest]>,
) -> std::borrow::Cow<'a, [ZoneChangeRequest]> {
    if !pack.has_madness()
        || !requests
            .iter()
            .any(|request| matches!(request.reason, ZoneMoveReason::Discard(_)))
    {
        return requests;
    }
    let query = RulesQuery::new(state, pack, rules);
    for index in 0..requests.len() {
        let request = &requests[index];
        if !matches!(request.reason, ZoneMoveReason::Discard(_)) {
            continue;
        }
        let Some(object) = query.object(request.object) else {
            continue;
        };
        let Some(owner) = query.owner(request.object) else {
            continue;
        };
        if object.location != query.location(ZoneKind::Hand, Some(owner)) {
            continue;
        }
        let Some(card) = query.card_definition(request.object) else {
            continue;
        };
        let Some(face) = pack.default_face(card) else {
            continue;
        };
        if face.madness_cost.is_none() {
            continue;
        }
        let ZoneDestination::Move { game, location, .. } = &request.destination else {
            continue;
        };
        if *game != state.active_game_id()
            || *location != query.location(ZoneKind::Graveyard, Some(owner))
        {
            continue;
        }
        let exile = query.location(ZoneKind::Exile, None);
        if let ZoneDestination::Move { location, .. } = &mut requests.to_mut()[index].destination {
            *location = exile;
        }
    }
    requests
}

fn stack_ability(engine: &MagicEngine, object: ObjectId) -> Option<&StackAbilityState> {
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let program = engine
        .pack
        .catalog()
        .program(definition.programs.resolution?)?;
    super::program_action::contains(&program.operations, ActionKind::MadnessChoice)
        .then_some(ability)
}

fn candidate(engine: &MagicEngine, ability: &StackAbilityState) -> Option<ObjectId> {
    let [TypedValue::Object(ObjectReference::Live(card))] = ability.captured.as_slice() else {
        return None;
    };
    let state = engine.state.objects().get(*card)?;
    if state.location != engine.location(ZoneKind::Exile, None)
        || engine.owner(*card) != Some(ability.owner)
    {
        return None;
    }
    let definition = engine.card_definition(*card)?;
    engine
        .pack
        .default_face(definition)?
        .madness_cost
        .map(|_| *card)
}

pub(super) fn current_candidates(engine: &MagicEngine, object: ObjectId) -> Option<Vec<ObjectId>> {
    Some(vec![candidate(engine, stack_ability(engine, object)?)?])
}

pub(super) fn cast_source(
    engine: &MagicEngine,
    card: ObjectId,
    player: vizier_core::PlayerId,
) -> Option<ObjectId> {
    let object = engine.stack_objects().last().copied()?;
    stack_ability(engine, object)
        .is_some_and(|ability| ability.owner == player && candidate(engine, ability) == Some(card))
        .then_some(object)
}

impl MagicEngine {
    /// The native instruction granting this exact exiled madness cast.
    /// Trusted checkpoint adapters use this after restoring the typed cursor.
    #[doc(hidden)]
    #[must_use]
    pub fn madness_cast_instruction_source(&self, card: ObjectId) -> Option<ObjectId> {
        cast_source(self, card, self.owner(card)?)
    }
}

pub(super) fn cost_id(
    engine: &MagicEngine,
    card: ObjectId,
    player: vizier_core::PlayerId,
) -> Option<vizier_content_magic::CostExprId> {
    cast_source(engine, card, player)?;
    let definition = engine.card_definition(card)?;
    engine.pack.default_face(definition)?.madness_cost
}

pub(super) fn augment_cast_plan(
    engine: &MagicEngine,
    card: ObjectId,
    player: vizier_core::PlayerId,
    plan: &mut BoundaryPlan,
) {
    let Some(source) = cast_source(engine, card, player) else {
        return;
    };
    plan.before
        .insert(0, super::resolve::start_resolving(engine, source));
    if let Some(batch) = plan.zone_change_batches.last_mut() {
        batch.push(ZoneChangeRequest::retire(source));
    }
    plan.after
        .insert(0, super::resolve::stop_resolving(engine, source));
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> MagicOutcome {
    if stack_ability(engine, object).is_none() {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    let Some(card) = candidate(engine, ability) else {
        return finish_decline(engine, meta, object, None);
    };
    engine.suspend_resolution_for_object_choice(meta, object, ability.owner, vec![card])
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let card = stack_ability(engine, stack_object).and_then(|ability| candidate(engine, ability));
    if selected.is_some() && selected != card {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if let Some(card) = selected {
        return finish_cast(engine, meta, stack_object, card);
    }
    finish_decline(engine, meta, stack_object, card)
}

fn finish_decline(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    card: Option<ObjectId>,
) -> MagicOutcome {
    let mut requests = vec![ZoneChangeRequest::retire(stack_object)];
    if let Some(card) = card {
        let Some(owner) = engine.owner(card) else {
            return faulted(EngineFault::SpellOwner);
        };
        requests.push(
            ZoneChangeRequest::move_to(
                card,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Graveyard, Some(owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::DeclinedMadness),
        );
    }
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            before: vec![super::resolve::start_resolving(engine, stack_object)],
            zone_change_batches: vec![requests],
            after: vec![super::resolve::stop_resolving(engine, stack_object)],
            ..BoundaryPlan::default()
        },
        engine.priority_starter(),
    )
}

fn finish_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    card: ObjectId,
) -> MagicOutcome {
    if cast_source(engine, card, meta.player) != Some(stack_object) {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    engine.begin_madness_cast(meta, card)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::replace_discard_requests;
    use crate::CardPack;
    use crate::game::test_support::object_in;
    use crate::game::{MagicEngine, MatchId, PlayerId};
    use crate::state::{
        DiscardCause, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneDestination, ZoneKind,
        ZoneMoveReason,
    };

    pub(crate) fn only_discarded_madness_cards_replace_graveyard_with_exile() {
        const MAD: &str = "00000000-0000-4000-8000-000000007235";
        const PLAIN: &str = "00000000-0000-4000-8000-000000007236";
        let source = concat!(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000007235","name":"Generic Mad Creature","layout":"normal","mana_cost":"{4}{B}","type_line":"Creature — Vampire","oracle_text":"Madness {2}{B}","power":"3","toughness":"3","keywords":["Madness"]}"#,
            "\n",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000007236","name":"Generic Plain Creature","layout":"normal","mana_cost":"{B}","type_line":"Creature — Vampire","oracle_text":"","power":"3","toughness":"3"}"#,
        );
        let pack = CardPack::from_json_lines(source).expect("pack");
        let mad = pack.id_for_oracle(MAD).expect("mad");
        assert_eq!(pack.zone_change_trigger_definitions(mad).count(), 1);
        let plain = pack.id_for_oracle(PLAIN).expect("plain");
        let player = PlayerId(1);
        let opponent = PlayerId(2);
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([35; 16]),
            [35; 32],
            pack,
            [(player, vec![mad, plain]), (opponent, vec![plain; 2])],
            2,
        )
        .expect("game");
        let mad_object = object_in(&engine, Some(player), ZoneKind::Hand, MAD);
        let plain_object = object_in(&engine, Some(player), ZoneKind::Hand, PLAIN);
        let request = |object| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Graveyard, Some(player)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost))
        };
        let requests = [request(mad_object), request(plain_object)];
        let replaced = replace_discard_requests(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            std::borrow::Cow::Borrowed(&requests),
        );
        let ZoneDestination::Move { location, .. } = &replaced[0].destination else {
            panic!("madness move");
        };
        assert_eq!(*location, engine.location(ZoneKind::Exile, None));
        let ZoneDestination::Move { location, .. } = &replaced[1].destination else {
            panic!("plain move");
        };
        assert_eq!(
            *location,
            engine.location(ZoneKind::Graveyard, Some(player))
        );
    }
}
