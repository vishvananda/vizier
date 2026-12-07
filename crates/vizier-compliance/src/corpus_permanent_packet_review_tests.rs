//! Review evidence for the existing permanent-target, combat and Endure shapes.
//!
//! The set cases compose the ordinary target/destruction and counter-prevention
//! owners, activated payments and cleanup, combat keywords, Endure choices,
//! temporary-exile links and entry scry. No representation or recipient mapping
//! changes. Positive cases are the eight assigned set IDs; the tests below add
//! negative targets, payments, timing, blockers and source-departure boundaries.
//! Recipient admission remains unverified on this pre-cutover base.

const BRAMBLE: &str = include_str!("testdata/bramblecrush-legacy-review.mtg");
const VOID: &str = include_str!("testdata/void-rend-legacy-review.mtg");
const ETERNAL: &str = include_str!("testdata/merciless-eternal-probe.mtg");
const NURTURER: &str = include_str!("../../../compliance/cases/sets/TDM/kin-tree-nurturer.mtg");
const OUTRIDER: &str = include_str!("testdata/sandskitter-outrider-probe.mtg");
const CARVER: &str = include_str!("../../../compliance/cases/sets/TDM/dusyut-earthcarver.mtg");
const VONA: &str = include_str!("testdata/vona-butcher-of-magan-probe.mtg");
const PRISON: &str = include_str!("testdata/prison-realm-probe.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run_cases(cases: &[(String, u8, &[&str])]) {
    let sources = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (index, (source, code, facts)) in cases.iter().enumerate() {
        let result = execute(
            source.as_bytes(),
            "permanent-packet-review",
            crate::ExecutionPath::Native,
        );
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, *code, "case {index}: {output}");
        for fact in *facts {
            assert!(
                output.contains(fact),
                "case {index}: missing {fact}: {output}"
            );
        }
    }
}

pub(crate) fn parsed_destruction_foundations_cover_target_types_costs_and_turn_restriction() {
    run_cases(&[
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/destroy-noncreature-permanent.mtg"
            )
            .into(),
            0,
            &[
                "$artifact.zone = B.graveyard;",
                "$enchantment.zone = B.graveyard;",
                "$land.zone = B.graveyard;",
                "$walker.zone = B.graveyard;",
            ],
        ),
        (
            include_str!("testdata/controller-turn-nonland-destruction-probe.mtg").into(),
            0,
            &[
                "$subject.tapped = true;",
                "A.life = 3;",
                "$target.zone = B.graveyard;",
            ],
        ),
        (
            include_str!("testdata/controller-turn-destruction-rejects-opponent-turn-probe.mtg")
                .into(),
            1,
            &[],
        ),
    ]);
}

pub(crate) fn bramblecrush_excludes_every_creature_and_accepts_other_permanent_types() {
    let mut cases = vec![];
    for replacement in [
        "types = [artifact];",
        "types = [enchantment];",
        "types = [land];",
        "types = [planeswalker]; loyalty = 3;",
    ] {
        cases.push((
            BRAMBLE.replace("types = [artifact];", replacement),
            0,
            &["$artifact.zone = B.graveyard;"][..],
        ));
    }
    for replacement in [
        "types = [creature];",
        "types = [artifact, creature];",
        "types = [land, creature];",
    ] {
        let source = BRAMBLE.replace("types = [creature];", replacement);
        cases.push((
            with_actions(
                &source,
                "A cast \"Bramblecrush\" as $spell targeting $creature;",
            ),
            1,
            &["illegal_target_decision"][..],
        ));
    }
    cases.push((
        BRAMBLE.replace("zone = battlefield;", "zone = B.graveyard;"),
        1,
        &["no_legal_targets"][..],
    ));
    run_cases(&cases);
}

pub(crate) fn void_rend_excludes_lands_but_not_creatures_or_friendly_permanents() {
    let mut cases = vec![];
    for replacement in [
        "types = [creature]; power = 2; toughness = 2;",
        "types = [enchantment];",
        "types = [planeswalker]; loyalty = 3;",
    ] {
        cases.push((
            VOID.replace("types = [artifact];", replacement),
            0,
            &[
                "$target.zone = B.graveyard;",
                "$counter.zone = B.graveyard;",
            ][..],
        ));
    }
    for replacement in ["types = [land];", "types = [artifact, land];"] {
        cases.push((
            with_actions(
                &VOID.replace("types = [land];", replacement),
                "A cast \"Void Rend\" as $spell targeting $land;",
            ),
            1,
            &["illegal_target_decision"][..],
        ));
    }
    let friendly = VOID.replace(
        "card @artifact as $target { owner = B; controller = B;",
        "card @artifact as $target { owner = A; controller = A;",
    );
    cases.push((friendly, 0, &["$target.zone = A.graveyard;"][..]));
    // Resolve the counter alone: Void Rend must still be on the stack.
    cases.push((
        with_actions(
            VOID,
            "A cast \"Void Rend\" as $uncounterable targeting $target hold;
         A pass priority;
         B cast @counter as $counter targeting $uncounterable hold;
         B pass priority; A pass priority;",
        ),
        0,
        &[
            "$uncounterable.zone = stack;",
            "$target.zone = battlefield;",
        ][..],
    ));
    run_cases(&cases);
}

