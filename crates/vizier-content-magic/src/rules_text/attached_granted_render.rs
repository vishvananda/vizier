//! Preserve a combined attached characteristic and activated-ability clause.
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer};
use crate::{
    AbilityDefId, AbilityKind, StaticObjectRelation, StaticOperation, decode_static_operation,
};

impl RulesTextRenderer<'_> {
    pub(in crate::rules_text) fn render_attached_granted_group(
        &self,
        ids: &[AbilityDefId],
    ) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
        let [stats, grant] = ids else { return Ok(None) };
        let Some(stats) = self.catalog.ability(*stats) else {
            return Ok(None);
        };
        let Some(grant) = self.catalog.ability(*grant) else {
            return Ok(None);
        };
        let ([stats_part], [grant_part]) = (
            stats.static_contributions.as_slice(),
            grant.static_contributions.as_slice(),
        ) else {
            return Ok(None);
        };
        if stats.kind != AbilityKind::Static
            || grant.kind != AbilityKind::Static
            || stats.owner != grant.owner
            || stats_part.selector != grant_part.selector
            || stats_part.condition.is_some()
            || grant_part.condition.is_some()
            || stats_part.selector.object_relation != StaticObjectRelation::AttachedToSource
        {
            return Ok(None);
        }
        let Some(program) = self.catalog.program(stats_part.program) else {
            return Ok(None);
        };
        let Ok(StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        }) = decode_static_operation(program)
        else {
            return Ok(None);
        };
        let Some(program) = self.catalog.program(grant_part.program) else {
            return Ok(None);
        };
        if !matches!(
            decode_static_operation(program),
            Ok(StaticOperation::GrantAbility {
                independent: false,
                only_if_no_rampage: false,
                ..
            })
        ) {
            return Ok(None);
        }
        Ok(Some(RulesTextBlock {
            source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
            tokens: self.render_granted_with_characteristics(grant, Some((power, toughness)))?,
        }))
    }
}
