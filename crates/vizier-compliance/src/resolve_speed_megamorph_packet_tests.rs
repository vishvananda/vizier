//! These cards compose existing chosen-type grants, modes, speed, costs and
//! face-down owners. No representation or recipient mapping changes are made.
//! The set IDs are set.ONS.steely-resolve, set.ARB.soul-manipulation,
//! set.DFT.{starting-column,avishkar-raceway,amonkhet-raceway} and
//! set.DTK.{marang-river-skeleton,gudul-lurker,stormcrag-elemental}.
//! Their foundation links cover positive/negative chosen-type, shroud, modal,
//! speed, cost and face-down boundaries. `PlayerView` tests exercise issued
//! actions, both recipients and view wire round trips at each continuation.
//! `resolve_target_legality` and `resolution_evaluation_context` share the existing
//! modal/splice target binding; `foundation.effects.modal_counter_return_partial_target`
//! proves that a departed first-mode target cannot suppress another legal mode.
//! The recipient tests are source-bound to base a49e20dc7dde8f3dc13cb01911a28c0744768fd8.
//! Source-bound evidence certifies this checkout; unified integration admission
//! remains unverified. Retain the speed tests' slow timings for the owner.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

const SOURCES: [&str; 8] = [
    include_str!("../../../compliance/cases/sets/ONS/steely-resolve.mtg"),
    include_str!("../../../compliance/cases/sets/ARB/soul-manipulation.mtg"),
    include_str!("../../../compliance/cases/sets/DFT/starting-column.mtg"),
    include_str!("../../../compliance/cases/sets/DFT/avishkar-raceway.mtg"),
    include_str!("../../../compliance/cases/sets/DFT/amonkhet-raceway.mtg"),
    include_str!("testdata/marang-river-skeleton-review.mtg"),
    include_str!("../../../compliance/cases/sets/DTK/gudul-lurker.mtg"),
    include_str!("../../../compliance/cases/sets/DTK/stormcrag-elemental.mtg"),
];
fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Steely Resolve",
            "Cylian Elf",
            "Cabal Evangel",
            "Feral Instinct",
            "Balduvian Bears",
            "Devoted Hero",
            "Dwarven Trader",
            "Soul Manipulation",
            "Starting Column",
            "Craw Wurm",
            "Mending Touch",
            "Spatial Contortion",
            "Archivist",
            "Onyx Goblet",
            "Urza's Bauble",
            "Avishkar Raceway",
            "Amonkhet Raceway",
            "Marang River Skeleton",
            "Gudul Lurker",
            "Stormcrag Elemental",
            "Wastes",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}
