//! These cards compose existing attachment, keyword and granted-ability shapes.
//! Shared owners are `compiler_equip`, `compiler_static::attached_characteristics`,
//! `compiler_granted_ability_attached` and `game::attach_object`. The set cases and
//! their positive/negative probes exercise both recipient views at initial,
//! targeting, payment, scry, reattachment, departure and resolution boundaries.
//! This is local recipient evidence on the job base; unified integration
//! admission remains unverified.

use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutedFixture, ExecutionPath,
    build_fixture, elaborate_input, execute_fixture_with_path, parse_input,
};
use vizier_magic::CardPack;
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! equipment_case {
    ($path:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/",
            $path,
            ".mtg"
        ))
    };
}

fn compiler_for(names: &[&str]) -> CasePackCompiler {
    let mut names = names.to_vec();
    names.extend(["Plains", "Island", "Swamp", "Mountain", "Forest"]);
    CasePackCompiler::for_named_cards(&names).unwrap()
}

fn run(source: &str, pack: &CardPack, path: ExecutionPath, rejected: bool) -> ExecutedFixture {
    let input =
        elaborate_input(parse_input(source, "equipment-review.mtg").unwrap(), pack).unwrap();
    let prefix = if rejected && matches!(path, ExecutionPath::PlayerView) {
        let mut prefix_input = input.clone();
        prefix_input.actions.pop();
        // Build both runs from the same full input, including cards introduced
        // by the final cast. A one-action refusal also has a valid empty prefix.
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let prefix = execute_fixture_with_path(fixture, &prefix_input, path).unwrap();
        assert_eq!(
            prefix.report.category,
            CaseCategory::Legal,
            "{:?}",
            prefix.report
        );
        assert_eq!(prefix.report.outcomes.len(), prefix_input.actions.len());
        assert!(prefix.report.replay_checked);
        Some(prefix)
    } else {
        None
    };
    let fixture = build_fixture(&input, pack.clone()).unwrap();
    let result = match execute_fixture_with_path(fixture, &input, path) {
        Ok(result) => result,
        Err(error) => {
            assert_eq!(
                error.kind(),
                ComplianceErrorKind::RecipientRejected,
                "{error}"
            );
            return prefix.expect("recipient rejection requires a successful prefix");
        }
    };
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{:?}",
        result.report
    );
    assert!(
        result.report.outcomes[..input.actions.len() - 1]
            .iter()
            .all(|outcome| {
                matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )
            }),
        "{:?}",
        result.report
    );
    let last = result.report.outcomes.last().unwrap().result();
    if rejected {
        assert_eq!(last, proto::ActionResult::Rejected);
    } else {
        assert!(matches!(
            last,
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        ));
    }
    if !rejected {
        assert!(result.report.replay_checked);
    }
    result
}

fn assert_keyword(
    result: &ExecutedFixture,
    pack: &CardPack,
    alias: &str,
    keyword: &str,
    present: bool,
) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let keyword = pack.catalog().registries.keywords.id_for(keyword).unwrap();
    assert_eq!(
        engine
            .current_characteristics(aliases[alias])
            .unwrap()
            .keywords
            .contains(&keyword),
        present
    );
}

#[derive(Clone, Copy)]
enum KeywordProbe {
    GrantsAndOpponent,
    FriendlySpell,
    FormerBearer,
    OpponentAbility,
    Departure,
}

