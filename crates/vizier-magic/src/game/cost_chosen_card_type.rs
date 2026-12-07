//! Source-selected card-type spell reductions use the recorded entry choice.
use super::MagicEngine;
use crate::state::CurrentCharacteristics;
use crate::state::{
    CHOSEN_CARD_TYPE_DESIGNATION, Duration, ObjectRole, RuleTag, RulesSource, TypedValue,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn matches(
    engine: &MagicEngine,
    source: ObjectId,
    spell: &CurrentCharacteristics,
    caster: Option<PlayerId>,
) -> bool {
    let Some(player) = caster.or(spell.controller) else {
        return false;
    };
    if engine.controller(source) != Some(player)
        || !engine.state.objects().get(source).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        })
    {
        return false;
    }
    let Some(object) = engine.state.objects().get(source) else {
        return false;
    };
    let mut chosen = None;
    for designation in &object.designations {
        if designation.kind != CHOSEN_CARD_TYPE_DESIGNATION {
            continue;
        }
        if chosen.is_some()
            || designation.slot != 0
            || designation.duration != Duration::Permanent
            || designation.source != RulesSource::Rule(RuleTag(48))
        {
            return false;
        }
        let TypedValue::CardType(card_type) = &designation.value else {
            return false;
        };
        chosen = Some(*card_type);
    }
    chosen.is_some_and(|card_type| spell.type_line.card_types.contains(&card_type))
}
