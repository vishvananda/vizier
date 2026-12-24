//! Existing casting fixtures exercise recipient retained identity and cost owners.
use crate::ExecutionPath;

#[cfg(test)]
#[path = "player_view_retained_root_tests.rs"]
pub(crate) mod roots;

pub(super) fn compare_cases(cases: &[(&str, u8)]) {
    compare_cases_with_oracle(cases, &[]);
}

#[test]
fn exact_invented_damage_keyword_filters_agree_through_both_boundaries() {
    compare_private_cases(&[
        (
            "required and excluded deathtouch",
            include_bytes!("testdata/mass-damage-selects-deathtouch-original.mtg"),
            include_str!("testdata/mass-damage-selects-deathtouch-original.check"),
        ),
        (
            "required and excluded infect",
            include_bytes!("testdata/mass-damage-selects-infect-original.mtg"),
            include_str!("testdata/mass-damage-selects-infect-original.check"),
        ),
    ]);
}

#[test]
fn exact_toughness_only_team_boost_and_late_animation_remain_paired() {
    compare_private_cases(&[(
        "green toughness-only team boost captures only the current controlled creatures",
        include_bytes!("testdata/activated-team-boost-two-green-original.mtg"),
        include_str!("testdata/activated-team-boost-two-green-original.check"),
    )]);
}

#[test]
fn exact_kindred_enchantment_indestructible_uses_the_subtype_scope() {
    compare_private_cases(&[(
        "an unqualified Goblin grant includes a Kindred enchantment unlike Elf creatures only",
        include_bytes!("testdata/subtype-grant-includes-kindred-original.mtg"),
        include_str!("testdata/subtype-grant-includes-kindred-original.check"),
    )]);
}

#[test]
fn exact_didgeridoo_places_a_kindred_planeswalker_but_not_an_instant() {
    compare_private_cases(&[(
        "Didgeridoo uses permanence independently of the Minotaur subtype",
        include_bytes!("testdata/optional-hand-permanent-type-filter-original.mtg"),
        include_str!("testdata/optional-hand-permanent-type-filter-original.check"),
    )]);
}

#[test]
fn exact_four_type_target_domain_and_unlabelled_magecraft_remain_paired() {
    compare_private_cases(&[
        (
            "the synthetic four-type destruction spell refuses a planeswalker",
            include_bytes!(
                "testdata/target-permanent-type-union-excludes-planeswalker-original.mtg"
            ),
            include_str!(
                "testdata/target-permanent-type-union-excludes-planeswalker-original.check"
            ),
        ),
        (
            "an unlabelled cast-or-copy trigger gains seven life four times",
            include_bytes!("testdata/magecraft-unlabelled-life-seven-original.mtg"),
            include_str!("testdata/magecraft-unlabelled-life-seven-original.check"),
        ),
    ]);
}

#[test]
fn exact_intrinsic_count_and_subgame_departures_remain_paired() {
    compare_private_cases(&[
        (
            "an intrinsic land activation counts its controller's creatures",
            include_bytes!("testdata/controlled-creature-pump-locks-count-original.mtg"),
            include_str!("testdata/controlled-creature-pump-locks-count-original.check"),
        ),
        (
            "subgame return defers parent creature departures above Shahrazad",
            include_bytes!("testdata/subgame-deferred-parent-triggers-original.mtg"),
            include_str!("testdata/subgame-deferred-parent-triggers-original.check"),
        ),
        (
            "a parent spell removed during resolution is not put in the graveyard",
            include_bytes!("testdata/subgame-parent-spell-removal-original.mtg"),
            include_str!("testdata/subgame-parent-spell-removal-original.check"),
        ),
    ]);
}

#[test]
fn exact_choose_three_refuses_repeated_modes_without_permission() {
    compare_private_cases(&[(
        "ordinary choose-three rejects repeating one mode",
        include_bytes!("testdata/repeat-modes-distinct-near-miss-original.mtg"),
        include_str!("testdata/repeat-modes-distinct-near-miss-original.check"),
    )]);
}

#[test]
fn exact_tapless_imprint_and_repeated_token_modes_remain_paired() {
    compare_private_cases(&[
        (
            "tapless imprint grants the two original zero-cost activations",
            include_bytes!("testdata/imprint-all-activated-abilities-original.mtg"),
            include_str!("testdata/imprint-all-activated-abilities-original.check"),
        ),
        (
            "repeated token creation resolves before destruction in printed order",
            include_bytes!("testdata/repeat-modes-printed-order-original.mtg"),
            include_str!("testdata/repeat-modes-printed-order-original.check"),
        ),
    ]);
}