fn verify_keyword(
    source: &str,
    protection: &str,
    pack: &CardPack,
    path: ExecutionPath,
    probe: KeywordProbe,
) {
    let final_action = "  B cast @probe as $probe targeting $other;\n";
    let pass_then_cast = format!("  A pass priority;\n{final_action}");
    assert_eq!(source.matches(&pass_then_cast).count(), 1);
    match probe {
        KeywordProbe::GrantsAndOpponent => {
            if matches!(path, ExecutionPath::Native) {
                run(&source.replace(final_action, ""), pack, path, false);
            }
            let result = run(source, pack, path, true);
            assert_keyword(&result, pack, "carrier", "Haste", false);
            assert_keyword(&result, pack, "carrier", protection, false);
            assert_keyword(&result, pack, "other", "Haste", true);
            assert_keyword(&result, pack, "other", protection, true);
        }
        KeywordProbe::FriendlySpell => {
            run(
                &source.replace(
                    &pass_then_cast,
                    "  A cast @probe as $probe targeting $other;\n",
                ),
                pack,
                path,
                protection == "Shroud",
            );
        }
        KeywordProbe::FormerBearer => {
            let result = run(
                &source.replace(
                    final_action,
                    "  B cast @probe as $probe targeting $carrier;\n",
                ),
                pack,
                path,
                false,
            );
            assert_zone(&result, "carrier", vizier_magic::state::ZoneKind::Graveyard);
        }
        KeywordProbe::OpponentAbility => {
            run(
                &source.replace(
                    final_action,
                    "  B activate $device ability printed 1 targeting $other;\n",
                ),
                pack,
                path,
                true,
            );
        }
        KeywordProbe::Departure => {
            let departure = source.replace(
                &pass_then_cast,
                "  A cast @artifact_probe as $artifact_probe targeting $equipment;\n",
            );
            let result = run(&departure, pack, path, false);
            assert_keyword(&result, pack, "other", "Haste", false);
            assert_keyword(&result, pack, "other", protection, false);
            assert_zone(
                &result,
                "equipment",
                vizier_magic::state::ZoneKind::Graveyard,
            );
        }
    }
}

fn assert_zone(result: &ExecutedFixture, alias: &str, kind: vizier_magic::state::ZoneKind) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let object = engine.state().objects().get(aliases[alias]).unwrap();
    assert_eq!(
        engine
            .state()
            .active_instance()
            .regions
            .get(object.location.region)
            .unwrap()
            .kind,
        kind
    );
}

pub(crate) fn haste_and_targeting_reject_only_the_protected_target() {
    for (source, protection) in [
        (
            include_str!("testdata/sets-MRD-lightning-greaves-mutation.mtg"),
            "Shroud",
        ),
        (
            include_str!("testdata/sets-M12-swiftfoot-boots-mutation.mtg"),
            "Hexproof",
        ),
    ] {
        let pack = keyword_pack(source);
        for probe in [
            KeywordProbe::GrantsAndOpponent,
            KeywordProbe::FriendlySpell,
            KeywordProbe::FormerBearer,
            KeywordProbe::OpponentAbility,
            KeywordProbe::Departure,
        ] {
            verify_keyword(source, protection, &pack, ExecutionPath::Native, probe);
        }
    }
}

fn keyword_pack(source: &str) -> CardPack {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| compiler_for(&["Lightning Greaves", "Swiftfoot Boots"]));
    compiler
        .compile_fixture(&parse_input(source, "equipment-review.mtg").unwrap())
        .unwrap()
}

fn recipient_keyword(source: &str, protection: &str, probe: KeywordProbe) {
    let pack = keyword_pack(source);
    verify_keyword(source, protection, &pack, ExecutionPath::PlayerView, probe);
}

fn greaves_recipient_haste_and_opponent_spell() {
    recipient_keyword(
        include_str!("testdata/sets-MRD-lightning-greaves-mutation.mtg"),
        "Shroud",
        KeywordProbe::GrantsAndOpponent,
    );
}

fn greaves_recipient_friendly_spell() {
    recipient_keyword(
        include_str!("testdata/sets-MRD-lightning-greaves-mutation.mtg"),
        "Shroud",
        KeywordProbe::FriendlySpell,
    );
}

fn greaves_recipient_former_bearer() {
    recipient_keyword(
        include_str!("testdata/sets-MRD-lightning-greaves-mutation.mtg"),
        "Shroud",
        KeywordProbe::FormerBearer,
    );
}

fn greaves_recipient_opponent_ability() {
    recipient_keyword(
        include_str!("testdata/sets-MRD-lightning-greaves-mutation.mtg"),
        "Shroud",
        KeywordProbe::OpponentAbility,
    );
}

fn greaves_recipient_departure() {
    recipient_keyword(
        include_str!("testdata/sets-MRD-lightning-greaves-mutation.mtg"),
        "Shroud",
        KeywordProbe::Departure,
    );
}

fn boots_recipient_haste_and_opponent_spell() {
    recipient_keyword(
        include_str!("testdata/sets-M12-swiftfoot-boots-mutation.mtg"),
        "Hexproof",
        KeywordProbe::GrantsAndOpponent,
    );
}

fn boots_recipient_friendly_spell() {
    recipient_keyword(
        include_str!("testdata/sets-M12-swiftfoot-boots-mutation.mtg"),
        "Hexproof",
        KeywordProbe::FriendlySpell,
    );
}

