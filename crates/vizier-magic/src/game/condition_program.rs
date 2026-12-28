//! Evaluates a read-only condition program against the current game state.
//!
//! The same program answers a trigger's intervening "if", a cost's condition
//! and an activation's condition. Its consumer decides when to ask and which
//! source and player it is about.

use crate::game::evaluator::EvaluationContinuationExt as _;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{Program, ProgramKind, ValueType, VerificationReport};

use super::EngineFault;
use super::evaluator::{EvaluationError, RuntimeValue, evaluate_verified, sequence};
use super::query::RulesQuery;
use crate::state::{
    CharacteristicError, CharacteristicRules, EvaluationContinuation, MagicState, ObjectReference,
    derive_before_power_toughness_without_static, derive_for_guard,
};

/// Whether `program` accepts `source` and its `player`: the controller of an
/// ability, or the player who casts the spell or activates the ability.
pub(super) fn holds(
    query: RulesQuery<'_>,
    program: vizier_content_magic::ProgramId,
    source: &ObjectReference,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    let Some(parameters) = parameters(query, program, source, player)? else {
        return Ok(false);
    };
    evaluate(query, program, verification, parameters)
}

/// Whether a `program` accepts a permanent that has not entered yet (rule
/// 614.12). A token has no object until it enters, so the program's source is
/// only an identity that its filters leave out.
pub(super) fn holds_for_entry(
    query: RulesQuery<'_>,
    program: vizier_content_magic::ProgramId,
    source: ObjectId,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    let parameters = match program.parameters.as_slice() {
        [only] if only.value_type == ValueType::Player => vec![RuntimeValue::Player(player)],
        [object, only]
            if object.value_type == ValueType::Object && only.value_type == ValueType::Player =>
        {
            vec![
                RuntimeValue::Object(ObjectReference::Live(source)),
                RuntimeValue::Player(player),
            ]
        }
        _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
    };
    // The entry condition can read the payment of the spell that enters.
    evaluate(query.of_entering(source), program, verification, parameters)
}