#[test]
fn exact_proliferating_spell_and_plural_verse_placement_remain_paired() {
    compare_private_cases(&[
        (
            "proliferating instant retains the chapter target choice",
            include_bytes!("testdata/proliferate-into-targeted-saga-chapter-original.mtg"),
            include_str!("testdata/proliferate-into-targeted-saga-chapter-original.check"),
        ),
        (
            "a single optional upkeep placement adds two verse counters",
            include_bytes!("testdata/two-counters-original.mtg"),
            include_str!("testdata/two-counters-original.check"),
        ),
    ]);
}

#[test]
fn exact_haunt_hexproof_and_preparation_probes_remain_paired() {
    compare_private_cases(&[
        (
            "haunt spell previously destroyed an enchantment",
            include_bytes!("testdata/real-card-admission-originals/spell.mtg"),
            include_str!("testdata/real-card-admission-originals/spell.check"),
        ),
        (
            "countered enchantment-destroying haunt spell",
            include_bytes!("testdata/real-card-admission-originals/countered-spell.mtg"),
            include_str!("testdata/real-card-admission-originals/countered-spell.check"),
        ),
        (
            "all enchantment targets became illegal",
            include_bytes!("testdata/real-card-admission-originals/all-targets-illegal.mtg"),
            include_str!("testdata/real-card-admission-originals/all-targets-illegal.check"),
        ),
        (
            "qualified hexproof from black against a pump spell",
            include_bytes!("testdata/real-card-admission-originals/hexproof-from-black-spell.mtg"),
            include_str!("testdata/real-card-admission-originals/hexproof-from-black-spell.check"),
        ),
        (
            "qualified hexproof from white against a pump spell",
            include_bytes!("testdata/real-card-admission-originals/hexproof-from-white-spell.mtg"),
            include_str!("testdata/real-card-admission-originals/hexproof-from-white-spell.check"),
        ),
        (
            "self-tap-only preparation and its original payoff",
            include_bytes!("testdata/prepared-source-and-cast-original.mtg"),
            include_str!("testdata/prepared-source-and-cast-original.check"),
        ),
    ]);
}

#[test]
fn exact_opening_creature_and_flash_equipment_continuations_remain_paired() {
    compare_private_cases(&[
        (
            "an intrinsic creature enters from the opening hand and attacks immediately",
            include_bytes!("testdata/creature-ready-original.mtg"),
            include_str!("testdata/creature-ready-original.check"),
        ),
        (
            "an Equipment with flash is recast above its own older entry trigger",
            include_bytes!("testdata/for-mirrodin-source-reentered-original.mtg"),
            include_str!("testdata/for-mirrodin-source-reentered-original.check"),
        ),
    ]);
}

#[test]
fn exact_prevented_damage_cannot_pay_a_regeneration_counter_cost() {
    compare_private_cases(&[(
        "fully prevented damage cannot create a counter to pay regeneration",
        include_bytes!("testdata/prevented-controller-damage-adds-no-counter-original.mtg"),
        include_str!("testdata/prevented-controller-damage-adds-no-counter-original.check"),
    )]);
}

#[test]
fn exact_attachment_layers_and_subtype_revalidation_remain_paired() {
    compare_private_cases(&[
        (
            "untapped source prevents new Aura attachments without removing existing ones",
            include_bytes!("testdata/attached-return-respects-new-aura-restrictions-original.mtg"),
            include_str!("testdata/attached-return-respects-new-aura-restrictions-original.check"),
        ),
        (
            "animation layers preserve an intrinsic four-mana artifact Forest",
            include_bytes!("testdata/static-attached-animate-artifact-layer-order-original.mtg"),
            include_str!("testdata/static-attached-animate-artifact-layer-order-original.check"),
        ),
        (
            "exact two-subtype Kindred targeting revalidates a type replacement",
            include_bytes!("testdata/required-subtype-target-revalidation-original.mtg"),
            include_str!("testdata/required-subtype-target-revalidation-original.check"),
        ),
    ]);
}

#[test]
fn exact_unnamed_artifact_coefficients_and_entry_counter_kind_are_retained() {
    compare_private_cases(&[
        (
            "unequal nonzero artifact-count power and toughness coefficients",
            include_bytes!("testdata/artifact-count-unequal-stats-original.mtg"),
            include_str!("testdata/artifact-count-unequal-stats-original.check"),
        ),
        (
            "entry trigger places one plus-two-plus-two counter",
            include_bytes!("testdata/entry-target-counter-two-two-original.mtg"),
            include_str!("testdata/entry-target-counter-two-two-original.check"),
        ),
    ]);
}

