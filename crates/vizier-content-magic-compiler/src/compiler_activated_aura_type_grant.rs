use crate::{
    EffectRecipient, EffectSpec, GrantedKeyword, ObjectRelationKind, RelatedObjectSetSelector,
};

pub(crate) fn effects(keyword: GrantedKeyword) -> (Vec<EffectSpec>, &'static str, &'static str) {
    (
        vec![EffectSpec::RelatedObjectsGainKeyword {
            keyword,
            selector: RelatedObjectSetSelector {
                subject: EffectRecipient::AttachedObject,
                relation: ObjectRelationKind::SharesCreatureType,
                filters: Vec::new(),
            },
        }],
        "activated.attached_creature_type_keyword_grant",
        "continuous.attached_creature_type_keyword_grant_until_end_of_turn",
    )
}

#[cfg(test)]
#[path = "compiler_activated_aura_type_grant_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::compiles_attached_and_shared_creature_type_keyword_grant();
}
