//! Complete all optional top-card ante visits before applying their life totals.

use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, ResourceSequenceKind};

use super::command::{
    BoundaryPlan, InitialMutation, InitialPlan, ResolutionAnswers, ResolutionDecision, faulted,
};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::resolve::InstantResolutionEffects;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::SemanticScalarPlayerIteration;
use crate::state::{
    CauseRef, DecisionValue, GameInt, MagicEventKind, ObjectReference, RulesSource, SpellState,
    TargetRef, VariableId, ZoneChangeRequest, ZoneKind,
};

// A resolution with this exact unannounced program has no announced variables.
// The ordered signed receipts retain each visited player's yes/no answer using
// the existing public and checkpointed StackChoices storage.
const FIRST_RECEIPT: u32 = u32::MAX - 32_768;
const OPTIONS: [DecisionValue; 2] = [DecisionValue::Bool(false), DecisionValue::Bool(true)];

struct Resolution<'a> {
    spell: &'a SpellState,
    total: GameInt,
    receipts: BTreeMap<PlayerId, bool>,
    players: Vec<PlayerId>,
}

impl<'a> Resolution<'a> {
    fn load(engine: &'a MagicEngine, object: ObjectId) -> Result<Self, EngineFault> {
        let query = engine.rules_query();
        let spell = query.stack_spell(object).ok_or(EngineFault::StackObject)?;
        let total = total(engine, object).ok_or(EngineFault::ProgramEvaluation)?;
        let players = query.players_in_apnap_order();
        let ring = &engine.active_game().player_ring;
        if ring.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut receipts = BTreeMap::new();
        for (offset, (key, value)) in (0u32..).zip(&spell.choices.variables) {
            let id = value
                .get()
                .unsigned_abs()
                .checked_sub(1)
                .and_then(|value| u32::try_from(value).ok())
                .map(PlayerId)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            if key.0 != FIRST_RECEIPT + offset
                || !ring.contains(&id)
                || receipts.insert(id, value.get() > 0).is_some()
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        }
        Ok(Self {
            spell,
            total: total.into(),
            receipts,
            players,
        })
    }

    fn next(&self, engine: &MagicEngine) -> Option<(usize, PlayerId, ObjectId)> {
        engine
            .rules_query()
            .optional_location(ZoneKind::Ante, None)?;
        self.players
            .iter()
            .copied()
            .enumerate()
            .find_map(|(index, player)| {
                if self.receipts.contains_key(&player) {
                    return None;
                }
                let library = engine.location(ZoneKind::Library, Some(player));
                let top = engine.rules_query().objects_in(library).last().copied()?;
                Some((index, player, top))
            })
    }

    /// Setting a life total is a gain or a loss of the difference, which
    /// replacements and prohibitions apply to (rule 119.5).
    fn life_events(&self, engine: &MagicEngine) -> Result<Vec<MagicEventKind>, EngineFault> {
        let mut events = Vec::new();
        for player in &self.players {
            if self.receipts.get(player) != Some(&true) {
                continue;
            }
            let Some(state) = engine.player(*player) else {
                continue;
            };
            let change = self
                .total
                .get()
                .checked_sub(state.life.get())
                .ok_or(EngineFault::LifeOverflow)?;
            let event = super::effect_creation::life_change_after(
                engine.rules_query(),
                *player,
                change,
                events.iter(),
            )?;
            events.extend(event);
        }
        Ok(events)
    }
}

fn total(engine: &MagicEngine, object: ObjectId) -> Option<i64> {
    let spell = engine.rules_query().stack_spell(object)?;
    let (program, _) = engine.pack.verified_program(spell.program)?;
    let ResourceSequenceKind::OptionalTopCardAnte { life_total } =
        program.all_players_resource_sequence()?
    else {
        return None;
    };
    Some(life_total)
}

#[test]
fn public_ante_progress_requires_the_exact_published_resolution() {
    use vizier_rules::Operation;

    let pack = super::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Rebirth").unwrap();
    let resolution = pack
        .abilities(card)
        .into_iter()
        .find_map(vizier_content_magic::AbilityDefinition::primary_program)
        .unwrap();
    let (program, _) = pack.verified_program(resolution).unwrap();
    assert_eq!(
        program.all_players_resource_sequence(),
        Some(ResourceSequenceKind::OptionalTopCardAnte { life_total: 20 })
    );

    let mut carried = program.clone();
    let Operation::ApplyAction {
        continuation_slot, ..
    } = &mut carried.operations[3]
    else {
        panic!("typed ante action");
    };
    *continuation_slot = Some(1);
    assert_eq!(carried.all_players_resource_sequence(), None);

    let mut additional = program.clone();
    additional
        .operations
        .insert(4, program.operations[3].clone());
    assert_eq!(additional.all_players_resource_sequence(), None);
}

pub(super) fn is_pending(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    matches!(cursor.subject, InFlightSubject::ResolutionAbility(object)
        if is_resolving(engine, object))
        && matches!(cursor.stage, InFlightStage::ValueChoice { .. })
}

pub(in crate::game) fn is_resolving(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.rules_query().is_resolving_object(object) && total(engine, object).is_some()
}