fn run(source: &str, legal: bool, path: ExecutionPath) -> ExecutedFixture {
    let parsed = parse_input(source, "resolve-speed-megamorph-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}\n{source}"));
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{path:?}: {:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}\n{source}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    }
    result
}
fn facts(result: &ExecutedFixture, source: &str, expected: &[&str]) {
    let parsed = parse_input(source, "observed-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let text = serialize_observation(&observe(result, &input).unwrap()).unwrap();
    let diagnostic = text
        .lines()
        .filter(|line| {
            line.contains(".zone =")
                || line.contains(".cards_drawn")
                || line.contains(".tapped")
                || line.contains(".life")
                || line.contains(".library.objects")
                || line.contains(".hand.objects")
        })
        .collect::<Vec<_>>()
        .join("\n");
    for fact in expected {
        assert!(
            text.lines().any(|line| line == *fact),
            "missing {fact}\n{diagnostic}"
        );
    }
}
fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn steely_resolve_rejects_only_the_protected_target() {
    let source = SOURCES[0];
    run(source, false, ExecutionPath::Native);
    let prefix = source.replace(
        "  A cast \"Feral Instinct\" as $elf_spell targeting $elf;",
        "",
    );
    let result = run(&prefix, true, ExecutionPath::Native);
    facts(
        &result,
        &prefix,
        &[
            "$resolve.zone = battlefield;",
            "$human.power = 3;",
            "$elf.power = 2;",
        ],
    );
    let other_type = source.replace("choice 0 = Elf", "choice 0 = Goblin");
    let result = run(&other_type, true, ExecutionPath::Native);
    facts(
        &result,
        &other_type,
        &["$elf.power = 3;", "$human.power = 3;"],
    );
}

fn soul_manipulation_each_mode_has_its_own_targets() {
    let source = SOURCES[1];
    let result = run(source, true, ExecutionPath::Native);
    facts(
        &result,
        source,
        &[
            "$pending.zone = B.graveyard;",
            "$grave_creature.zone = A.hand;",
        ],
    );
    let first = source
        .replace("[mode 1, mode 2]", "[mode 1]")
        .replace(" target_group 2 = [$grave_creature];", "");
    let result = run(&first, true, ExecutionPath::Native);
    facts(
        &result,
        &first,
        &[
            "$pending.zone = B.graveyard;",
            "$grave_creature.zone = A.graveyard;",
        ],
    );
    let second = source
        .replace("[mode 1, mode 2]", "[mode 2]")
        .replace(" target_group 1 = [$pending];", "")
        .replace("target_group 2", "target_group 1");
    let result = run(&second, true, ExecutionPath::Native);
    facts(
        &result,
        &second,
        &[
            "$pending.zone = battlefield;",
            "$grave_creature.zone = A.hand;",
        ],
    );
}

fn soul_manipulation_refuses_wrong_domains_and_empty_modes() {
    let source = SOURCES[1];
    let before_resolution = source.replace("  B pass priority; A pass priority;", "");
    for negative in [
        before_resolution.replace("[mode 1, mode 2]", "[]"),
        before_resolution.replace("\"Balduvian Bears\"", "\"Mind Stone\""),
        before_resolution.replace(
            "owner = A; zone = A.graveyard;",
            "owner = B; zone = B.graveyard;",
        ),
        before_resolution.replace("\"Dwarven Trader\"", "\"Mind Stone\""),
    ] {
        run(&negative, false, ExecutionPath::Native);
    }
}

fn starting_column_allows_discarding_a_newly_drawn_card() {
    let source = SOURCES[2];
    // Three turn draws remove the top cards; reserve6 is then drawn by the ability.
    let drawn = source.replace("choice 0 = $discard", "choice 0 = $reserve6");
    let result = run(&drawn, true, ExecutionPath::Native);
    facts(
        &result,
        &drawn,
        &["$reserve6.zone = A.graveyard;", "$discard.zone = A.hand;"],
    );
}

fn raceway_cases_pay_costs_and_grant_haste() {
    for source in &SOURCES[3..5] {
        run(source, true, ExecutionPath::Native);
    }
}

fn max_speed_activations_refuse_below_four() {
    for (index, body) in [
        (2, "A activate $column ability printed 3;"),
        (
            3,
            "A play $raceway; A activate $raceway ability printed 3 choosing { discard = $discard; };",
        ),
        (
            4,
            "A play $raceway; A cast $creature; A activate $raceway ability printed 3 targeting $creature;",
        ),
    ] {
        run(&actions(SOURCES[index], body), false, ExecutionPath::Native);
    }
}

fn megamorph_cases_restore_the_printed_card_with_a_counter() {
    for source in &SOURCES[5..] {
        run(source, true, ExecutionPath::Native);
    }
}

fn megamorph_face_down_is_two_two_and_turn_up_requires_the_printed_cost() {
    for (index, ability, mana, underpaid) in [
        (5, 2, "black: 10", "black: 6"),
        (6, 2, "blue: 4", "blue: 3"),
        (7, 2, "red: 9", "red: 8"),
    ] {
        let source = actions(
            SOURCES[index],
            &format!("A activate $morph ability printed {ability};"),
        );
        let result = run(&source, true, ExecutionPath::Native);
        facts(
            &result,
            &source,
            &[
                "$morph.face_down = true;",
                "$morph.power = 2;",
                "$morph.toughness = 2;",
            ],
        );
        let source = actions(
            &source.replace(mana, underpaid),
            &format!(
                "A activate $morph ability printed {ability}; A activate $morph ability printed {ability};"
            ),
        );
        run(&source, false, ExecutionPath::Native);
    }
}

fn gudul_lurker_is_blockable_face_down_and_unblockable_face_up() {
    let source = SOURCES[6].replace("  A activate $morph ability printed 2;\n", "");
    let blocked = source.replace("B block [];", "B block [$blocker -> $unblockable];");
    run(&blocked, false, ExecutionPath::Native);
    let face_down = actions(&SOURCES[6].replace("  mana A = { blue: 4 };", "  mana A = { blue: 4 };\n  card \"Island\" as $draw { owner = A; zone = A.library; }\n  card \"Island\" as $b_draw { owner = B; zone = B.library; }"), "A activate $morph ability printed 2; A attack [] at B; B attack [] at A; A attack [$morph] at B hold; B block [$blocker -> $morph];");
    run(&face_down, true, ExecutionPath::Native);
}

fn regeneration_is_consumed_by_one_destruction() {
    let source = actions(
        SOURCES[5],
        "A activate $regenerator ability printed 1; A cast @destroy as $first targeting $regenerator; A cast @destroy as $second targeting $regenerator;",
    );
    let result = run(&source, true, ExecutionPath::Native);
    facts(&result, &source, &["$regenerator.zone = A.graveyard;"]);
}

fn steely_resolve_shroud_applies_to_both_players_and_to_abilities() {
    for source in [
        SOURCES[0].to_owned(),
        SOURCES[0].replace("owner = B; controller = B;", "owner = A; controller = A;"),
    ] {
        run(&source, false, ExecutionPath::Native);
    }
    let source = SOURCES[0].replace("state {", "definitions { card @device { name = \"Generic Targeting Device\"; types = [artifact]; oracle_text = \"{0}: Target creature gets +1/+1 until end of turn.\"; } } state {")
        .replace("state {", "state { card @device as $device { owner = A; controller = A; zone = battlefield; }");
    let source = actions(
        &source,
        "A cast $resolve; A choose for $resolve choice 0 = Elf; A activate $device ability printed 1 targeting $human; A activate $device ability printed 1 targeting $elf;",
    );
    run(&source, false, ExecutionPath::Native);
}

fn steely_resolve_grant_ends_when_the_enchantment_departs() {
    let source = SOURCES[0].replace("state {", "definitions { card @destroy { name = \"Generic Enchantment Removal\"; types = [instant]; abilities { spell destroy_target card_type enchantment; } } } state {");
    let source = actions(
        &source,
        "A cast $resolve; A choose for $resolve choice 0 = Elf; A cast @destroy as $destroy targeting $resolve; A cast \"Feral Instinct\" as $elf_spell targeting $elf;",
    );
    let result = run(&source, true, ExecutionPath::Native);
    facts(
        &result,
        &source,
        &["$resolve.zone = A.graveyard;", "$elf.power = 3;"],
    );
}

fn starting_column_can_pay_all_five_colored_mana_costs() {
    let source = SOURCES[2].replace("definitions {", "definitions { card @all_colors { name = \"Generic Five Colors Payment\"; types = [enchantment]; mana_cost = [colored white 1, colored blue 1, colored black 1, colored red 1, colored green 1]; }")
        .replace("state {", "state { card \"Starting Column\" as $mana3 { owner = A; controller = A; zone = battlefield; } card \"Starting Column\" as $mana4 { owner = A; controller = A; zone = battlefield; } card \"Starting Column\" as $mana5 { owner = A; controller = A; zone = battlefield; }");
    let source = actions(&source, "A cast @all_colors as $payment;");
    let result = run(&source, true, ExecutionPath::Native);
    facts(
        &result,
        &source,
        &[
            "$payment.zone = battlefield;",
            "$column.tapped = true;",
            "$mana_column.tapped = true;",
            "$mana3.tapped = true;",
            "$mana4.tapped = true;",
            "$mana5.tapped = true;",
        ],
    );
}

fn steely_resolve_recipient_actions_and_replay() {
    run(SOURCES[0], false, ExecutionPath::PlayerView);
}

fn soul_manipulation_recipient_actions_and_replay() {
    run(SOURCES[1], true, ExecutionPath::PlayerView);
}

fn starting_column_recipient_actions_and_replay() {
    run(SOURCES[2], true, ExecutionPath::PlayerView);
}

fn avishkar_raceway_recipient_actions_and_replay() {
    run(SOURCES[3], true, ExecutionPath::PlayerView);
}

fn amonkhet_raceway_recipient_actions_and_replay() {
    run(SOURCES[4], true, ExecutionPath::PlayerView);
}

fn marang_river_skeleton_recipient_actions_and_replay() {
    run(SOURCES[5], true, ExecutionPath::PlayerView);
}

fn gudul_lurker_recipient_actions_and_replay() {
    run(SOURCES[6], true, ExecutionPath::PlayerView);
}

fn stormcrag_elemental_recipient_actions_and_replay() {
    run(SOURCES[7], true, ExecutionPath::PlayerView);
}

fn soul_manipulation_resolves_the_other_mode_after_a_target_departs() {
    let source = SOURCES[1].replace("state {", "definitions { card @counter { name = \"Generic Counter\"; types = [instant]; oracle_text = \"Counter target spell.\"; } card @return { name = \"Generic Graveyard Return\"; types = [instant]; oracle_text = \"Return target creature card from your graveyard to your hand.\"; } } state {");
    for extra in [
        "A cast @counter as $extra targeting $pending;",
        "A cast @return as $extra targeting $grave_creature;",
    ] {
        let source = actions(
            &source,
            &format!(
                "B cast \"Balduvian Bears\" as $pending hold; B pass priority; A cast $soul hold choosing {{ mode_group 1 = [mode 1, mode 2]; target_group 1 = [$pending]; target_group 2 = [$grave_creature]; }}; {extra}"
            ),
        );
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = run(&source, true, path);
            facts(
                &result,
                &source,
                &[
                    "$pending.zone = B.graveyard;",
                    "$grave_creature.zone = A.hand;",
                ],
            );
        }
    }
}