/// Whether a `program` that reads no source accepts `player`. A program with
/// any other parameter is a fault.
pub(super) fn holds_for_player(
    query: RulesQuery<'_>,
    program: vizier_content_magic::ProgramId,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    let [only] = program.parameters.as_slice() else {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    };
    if only.value_type != ValueType::Player {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    evaluate(
        query,
        program,
        verification,
        vec![RuntimeValue::Player(player)],
    )
}

/// The integer that an inline read-only `program` leaves in `register` for
/// `source` and its `player`. A source that is gone or a program that refuses
/// counts nothing (rules 509.1b and 613.11).
pub(crate) fn count_inline(
    pack: &crate::CardPack,
    state: &MagicState,
    rules: &CharacteristicRules,
    program: &Program,
    register: u16,
    source: ObjectId,
    player: PlayerId,
) -> Result<i64, CharacteristicError> {
    if program.kind != ProgramKind::TriggerCondition {
        return Err(CharacteristicError::ConditionProgram);
    }
    let game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let address = state
        .active_or_enclosing_flow(game)
        .ok_or(CharacteristicError::UnknownObject)?
        .address();
    let query = RulesQuery::for_flow(state, address, pack, rules)
        .map_err(|_| CharacteristicError::UnknownObject)?
        .for_guard(&[]);
    let verification = pack
        .ruleset()
        .verify(program)
        .map_err(|_| CharacteristicError::ConditionProgram)?;
    let source_ref = ObjectReference::Live(source);
    let Some(parameters) = parameters(query, program, &source_ref, player)
        .map_err(|_| CharacteristicError::ConditionProgram)?
    else {
        return Ok(0);
    };
    let mut continuation = EvaluationContinuation::new(
        program,
        parameters,
        verification.register_count,
        verification.worst_case_work,
    )
    .map_err(|_| CharacteristicError::ConditionProgram)?;
    let chunk = match continuation.resume(&query, pack.ruleset(), program, sequence::Mode::Drain) {
        Ok(chunk) => chunk,
        Err(EvaluationError::ExplicitFailure(_)) => return Ok(0),
        Err(_) => return Err(CharacteristicError::ConditionProgram),
    };
    if !chunk.complete || chunk.stop != sequence::Stop::Complete || !chunk.effects.is_empty() {
        return Err(CharacteristicError::ConditionProgram);
    }
    if continuation.state.invalid_registers.contains(&register) {
        return Ok(0);
    }
    match continuation
        .registers
        .values
        .get_mut(usize::from(register))
        .and_then(Option::take)
    {
        None => Ok(0),
        Some(RuntimeValue::Int(value)) => Ok(value),
        Some(_) => Err(CharacteristicError::ConditionProgram),
    }
}

/// The integer that a read-only `program` leaves in `register` for `source`
/// and its `player`. A source that is gone and a program that refuses count
/// nothing. One call runs one program.
pub(super) fn count(
    query: RulesQuery<'_>,
    program: vizier_content_magic::ProgramId,
    register: u16,
    source: &ObjectReference,
    player: PlayerId,
) -> Result<i64, EngineFault> {
    match value(query, program, register, source, player)? {
        None => Ok(0),
        Some(RuntimeValue::Int(value)) => Ok(value),
        Some(_) => Err(EngineFault::TriggerConditionProgramUnhandled),
    }
}

/// What a read-only `program` leaves in `register`. `None` is a source that
/// is gone, a program that refuses, or a value that cannot be determined.
fn value(
    query: RulesQuery<'_>,
    program: vizier_content_magic::ProgramId,
    register: u16,
    source: &ObjectReference,
    player: PlayerId,
) -> Result<Option<RuntimeValue>, EngineFault> {
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    if program.kind != ProgramKind::TriggerCondition {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    let Some(parameters) = parameters(query, program, source, player)? else {
        return Ok(None);
    };
    let mut continuation = EvaluationContinuation::new(
        program,
        parameters,
        verification.register_count,
        verification.worst_case_work,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let chunk =
        match continuation.resume(&query, query.pack.ruleset(), program, sequence::Mode::Drain) {
            Ok(chunk) => chunk,
            Err(EvaluationError::ExplicitFailure(_)) => return Ok(None),
            Err(_) => return Err(EngineFault::ProgramEvaluation),
        };
    if !chunk.complete || chunk.stop != sequence::Stop::Complete || !chunk.effects.is_empty() {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    // A number that cannot be determined, such as one of a player that
    // nothing chose, is 0 (rule 208.2a).
    if continuation.state.invalid_registers.contains(&register) {
        return Ok(None);
    }
    Ok(continuation
        .registers
        .values
        .get_mut(usize::from(register))
        .and_then(Option::take))
}

/// Whether the test of a target player accepts `candidate` for an ability of
/// `source` that `controller` controls, with the player of the event that the
/// ability stored. A source that is gone accepts nobody.
pub(super) fn holds_for_candidate(
    query: RulesQuery<'_>,
    program: vizier_content_magic::ProgramId,
    source: &ObjectReference,
    controller: PlayerId,
    candidate: PlayerId,
    event_player: Option<PlayerId>,
) -> Result<bool, EngineFault> {
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    let (object, first, second, event) = match program.parameters.as_slice() {
        [object, first, second] => (object, first, second, None),
        [object, first, second, event] if event.value_type == ValueType::Player => {
            (object, first, second, Some(event))
        }
        _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
    };
    if object.value_type != ValueType::Object
        || first.value_type != ValueType::Player
        || second.value_type != ValueType::Player
    {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    if query.reference_object(source).is_none() {
        return Ok(false);
    }
    let mut values = vec![
        RuntimeValue::Object(source.clone()),
        RuntimeValue::Player(controller),
        RuntimeValue::Player(candidate),
    ];
    if event.is_some() {
        let Some(player) = event_player else {
            return Ok(false);
        };
        values.push(RuntimeValue::Player(player));
    }
    evaluate(query, program, verification, values)
}

/// The player alone, or the source and the player. `None` is a program that
/// reads a source that no longer exists.
fn parameters(
    query: RulesQuery<'_>,
    program: &Program,
    source: &ObjectReference,
    player: PlayerId,
) -> Result<Option<Vec<RuntimeValue>>, EngineFault> {
    match program.parameters.as_slice() {
        [only] if only.value_type == ValueType::Player => {
            Ok(Some(vec![RuntimeValue::Player(player)]))
        }
        [object, only]
            if object.value_type == ValueType::Object && only.value_type == ValueType::Player =>
        {
            Ok(query.reference_object(source).map(|_| {
                vec![
                    RuntimeValue::Object(source.clone()),
                    RuntimeValue::Player(player),
                ]
            }))
        }
        _ => Err(EngineFault::TriggerConditionProgramUnhandled),
    }
}

/// Whether the guard of a static ability holds for its live `source`. The
/// guard reads the current game, but no characteristic that layer 6 or a
/// later layer sets. Every ability it can guard applies in those layers.
///
/// Reading one object costs one derivation per state, which the memo keeps;
/// the program's verified work bound limits the rest.
pub(crate) fn guard_holds(
    pack: &crate::CardPack,
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    program: vizier_content_magic::ProgramId,
) -> Result<bool, CharacteristicError> {
    let owner = zone_card_owner(state, source);
    // The compiler gives a program that reads more than the early layers to
    // rules that are asked only at a declaration (rule 613.8).
    let definition = pack.catalog().program(program);
    let declared = definition
        .is_some_and(|definition| !vizier_content_magic::guards_static_ability(definition));
    let before_types = definition.is_some_and(vizier_content_magic::reads_before_type_layer);
    for_static_source(
        pack,
        state,
        rules,
        source,
        owner,
        before_types,
        |query, controller| {
            let query = if declared {
                query.after_every_layer()
            } else {
                query
            };
            holds(query, program, &ObjectReference::Live(source), controller)
        },
    )
    .map(|answer| answer.unwrap_or(false))
}

/// The owner of a card that no player controls, who is "you" for its
/// abilities (rule 108.4a).
fn zone_card_owner(state: &MagicState, source: ObjectId) -> Option<PlayerId> {
    state
        .objects()
        .get(source)
        .filter(|object| matches!(object.role, crate::state::ObjectRole::ZoneCard))
        .and_then(|_| super::query::owner(state, source))
}

/// The guard of an ability that functions on a card outside the battlefield
/// and the stack. Such a card has no controller, so its owner is "you"
/// (rule 108.4a).
pub(crate) fn zone_guard_holds(
    pack: &crate::CardPack,
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    program: vizier_content_magic::ProgramId,
) -> Result<bool, CharacteristicError> {
    let owner = super::query::owner(state, source);
    for_static_source(
        pack,
        state,
        rules,
        source,
        owner,
        false,
        |query, controller| holds(query, program, &ObjectReference::Live(source), controller),
    )
    .map(|answer| answer.unwrap_or(false))
}

/// The count that a static ability multiplies, under the same limits as its
/// guard: the change applies in layer 7c (rule 613.4c).
pub(crate) fn guard_count(
    pack: &crate::CardPack,
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    program: vizier_content_magic::ProgramId,
    register: u16,
) -> Result<i64, CharacteristicError> {
    let owner = zone_card_owner(state, source);
    // A value of layer 7 can read the keywords that layer 6 set.
    let keywords = pack
        .catalog()
        .program(program)
        .is_some_and(|definition| !vizier_content_magic::guards_static_ability(definition));
    for_static_source(
        pack,
        state,
        rules,
        source,
        owner,
        false,
        |query, controller| {
            let query = if keywords {
                query.with_keywords()
            } else {
                query
            };
            count(
                query,
                program,
                register,
                &ObjectReference::Live(source),
                controller,
            )
        },
    )
    .map(|value| value.unwrap_or(0))
}

/// The objects that a static ability of `source` reads, under the same limits
/// as its count: no object is read past layer 5.
pub(crate) fn guard_objects(
    pack: &crate::CardPack,
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    program: vizier_content_magic::ProgramId,
    register: u16,
    before_types: bool,
) -> Result<Vec<ObjectReference>, CharacteristicError> {
    let owner = zone_card_owner(state, source);
    for_static_source(
        pack,
        state,
        rules,
        source,
        owner,
        before_types,
        |query, controller| match value(
            query,
            program,
            register,
            &ObjectReference::Live(source),
            controller,
        )? {
            None => Ok(Vec::new()),
            Some(RuntimeValue::ObjectSet(objects)) => Ok(objects),
            Some(_) => Err(EngineFault::TriggerConditionProgramUnhandled),
        },
    )
    .map(Option::unwrap_or_default)
}

/// Ask about the game on behalf of a static ability of `source`, as layers 1
/// to 5 leave it. `None` is a source with no controller and no owner that the
/// caller gives in its place.
fn for_static_source<T>(
    pack: &crate::CardPack,
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    owner: Option<PlayerId>,
    before_types: bool,
    ask: impl FnOnce(RulesQuery<'_>, PlayerId) -> Result<T, EngineFault>,
) -> Result<Option<T>, CharacteristicError> {
    crate::state::note_board_read();
    let game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let address = state
        .active_or_enclosing_flow(game)
        .ok_or(CharacteristicError::UnknownObject)?
        .address();
    let query = RulesQuery::for_flow(state, address, pack, rules)
        .map_err(|_| CharacteristicError::UnknownObject)?;
    // A program that reads nothing that layers 3 to 5 set can guard a change
    // that one of them makes, so its source must not derive them here.
    let (controller, substitutions) = if before_types {
        (
            query.current_controller(source)?,
            derive_before_power_toughness_without_static(state, pack.catalog(), rules, source)?
                .text_substitutions
                .clone(),
        )
    } else {
        let current = derive_for_guard(state, pack.catalog(), rules, source)?;
        (current.controller, current.text_substitutions.clone())
    };
    let Some(controller) = controller.or(owner) else {
        return Ok(None);
    };
    let query = query.for_guard(&substitutions);
    ask(query, controller)
        .map(Some)
        .map_err(|_| CharacteristicError::ConditionProgram)
}

/// Runs a condition program. `Fail` is the answer "no". An effect is a fault.
pub(super) fn evaluate(
    query: RulesQuery<'_>,
    program: &Program,
    verification: VerificationReport,
    parameters: Vec<RuntimeValue>,
) -> Result<bool, EngineFault> {
    match program.kind {
        ProgramKind::TriggerCondition | ProgramKind::TriggerEventCondition => {}
        ProgramKind::Resolution
        | ProgramKind::ActivatedCost
        | ProgramKind::TriggerResolution
        | ProgramKind::Replacement
        | ProgramKind::ContinuousContribution
        | ProgramKind::StateBasedAction
        | ProgramKind::ProjectionContribution => {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
    }
    match evaluate_verified(
        &query,
        query.pack.ruleset(),
        program,
        verification,
        parameters,
    ) {
        Ok(effects) if effects.is_empty() => Ok(true),
        Ok(_) => Err(EngineFault::TriggerConditionProgramUnhandled),
        Err(EvaluationError::ExplicitFailure(_)) => Ok(false),
        Err(_) => Err(EngineFault::ProgramEvaluation),
    }
}
