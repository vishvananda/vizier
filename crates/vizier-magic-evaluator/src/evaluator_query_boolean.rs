//! Boolean state queries kept outside the evaluator dispatch hub.
use super::{
    EvaluationError, QueryKind, RegisterFile, RuntimeQueries, RuntimeValue, TargetRef, bool_value,
    int_value, object_value, player_value, target_value,
};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: vizier_rules::Register,
    kind: QueryKind,
    inputs: &[vizier_rules::Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    let matched = match (kind, inputs) {
        (QueryKind::AbilityActionUntaken, [ability]) => {
            queries.ability_action_untaken(super::ability_value(registers, ability.index)?)
        }
        (QueryKind::DepartedObjectHadCounters, [object]) => {
            queries.departed_object_had_counters(object_value(registers, object.index)?)
        }
        (
            QueryKind::ObjectIsTapped
            | QueryKind::ObjectIsSuspected
            | QueryKind::ObjectIsSnow
            | QueryKind::ObjectIsSuspended,
            [object],
        ) => {
            let object = object_value(registers, object.index)?;
            match kind {
                QueryKind::ObjectIsTapped => queries.object_is_tapped(object),
                QueryKind::ObjectIsSuspected => queries.object_is_suspected(object),
                QueryKind::ObjectIsSuspended => queries.object_is_suspended(object),
                QueryKind::ObjectIsSnow => queries.object_is_snow(object),
                _ => unreachable!("object state query matched another kind"),
            }
        }
        (QueryKind::PlayerControlsOwnCommander, [player]) => {
            queries.player_controls_own_commander(player_value(registers, player.index)?)
        }
        (QueryKind::PlayerLifeMayBecome, [player, total]) => queries.player_life_may_become(
            player_value(registers, player.index)?,
            int_value(registers, total.index)?,
        ),
        (QueryKind::PlayerControlsSnowSwamp, [player]) => {
            queries.player_controls_snow_swamp(player_value(registers, player.index)?)
        }
        (
            QueryKind::ControlledPermanentThreshold,
            [
                incoming,
                controller,
                kind_tag,
                basic_only,
                exclude_source,
                minimum,
                count,
            ],
        ) => {
            let TargetRef::Object(incoming) = target_value(registers, incoming.index)? else {
                return Err(EvaluationError::InvalidObjectReference);
            };
            let threshold = vizier_content_magic::EntryPermanentThreshold::from_operands(
                int_value(registers, kind_tag.index)?,
                bool_value(registers, basic_only.index)?,
                bool_value(registers, exclude_source.index)?,
                bool_value(registers, minimum.index)?,
                int_value(registers, count.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
            queries.controlled_permanents_meet_threshold(
                *incoming,
                player_value(registers, controller.index)?,
                threshold,
            )
        }
        (QueryKind::TargetIsSnow, [target]) => {
            queries.target_is_snow(target_value(registers, target.index)?)
        }
        _ => return Ok(false),
    }
    .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Bool(matched));
    Ok(true)
}