pub(crate) fn merciless_eternal_pays_each_time_and_afflicts_once_per_blocking_event() {
    let activate = "A activate $eternal ability printed 2 choosing { discard = $discard; };";
    let mut cases = vec![
        (
            with_actions(ETERNAL, activate),
            0,
            &[
                "$eternal.power = 4;",
                "$eternal.toughness = 4;",
                "$discard.zone = A.graveyard;",
                "$discard2.zone = A.hand;",
            ][..],
        ),
        (
            with_actions(&ETERNAL.replace("black: 6", "black: 2"), activate),
            1,
            &["cannot_pay"][..],
        ),
        (
            with_actions(ETERNAL, &format!("{activate} {activate}")),
            1,
            &[][..],
        ),
        (
            with_actions(ETERNAL, "A attack [$eternal] at B;"),
            0,
            &["B.life = 18;", "$discard.zone = A.hand;"][..],
        ),
    ];
    let original_blocker = "card \"Colossapede\" as $blocker";
    assert!(ETERNAL.contains(original_blocker), "printed blocker anchor");
    let two_blockers = ETERNAL
        .replacen(original_blocker, "card \"Aegis Turtle\" as $blocker", 1)
        .replacen("  mana A =", "  card \"Aegis Turtle\" as $blocker2 { owner = B; controller = B; zone = battlefield; }\n  mana A =", 1);
    assert_ne!(two_blockers, ETERNAL);
    cases.push((
        with_actions(
            &two_blockers,
            "A attack [$eternal] at B hold;
         B block [$blocker -> $eternal, $blocker2 -> $eternal];
         A pass priority; B pass priority;",
        ),
        0,
        &["B.life = 18;"][..],
    ));
    let before_cleanup = ETERNAL.replace("  B attack [] at A;", "");
    cases.push((
        before_cleanup,
        0,
        &[
            "$eternal.power = 6;",
            "$eternal.toughness = 6;",
            "$blocker.zone = B.graveyard;",
            "B.life = 18;",
        ][..],
    ));
    run_cases(&cases);
}

pub(crate) fn vona_restricts_turn_targets_tapping_and_life_but_allows_combat_activation() {
    let activate = "A activate $vona ability printed 2 targeting $artifact;";
    let opponent_turn = VONA.replace(
        "state {",
        "state {
        turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; }
        priority { holder = B; started_with = B; passed = []; }",
    );
    let cases = [
        (with_actions(&opponent_turn, &format!("B pass priority; {activate}")), 1, &[][..]),
        (with_actions(VONA, "A activate $vona ability printed 2 targeting $land;"), 1,
            &["illegal_target_decision"][..]),
        (with_actions(&VONA.replace("life = 10;", "life = 6;"), activate), 1,
            &["cannot_pay"][..]),
        (with_actions(&VONA.replace("zone = battlefield; controlled_since", "zone = battlefield; tapped = true; controlled_since"), activate),
            1, &["cannot_pay"][..]),
        (with_actions(&VONA
            .replace("controller = A; zone = battlefield; controlled_since = before_current_turn;", "zone = A.hand;")
            .replace("state {", "state { mana A = { white: 4, black: 1 };"),
            &format!("A cast $vona; {activate}")), 1,
            &["cannot_pay"][..]),
        (with_actions(&VONA.replace("life = 10;", "life = 20;"),
            &format!("{activate} A activate $vona ability printed 2 targeting $vona;")), 1,
            &["cannot_pay"][..]),
        (with_actions(VONA,
            "A attack [$vona] at B hold;
             B block [];
             A activate $vona ability printed 2 targeting $artifact;"), 0,
            &["$vona.tapped = true;", "$artifact.zone = B.graveyard;", "A.life = 7;",
              "B.life = 16;"][..]),
    ];
    run_cases(&cases);
}