#[test]
fn tapless_counter_choices_and_intrinsic_creature_equipment_remain_exact() {
    compare_private_cases(&[
        (
            "tapless source counter cap recalculates on resolution",
            include_bytes!("testdata/bounded-source-counter-cap-rechecks-original.mtg"),
            include_str!("testdata/bounded-source-counter-cap-rechecks-original.check"),
        ),
        (
            "tapless zero and X choices",
            include_bytes!("testdata/bounded-source-counter-choice-endpoints-original.mtg"),
            include_str!("testdata/bounded-source-counter-choice-endpoints-original.check"),
        ),
        (
            "intrinsic creature Equipment with Living weapon",
            include_bytes!("testdata/living-weapon-creature-equipment-original.mtg"),
            include_str!("testdata/living-weapon-creature-equipment-original.check"),
        ),
    ]);
}

#[test]
fn exact_aura_and_banding_expiry_variants_agree_through_both_recipients() {
    compare_private_cases(&[
        (
            "shared flying granted by a flash Aura",
            include_bytes!("testdata/aura-shared-type-expires-original.mtg"),
            include_str!("testdata/aura-shared-type-expires-original.check"),
        ),
        (
            "damage to creatures without banding after cleanup",
            include_bytes!("testdata/target-banding-expires-at-cleanup-original.mtg"),
            include_str!("testdata/target-banding-expires-at-cleanup-original.check"),
        ),
    ]);
}

#[test]
fn exiling_source_as_cost_preserves_the_exact_duration_probes() {
    compare_private_cases(&[
        (
            "control duration never begins",
            include_bytes!("testdata/source-exile-control-condition-no-effect-original.mtg"),
            include_str!("testdata/source-exile-control-condition-no-effect-original.check"),
        ),
        (
            "tapped duration never begins",
            include_bytes!("testdata/source-exile-tapped-duration-no-effect-original.mtg"),
            include_str!("testdata/source-exile-tapped-duration-no-effect-original.check"),
        ),
        (
            "tapped duration remains absent after cleanup",
            include_bytes!(
                "testdata/source-exile-tapped-duration-no-effect-at-cleanup-original.mtg"
            ),
            include_str!(
                "testdata/source-exile-tapped-duration-no-effect-at-cleanup-original.check"
            ),
        ),
    ]);
}

#[test]
fn printed_oteclan_craft_and_granted_flying_agree_through_both_views() {
    compare_cases(&[
        ("foundation/05-effects/craft-artifact-material", 0),
        ("foundation/05-effects/craft-wrong-material-type", 1),
        ("foundation/05-effects/craft-oteclan-grant", 0),
        ("foundation/05-effects/craft-oteclan-reject-flying", 1),
        ("foundation/05-effects/craft-oteclan-reject-idle", 1),
        ("foundation/05-effects/craft-oteclan-expires", 1),
        ("foundation/05-effects/craft-oteclan-flying-control", 0),
    ]);
}

#[test]
fn printed_alchemists_retrieval_modes_agree_through_predefined_oracle_ids() {
    compare_cases(&[
        ("foundation/02-casting/cleave-printed-controller", 1),
        (
            "foundation/02-casting/cleave-printed-controller-own-control",
            0,
        ),
        ("foundation/02-casting/cleave-cleaved-controller", 0),
        (
            "foundation/02-casting/cleave-cleaved-controller-land-control",
            1,
        ),
    ]);
}

/// The root-order audit forces `PlayerView` in both offer probes. Keep the
/// audit on the recipient run and use the same actions without it on Native.
pub(super) fn native_case(source: &[u8]) -> String {
    std::str::from_utf8(source)
        .unwrap()
        .replace("\"boundary:recipient-root-order\"", "\"proof:native\"")
}

/// Synthetic emitted-cost fixtures are retained privately when no card prints
/// the cost shape. Check their original facts as well as boundary parity.
pub(super) fn compare_private_cases(cases: &[(&str, &[u8], &str)]) {
    let sources: Vec<_> = cases.iter().map(|(_, source, _)| *source).collect();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused private retained-cost compiler");
    for &(name, source, checks) in cases {
        let mut facts = checks
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty());
        let expected = match facts.next() {
            Some("legal;") => 0,
            Some("illegal;") => 1,
            other => panic!("{name}: unexpected private expectation {other:?}"),
        };
        let native = run(native_case(source).as_bytes(), name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        for outcome in [&native, &recipient] {
            assert_eq!(
                outcome.code,
                expected,
                "{name}: {}",
                String::from_utf8_lossy(&outcome.output)
            );
        }
        if expected == 0 {
            assert_eq!(
                native.output, recipient.output,
                "{name}: observation parity"
            );
            let observation = std::str::from_utf8(&native.output).expect("UTF-8 observation");
            for fact in facts {
                assert!(
                    private_fact_matches(observation, fact),
                    "{name}: expected {fact}\n{observation}"
                );
            }
        }
    }
}

