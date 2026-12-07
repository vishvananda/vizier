//! Render a source counter after a death or sacrifice observation.

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, ZoneChangeReasonFilter,
};

use super::controlled_entry_counter_render::{
    append_observed_permanent, append_source_placement, plain_zone_counter_trigger,
};
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use TriggerControllerScope::{Any, OpponentOfSourceController, SourceController};

    let invalid = || RulesTextErrorKind::InvalidProgramShape("fixed departure source counters");
    let trigger = plain_zone_counter_trigger(ability).ok_or_else(invalid)?;
    let filter = trigger.object_filter.as_ref().ok_or_else(invalid)?;
    if trigger.from_zone != Some(AbilityZone::Battlefield) || !ability.targets.is_empty() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if super::death_group_render::append_prefix(&mut output, catalog, ability)? {
        output.text(", ");
        append_source_placement(&mut output, catalog, face, ability).ok_or_else(invalid)?;
        return Ok(output.finish());
    }
    match (
        trigger.zone_change_reason,
        trigger.to_zone,
        trigger.controller_scope,
    ) {
        (ZoneChangeReasonFilter::Any, Some(AbilityZone::Graveyard), controller) => {
            output.text("Whenever ");
            append_observed_permanent(&mut output, catalog, filter, trigger.exclude_source)
                .ok_or_else(invalid)?;
            output.text(match controller {
                Any => "",
                SourceController => " you control",
                OpponentOfSourceController => " an opponent controls",
                _ => return Err(invalid()),
            });
            let dies = matches!(filter, TargetPredicate::PermanentTypes(types) if types.iter().all(|kind| {
                catalog.registries.card_types.get(*kind).is_some_and(|kind| {
                    matches!(kind.external_id.as_str(), "Creature" | "Planeswalker")
                })
            })) || matches!(filter, TargetPredicate::PermanentSubtypes(_));
            output.text(if dies {
                " dies, "
            } else {
                " is put into a graveyard from the battlefield, "
            });
        }
        (ZoneChangeReasonFilter::Sacrifice, None, SourceController) => {
            output.text("Whenever you sacrifice ");
            append_observed_permanent(&mut output, catalog, filter, trigger.exclude_source)
                .ok_or_else(invalid)?;
            output.text(", ");
        }
        _ => return Err(invalid()),
    }
    append_source_placement(&mut output, catalog, face, ability).ok_or_else(invalid)?;
    Ok(output.finish())
}
