use super::core_action_plan::CoreActionSink;
use super::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, TargetRef};
use vizier_content_magic::StaticOperation;

pub(super) fn plan(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    action: &super::evaluator::CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let super::evaluator::CoreActionEffect::TurnSourceFaceUp {
        target,
        plus_one_counter,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::UnsupportedTeamTarget);
    };
    if forbidden_face_up(engine, *object) {
        sink.mutations.extend(super::knowledge::objects_mutations(
            engine,
            &crate::state::RulesSource::Rule(super::cloak::CLOAK_FACE_DOWN),
            &engine.participating_players(),
            &[*object],
        )?);
        return Ok(());
    }
    if super::object_change::prohibited(
        engine.rules_query(),
        *object,
        vizier_rules::ObjectChange::TurnFaceUp,
    ) {
        return Ok(());
    }
    if let Some(mutation) = super::face_down_cast::turn_face_up_mutation(engine, *object) {
        sink.mutations.push(mutation);
        if *plus_one_counter {
            add_counter(engine, *object, sink.mutations)?;
        }
        as_turned_face_up(engine, player, *object, 0, sink.mutations)?;
    }
    Ok(())
}

/// The counters that the permanent's own "as turned face up" abilities put on
/// it, in the transaction that turns it face up (rules 614.1e and 708.11).
/// The abilities are those it has face up (rule 708.8). `x` is the X that was
/// paid to turn it face up, zero without such a payment.
pub(super) fn as_turned_face_up(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    object: vizier_core::ObjectId,
    x: i64,
    mutations: &mut Vec<crate::state::MagicEventKind>,
) -> Result<(), EngineFault> {
    // The face transition alone cannot identify who performed the action.
    // Only a successful action reaches this point. The observers of the act
    // read the permanent; the public history keeps the actor alone, without a
    // link to the card or its hidden face.
    record_actor(engine.rules_query(), player, object, mutations);
    let Some(card) = engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
    else {
        return Ok(());
    };
    let abilities = match &card.copy {
        Some(copy) => &copy.copiable.abilities[..],
        None => card
            .card_definition()
            .and_then(|definition| engine.pack.default_face(definition))
            .map_or(&[][..], |face| &face.abilities[..]),
    };
    let catalog = engine.pack.catalog();
    // The other abilities of the permanent read the X of its cost (rule
    // 702.37f), so the number stays with the permanent.
    let cost_has_x = abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .any(|ability| {
            ability.activation.is_some() && engine.pack.activation_has_variable_mana_cost(ability)
        });
    if cost_has_x {
        mutations.extend(super::kicker_record::turned_up_x(engine, object, x)?);
    }
    let mut totals = std::collections::BTreeMap::<i64, i64>::new();
    for id in abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter_map(|ability| ability.programs.replacement)
    {
        let Some(Ok(operation)) = catalog
            .program(id)
            .map(vizier_content_magic::decode_static_operation)
        else {
            continue;
        };
        if operation == StaticOperation::TurnedFaceUpAttach {
            mutations.push(super::face_up_choice::owed(&engine.state, object)?);
            continue;
        }
        let (counter, count) = if let StaticOperation::TurnedFaceUpCounters { counter, count } =
            operation
        {
            (counter, i64::from(count))
        } else if let StaticOperation::TurnedFaceUpCountersByCount { counter, register } = operation
        {
            (counter, counted(engine, object, id, register)?)
        } else {
            continue;
        };
        let total = totals.entry(counter.runtime_tag()).or_default();
        *total = total.saturating_add(count.max(0));
    }
    for (counter, count) in totals {
        super::source_counter::change_target(
            engine,
            &TargetRef::Object(object),
            counter,
            count,
            mutations,
        )?;
    }
    Ok(())
}

pub(super) fn record_actor(
    query: super::query::RulesQuery<'_>,
    player: vizier_core::PlayerId,
    object: vizier_core::ObjectId,
    mutations: &mut Vec<crate::state::MagicEventKind>,
) {
    if query.pack.tracks_player_acts() {
        mutations.push(crate::state::MagicEventKind::KeywordActionPerformed {
            game: query.address().game,
            player,
            action: crate::state::PerformedKeywordAction::TurnPermanentFaceUp,
            amount: 0,
            object: Some(object),
            other: None,
        });
    }
}

/// The number that the program of `object` counts as it turns face up.
fn counted(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    program: vizier_content_magic::ProgramId,
    register: u16,
) -> Result<i64, EngineFault> {
    let controller = engine
        .state
        .objects()
        .get(object)
        .and_then(super::trigger_reference::object_controller)
        .ok_or(EngineFault::StackObject)?;
    let source = ObjectReference::Live(object);
    super::entry_count::count(
        engine.rules_query(),
        program,
        register,
        super::entry_count::EntryCountSource {
            object: Some(&source),
            controller,
            chosen_x: 0,
        },
    )
}

/// Counter placement belongs to the same transaction as revealing the object.
pub(super) fn add_counter(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    mutations: &mut Vec<crate::state::MagicEventKind>,
) -> Result<(), EngineFault> {
    super::source_counter::change_target(
        engine,
        &TargetRef::Object(object),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        1,
        mutations,
    )
}

// Rule 708.4: an instant or sorcery is revealed and stays face down.
fn forbidden_face_up(engine: &MagicEngine, object: vizier_core::ObjectId) -> bool {
    engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
        .and_then(crate::state::CardLikeRepresentation::card_definition)
        .and_then(|definition| engine.pack.default_face(definition))
        .is_some_and(|face| {
            ["Instant", "Sorcery"].iter().any(|word| {
                engine
                    .pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for(word)
                    .is_some_and(|kind| face.type_line.card_types.contains(&kind))
            })
        })
}