fn negative_domains_and_speed_restrictions_use_recipient_actions() {
    run(SOURCES[0], false, ExecutionPath::PlayerView);
    let source = SOURCES[1].replace("  B pass priority; A pass priority;", "");
    for source in [
        source.replace("[mode 1, mode 2]", "[]"),
        source.replace("\"Balduvian Bears\"", "\"Mind Stone\""),
        source.replace(
            "owner = A; zone = A.graveyard;",
            "owner = B; zone = B.graveyard;",
        ),
    ] {
        run(&source, false, ExecutionPath::PlayerView);
    }
    for (index, body) in [
        (2, "A activate $column ability printed 3;"),
        (
            3,
            "A play $raceway; A activate $raceway ability printed 3 choosing { discard = $discard; };",
        ),
        (
            4,
            "A play $raceway; A cast $creature; A activate $raceway ability printed 3 targeting $creature;",
        ),
    ] {
        reject_recipient(&actions(SOURCES[index], body));
    }
}

fn reject_recipient(source: &str) {
    let parsed = parse_input(source, "recipient-negative.mtg").unwrap();
    let count = parsed.actions.len();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let mut prefix = elaborate_input(parsed.clone(), &pack).unwrap();
    let fixture = build_fixture(&prefix, pack.clone()).unwrap();
    prefix.actions.pop();
    let result = execute_fixture_with_path(fixture, &prefix, ExecutionPath::PlayerView).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert_eq!(result.report.outcomes.len(), count - 1);
    assert!(result.report.replay_checked);
    let input = elaborate_input(parsed, &pack).unwrap();
    match execute_fixture_with_path(
        build_fixture(&input, pack).unwrap(),
        &input,
        ExecutionPath::PlayerView,
    ) {
        Ok(result) => {
            assert_eq!(result.report.category, CaseCategory::Illegal);
            assert_eq!(result.report.outcomes.len(), count);
        }
        Err(error) => {
            assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
        }
    }
}

