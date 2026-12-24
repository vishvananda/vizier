#[test]
fn opposing_creature_caster_payment_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "opposing caster pays",
            include_bytes!("testdata/generic-opposing-caster-paid.mtg"),
            include_str!("testdata/generic-opposing-caster-paid.check"),
        ),
        (
            "opposing caster declines",
            include_bytes!("testdata/generic-opposing-caster-declined.mtg"),
            include_str!("testdata/generic-opposing-caster-declined.check"),
        ),
        (
            "opposing caster cannot use observer mana",
            include_bytes!("testdata/generic-opposing-caster-short.mtg"),
            "illegal;\n",
        ),
        (
            "opponent casts a noncreature spell",
            include_bytes!("testdata/generic-opposing-caster-noncreature.mtg"),
            include_str!("testdata/generic-opposing-caster-noncreature.check"),
        ),
        (
            "controller casts a creature spell",
            include_bytes!("testdata/generic-opposing-caster-controller.mtg"),
            include_str!("testdata/generic-opposing-caster-controller.check"),
        ),
    ]);
}

#[test]
fn opposing_caster_damage_keeps_its_source_and_prevention() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "caster pays to avoid damage",
            include_bytes!("testdata/generic-opposing-damage-paid.mtg"),
            include_str!("testdata/generic-opposing-damage-paid.check"),
        ),
        (
            "caster declines and takes damage",
            include_bytes!("testdata/generic-opposing-damage-declined.mtg"),
            include_str!("testdata/generic-opposing-damage-declined.check"),
        ),
        (
            "damage prevention",
            include_bytes!("testdata/generic-opposing-damage-prevented.mtg"),
            include_str!("testdata/generic-opposing-damage-prevented.check"),
        ),
        (
            "source has left the battlefield",
            include_bytes!("testdata/generic-opposing-damage-source-gone.mtg"),
            include_str!("testdata/generic-opposing-damage-source-gone.check"),
        ),
    ]);
}
