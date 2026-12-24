//! Cast a fresh copy of a card while its cipher trigger resolves.
use crate::game::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CardSubstrate, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RulesSource,
    TypedValue, VirtualObjectKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn source(
    engine: &MagicEngine,
    stack: ObjectId,
) -> Option<(ObjectId, PlayerId)> {
    let ObjectRole::StackAbility(ability) = &engine.state.active_object(stack)?.role else {
        return None;
    };
    if !super::is_trigger(
        engine.pack.catalog(),
        engine.pack.catalog().ability(ability.definition)?,
    ) {
        return None;
    }
    let card = if let [copy] = ability.choices.ordered_objects.as_slice() {
        let mut copy = copy.clone();
        engine
            .rules_query()
            .resume_information_reference(&mut copy)?;
        let ObjectReference::Live(copy) = copy else {
            return None;
        };
        copy
    } else if let [TypedValue::Object(ObjectReference::Live(encoded))] = ability.captured.as_slice()
    {
        *encoded
    } else {
        return None;
    };
    Some((card, ability.controller))
}

pub(in crate::game) fn copy_source(engine: &MagicEngine, stack: ObjectId) -> Option<ObjectId> {
    let (card, _) = source(engine, stack)?;
    matches!(
        engine
            .state
            .active_object(card)?
            .representation
            .card_like()?
            .substrate,
        CardSubstrate::Virtual {
            kind: VirtualObjectKind::SpellCopy,
            ..
        }
    )
    .then_some(card)
}

pub(in crate::game) fn public_selection(
    engine: &MagicEngine,
    ability: &crate::state::StackAbilityState,
) -> bool {
    if !engine
        .pack
        .catalog()
        .ability(ability.definition)
        .is_some_and(|definition| super::is_trigger(engine.pack.catalog(), definition))
    {
        return false;
    }
    let [TypedValue::Object(encoded)] = ability.captured.as_slice() else {
        return false;
    };
    match ability.choices.ordered_objects.as_slice() {
        [] => true,
        [copy] => {
            let mut copy = copy.clone();
            if engine
                .rules_query()
                .resume_information_reference(&mut copy)
                .is_none()
            {
                return false;
            }
            let ObjectReference::Live(copy) = copy else {
                return false;
            };
            engine.state.active_object(copy).and_then(|row| row.representation.card_like())
                .is_some_and(|card| matches!(card.substrate, CardSubstrate::Virtual { kind: VirtualObjectKind::SpellCopy, owner, .. } if owner == ability.controller)
                    && card.copy.as_ref().is_some_and(|values| &values.copied_from == encoded))
        }
        _ => false,
    }
}

pub(in crate::game) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
) -> Option<MagicOutcome> {
    let (card, player) = source(engine, stack)?;
    if copy_source(engine, stack).is_some() {
        return None;
    }
    let candidates = crate::game::delayed_free_cast::current_candidates(engine, stack)?;
    if candidates.is_empty() {
        return None;
    }
    Some(begin_copy(engine, meta, stack, card, player))
}

fn begin_copy(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    card: ObjectId,
    player: PlayerId,
) -> MagicOutcome {
    let Some(ObjectRole::StackAbility(ability)) =
        engine.state.active_object(stack).map(|row| &row.role)
    else {
        return faulted(EngineFault::StackObject);
    };
    let before = ability.choices.clone();
    let id = match engine.state.objects().next_ids(1) {
        Ok(ids) => ids[0],
        Err(_) => return faulted(EngineFault::Arena),
    };
    let Some(copy) =
        crate::game::copy_spell_object::card_copy(engine, &ObjectReference::Live(card), player, id)
    else {
        return faulted(EngineFault::SpellDefinition);
    };
    let mut after = before.clone();
    after.ordered_objects = vec![ObjectReference::Live(id)];
    let plan = BoundaryPlan {
        before: vec![
            crate::game::resolve::start_resolving(engine, stack),
            MagicEventKind::ObjectCreated {
                object: Box::new(copy),
                placement: RegionPlacement::Top,
            },
            MagicEventKind::StackChoicesChanged {
                object: stack,
                before: Box::new(before),
                after: Box::new(after),
            },
        ],
        ..BoundaryPlan::default()
    };
    let outcome = engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(stack)),
        plan,
        ResolutionDecision {
            subject: InFlightSubject::ResolutionAbility(stack),
            player,
            stage: InFlightStage::ObjectChoice {
                candidates: vec![id],
                chosen: Vec::new(),
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        return crate::game::resolution_evaluation::pending_outcome(
            engine,
            engine.in_flight.as_ref().expect("cipher cast cursor"),
        );
    }
    outcome
}