fn speed_cases_assert_drawn_cards_and_untouched_library_cards() {
    for (index, drawn) in [(2, 3), (3, 2), (4, 2)] {
        let result = run(SOURCES[index], true, ExecutionPath::Native);
        facts(
            &result,
            SOURCES[index],
            &[
                &format!("A.cards_drawn = {drawn};"),
                "$reserve6.zone = A.hand;",
                "$reserve5.zone = A.library;",
            ],
        );
    }
}

/// Retain these assertions in the approved compliance adapter conformance test.
pub(crate) fn run_packet_regressions() {
    steely_resolve_rejects_only_the_protected_target();
    soul_manipulation_each_mode_has_its_own_targets();
    soul_manipulation_refuses_wrong_domains_and_empty_modes();
    starting_column_allows_discarding_a_newly_drawn_card();
    raceway_cases_pay_costs_and_grant_haste();
    max_speed_activations_refuse_below_four();
    megamorph_cases_restore_the_printed_card_with_a_counter();
    megamorph_face_down_is_two_two_and_turn_up_requires_the_printed_cost();
    gudul_lurker_is_blockable_face_down_and_unblockable_face_up();
    regeneration_is_consumed_by_one_destruction();
    steely_resolve_shroud_applies_to_both_players_and_to_abilities();
    steely_resolve_grant_ends_when_the_enchantment_departs();
    starting_column_can_pay_all_five_colored_mana_costs();
    steely_resolve_recipient_actions_and_replay();
    soul_manipulation_recipient_actions_and_replay();
    starting_column_recipient_actions_and_replay();
    avishkar_raceway_recipient_actions_and_replay();
    amonkhet_raceway_recipient_actions_and_replay();
    marang_river_skeleton_recipient_actions_and_replay();
    gudul_lurker_recipient_actions_and_replay();
    stormcrag_elemental_recipient_actions_and_replay();
    soul_manipulation_resolves_the_other_mode_after_a_target_departs();
    negative_domains_and_speed_restrictions_use_recipient_actions();
    speed_cases_assert_drawn_cards_and_untouched_library_cards();
}