fn boots_recipient_former_bearer() {
    recipient_keyword(
        include_str!("testdata/sets-M12-swiftfoot-boots-mutation.mtg"),
        "Hexproof",
        KeywordProbe::FormerBearer,
    );
}

fn boots_recipient_opponent_ability() {
    recipient_keyword(
        include_str!("testdata/sets-M12-swiftfoot-boots-mutation.mtg"),
        "Hexproof",
        KeywordProbe::OpponentAbility,
    );
}

fn boots_recipient_departure() {
    recipient_keyword(
        include_str!("testdata/sets-M12-swiftfoot-boots-mutation.mtg"),
        "Hexproof",
        KeywordProbe::Departure,
    );
}

fn verify_flash(source: &str, mana: u32, power: i64, toughness: i64) {
    let compiler = compiler_for(&[
        "Dueling Rapier",
        "Paladin's Shield",
        "Malamet Scythe",
        "Mirran Banesplitter",
    ]);
    let pack = compiler
        .compile_fixture(&parse_input(source, "equipment-review.mtg").unwrap())
        .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let entry = source.replace(
            "  A activate $equipment ability printed 4 targeting $other;\n",
            "",
        );
        let result = run(&entry, &pack, path, false);
        let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
        let carrier = result
            .fixture
            .engine
            .current_characteristics(aliases["carrier"])
            .unwrap();
        let other = result
            .fixture
            .engine
            .current_characteristics(aliases["other"])
            .unwrap();
        assert_eq!(
            (
                carrier.power.unwrap().get(),
                carrier.toughness.unwrap().get()
            ),
            (power, toughness)
        );
        assert_eq!(
            (other.power.unwrap().get(), other.toughness.unwrap().get()),
            (2, 2)
        );
        let result = run(source, &pack, path, false);
        let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
        let carrier = result
            .fixture
            .engine
            .current_characteristics(aliases["carrier"])
            .unwrap();
        let other = result
            .fixture
            .engine
            .current_characteristics(aliases["other"])
            .unwrap();
        assert_eq!(
            (
                carrier.power.unwrap().get(),
                carrier.toughness.unwrap().get()
            ),
            (2, 2)
        );
        assert_eq!(
            (other.power.unwrap().get(), other.toughness.unwrap().get()),
            (power, toughness)
        );
        run(
            &source.replace(
                &format!("colorless: {mana}"),
                &format!("colorless: {}", mana - 1),
            ),
            &pack,
            path,
            true,
        );
        let enemy = source.replace(
            "as $other { owner = A; controller = A;",
            "as $other { owner = B; controller = B;",
        );
        run(&enemy, &pack, path, true);
    }
}

fn dueling_rapier_flash_entry_and_paid_equip() {
    verify_flash(equipment_case!("AFR/dueling-rapier"), 4, 4, 2);
}

fn paladins_shield_flash_entry_and_paid_equip() {
    verify_flash(equipment_case!("AFR/paladin-s-shield"), 4, 2, 4);
}

fn malamet_scythe_flash_entry_and_paid_equip() {
    verify_flash(equipment_case!("LCI/malamet-scythe"), 6, 4, 4);
}

fn mirran_banesplitter_flash_entry_and_paid_equip() {
    verify_flash(equipment_case!("MOM/mirran-banesplitter"), 3, 4, 2);
}

pub(crate) fn indestructibility_stays_on_the_equipment() {
    let source = equipment_case!("SOM/darksteel-axe");
    let pack = compiler_for(&["Darksteel Axe", "Balduvian Bears", "Smelt", "Murder"])
        .compile_fixture(&parse_input(source, "equipment-review.mtg").unwrap())
        .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = run(source, &pack, path, false);
        assert_keyword(&result, &pack, "equipment", "Indestructible", true);
        assert_keyword(&result, &pack, "carrier", "Indestructible", false);
        let creature_destroy = source
            .replace(
                "mana B = { red: 1 };",
                "mana B = { black: 2, colorless: 1 };",
            )
            .replace("B cast \"Smelt\"", "B cast \"Murder\"")
            .replace("targeting $equipment;", "targeting $carrier;");
        let result = run(&creature_destroy, &pack, path, false);
        assert_zone(&result, "carrier", vizier_magic::state::ZoneKind::Graveyard);
        assert_zone(
            &result,
            "equipment",
            vizier_magic::state::ZoneKind::Battlefield,
        );
    }
}