pub(crate) fn sandskitter_outrider_rejects_one_blocker() {
    run_cases(&[(
        with_actions(
            OUTRIDER,
            "A attack [$attacker] at B hold; B block [$first -> $attacker];",
        ),
        1,
        &["illegal_blocker"],
    )]);
}

pub(crate) fn endure_departed_sources_create_the_correct_spirit() {
    crate::commander_foundation_tests::run_using(
        &crate::CasePackCompiler::new().expect("published Oracle cards"),
        include_str!("testdata/endure-zero-original.mtg"),
        include_str!("testdata/endure-zero-original.check"),
    );
    let mut cases = vec![];
    for (source, player, size) in [(NURTURER, "A", 1), (OUTRIDER, "A", 2), (CARVER, "B", 3)] {
        let removal = r#"definitions {
          card @remove { name = "Generic Endure Removal"; types = [instant]; oracle_text = "Destroy target creature."; }
        }"#;
        let source = if source.contains("definitions {") {
            source.replace("definitions {", &removal[..removal.len() - 1])
        } else {
            source.replace("state {", &format!("{removal}\nstate {{"))
        };
        let other = if player == "A" { "B" } else { "A" };
        let source = with_actions(
            &source,
            &format!(
                "{player} cast $counter_branch hold;
             {player} pass priority; {other} pass priority;
             {player} cast @remove as $remove targeting $counter_branch hold;
             {player} pass priority; {other} pass priority;
             {player} pass priority; {other} pass priority;"
            ),
        );
        cases.push((source, size));
    }
    let sources = cases
        .iter()
        .map(|(source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, size) in cases {
        let result = execute(
            source.as_bytes(),
            "departed-endure",
            crate::ExecutionPath::Native,
        );
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 0, "{output}");
        for fact in [
            format!("$created_token_1.power = {size};"),
            format!("$created_token_1.toughness = {size};"),
            "$created_token_1.subtypes = [\"Spirit\"];".into(),
            "$created_token_1.colors = [white];".into(),
        ] {
            assert!(output.contains(&fact), "missing {fact}: {output}");
        }
    }
}

pub(crate) fn prison_realm_observes_exile_scry_and_target_restrictions() {
    let (before_second, _) = PRISON.split_once("  A cast $prison2 hold;").unwrap();
    let exiled = format!("{before_second}}}");
    let target_prefix = "A cast $prison hold;
        A pass priority; B pass priority;
        A choose for $prison choice 0 = ordered [1, 2];";
    let cases = [
        (
            exiled,
            0,
            &[
                "$victim.zone = exile;",
                "$prison.zone = battlefield;",
                "A.library.objects = [$top, $bottom];",
            ][..],
        ),
        (
            with_actions(
                &PRISON.replace(
                    "card \"Jace Beleren\" as $victim { counters = {\"loyalty\": 3}; owner = B; controller = B;",
                    "card \"Jace Beleren\" as $victim { counters = {\"loyalty\": 3}; owner = B; controller = A;",
                ),
                &format!("{target_prefix} A choose for $prison choice 0 = [$victim];"),
            ),
            1,
            &["chosen target is not eligible"][..],
        ),
        (
            with_actions(
                &PRISON.replace(
                    "card \"Jace Beleren\" as $victim { counters = {\"loyalty\": 3};",
                    "card \"Urza's Bauble\" as $victim {",
                ),
                &format!("{target_prefix} A choose for $prison choice 0 = [$victim];"),
            ),
            1,
            &["chosen target is not eligible"][..],
        ),
        (
            with_actions(
                PRISON,
                &format!(
                    "{target_prefix}
             A choose for $prison choice 0 = [$victim];
             A cast \"Demystify\" as $removal targeting $prison hold;
             A pass priority; B pass priority;
             A pass priority; B pass priority;
             A choose for $prison choice 0 = ordered [];
             A pass priority; B pass priority;"
                ),
            ),
            0,
            &[
                "$victim.zone = battlefield;",
                "$prison.zone = A.graveyard;",
                "A.library.objects = [$bottom, $top];",
            ][..],
        ),
    ];
    run_cases(&cases);
}

#[test]
fn unprinted_endure_zero_remains_exact_on_both_boundaries() {
    crate::commander_foundation_tests::run_using(
        &crate::CasePackCompiler::new().expect("published Oracle cards"),
        include_str!("testdata/endure-zero-original.mtg"),
        include_str!("testdata/endure-zero-original.check"),
    );
}
