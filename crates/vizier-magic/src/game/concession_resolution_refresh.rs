//! Revalidate a surviving resolution decision against reducer-staged departure.

use super::{EngineFault, InFlightStage, MagicCommandMeta, MagicEngine};
use crate::game::command::ResolutionDecision;
use crate::game::in_flight::InFlightAction;

pub(super) fn refresh(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    cursor: InFlightAction,
) -> Result<Option<ResolutionDecision>, EngineFault> {
    if !engine
        .rules_query()
        .player_is_playing(cursor.decision_player)
    {
        return Ok(None);
    }
    let stage = match &cursor.stage {
        InFlightStage::ObjectChoice { .. } => {
            let object = cursor.subject.object();
            let Some(candidates) = crate::game::resolution_resource_payment::current_candidates(
                engine.rules_query(),
                object,
            )
            .or_else(|| crate::game::optional_resolution::current_candidates(engine, object)) else {
                return Ok(None);
            };
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            }
        }
        InFlightStage::ObjectGroupChoice {
            kind: crate::ObjectGroupChoiceKind::CostPayment,
            ..
        } if crate::game::resolution_object_payment::mandatory(
            engine.rules_query(),
            cursor.subject.object(),
        ) =>
        {
            let Some((player, group)) = crate::game::resolution_object_payment::current_choice(
                engine,
                cursor.subject.object(),
            ) else {
                return Ok(None);
            };
            if player != cursor.decision_player || group.minimum > group.maximum {
                return Ok(None);
            }
            InFlightStage::ObjectGroupChoice {
                source: group.source,
                kind: group.kind,
                minimum: group.minimum,
                maximum: group.maximum,
                ordered: group.ordered,
                candidates: group.candidates,
            }
        }
        InFlightStage::Variables { choices, .. } => InFlightStage::Variables {
            variables: crate::game::additional_cost::counted::with_beside_x(
                engine,
                cursor.decision_player,
                cursor.subject,
                engine.expected_in_flight_variable(&cursor)?,
            ),
            choices: choices.clone(),
        },
        stage => stage.clone(),
    };
    let mut refreshed = InFlightAction::after_boundary(
        &engine.state,
        meta,
        cursor.subject,
        cursor.decision_player,
        stage,
    )?;
    // Selected mana activations are proposals, not committed taps. Retain them
    // only while their sources remain legal after departure cleanup.
    let available =
        engine.available_mana_abilities_for_subject(cursor.decision_player, cursor.subject);
    refreshed.activated_mana_abilities = cursor
        .activated_mana_abilities
        .into_iter()
        .filter(|activation| available.contains(activation))
        .collect();
    let available_special = crate::game::controlled_play::special_mana_sources(engine, &refreshed);
    refreshed.activated_special_mana = cursor
        .activated_special_mana
        .into_iter()
        .filter(|effect| available_special.contains(effect))
        .collect();
    refreshed.evaluation = cursor.evaluation;
    refreshed.refresh_hash();
    if engine.validate_in_flight_action(&refreshed).is_err() {
        return Ok(None);
    }
    Ok(Some(ResolutionDecision {
        subject: refreshed.subject,
        player: refreshed.decision_player,
        stage: refreshed.stage,
        mana_abilities: refreshed.activated_mana_abilities,
        special_mana: refreshed.activated_special_mana,
        evaluation: refreshed.evaluation,
        answers: crate::game::command::ResolutionAnswers::default(),
    }))
}
