use crate::EffectSpec;

pub(crate) fn assert_intrinsic_blocker_qualification_support() {
    let cases = [
        (
            "This creature can't be blocked except by Walls and/or creatures with flying.",
            EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::BlockableOnlyByWallsOrFlying,
            ),
            "static.blockable_only_by_walls_or_flying",
            "combat.blocker_qualification",
            crate::StaticRestriction::BlockableOnlyByWallsOrFlying,
        ),
        (
            "This creature can't be blocked by creatures with power 3 or greater.",
            EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::CantBeBlockedByBlockerPowerAtLeast(3),
            ),
            "static.cant_be_blocked_by_blocker_power_at_least",
            "combat.blocker_power_prohibition",
            crate::StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { minimum_power: 3 },
        ),
    ];
    for (clause, effect, syntax, mechanic, restriction) in cases {
        let card = crate::compiler_activated_tests::compile_activation_fixture(clause, "Creature");
        let ability = &card.abilities[0];
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        let _ = (syntax, mechanic);
        assert_eq!(ability.spec.effects, [effect]);
        assert_eq!(
            crate::decode_static_restriction(&ability.program),
            Ok(restriction)
        );
    }
}