pub(crate) fn granted_scry_moves_and_allows_both_choices() {
    let source = equipment_case!("THS/witches-eye");
    let pack = compiler_for(&[
        "Witches' Eye",
        "Balduvian Bears",
        "Urza's Bauble",
        "Twiddle",
    ])
    .compile_fixture(&parse_input(source, "equipment-review.mtg").unwrap())
    .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        run(source, &pack, path, false);
        let moved = source.replace("colorless: 4", "colorless: 4, blue: 1").replace("  A activate $other ability printed 1;\n  A choose for $other choice 0 = [];", "  A cast oracle \"773ad2ef-5acc-49ea-8d85-056330e87039\" as $untap targeting $carrier;\n  A choose for $untap choice 0 = untap;\n  A activate $carrier ability printed 1;");
        run(&moved, &pack, path, true);
        let no_activation_mana = source
            .replace("colorless: 4", "colorless: 3")
            .replace("  A choose for $other choice 0 = [];\n", "");
        run(&no_activation_mana, &pack, path, true);
        let sick = source.replace("colorless: 4", "colorless: 4, green: 1").replace("as $carrier { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }", "as $carrier { owner = A; controller = A; zone = hand; }")
            .replace("actions {", "actions {\n  A cast $carrier;")
            .replace("  A choose for $carrier choice 0 = $first;\n  A activate $equipment ability printed 2 targeting $other;\n  A activate $other ability printed 1;\n  A choose for $other choice 0 = [];\n", "");
        run(&sick, &pack, path, true);
    }
}

macro_rules! foundation_case {
    ($path:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/05-effects/",
            $path,
            ".mtg"
        ))
    };
}

#[test]
fn foundation_targeting_proofs_reject_protection_with_priority() {
    let compiler = compiler_for(&[
        "Bilbo's Deadly Slice",
        "Gladecover Scout",
        "Grizzly Bears",
        "Murder",
        "Robe of Mirrors",
        "Doom Blade",
        "Nimble Mongoose",
        "Pincher Beetles",
        "Rod of Ruin",
        "Taoist Hermit",
    ]);
    for (source, protected) in [
        (foundation_case!("shroud-opponent-ability"), true),
        (foundation_case!("hexproof-opponent-ability"), true),
        (foundation_case!("hexproof-opponent-spell"), true),
        (
            foundation_case!("static-aura-shroud-rejects-targeting"),
            true,
        ),
        (foundation_case!("shroud-friendly-spell"), true),
        (foundation_case!("hexproof-friendly-spell"), false),
    ] {
        let unprotected = source
            .replace("abilities { keyword shroud; }", "")
            .replace("abilities { keyword hexproof; }", "")
            .replace("\"Nimble Mongoose\"", "\"Grizzly Bears\"")
            .replace("\"Pincher Beetles\"", "\"Grizzly Bears\"")
            .replace("\"Gladecover Scout\"", "\"Grizzly Bears\"")
            .replace(" grant_keyword shroud", "")
            .replace(
                "  A cast \"Robe of Mirrors\" as $aura targeting $bear;\n",
                "",
            );
        if protected {
            assert_ne!(
                unprotected, source,
                "targeting control must lose protection"
            );
        }
        for (variant, rejected) in [(source, protected), (unprotected.as_str(), false)] {
            let pack = compiler
                .compile_fixture(&parse_input(variant, "foundation-targeting.mtg").unwrap())
                .unwrap();
            for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
                let result = run(variant, &pack, path, rejected);
                assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
            }
        }
    }
}

pub(crate) fn recipient_keyword_departures() {
    greaves_recipient_departure();
    boots_recipient_departure();
}

pub(crate) fn recipient_protection_targeting() {
    greaves_recipient_haste_and_opponent_spell();
    greaves_recipient_friendly_spell();
    greaves_recipient_former_bearer();
    greaves_recipient_opponent_ability();
    boots_recipient_haste_and_opponent_spell();
    boots_recipient_friendly_spell();
    boots_recipient_former_bearer();
    boots_recipient_opponent_ability();
}

pub(crate) fn flash_entry_and_paid_equip() {
    dueling_rapier_flash_entry_and_paid_equip();
    paladins_shield_flash_entry_and_paid_equip();
    malamet_scythe_flash_entry_and_paid_equip();
    mirran_banesplitter_flash_entry_and_paid_equip();
}