pub(super) fn private_fact_matches(observation: &str, fact: &str) -> bool {
    if let Some(field) = fact.strip_suffix(" = absent;") {
        // The adapter normally omits absent facts. A different counter on the
        // same object does not count as evidence that this counter exists.
        return observation
            .lines()
            .filter_map(|line| line.split_once(" = "))
            .filter(|(observed, _)| *observed == field)
            .all(|(_, value)| value == "absent;");
    }
    if let Some(expected) = unordered_fixture_fact(fact) {
        return observation
            .lines()
            .any(|line| unordered_fixture_fact(line).as_ref() == Some(&expected));
    }
    observation.lines().any(|line| line == fact)
}

fn unordered_fixture_fact(line: &str) -> Option<(&str, Vec<&str>)> {
    let (field, objects) = line.split_once(" = [")?;
    let characteristic = field.starts_with('$')
        && [".colors", ".card_types", ".supertypes", ".subtypes"]
            .iter()
            .any(|suffix| field.ends_with(suffix));
    if field != "battlefield.objects" && !characteristic {
        return None;
    }
    let objects = objects.strip_suffix("];")?;
    let mut objects: Vec<_> = objects
        .split(", ")
        .filter(|item| !item.is_empty())
        .collect();
    objects.sort_unstable();
    Some((field, objects))
}

#[test]
fn private_battlefield_fact_requires_exact_membership_without_ordering() {
    let expected = "battlefield.objects = [$second, $first];";
    assert!(private_fact_matches(
        "battlefield.objects = [$first, $second];",
        expected
    ));
    assert!(!private_fact_matches(
        "battlefield.objects = [$first, $second, $extra];",
        expected
    ));
    assert!(private_fact_matches(
        "$subject.card_types = [\"Creature\", \"Enchantment\"];",
        "$subject.card_types = [\"Enchantment\", \"Creature\"];"
    ));
    assert!(!private_fact_matches(
        "A.library.objects = [$first, $second];",
        "A.library.objects = [$second, $first];"
    ));
}

#[test]
fn private_absence_matches_an_omitted_fact_but_not_a_recorded_counter() {
    let expected = "$subject.counter[\"+1/+1\"] = absent;";
    assert!(private_fact_matches(
        "$subject.counter[\"charge\"] = 1;\n",
        expected
    ));
    assert!(private_fact_matches(expected, expected));
    assert!(!private_fact_matches(
        "$subject.counter[\"+1/+1\"] = 1;\n",
        expected
    ));
}

#[test]
fn unprinted_zero_evoke_cost_retains_sacrifice_through_player_view() {
    compare_private_cases(&[(
        "evoke-zero-cost",
        include_bytes!("testdata/evoke-zero-cost-original.mtg"),
        include_str!("testdata/evoke-zero-cost-original.check"),
    )]);
}