pub(in crate::game) fn progress(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Option<SemanticScalarPlayerIteration> {
    let phase = Resolution::load(engine, object).ok()?;
    let (index, expected, _) = phase.next(engine)?;
    // A later player cannot already have a receipt while an earlier eligible
    // visit is pending. Validate the observed prefix without reading any face.
    (chooser == expected
        && !phase.players[index..]
            .iter()
            .any(|player| phase.receipts.contains_key(player)))
    .then_some(SemanticScalarPlayerIteration {
        players: phase.players,
        index: u32::try_from(index).ok()?,
    })
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let stage = &cursor.stage;
    (cursor.evaluation.is_none()
        && matches!(stage, InFlightStage::ValueChoice { candidates } if candidates == &OPTIONS)
        && progress(engine, cursor.subject.object(), cursor.decision_player).is_some())
    .then_some(())
    .ok_or(EngineFault::InvalidInFlightCursor)
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    players: &[PlayerId],
    checked_total: i64,
) -> MagicOutcome {
    let Ok(phase) = Resolution::load(engine, object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if phase.total.get() != checked_total
        || players != super::evaluator::RuntimeQueries::players_in_turn_order(&engine.rules_query())
        || !phase.receipts.is_empty()
    {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let plan = super::resolution_evaluation::resolution_prefix(engine, object);
    let Some((_, chooser, _)) = phase.next(engine) else {
        return engine.finish_instant(
            meta,
            object,
            InstantResolutionEffects {
                mutations: plan.before,
                ..InstantResolutionEffects::default()
            },
        );
    };
    suspend(
        engine,
        meta,
        object,
        chooser,
        super::command::initial_mutations(plan),
    )
}

pub(super) fn after_departure(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<(BoundaryPlan, Option<ResolutionDecision>), EngineFault> {
    if !is_resolving(engine, object) {
        // The spell itself can leave the game with its owner.
        return Ok((BoundaryPlan::default(), None));
    }
    let phase = Resolution::load(engine, object)?;
    if let Some((_, chooser, _)) = phase.next(engine) {
        return Ok((BoundaryPlan::default(), Some(decision(object, chooser))));
    }
    let owner = engine.owner(object).ok_or(EngineFault::SpellOwner)?;
    let request =
        super::adventure_layout::resolved_spell_move(engine.rules_query(), object, owner)?;
    Ok((
        BoundaryPlan {
            middle: phase.life_events(engine)?,
            zone_change_batches: vec![vec![request]],
            after: vec![super::resolve::stop_resolving(engine, object)],
            ..BoundaryPlan::default()
        },
        None,
    ))
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> MagicOutcome {
    let DecisionValue::Bool(accepted) = selected else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let result = finish_visit(engine, cursor, accepted);
    result.unwrap_or_else(faulted)
}

fn finish_visit(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    accepted: bool,
) -> Result<MagicOutcome, EngineFault> {
    validate(engine, cursor)?;
    let object = cursor.subject.object();
    let phase = Resolution::load(engine, object)?;
    let (_, player, top) = phase
        .next(engine)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let mut request = None;
    if accepted {
        let ante = engine.location(ZoneKind::Ante, None);
        request = Some(
            super::zone_move::plan(engine.rules_query(), &TargetRef::Object(top), ante, player)?
                .ok_or(EngineFault::InvalidResolutionEffect)?,
        );
    }
    let before = phase.spell.choices.clone();
    let mut after = before.clone();
    let offset =
        u32::try_from(phase.receipts.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    let id = i64::from(player.0) + 1;
    after.variables.insert(
        VariableId(FIRST_RECEIPT + offset),
        (if accepted { id } else { -id }).into(),
    );
    let receipt = MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before),
        after: Box::new(after),
    };
    let mut mutations = vec![InitialMutation::Events(vec![receipt.clone()])];
    let requests: Vec<ZoneChangeRequest> = request.into_iter().collect();
    if !requests.is_empty() {
        mutations.push(InitialMutation::ZoneChanges(requests.clone()));
    }
    let (state, _) = engine.preview_initial_mutations(
        &engine.state,
        source(object),
        CauseRef::Command(cursor.meta.command_id),
        mutations.clone(),
    )?;
    let (chooser, life) = engine.query_staged_state(state, |staged| {
        let phase = Resolution::load(staged, object)?;
        Ok::<_, EngineFault>(match phase.next(staged) {
            Some((_, player, _)) => (Some(player), Vec::new()),
            None => (None, phase.life_events(staged)?),
        })
    })?;
    if let Some(chooser) = chooser {
        return Ok(suspend(
            engine,
            cursor.meta,
            object,
            chooser,
            InitialPlan {
                lifelink: Vec::new(),
                mutations,
                ..InitialPlan::default()
            },
        ));
    }
    let suspended = engine.in_flight.take();
    let outcome = engine.finish_instant_with_middle(
        cursor.meta,
        object,
        InstantResolutionEffects {
            mutations: vec![receipt],
            before_zone_change_batches: (!requests.is_empty())
                .then_some(vec![requests])
                .unwrap_or_default(),
            ..InstantResolutionEffects::default()
        },
        life,
    );
    if matches!(outcome, MagicOutcome::Faulted(_)) {
        engine.in_flight = suspended;
    }
    Ok(outcome)
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    chooser: PlayerId,
    initial: InitialPlan,
) -> MagicOutcome {
    let outcome = engine.commit_resolution_pause_initial(
        meta,
        source(object),
        initial,
        decision(object, chooser),
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        MagicOutcome::SuspendedValueChoice(
            engine.pending_value_decision().expect("stored ante choice"),
        )
    } else {
        outcome
    }
}

fn decision(object: ObjectId, chooser: PlayerId) -> ResolutionDecision {
    ResolutionDecision {
        subject: InFlightSubject::ResolutionAbility(object),
        player: chooser,
        stage: InFlightStage::ValueChoice {
            candidates: OPTIONS.to_vec(),
        },
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::default(),
    }
}

fn source(object: ObjectId) -> RulesSource {
    RulesSource::Object(ObjectReference::Live(object))
}
