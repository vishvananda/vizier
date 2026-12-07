//! The second cascade mana-value test applies to the chosen spell face.
use super::super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, StackChoices};
use vizier_core::{ObjectId, PlayerId};

const FRONT: ModeId = ModeId(70_285_001);
const OTHER: ModeId = ModeId(70_285_002);

fn alternate(engine: &MagicEngine, card: ObjectId) -> bool {
    engine.card_definition(card).is_some_and(|id| {
        engine.pack.modal_back_face(id).is_some()
            || engine.pack.split_halves(id).is_some()
            || super::super::adventure_layout::spell_face(&engine.pack, id).is_some()
    })
}

fn preview(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    card: ObjectId,
    mode: ModeId,
) -> Option<(MagicEngine, InFlightSubject, StackChoices)> {
    let id = engine.card_definition(card)?;
    let back = mode == OTHER && engine.pack.modal_back_face(id).is_some();
    let subject = if back {
        InFlightSubject::CastBack(card)
    } else {
        InFlightSubject::Cast(card)
    };
    let mut view = engine.clone();
    let mut cursor =
        InFlightAction::for_subject_modes(&engine.state, meta, subject, 1, 1, vec![mode]).ok()?;
    cursor.evaluation = super::super::resolution_evaluation::discover_evaluation(engine);
    let mut choices = StackChoices::default();
    if let Some(halves) = engine.pack.split_halves(id) {
        cursor.cast_face = Some(halves[usize::from(mode == OTHER)]);
    } else if super::super::adventure_layout::spell_face(&engine.pack, id).is_some() {
        choices
            .modes
            .push(ModeId(if mode == OTHER { 2 } else { 1 }));
    }
    cursor.begin_payment(choices.clone()).ok()?;
    view.in_flight = Some(cursor);
    Some((view, subject, choices))
}

fn permitted(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
    choices: &StackChoices,
) -> bool {
    let card = subject.object();
    let back = matches!(subject, InFlightSubject::CastBack(_));
    if back
        && engine
            .card_definition(card)
            .and_then(|id| engine.pack.modal_back_face(id))
            .is_none_or(|face| engine.pack.is_land_face(face))
    {
        return false;
    }
    super::casting::selected_face_allowed(engine, card, back, player)
        && engine.additional_costs_have_completion(player, subject, choices)
        && (engine.subject_can_pay(player, subject, choices)
            || engine
                .spell_payment_options_with_static_modifiers(subject, choices)
                .is_some_and(|options| {
                    options.iter().any(|(requirements, _, life)| {
                        super::super::life_paid_mana::can_pay_life(engine, player, u64::from(*life))
                            && (engine
                                .auto_source_plan(player, card, requirements)
                                .is_some()
                                || engine.can_pay_with_special_sources(
                                    player,
                                    subject,
                                    requirements,
                                ))
                    })
                }))
        && if engine
            .ability_for_subject(subject)
            .is_some_and(|ability| ability.mode_choice.is_some())
        {
            engine.modal_ability_has_completion(subject)
        } else {
            super::super::actions::target_groups_have_completion(
                &engine.legal_target_groups_for_subject_with_choices(subject, choices),
            )
        }
}

fn legal_modes(engine: &MagicEngine, card: ObjectId, player: PlayerId) -> Vec<ModeId> {
    let mut meta = engine.in_flight.as_ref().map_or(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: vizier_core::ClientCommandId(0),
            actor: vizier_core::ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: super::super::CommandOrigin::Player,
        },
        |cursor| cursor.meta,
    );
    meta.player = player;
    meta.actor = vizier_core::ActorId(u64::from(player.0));
    [FRONT, OTHER]
        .into_iter()
        .filter(|mode| {
            preview(engine, meta, card, *mode)
                .is_some_and(|(view, subject, choices)| permitted(&view, subject, player, &choices))
        })
        .collect()
}

pub(super) fn has_completion(engine: &MagicEngine, card: ObjectId, player: PlayerId) -> bool {
    if alternate(engine, card) {
        !legal_modes(engine, card, player).is_empty()
    } else {
        permitted(
            engine,
            InFlightSubject::Cast(card),
            player,
            &StackChoices::default(),
        )
    }
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    card: ObjectId,
) -> MagicOutcome {
    if !alternate(engine, card) {
        let parent = super::super::resolution_evaluation::discover_evaluation(engine);
        let outcome = engine.begin_cast_with_face_choice(meta, card, StackChoices::default());
        retain(engine, parent);
        return outcome;
    }
    let modes = legal_modes(engine, card, meta.player);
    if modes.len() == 1 {
        return announce(engine, meta, card, modes[0]);
    }
    let cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(card),
        1,
        1,
        modes,
    ) {
        Ok(mut cursor) => {
            cursor.evaluation = super::super::resolution_evaluation::discover_evaluation(engine);
            cursor.refresh_hash();
            cursor
        }
        Err(error) => return super::super::command::faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || super::super::command::faulted(super::super::EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(in crate::game) fn expected_modes(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<Vec<ModeId>> {
    let InFlightStage::Modes { modes, .. } = &cursor.stage else {
        return None;
    };
    if modes.is_empty() || !modes.iter().all(|mode| [FRONT, OTHER].contains(mode)) {
        return None;
    }
    let InFlightSubject::Cast(card) = cursor.subject else {
        return None;
    };
    super::cast_context(engine, card, cursor.decision_player)?;
    Some(legal_modes(engine, card, cursor.decision_player))
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    selections: &[ModeId],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    expected_modes(engine, cursor)?;
    let card = cursor.subject.object();
    let [mode] = selections else {
        return Some(super::super::command::rejected(
            super::super::CommandRejection::IllegalModeDecision,
        ));
    };
    Some(announce(engine, meta, card, *mode))
}

fn announce(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    card: ObjectId,
    mode: ModeId,
) -> MagicOutcome {
    let Some((view, subject, choices)) = preview(engine, meta, card, mode) else {
        return super::super::command::faulted(super::super::EngineFault::DecisionRouting);
    };
    let parent = super::super::resolution_evaluation::discover_evaluation(engine);
    let face = view.in_flight.as_ref().and_then(|cursor| cursor.cast_face);
    engine.in_flight = view.in_flight;
    let outcome = engine.begin_cast_selected_face(
        meta,
        card,
        matches!(subject, InFlightSubject::CastBack(_)),
        choices,
        false,
    );
    if let Some(cursor) = engine
        .in_flight
        .as_mut()
        .filter(|cursor| cursor.subject == subject)
        && face.is_some()
    {
        cursor.cast_face = face;
        cursor.refresh_hash();
    }
    retain(engine, parent);
    outcome
}

fn retain(engine: &mut MagicEngine, evaluation: Option<crate::state::ProgramEvaluation>) {
    if let Some(evaluation) = evaluation
        && let Some(cursor) = &mut engine.in_flight
    {
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
    }
}

pub(in crate::game) fn labels(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> std::collections::BTreeMap<u32, String> {
    let Some(modes) = expected_modes(engine, cursor) else {
        return std::collections::BTreeMap::new();
    };
    let Some(card) = engine
        .card_definition(cursor.subject.object())
        .and_then(|id| engine.pack.catalog().card(id))
    else {
        return std::collections::BTreeMap::new();
    };
    modes
        .into_iter()
        .filter_map(|mode| {
            let face = engine
                .pack
                .catalog()
                .face(*card.faces.get(usize::from(mode == OTHER))?)?;
            let name = engine
                .pack
                .catalog()
                .registries
                .card_names
                .get(face.name)?
                .external_id
                .clone();
            Some((mode.0, name))
        })
        .collect()
}