pub(super) fn compare_cases_with_oracle(
    cases: &[(&str, u8)],
    oracle: &[vizier_content_magic::CardSource],
) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases
        .iter()
        .map(|(case, expected)| {
            let relative = format!("compliance/cases/{case}.mtg");
            let source = std::fs::read(root.join(&relative)).unwrap_or_else(|error| {
                panic!("canonical retained-cost fixture {relative}: {error}")
            });
            (relative, source, *expected)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(&sources, oracle)
        .expect("focused Oracle compiler");
    let mut failures = Vec::new();
    for (relative, source, expected) in cases {
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        if native.code != expected
            || recipient.code != expected
            || (expected == 0 && recipient.output != native.output)
        {
            failures.push(format!(
                "{relative}: expected {expected}; Native {}: {}; PlayerView {}: {}",
                native.code,
                String::from_utf8_lossy(&native.output),
                recipient.code,
                if recipient.code != 0 {
                    String::from_utf8_lossy(&recipient.output).into_owned()
                } else {
                    "successful observations differ".to_owned()
                }
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn madness_discard_and_casting_agree_through_player_view() {
    crate::corpus_token_return_packet_tests::revolutionist_madness_exiles_then_allows_declining_or_returning_a_sorcery();
    crate::corpus_token_return_packet_tests::canonical_choice_cases_match_oracle_through_both_paths(
    );
    crate::player_view_escalate_tests::discard_costs_agree_through_player_view();
    crate::paid_flash_foundation_tests::paid_flash_exemplars_agree_through_both_recipient_views();
    crate::player_view_madness_foundation_tests::madness_foundation_and_exemplars_agree_through_player_view();
    compare_cases(&[
        ("foundation/02-casting/madness-declined", 0),
        ("foundation/02-casting/madness-optional-cast", 0),
        ("foundation/02-casting/madness-repeated-casts", 0),
        ("foundation/02-casting/madness-waits-for-trigger", 1),
        ("foundation/02-casting/madness-near-miss", 0),
        ("foundation/05-effects/connive-madness-discard", 0),
        ("sets/EMN/weirded-vampire", 0),
        ("sets/SOI/incorrigible-youths", 0),
        ("sets/SOI/twins-of-maurer-estate", 0),
        ("sets/TOR/arrogant-wurm", 0),
    ]);
}

#[test]
fn raid_self_costs_agree_through_player_view() {
    compare_cases(&[
        ("foundation/05-effects/raid-cost-only-self", 1),
        ("foundation/05-effects/raid-cost-reduction", 0),
        ("foundation/05-effects/raid-cost-no-attack", 1),
        ("foundation/05-effects/raid-cost-colored-mana", 1),
        ("sets/RIX/siren-reaver", 0),
    ]);
}

#[test]
fn entwine_costs_and_mode_elections_agree_through_player_view() {
    compare_private_cases(&[
        (
            "three-mode entwine rejects selecting only two modes",
            include_bytes!("testdata/entwine-partial-all-rejected-original.mtg"),
            include_str!("testdata/entwine-partial-all-rejected-original.check"),
        ),
        (
            "three-mode entwine resolves all three modes",
            include_bytes!("testdata/entwine-three-modes-original.mtg"),
            include_str!("testdata/entwine-three-modes-original.check"),
        ),
    ]);
    crate::aura_activation_packet_tests::temporary_keywords_and_modifiers_expire();
    crate::paid_flash_foundation_tests::ghitu_fire_pays_both_chosen_x_and_the_timing_surcharge();
    crate::web_slinging_foundation_tests::exemplars_agree_through_player_view();
    crate::player_view_escalate_tests::mana_and_modes_agree_through_player_view();
    crate::player_view_escalate_tests::color_and_refusals_agree_through_player_view();
    crate::chosen_color_mana_foundation_tests::every_fixed_and_recorded_color_agrees_through_player_views();
    crate::player_view_replicate_tests::replicate_foundation_and_exemplars_agree_through_player_view();
    crate::player_view_replicate_tests::instance_elections_and_copies_survive_independent_recipient_roots();
    crate::player_view_emerge_tests::foundation_costs_and_entry_history_agree_through_player_view();
    crate::player_view_spree_tests::foundation_agrees_through_both_boundaries();
    crate::player_view_spree_tests::selected_costs_and_modes_survive_independent_recipient_roots();
    crate::player_view_sneak_tests::assert_sneak_cases();
    compare_cases(&[
        ("foundation/02-casting/entwine-mana-paid", 0),
        ("foundation/02-casting/entwine-mana-insufficient", 1),
        ("foundation/02-casting/entwine-sacrifice-paid", 0),
        ("foundation/02-casting/entwine-sacrifice-short", 1),
        ("foundation/02-casting/entwine-sacrifice-unpaid", 0),
        ("foundation/02-casting/entwine-single-modes", 0),
        ("foundation/02-casting/entwine-without-keyword", 1),
        ("foundation/02-casting/entwine-wrong-color", 1),
    ]);
}

#[test]
fn craft_material_costs_and_linked_colors_agree_through_player_view() {
    crate::paid_flash_foundation_tests::canonical_entry_boundaries_show_night_face_and_artifact_exile();
    crate::chosen_color_mana_foundation_tests::fixed_or_chosen_foundations_and_exemplar_agree_through_player_views();
    crate::player_view_conspire_tests::foundation_and_exemplars_agree_through_both_views();
    compare_cases(&[
        ("sets/DTK/dromoka-s-gift", 0),
        ("sets/DTK/echoes-of-the-kin-tree", 0),
        ("sets/FRF/cached-defenses", 0),
        ("sets/FRF/honor-s-reward", 0),
        ("sets/LCI/sunbird-standard-sunbird-effigy", 0),
        ("foundation/05-effects/craft-one-material", 0),
        ("foundation/05-effects/craft-creature-material", 0),
        (
            "foundation/05-effects/craft-creature-material-rejects-noncreature",
            1,
        ),
        ("foundation/05-effects/craft-many-creatures", 0),
        (
            "foundation/05-effects/craft-duplicate-material-object-near-miss",
            1,
        ),
        ("foundation/05-effects/craft-many-creatures-near-miss", 1),
        ("foundation/05-effects/craft-colors-mana", 0),
        ("foundation/05-effects/craft-mixed-materials", 0),
        ("foundation/05-effects/craft-no-material", 1),
        ("foundation/05-effects/craft-opponent-permanent", 1),
        ("foundation/05-effects/craft-self-material", 1),
    ]);
}

#[test]
fn unprinted_land_choice_and_trigger_witnesses_replay_on_both_boundaries() {
    compare_private_cases(&[
        (
            "end-step-hardcoded-sacrifice",
            include_bytes!("testdata/end-step-hardcoded-sacrifice-original.mtg"),
            include_str!("testdata/end-step-hardcoded-sacrifice-original.check"),
        ),
        (
            "nonkicker-entry-condition",
            include_bytes!("testdata/nonkicker-entry-condition-original.mtg"),
            include_str!("testdata/nonkicker-entry-condition-original.check"),
        ),
        (
            "same-source-independent-land-choices",
            include_bytes!("testdata/same-source-independent-land-choices-original.mtg"),
            include_str!("testdata/same-source-independent-land-choices-original.check"),
        ),
        (
            "static-selector-anthems",
            include_bytes!("testdata/static-selector-anthems-original.mtg"),
            include_str!("testdata/static-selector-anthems-original.check"),
        ),
    ]);
}

#[test]
fn unprinted_tap_only_draw_three_agrees_through_both_boundaries() {
    compare_private_cases(&[(
        "draw-three-tap-only",
        include_bytes!("testdata/draw-three-tap-only-original.mtg"),
        include_str!("testdata/draw-three-tap-only-original.check"),
    )]);
}

#[test]
fn unprinted_colorless_vivid_source_generates_no_mana_on_either_boundary() {
    let source = include_str!("testdata/vivid-colorless-source-original.mtg");
    let activate_only = source.replace("  A cast $payment;\n", "");
    assert_ne!(source, activate_only);
    compare_private_cases(&[
        (
            "original-vivid-colorless-source",
            source.as_bytes(),
            include_str!("testdata/vivid-colorless-source-original.check"),
        ),
        (
            "no-colors-generate-no-mana",
            activate_only.as_bytes(),
            "legal;\n$subject.tapped = true;\nA.mana[0].amount = absent;\n",
        ),
    ]);
}

#[test]
fn unprinted_colorless_only_converge_payment_agrees_through_both_boundaries() {
    compare_private_cases(&[(
        "unprinted-colorless-only-converge-payment",
        include_bytes!("testdata/draw-life-paid-only-colorless-original.mtg"),
        include_str!("testdata/draw-life-paid-only-colorless-original.check"),
    )]);
}

#[test]
fn unprinted_world_artifact_and_plural_entry_discard_replay_on_both_boundaries() {
    compare_private_cases(&[
        (
            "tied-world-artifact-and-enchantment",
            include_bytes!("testdata/world-rule-tied-newest-all-leave-original.mtg"),
            include_str!("testdata/world-rule-tied-newest-all-leave-original.check"),
        ),
        (
            "plural-entry-discard-with-short-hand",
            include_bytes!("testdata/entry-opponent-discard-plural-short-hand-original.mtg"),
            include_str!("testdata/entry-opponent-discard-plural-short-hand-original.check"),
        ),
    ]);
}

#[test]
fn unprinted_vanishing_and_artifact_eternalize_replay_on_both_boundaries() {
    compare_private_cases(&[
        (
            "vanishing on an enchantment",
            include_bytes!("testdata/vanishing-eternalize-original/entry-counts.mtg"),
            include_str!("testdata/vanishing-eternalize-original/entry-counts.check"),
        ),
        (
            "numberless vanishing loses its time counters to a life ability",
            include_bytes!("testdata/vanishing-eternalize-original/numberless-last.mtg"),
            include_str!("testdata/vanishing-eternalize-original/numberless-last.check"),
        ),
        (
            "eternalize retains an extra card type and replaces two colors",
            include_bytes!("testdata/vanishing-eternalize-original/eternalize-copy.mtg"),
            include_str!("testdata/vanishing-eternalize-original/eternalize-copy.check"),
        ),
    ]);
}

#[test]
fn unprinted_artifact_land_keeps_its_land_subtypes_on_both_boundaries() {
    compare_private_cases(&[(
        "colorless Aura removes Equipment but retains Forest and Gate",
        include_bytes!("testdata/aura-land-transformation-keeps-subtypes-original.mtg"),
        include_str!("testdata/aura-land-transformation-keeps-subtypes-original.check"),
    )]);
}

#[test]
fn unprinted_variable_drain_and_keyword_pump_replay_on_both_boundaries() {
    let pump_checks = include_str!("testdata/target-pump-keyword-scry-original.check")
        .replace("%{2 + power_change}", "5")
        .replace("%{20 + toughness_change}", "20");
    compare_private_cases(&[
        (
            "variable target drain",
            include_bytes!("testdata/target-player-loses-and-controller-gains-x-original.mtg"),
            include_str!("testdata/target-player-loses-and-controller-gains-x-original.check"),
        ),
        (
            "stat changes with first strike and scry",
            include_bytes!("testdata/target-pump-keyword-scry-original.mtg"),
            &pump_checks,
        ),
    ]);
}

#[test]
fn original_ante_template_retains_custom_declaration_and_empty_library_skip() {
    let template = include_str!("testdata/optional-top-card-ante-original.mtg");
    let source = vizier_compliance_core::template::expand_input(template, None)
        .expect("original optional ante input");
    let checks = vizier_compliance_core::template::expand_check(
        include_str!("testdata/optional-top-card-ante-original.check"),
        template,
        None,
    )
    .expect("original optional ante expectations");
    compare_private_cases(&[(
        "optional ante with an empty library and a nonprinted life total",
        source.as_bytes(),
        &checks,
    )]);
}

#[test]
fn hypothetical_white_as_black_preserves_restricted_x_receipts() {
    let template = include_str!(
        "testdata/restricted-x-payment-original/drain-life-x-requires-actual-black.mtg"
    );
    let source = vizier_compliance_core::template::expand_input(template, None)
        .expect("original Drain Life template");
    let checks = vizier_compliance_core::template::expand_check(
        include_str!(
            "testdata/restricted-x-payment-original/drain-life-x-requires-actual-black.check"
        ),
        template,
        None,
    )
    .expect("original Drain Life checks");
    compare_private_cases(&[
        (
            "drain-life-x-requires-actual-black",
            source.as_bytes(),
            &checks,
        ),
        (
            "restricted-x-spend-as-keeps-original-color",
            include_bytes!(
                "testdata/restricted-x-payment-original/restricted-x-spend-as-keeps-original-color.mtg"
            ),
            include_str!(
                "testdata/restricted-x-payment-original/restricted-x-spend-as-keeps-original-color.check"
            ),
        ),
    ]);
}

#[test]
fn intrinsic_noncreature_land_reattachment_restrictions_remain_distinct() {
    compare_private_cases(&[(
        "intrinsic-land-reattachment",
        include_bytes!("testdata/attached-reattach-legality-original.mtg"),
        include_str!("testdata/attached-reattach-legality-original.check"),
    )]);
}

#[test]
fn hypothetical_fourth_library_position_keeps_exact_aura_proof() {
    compare_private_cases(&[(
        "fourth-library-position",
        include_bytes!("testdata/attached-library-position-fourth-original.mtg"),
        include_str!("testdata/attached-library-position-fourth-original.check"),
    )]);
}

#[test]
fn aura_enchantment_creature_noncombat_damage_remains_distinct() {
    compare_private_cases(&[(
        "enchantment-creature-noncombat-damage",
        include_bytes!("testdata/attached-enchantment-damage-prevention-original.mtg"),
        include_str!("testdata/attached-enchantment-damage-prevention-original.check"),
    )]);
}

#[test]
fn artifact_protection_attachment_type_transitions_remain_distinct() {
    compare_private_cases(&[
        (
            "artifact-protection-detaches-aura",
            include_bytes!("testdata/artifact-protection-detaches-aura-original.mtg"),
            include_str!("testdata/artifact-protection-detaches-aura-original.check"),
        ),
        (
            "artifact-protection-detaches-equipment",
            include_bytes!("testdata/artifact-protection-detaches-equipment-original.mtg"),
            include_str!("testdata/artifact-protection-detaches-equipment-original.check"),
        ),
        (
            "artifact-protection-rejects-aura-target",
            include_bytes!("testdata/artifact-protection-rejects-aura-target-original.mtg"),
            include_str!("testdata/artifact-protection-rejects-aura-target-original.check"),
        ),
    ]);
}

#[test]
fn multiple_intrinsic_backup_instances_keep_separate_grants() {
    compare_private_cases(&[(
        "multiple-intrinsic-backup-instances",
        include_bytes!("testdata/backup-multiple-original.mtg"),
        include_str!("testdata/backup-multiple-original.check"),
    )]);
}

#[test]
fn retained_union_and_modal_discard_hypotheses_keep_original_boundaries() {
    compare_private_cases(&[
        (
            "destroy-creature-or-planeswalker-spell",
            include_bytes!("testdata/destroy-creature-or-planeswalker-spell-original.mtg"),
            include_str!("testdata/destroy-creature-or-planeswalker-spell-original.check"),
        ),
        (
            "revealed-nonland-discard-modal",
            include_bytes!("testdata/revealed-nonland-discard-modal-original.mtg"),
            include_str!("testdata/revealed-nonland-discard-modal-original.check"),
        ),
    ]);
}

#[test]
fn exact_activated_creature_or_planeswalker_union_retains_paid_tap() {
    compare_private_cases(&[(
        "activated destroy accepts a planeswalker and taps its source",
        include_bytes!("testdata/destroy-creature-or-planeswalker-activated-original.mtg"),
        include_str!("testdata/destroy-creature-or-planeswalker-activated-original.check"),
    )]);
}

#[test]
fn instant_modal_sneak_casts_keep_original_combat_timing() {
    compare_private_cases(&[
        (
            "sneak-modal-alternative",
            include_bytes!("testdata/sneak-modal-alternative-original.mtg"),
            include_str!("testdata/sneak-modal-alternative-original.check"),
        ),
        (
            "sneak-modal-printed",
            include_bytes!("testdata/sneak-modal-printed-original.mtg"),
            include_str!("testdata/sneak-modal-printed-original.check"),
        ),
    ]);
}

#[test]
fn paradox_graveyard_flashback_self_count_remains_paired() {
    compare_private_cases(&[(
        "graveyard Flashback counts itself and exiles after resolving",
        include_bytes!("testdata/paradox-draw-includes-self-original.mtg"),
        include_str!("testdata/paradox-draw-includes-self-original.check"),
    )]);
}

#[test]
fn opus_synthetic_nonmatching_and_menace_inputs_remain_paired() {
    compare_private_cases(&[
        (
            "original Opus nonmatching causes",
            include_bytes!("testdata/opus-nonmatching-original.mtg"),
            include_str!("testdata/opus-nonmatching-original.check"),
        ),
        (
            "original Opus menace sequence",
            include_bytes!("testdata/opus-maestro-menace-original.mtg"),
            include_str!("testdata/opus-maestro-menace-original.check"),
        ),
    ]);
}

#[test]
fn opus_departed_source_power_exact_original_agrees_through_both_boundaries() {
    compare_private_cases(&[(
        "departed observer retains four power without countering its new incarnation",
        include_bytes!("testdata/opus-departed-source-power-original.mtg"),
        include_str!("testdata/opus-departed-source-power-original.check"),
    )]);
}

#[test]
fn exact_level_counter_cost_restores_the_lower_band_through_both_boundaries() {
    compare_private_cases(&[(
        "original one-counter payment restores the bounded level band",
        include_bytes!("testdata/leveler-counter-loss-original.mtg"),
        include_str!("testdata/leveler-counter-loss-original.check"),
    )]);
}

#[test]
fn smaller_bestow_synthetic_pump_remains_paired() {
    compare_private_cases(&[(
        "original smaller bestow and countered host pump",
        include_bytes!("testdata/bestow-alternative-cost-original.mtg"),
        include_str!("testdata/bestow-alternative-cost-original.check"),
    )]);
}

#[test]
fn disguise_blue_single_color_turn_up_original_remains_paired() {
    compare_private_cases(&[(
        "exact synthetic {2}{U} disguise turn-up",
        include_bytes!("testdata/disguise-blue-turn-up-original.mtg"),
        include_str!("testdata/disguise-blue-turn-up-original.check"),
    )]);
}

#[test]
fn exact_synthetic_graft_three_entry_agrees_through_both_boundaries() {
    compare_private_cases(&[(
        "original one-one creature gets three graft counters on entry",
        include_bytes!("testdata/graft-entry-3-counter-target-original.mtg"),
        include_str!("testdata/graft-entry-3-counter-target-original.check"),
    )]);
}

#[test]
fn hypothetical_cleave_removes_controller_restriction_and_flying() {
    compare_private_cases(&[(
        "cleave-multiple-brackets-original",
        include_bytes!("testdata/cleave-multiple-brackets-original.mtg"),
        include_str!("testdata/cleave-multiple-brackets-original.check"),
    )]);
}

#[test]
fn original_eternalize_entry_draw_replays_on_both_boundaries() {
    compare_private_cases(&[(
        "eternalized token retains its entry draw",
        include_bytes!("testdata/eternalize-entry-trigger-original.mtg"),
        include_str!("testdata/eternalize-entry-trigger-original.check"),
    )]);
}

#[test]
fn synthetic_void_end_step_observes_countered_opponent_warp() {
    compare_private_cases(&[(
        "synthetic Void end step observes countered opponent Warp",
        include_bytes!("testdata/void-opponent-warp-countered-original.mtg"),
        include_str!("testdata/void-opponent-warp-countered-original.check"),
    )]);
}

#[test]
fn original_three_mana_ninjutsu_replays_on_both_boundaries() {
    compare_private_cases(&[(
        "original generic one blue black ninjutsu",
        include_bytes!("testdata/ninjutsu-multicolor-original/input.mtg"),
        include_str!("testdata/ninjutsu-multicolor-original/check.check"),
    )]);
}
