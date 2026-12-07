use crate::{AbilityAst, EffectSpec};

pub(crate) fn enters_tapped(threshold: Option<i64>) -> (AbilityAst, &'static str, &'static str) {
    enters_tapped_unless(
        threshold.map(vizier_content_magic::EntryTapException::AnyPlayerLifeAtMost),
    )
}

pub(crate) fn enters_tapped_unless(
    unless: Option<vizier_content_magic::EntryTapException>,
) -> (AbilityAst, &'static str, &'static str) {
    use vizier_content_magic::EntryTapException;

    (
        AbilityAst::StaticEffects {
            active_zones: vec![crate::AbilityZone::Battlefield],
            effects: vec![EffectSpec::EntersTapped { unless }],
            duration: Some(crate::EffectDuration::WhileSource),
        },
        "static.enters_tapped",
        match unless {
            None => "replacement.enters_tapped",
            Some(EntryTapException::AnyPlayerLifeAtMost(_)) => {
                "replacement.enters_tapped_unless_any_player_life_at_most"
            }
            Some(EntryTapException::OpponentsAtLeast(_)) => {
                "replacement.enters_tapped_unless_opponents_at_least"
            }
            Some(EntryTapException::ControlledPermanentThreshold(_)) => {
                "replacement.enters_tapped_unless_controlled_permanent_threshold"
            }
        },
    )
}
