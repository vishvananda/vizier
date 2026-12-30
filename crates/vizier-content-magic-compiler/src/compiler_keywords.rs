pub(super) fn canonical_flag<'a>(part: &str, keywords: &'a [String]) -> Option<&'a str> {
    keywords
        .iter()
        .find(|keyword| keyword.eq_ignore_ascii_case(part) && supported_rules_keyword(keyword))
        .map(String::as_str)
}

fn parse_keyword_flags(clause: &str, keywords: &[String]) -> Option<Vec<String>> {
    let mut flags = Vec::new();
    for part in clause.split([',', ';']).map(str::trim) {
        if let Some(qualities) = crate::compiler_hexproof_from::parse(part) {
            flags.extend(
                qualities
                    .into_iter()
                    .map(|quality| quality.oracle_name().to_owned()),
            );
        } else {
            flags.push(canonical_flag(part, keywords)?.to_owned());
        }
    }
    Some(flags)
}

const RULES_KEYWORDS: &[&str] = &[
    "Aftermath",
    "Hidden agenda",
    "Annihilator",
    "Ascend",
    "Assist",
    "Banding",
    "Bargain",
    "Teamwork",
    "Battle cry",
    "Battle Cry",
    "Companion",
    "Convoke",
    "Changeling",
    "Daybound",
    "Deathtouch",
    "Devoid",
    "Defender",
    "Delve",
    "Dethrone",
    "Enchant",
    "Evolve",
    "Fear",
    "First strike",
    "Flash",
    "Double strike",
    "Flying",
    "Fuse",
    "Improvise",
    "Increment",
    "Indestructible",
    "Infect",
    "Intimidate",
    "Landwalk",
    "Forestwalk",
    "Haste",
    "Hexproof",
    "Horsemanship",
    "Islandwalk",
    "Jump-start",
    "Beam me up",
    "Paradigm",
    "Epic",
    "Lifelink",
    "Mobilize",
    "Mountainwalk",
    "Myriad",
    "Nightbound",
    "Plainswalk",
    "Exalted",
    "Extort",
    "Wither",
    "Prowess",
    "Provoke",
    "Mill",
    "Melee",
    "Menace",
    "Enlist",
    "Mentor",
    "Start your engines!",
    "Storied",
    "Swampwalk",
    "Reach",
    "Retrace",
    "Shadow",
    "Skulk",
    "Shroud",
    "Phasing",
    "Training",
    "Decayed",
    "Trample",
    "Umbra armor",
    "Vigilance",
    "Rampage",
];

/// The keyword abilities of rule 702, with the names that source metadata spells
/// for their variants. Landwalk and cycling variants are matched by suffix.
const KEYWORD_ABILITIES: &[&str] = &[
    "Deathtouch",
    "Defender",
    "Double strike",
    "Enchant",
    "Equip",
    "First strike",
    "Flash",
    "Flying",
    "Haste",
    "Hexproof",
    "Hexproof from",
    "Indestructible",
    "Intimidate",
    "Landwalk",
    "Lifelink",
    "Protection",
    "Reach",
    "Shroud",
    "Trample",
    "Vigilance",
    "Ward",
    "Banding",
    "Bands with other",
    "Rampage",
    "Cumulative upkeep",
    "Flanking",
    "Phasing",
    "Buyback",
    "Shadow",
    "Cycling",
    "Echo",
    "Horsemanship",
    "Fading",
    "Kicker",
    "Multikicker",
    "Flashback",
    "Madness",
    "Fear",
    "Morph",
    "Megamorph",
    "Amplify",
    "Provoke",
    "Storm",
    "Affinity",
    "Entwine",
    "Modular",
    "Sunburst",
    "Bushido",
    "Soulshift",
    "Splice",
    "Offering",
    "Ninjutsu",
    "Commander ninjutsu",
    "Epic",
    "Convoke",
    "Dredge",
    "Transmute",
    "Bloodthirst",
    "Haunt",
    "Replicate",
    "Forecast",
    "Graft",
    "Recover",
    "Ripple",
    "Split second",
    "Suspend",
    "Vanishing",
    "Absorb",
    "Aura swap",
    "Delve",
    "Fortify",
    "Frenzy",
    "Gravestorm",
    "Poisonous",
    "Transfigure",
    "Champion",
    "Changeling",
    "Evoke",
    "Hideaway",
    "Prowl",
    "Reinforce",
    "Conspire",
    "Persist",
    "Wither",
    "Retrace",
    "Devour",
    "Exalted",
    "Unearth",
    "Cascade",
    "Annihilator",
    "Level Up",
    "Rebound",
    "Umbra armor",
    "Totem armor",
    "Infect",
    "Battle cry",
    "Living weapon",
    "Undying",
    "Miracle",
    "Soulbond",
    "Overload",
    "Scavenge",
    "Unleash",
    "Cipher",
    "Evolve",
    "Extort",
    "Fuse",
    "Bestow",
    "Tribute",
    "Dethrone",
    "Hidden agenda",
    "Double agenda",
    "Outlast",
    "Prowess",
    "Dash",
    "Exploit",
    "Menace",
    "Renown",
    "Awaken",
    "Devoid",
    "Ingest",
    "Myriad",
    "Surge",
    "Skulk",
    "Emerge",
    "Escalate",
    "Melee",
    "Crew",
    "Fabricate",
    "Partner",
    "Partner with",
    "Friends forever",
    "Choose a background",
    "Doctor's companion",
    "Undaunted",
    "Improvise",
    "Aftermath",
    "Hidden agenda",
    "Embalm",
    "Eternalize",
    "Afflict",
    "Ascend",
    "Assist",
    "Jump-start",
    "Mentor",
    "Afterlife",
    "Riot",
    "Spectacle",
    "Escape",
    "Companion",
    "Mutate",
    "Encore",
    "Boast",
    "Foretell",
    "Demonstrate",
    "Daybound",
    "Nightbound",
    "Disturb",
    "Decayed",
    "Cleave",
    "Training",
    "Compleated",
    "Reconfigure",
    "Blitz",
    "Casualty",
    "Enlist",
    "Read ahead",
    "Ravenous",
    "Squad",
    "Space sculptor",
    "Visit",
    "Prototype",
    "Living metal",
    "More Than Meets the Eye",
    "For Mirrodin!",
    "Toxic",
    "Backup",
    "Bargain",
    "Craft",
    "Disguise",
    "Solved",
    "Plot",
    "Saddle",
    "Spree",
    "Freerunning",
    "Gift",
    "Offspring",
    "Impending",
    "Exhaust",
    "Max speed",
    "Start your engines!",
    "Harmonize",
    "Mobilize",
    "Job select",
    "Tiered",
    "Station",
    "Warp",
    "Infinity",
    "∞",
    "Mayhem",
    "Web-slinging",
    "Firebending",
    "Sneak",
    "Increment",
    "Paradigm",
    "Power-up",
    "Teamwork",
    "Storied",
];

/// Whether a metadata keyword names a keyword ability (rule 702). Any other name
/// is a keyword action (rule 701), an ability word or a flavor word (rules
/// 207.2c and 207.2d) or the name of a mode. Such a name has no rules meaning
/// apart from the printed text, which the parsed face carries.
pub(super) fn is_keyword_ability(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with("walk")
        || lower.ends_with("cycling")
        || lower.ends_with(" offering")
        || KEYWORD_ABILITIES
            .iter()
            .any(|ability| ability.eq_ignore_ascii_case(name))
}

pub(super) fn supported_rules_keyword(keyword: &str) -> bool {
    RULES_KEYWORDS.contains(&keyword)
        || vizier_content_magic::HexproofFromQuality::ALL
            .iter()
            .any(|quality| quality.oracle_name() == keyword)
        || keyword == vizier_content_magic::GrantedKeyword::HexproofFromDescribed.oracle_name()
}

pub(super) fn supported_source_keyword(keyword: &str) -> bool {
    supported_rules_keyword(keyword)
        || crate::compiler_activated::typecycling::source_keyword(keyword)
        || matches!(
            keyword,
            "Ingest"
                | "Afflict"
                | "Afterlife"
                | "Hexproof from"
                | "Firebending"
                | "Vanishing"
                | "Endure"
                | "Blight"
                | "Adapt"
                | "Outlast"
                | "Alliance"
                | "Backup"
                | "Bloodthirst"
                | "Bushido"
                | "Persist"
                | "Champion"
                | "Haunt"
                | "Soulbond"
                | "Riot"
                | "Ripple"
                | "Tribute"
                | "Renew"
                | "Renown"
                | "Soulshift"
                | "Detain"
                | "Amplify"
                | "Devour"
                | "Demonstrate"
                | "Double team"
                | "Spell mastery"
                | "Dredge"
                | "Equip"
                | "Fading"
                | "Fabricate"
                | "Flanking"
                | "For Mirrodin!"
                | "Forecast"
                | "Toxic"
                | "Transmute"
                | "Storm"
                | "Scavenge"
                | "Reinforce"
                | "Replicate"
                | "Support"
                | "Conspire"
                | "Casualty"
                | "Affinity"
                | "Boast"
                | "Exhaust"
                | "Exploit"
                | "Living metal"
                | "Living weapon"
                | "Explore"
                | "Blitz"
                | "Bolster"
                | "Amass"
                | "Embalm"
                | "Encore"
                | "Echo"
                | "Buyback"
                | "Bloodrush"
                | "Channel"
                | "Cohort"
                | "Corrupted"
                | "Imprint"
                | "Hideaway"
                | "Lieutenant"
                | "Entwine"
                | "Spree"
                | "Tiered"
                | "Escape"
                | "Emerge"
                | "Surge"
                | "Impending"
                | "Web-slinging"
                | "Eternalize"
                | "Evoke"
                | "Cycling"
                | "Power-up"
                | "Undying"
                | "Unearth"
                | "Unleash"
                | "Dash"
                | "Warp"
                | "Bestow"
                | "Disturb"
                | "More Than Meets the Eye"
                | "Flashback"
                | "Harmonize"
                | "Splice"
                | "Sunburst"
                | "Compleated"
                | "Suspend"
                | "Ninjutsu"
                | "Commander ninjutsu"
                | "Sneak"
                | "Madness"
                | "Miracle"
                | "Mayhem"
                | "Graft"
                | "Ravenous"
                | "Freerunning"
                | "Prowl"
                | "Spectacle"
                | "Modular"
                | "Mutate"
                | "Foretell"
                | "Level Up"
                | "Station"
                | "Crew"
                | "Saddle"
                | "Escalate"
                | "Strive"
                | "Cascade"
                | "Cipher"
                | "Clash"
                | "Cloak"
                | "Will of the council"
                | "Council's dilemma"
                | "Discover"
                | "Connive"
                | "Fight"
                | "Goad"
                | "Craft"
                | "Cumulative upkeep"
                | "Gift"
                | "Job select"
                | "Kicker"
                | "Squad"
                | "Offspring"
                | "Multikicker"
                | "Double"
                | "Manifest"
                | "Manifest dread"
                | "Disguise"
                | "Plot"
                | "Megamorph"
                | "Morph"
                | "Food"
                | "Repartee"
                | "Rebound"
                | "Recover"
                | "Undaunted"
                | "Transfigure"
                | "Fortify"
                | "Gravestorm"
                | "Regenerate"
                | "Role token"
                | "Scry"
                | "Surveil"
                | "Heal"
                | "Battalion"
                | "Pack tactics"
                | "Learn"
                | "Recruit"
                | "Landfall"
                | "Constellation"
                | "Collect evidence"
                | "Disappear"
                | "Earthbend"
                | "Eerie"
                | "Enrage"
                | "Flurry"
                | "Valiant"
                | "Inspired"
                | "Survival"
                | "Radiance"
                | "Kinship"
                | "Parley"
                | "Exert"
                | "Magecraft"
                | "Opus"
                | "Protection"
                | "Prepared"
                | "Suspect"
                | "Populate"
                | "Proliferate"
                | "Time Travel"
                | "Incubate"
                | "Transform"
                | "Convert"
                | "Legendary landwalk"
                | "Nonbasic landwalk"
                | "Snow landwalk"
                | "Treasure"
                | "Chroma"
                | "Vivid"
                | "Waterbend"
                | "Ward"
                | "Fateful hour"
                | "Hellbent"
                | "Paradox"
                | "Undergrowth"
                | "Infusion"
                | "Descend"
                | "Jump"
                | "Threshold"
                | "Coven"
                | "Formidable"
                | "Split second"
        )
        || keyword.strip_suffix("walk").is_some_and(|subtype| {
            subtype
                .chars()
                .next()
                .is_some_and(|first| first.is_ascii_uppercase())
                && subtype
                    .chars()
                    .all(|character| character.is_ascii_alphabetic())
        })
}

pub(crate) fn filter_keyword_metadata(card: &mut crate::NormalizedCard) {
    // Ability words and keyword actions are lowered from their Oracle clauses;
    // they are not additional intrinsic keyword abilities.
    card.keywords.retain(|keyword| {
        !matches!(
            keyword.as_str(),
            "Treasure"
                | "Conjure"
                | "Seek"
                | "Venture into the dungeon"
                | "Populate"
                | "Proliferate"
                | "Time Travel"
                | "Max speed"
                | "Celebration"
                | "Behold"
                | "Craft"
                | "Learn"
                | "Recruit"
                | "Empower Jace"
                | "Endure"
                | "Blight"
                | "Adapt"
                | "Outlast"
                | "Alliance"
                | "Blitz"
                | "Bolster"
                | "Battalion"
                | "Pack tactics"
                | "Landfall"
                | "Constellation"
                | "Collect evidence"
                | "Disappear"
                | "Earthbend"
                | "Eerie"
                | "Enrage"
                | "Flurry"
                | "Valiant"
                | "Inspired"
                | "Survival"
                | "Radiance"
                | "Kinship"
                | "Parley"
                | "Exert"
                | "Magecraft"
                | "Opus"
                | "Goad"
                | "Prepared"
                | "Suspect"
                | "Raid"
                | "Repartee"
                | "Revolt"
                | "Rally"
                | "Saddle"
                | "Fateful hour"
                | "Hellbent"
                | "Jump"
                | "Lieutenant"
                | "Paradox"
                | "Undergrowth"
                | "Infusion"
                | "Escalate"
                | "Strive"
                | "Spell mastery"
                | "Support"
                | "Heroic"
                | "Morbid"
                | "Void"
                | "Cascade"
                | "Clash"
                | "Cloak"
                | "Will of the council"
                | "Council's dilemma"
                | "Detain"
                | "Discover"
                | "Delirium"
                | "Adamant"
                | "Converge"
                | "Domain"
                | "Addendum"
                | "Ferocious"
                | "Food"
                | "Investigate"
                | "Solved"
                | "Monstrosity"
                | "Renown"
                | "Boast"
                | "Exhaust"
                | "Metalcraft"
                | "Chroma"
                | "Vivid"
                | "Waterbend"
        )
    });
    card.keywords.retain(|keyword| keyword != "Airbend");
    crate::compiler_fight::remove_mechanic_keyword(&mut card.keywords);
}

type RegisteredKeywordFlagsRecognizer = fn(&str, &[String]) -> Option<Vec<String>>;
fn registered_keyword_flags_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<RegisteredKeywordFlagsRecognizer> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<RegisteredKeywordFlagsRecognizer>> =
        std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<RegisteredKeywordFlagsRecognizer>::new(vec![SyntaxForm {
            id: "mtg.frame.keyword-flags",
            mechanic: "keyword.intrinsic-flags",
            recognizer: parse_keyword_flags,
            fixtures: &["fixtures/cards/registered-keyword-metadata.jsonl"],
        }])
        .expect("keyword flag registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_keyword_flags_registry())
}

pub(crate) fn retain_intrinsic_flags(
    card: &mut crate::NormalizedCard,
    frames: &[crate::FrameSyntax],
    declared: &[&str],
) {
    // Imported hints include abilities granted to other objects. Only an
    // accepting intrinsic clause or a declaring node can put a grantable
    // flag on the printing.
    card.keywords.retain(|keyword| {
        crate::compiler_static::parse_granted_keyword(&keyword.to_ascii_lowercase()).is_none()
            || has_intrinsic_origin(frames, keyword, None)
            || declared
                .iter()
                .any(|name| name.eq_ignore_ascii_case(keyword))
    });
}

pub(crate) fn has_intrinsic_origin(
    frames: &[crate::FrameSyntax],
    keyword: &str,
    face_index: Option<usize>,
) -> bool {
    frames.iter().any(|frame| {
        let source = frame.value();
        face_index.is_none_or(|index| source.face_index == index)
            && matches!(&source.subject, crate::FrameSyntaxSubject::Keyword(name)
                if name.eq_ignore_ascii_case(keyword))
    })
}

#[cfg(test)]
mod tests {
    use super::supported_source_keyword;
    use crate::{compile_json_line, default_ruleset};

    #[test]
    fn intrinsic_oracle_clauses_infer_the_same_metadata_as_source_flags() {
        let ruleset = default_ruleset().unwrap();
        for (text, keywords) in [
            (
                "Flash\nWhen this creature enters, target creature an opponent controls gets -2/-0 until end of turn.",
                vec!["Flash"],
            ),
            ("Shroud\nVanishing 4", vec!["Shroud"]),
            ("Flying, vigilance", vec!["Flying", "Vigilance"]),
        ] {
            let mut source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000006280",
                "name": "Generic Intrinsic Subject", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "3", "oracle_text": text,
            });
            let inferred = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            source["keywords"] = serde_json::json!(keywords);
            let explicit = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            assert_eq!(inferred.card.keywords, explicit.card.keywords);
            assert_eq!(inferred.abilities.len(), explicit.abilities.len());
            for (inferred, explicit) in inferred.abilities.iter().zip(&explicit.abilities) {
                assert_eq!(inferred.spec, explicit.spec);
                assert_eq!(inferred.program, explicit.program);
            }
        }
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000006280",
            "name": "Generic Keyword Choice", "layout": "normal", "type_line": "Creature",
            "power": "2", "toughness": "3",
            "oracle_text": "{0}: This creature gets -1/-1 and gains your choice of banding, flying, first strike, or trample until end of turn.",
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        assert!(
            compiled.card.keywords.is_empty(),
            "effect options are not intrinsic keyword clauses"
        );
        for text in [
            "Flashier",
            "Shroud 2",
            "Flying only on your turn",
            "This creature gains flash.",
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000006280",
                "name": "Generic Intrinsic Near Miss", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "3", "oracle_text": text,
            });
            assert!(
                crate::compile_oracle_fixture(&source.to_string(), &ruleset).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn costed_keywords_compile_and_render_only_their_printed_contracts() {
        crate::compiler_prowl::tests::printed_costs_roundtrip();
        crate::compiler_prowl::exemplar_tests::exemplar_oracle_clauses_compile_and_roundtrip();
        crate::compiler_web_slinging::entry_tests::entry_condition_and_token_payoff_roundtrip();
        crate::compiler_web_slinging::tests::printed_costs_roundtrip_and_preserve_other_clauses();
        crate::compiler_spectacle::tests::printed_costs_roundtrip();
        crate::compiler_spectacle::tests::paid_entry_condition_roundtrips_and_renders_from_typed_ir(
        );
        crate::compiler_surge::tests::printed_costs_roundtrip_and_preserve_other_clauses();
        crate::compiler_freerunning::tests::printed_costs_roundtrip();
        crate::compiler_conspire_grant::tests::spell_grants_parse_lower_render_and_roundtrip();
        crate::compiler_conspire::tests::printed_instances_lower_render_and_roundtrip();
        crate::compiler_casualty::tests::independent_cost_instances_are_refused();
        crate::compiler_casualty::tests::oracle_copy_program_and_artifact_roundtrip();
        crate::compiler_keywords_ward_tests::keyword_lists_preserve_standalone_ward_costs_and_roundtrip();
        crate::compiler_keywords_ward_tests::keyword_lists_refuse_missing_costs_and_nonkeyword_clauses();
        crate::compiler_embalm::tests::metadata_requires_a_fixed_embalm_cost();
        crate::compiler_embalm::tests::oracle_catalog_roundtrip_and_renderer_refuses_mutant();
        crate::compiler_ravenous::tests::malformed_and_metadata_only_ravenous_are_refused();
        crate::compiler_ravenous::tests::ravenous_compiles_renders_and_roundtrips_the_casting_threshold();
        crate::compiler_strive::tests::metadata_does_not_supply_cost_and_near_misses_refuse();
        crate::compiler_fuse_tests::fuse_derives_ordered_bodies_combined_cost_and_keeps_printed_text();
        crate::compiler_fuse_tests::metadata_does_not_grant_fuse();
        crate::compiler_fuse_tests::a_half_that_arms_a_trigger_refuses_fuse();
        crate::compiler_fuse_tests::fused_temporary_bodies_keep_their_owners_and_render_without_a_mode_menu();
        crate::compiler_fuse_tests::printed_bodies_keep_their_existing_programs_under_fuse();
        crate::compiler_miracle_tests::printed_costs_roundtrip_with_spell_effects_and_distinct_hashes();
        crate::compiler_miracle_tests::duplicate_costs_are_refused();
        crate::compiler_miracle_tests::a_changed_or_missing_cost_cannot_reuse_source_provenance();
        crate::compiler_teamwork::tests::numeric_teamwork_uses_a_typed_optional_cost();
        crate::compiler_convert_trigger::assertions();
        crate::compiler_token_damage::assertions();
        crate::compiler_convert::tests::convert_reuses_transform_ir_and_preserves_vocabulary_in_artifacts();
        crate::compiler_converted_cast::tests::converted_cost_has_source_receipts_and_roundtrips_through_catalog();
        crate::compiler_converted_cast::tests::converted_cost_refuses_wrong_layout_back_face_duplicate_and_near_miss();
        crate::compiler_bargain::tests::bargain_condition_and_discount_use_typed_owners();
        crate::compiler_offspring::tests::printed_cost_copy_and_catalog_roundtrip();
        crate::compiler_backup::tests::independent_grants_encode_and_refuse_near_misses();
        crate::compiler_backup::tests::printed_order_amounts_and_ability_kinds();
        crate::compiler_backup::tests::printed_forms_render_and_roundtrip();
        crate::compiler_backup::tests::malformed_and_unprinted_backup_refuse();
        crate::compiler_backup::tests::rules_text_preserves_each_backup_keyword_boundary();
        crate::compiler_graft::tests::numbered_instances_reminders_and_land_roundtrip();
        crate::compiler_graft::tests::refuses_malformed_metadata_and_mutated_trigger();
        crate::compiler_modular::tests::assert_modular_support();
        crate::compiler_support::tests::oracle_support_quantities_costs_and_cantrip_roundtrip();
        crate::compiler_support::tests::support_targets_a_distinct_group_of_up_to_its_count();
        crate::compiler_sunburst::tests::printed_variants_compile_render_and_roundtrip();
        crate::compiler_sunburst::tests::malformed_and_metadata_only_sunburst_are_refused();
        crate::compiler_megamorph::tests::costs_lower_to_counter_bearing_special_action_and_render(
        );
        crate::compiler_megamorph::tests::near_miss_wording_and_nonmana_costs_refuse();
        crate::compiler_megamorph::tests::counter_bearing_action_round_trips_in_cardpack();
        crate::compiler_aftermath::tests::oracle_keyword_is_face_local_and_round_trips();
        crate::compiler_aftermath::tests::stack_return_uses_the_existing_typed_move_contract();
        crate::compiler_jump_start::tests::jump_start_is_local_to_the_face_that_prints_it();
        crate::compiler_jump_start::tests::near_misses_and_unprinted_metadata_do_not_grant_jump_start();
        crate::compiler_jump_start::tests::oracle_jump_start_compiles_and_round_trips_without_source_keywords();
        crate::compiler_retrace::tests::oracle_retrace_compiles_and_round_trips_without_source_keywords();
        crate::compiler_retrace::tests::near_misses_and_unprinted_metadata_do_not_grant_retrace();
        crate::compiler_bloodthirst::tests::values_composition_and_repeated_instances_compile_render_and_roundtrip();
        crate::compiler_bloodthirst::tests::malformed_values_and_nearby_ir_are_rejected();
        crate::compiler_bestow_order_tests::bestow_and_intrinsic_keywords_follow_oracle_order();
        crate::compiler_triggers::persist::tests::persist_compiles_from_oracle_and_composes_without_metadata();
        crate::compiler_triggers::persist::tests::persist_artifact_roundtrip_preserves_condition_capture_and_counter();
        crate::compiler_triggers::persist::tests::persist_rejects_near_miss_text_and_renderer_mutants();
        crate::compiler_triggers::soulshift::tests::soulshift_compiles_renders_and_roundtrips_numbers_and_instances();
        crate::compiler_triggers::soulshift::tests::soulshift_rejects_malformed_and_metadata_only_clauses();
        crate::compiler_triggers::soulshift::tests::soulshift_artifact_roundtrip_preserves_target_bound_and_optional_move();
        crate::compiler_triggers::soulshift::tests::soulshift_recognition_uses_oracle_without_metadata_and_composes_with_flying();
        crate::oracle_comparison::soulshift::tests::soulshift_separators_preserve_numbers_and_nonkeyword_clauses();
        crate::compiler_bestow::tests::bestow_cost_and_aura_program_round_trip();
        crate::compiler_toxic::tests::malformed_values_and_unprinted_keyword_reject();
        crate::compiler_toxic::tests::numeric_values_compile_decode_and_render();
        crate::compiler_splice_tests::oracle_lowering_catalog_round_trip_and_rendering();
        crate::compiler_splice_tests::evidence_commits_splice_qualification_cost_and_order();
        crate::compiler_splice_tests::keyword_metadata_is_optional_and_does_not_admit_incomplete_splice();
        crate::compiler_mutate::tests::mutate_cost_and_graveyard_permission_are_typed_and_rendered(
        );
        crate::compiler_mutate::tests::mutate_without_metadata_is_recognized_but_incomplete_wording_is_rejected();
        crate::compiler_mutate::tests::mutate_evidence_commits_the_typed_cost_and_permission();
        crate::compiler_disturb::tests::disturb_cost_and_both_faces_compile_roundtrip_and_render();
        crate::compiler_disturb::tests::disturb_refuses_wrong_layout_face_duplicate_and_near_miss();
        crate::compiler_blitz::tests::costs_permission_hidden_death_and_catalog_roundtrip();
        crate::compiler_blitz::tests::unpaired_graveyard_permission_is_refused();
        crate::compiler_dash::tests::printed_costs_compile_render_and_roundtrip();
        crate::compiler_dash::tests::near_misses_refuse_instead_of_erasing_costs();
        crate::compiler_emerge::tests::printed_costs_compile_render_and_roundtrip();
        crate::compiler_emerge_tokens::tests::conditional_tokens_keep_their_quantity();
        crate::compiler_echo::tests::compiles_and_renders_echo_from_typed_trigger();
        crate::compiler_escape::tests::escape_lowering_round_trips_and_renders_typed_costs();
        crate::compiler_escape::tests::escape_rejects_duplicate_costs();
        crate::compiler_evoke::tests::printed_evoke_costs_roundtrip_with_their_conditional_trigger(
        );
        crate::compiler_evoke::tests::colored_exile_evoke_costs_compile_and_roundtrip();
        crate::compiler_evoke::tests::evoke_metadata_requires_a_printed_cost();
        crate::compiler_madness::tests::oracle_madness_roundtrips_as_a_distinct_cost();
        crate::compiler_madness_tests::mana_madness_retains_spell_effects_and_creature_keywords();
        crate::compiler_madness_tests::duplicate_madness_costs_are_rejected_instead_of_silently_replaced();
        crate::compiler_foretell::tests::printed_foretell_costs_compile_and_render();
        crate::compiler_warp::tests::printed_costs_compile_render_and_roundtrip();
        crate::compiler_warp::tests::near_misses_refuse_instead_of_erasing_costs();
    }

    fn assert_keyword_family_contracts() {
        crate::compiler_conditional_named_modifier::tests::named_modifiers_preserve_full_and_short_source_names();
        crate::compiler_storied::tests::storied_compiles_and_renders_without_reminder_or_name_dispatch();
        crate::compiler_storied::oracle_tests::storied_reminder_and_short_self_reference_compile();
        crate::compiler_time_travel::tests::time_travel_compiles_renders_and_roundtrips();
        crate::compiler_target_sacrifice::tests::targeting_sacrifice_compiles_renders_and_roundtrips_without_identity();
        crate::compiler_assist_tests::assist_metadata_does_not_accept_a_near_miss();
        crate::compiler_assist_tests::metadata_without_a_printed_clause_cannot_grant_assist();
        crate::compiler_mayhem::tests::typed_permission_roundtrips_and_renders_both_forms();
        crate::compiler_leveler::tests::bands_preserve_other_ability_owners_and_reject_near_misses(
        );
        crate::compiler_leveler::tests::level_frames_compile_render_and_round_trip();
        crate::compiler_triggers::alliance::tests::assert_alliance_contract();
        crate::compiler_bolster::tests::oracle_forms_compile_with_shared_action_and_resolution_choice();
        crate::compiler_bolster::tests::typed_bolster_artifact_and_rendering_roundtrip();
        crate::compiler_station::tests::station_compiles_typed_cost_and_conditional_characteristics(
        );
        crate::compiler_clash::tests::oracle_clash_compositions_round_trip_through_cardpack_and_rules_text();
        crate::compiler_storm::tests::oracle_variants_lower_render_and_roundtrip();
        crate::compiler_replicate::tests::oracle_costs_lower_render_and_roundtrip();
        crate::compiler_flanking::tests::printed_forms_lower_render_and_roundtrip();
        crate::compiler_flanking::tests::near_misses_and_unprinted_metadata_reject();
        crate::compiler_flanking::tests::decoder_rejects_altered_trigger_and_effect();
        crate::compiler_undying::tests::assertions();
        crate::compiler_wither_tests::wither_metadata_does_not_accept_a_near_miss();
        crate::compiler_wither_tests::wither_oracle_forms_compile_render_and_keep_stable_keyword_tag();
        crate::compiler_infect_tests::infect_oracle_forms_compile_render_and_keep_stable_keyword_tag();
        crate::compiler_infect_tests::infect_metadata_does_not_accept_a_near_miss();
        crate::compiler_speed_tests::assert_speed_contracts();
        crate::compiler_triggers::battalion::tests::assert_battalion_contract();
        crate::compiler_triggers::pack_tactics::tests::assert_contract();
        crate::compiler_triggers::battle_cry::tests::assert_battle_cry_contract();
        crate::compiler_triggers::constellation::tests::assert_constellation_contract();
        crate::compiler_proliferate::tests::proliferate_then_draw_lowers_draw_after_the_choice();
        crate::compiler_proliferate::tests::generic_proliferate_spell_compiles_to_typed_action();
        crate::compiler_proliferate::tests::exemplar_oracle_forms_compile_without_card_identity_dispatch();
        crate::compiler_proliferate::tests::generic_proliferate_rules_text_is_decoded_from_the_action();
        crate::compiler_triggers::dethrone::tests::assert_contract();
        crate::compiler_triggers::evolve::tests::assert_contract();
        crate::compiler_triggers::exalted::tests::assert_exalted_contract();
        crate::compiler_triggers::provoke::tests::printed_forms_roundtrip_and_reject_altered_contracts();
        crate::compiler_triggers::increment::tests::assert_contract();
        crate::compiler_triggers::melee::tests::melee_compiles_renders_and_round_trips_without_identity_dispatch();
        crate::compiler_triggers::melee::tests::melee_near_misses_and_decoder_mutants_are_refused();
        crate::compiler_triggers::mentor::tests::mentor_compiles_renders_and_roundtrips_its_complete_typed_contract();
        crate::compiler_triggers::mentor::tests::mentor_decoder_refuses_changed_trigger_target_or_effect();
        crate::compiler_extort::tests::extort_compiles_renders_and_roundtrips_independent_instances(
        );
        crate::compiler_extort::tests::extort_renderer_refuses_changed_trigger_payment_or_loss();
        crate::compiler_triggers::prowess::tests::prowess_compiles_from_plain_reminder_and_compound_oracle_text();
        crate::compiler_triggers::prowess::tests::prowess_metadata_does_not_turn_near_miss_into_keyword();
        crate::compiler_triggers::rally::tests::assert_rally_contract();
        crate::compiler_triggers::training::tests::assert_contract();
        crate::compiler_affinity::tests::compiles_artifact_and_land_affinity_from_oracle_text();
        crate::compiler_detain::tests::detain_compiles_targets_triggers_cantrip_and_renders();
        crate::compiler_goad::tests::goad_oracle_compiles_and_renders_from_typed_rule();
        crate::compiler_changeling_tests::changeling_oracle_lowers_and_renders_without_source_text(
        );
        crate::compiler_changeling_tests::keyword_metadata_cannot_make_a_near_miss_a_changeling();
        crate::compiler_activated::bloodrush::tests::bloodrush_compiles_and_renders_from_typed_activation();
        crate::compiler_activated::channel::tests::channel_activations();
        crate::compiler_activated::cohort::tests::cohort_compiles_renders_and_roundtrips_typed_effects();
        crate::compiler_activated::renew::tests::renew_composed_counters_render_and_round_trip();
        crate::compiler_activated::cycling::tests::cycling_oracle_compiles_and_renders_from_typed_ability();
        crate::compiler_activated::reinforce::tests::assert_reinforce_contract();
        crate::compiler_activated::scavenge::tests::scavenge_compiles_renders_and_roundtrips();
        crate::compiler_activated::eternalize::tests::printed_keyword_catalog_codec_and_rendering();
        crate::compiler_activated::unearth::tests::unearth_oracle_compiles_and_renders();
        crate::compiler_ward::tests::unprinted_ward_is_refused();
        crate::compiler_ward::tests::ward_mana_and_life_oracle_text_compile_and_render();
        crate::compiler_triggers::heroic::tests::assert_heroic_contract();
        crate::compiler_triggers::valiant::tests::valiant_compiles_renders_roundtrips_generic_effects();
        crate::compiler_triggers::repartee::tests::repartee_effects_compile_render_and_roundtrip();
        crate::compiler_triggers::landfall::tests::assert_landfall_contract();
        crate::compiler_crew::tests::assert_crew_threshold_lowers_as_shared_tap_cost_and_type_change();
        crate::compiler_saddle::tests::thresholds_timing_observation_and_artifact_roundtrip();
        crate::compiler_saddle::tests::malformed_thresholds_are_refused_and_attack_observation_is_preserved();
        crate::compiler_devoid_tests::devoid_plain_and_reminder_clauses_define_color_without_changing_identity();
        crate::compiler_devoid_tests::devoid_metadata_without_oracle_clause_does_not_define_color();
        crate::compiler_fight::tests::oracle_entry_fight_lowers_from_generic_text();
        crate::compiler_fight::tests::oracle_two_target_fight_requires_disjoint_creature_types();
        crate::compiler_improvise_tests::assert_improvise_compiler_contract();
        crate::compiler_convoke_devour_order_tests::
            devour_does_not_hide_source_order_of_intrinsic_keywords();
        crate::compiler_convoke_tests::convoke_compiles_from_plain_reminder_and_compound_oracle_text();
        crate::compiler_convoke_tests::convoke_metadata_does_not_accept_a_near_miss();
        crate::compiler_activated::typecycling::tests::typecycling_compiles_and_renders_from_typed_search();
        crate::compiler_activated::typecycling::tests::step_through_compiles_both_clauses();
        crate::compiler_delve_tests::delve_compiles_from_plain_reminder_and_compound_oracle_text();
        crate::compiler_delve_tests::delve_metadata_does_not_accept_a_near_miss();
        crate::compiler_deathtouch_foundation_tests::deathtouch_keyword_lowers_from_plain_and_reminder_oracle_text();
        crate::compiler_deathtouch_foundation_tests::a_deathtouch_metadata_hint_does_not_turn_unrelated_oracle_text_into_the_keyword();
        crate::compiler_umbra_armor_tests::metadata_does_not_admit_an_unsupported_umbra_clause();
        crate::compiler_indestructible_foundation_tests::indestructible_lowers_on_creatures_and_artifact_lands();
        crate::compiler_indestructible_foundation_tests::a_keyword_hint_does_not_turn_a_near_miss_into_indestructible();
        crate::compiler_menace_tests::menace_oracle_forms_compile_and_render_as_a_keyword();
        crate::compiler_menace_tests::a_similar_word_does_not_lower_to_menace();
        crate::compiler_triggers::graveyard_damage::tests::assert_parses_and_lowers_combat_damage_graveyard_life_loss();
        crate::compiler_flash_tests::flash_oracle_keyword_compiles_in_plain_reminder_and_compound_forms();
        crate::compiler_flash_tests::flash_like_word_is_not_the_keyword();
        crate::compiler_hexproof_tests::hexproof_plain_and_reminder_text_compile_as_a_keyword();
        crate::compiler_hexproof_tests::hexproof_metadata_does_not_admit_a_near_miss();
        crate::compiler_shroud_tests::assert_shroud_contract();
        crate::compiler_flash_tests::assert_flash_and_first_strike_compile_and_render_from_oracle();
        crate::compiler_flashback::assert_flashback_mana_cost_compiles_as_typed_alternative();
    }

    #[test]
    fn accepts_only_supported_keywords_present_in_source_metadata() {
        crate::compiler_spell_mastery::tests::spell_mastery_composes_typed_effects_and_renders_without_card_dispatch();
        crate::compiler_spell_mastery::tests::spell_mastery_near_miss_and_metadata_do_not_grant_the_condition();
        crate::compiler_skulk_tests::oracle_forms_roundtrip_and_render_without_source_text();
        crate::compiler_skulk_tests::stable_tag_grants_targets_and_near_miss_share_one_keyword();
        crate::compiler_annihilator::tests::numeric_instances_compile_render_and_round_trip();
        crate::compiler_annihilator::exemplar_tests::exact_oracle_exemplars_compile();
        crate::compiler_activated::transmute::tests::transmute_compiles_renders_and_roundtrips_on_every_card_type();
        crate::compiler_mobilize::tests::mobilize_compiles_parameterized_attacking_token_batches();
        crate::compiler_mobilize::tests::mobilize_does_not_rebind_a_delayed_source_sacrifice();
        crate::compiler_mobilize::tests::mobilize_renders_decodes_and_round_trips();
        crate::compiler_myriad::tests::oracle_myriad_lowers_to_a_source_attack_and_one_copy_instruction();
        crate::compiler_myriad::tests::oracle_myriad_renders_decodes_and_round_trips();
        crate::compiler_myriad::tests::myriad_and_intrinsic_keywords_keep_their_printed_positions();
        crate::compiler_myriad::tests::repeated_myriad_in_one_clause_has_distinct_delayed_links();
        assert_keyword_family_contracts();
        crate::compiler_intimidate_tests::oracle_forms_roundtrip_and_render_without_source_text();
        crate::compiler_intimidate_tests::stable_tag_grants_targets_and_near_miss_share_one_keyword(
        );
        crate::compiler_horsemanship_tests::oracle_forms_roundtrip_and_render();
        crate::compiler_horsemanship_tests::stable_grant_tag_and_near_miss();
        crate::compiler_horsemanship_tests::target_and_grant_use_the_same_keyword();
        for oracle_text in ["Lifelink", "Flying, lifelink"] {
            let keywords = if oracle_text == "Lifelink" {
                r#"["Lifelink"]"#
            } else {
                r#"["Flying","Lifelink"]"#
            };
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000a515","name":"Generic Lifelink Creature","layout":"normal","mana_cost":"{{1}}{{W}}","type_line":"Creature — Knight","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":{keywords}}}"#,
            );
            let compiled = compile_json_line(&source, &default_ruleset().expect("ruleset"))
                .expect("lifelink compiles");
            assert!(
                compiled
                    .card
                    .keywords
                    .iter()
                    .any(|keyword| keyword == "Lifelink")
            );
        }
        assert_eq!(crate::GrantedKeyword::Deathtouch.runtime_tag(), 18);
        assert_eq!(crate::GrantedKeyword::Lifelink.runtime_tag(), 19);
        assert_eq!(
            crate::GrantedKeyword::from_runtime_tag(18),
            Some(crate::GrantedKeyword::Deathtouch)
        );
        assert_eq!(
            crate::GrantedKeyword::from_runtime_tag(19),
            Some(crate::GrantedKeyword::Lifelink)
        );
        assert_eq!(
            crate::compiler_static::parse_granted_keyword("lifelink"),
            Some(crate::GrantedKeyword::Lifelink)
        );
        crate::compiler_spell_prohibition::tests::assert_dromoka_clauses_lower_to_separate_restrictions();
        assert!(supported_source_keyword("Regenerate"));
        assert!(supported_source_keyword("Heal"));
        assert!(supported_source_keyword("Cumulative upkeep"));
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000024","name":"Any Thorn Knight","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Human Knight","oracle_text":"Protection from red; banding","power":"2","toughness":"2","keywords":["Protection","Banding"]}"#,
            &ruleset,
        )
        .expect("compound protection and banding");
        assert_eq!(
            compiled.card.keywords,
            vec!["Protection".to_owned(), "Banding".to_owned()]
        );
    }

    #[test]
    fn printed_helium_squirter_counter_qualified_grant_compiles_and_renders() {
        let source = serde_json::json!({
            "oracle_id": "a65ba9bd-1bc6-41c1-a2a4-04b97a5e9541",
            "name": "Helium Squirter", "layout": "normal", "mana_cost": "{4}{U}",
            "type_line": "Creature — Beast Mutant", "power": "0", "toughness": "0",
            "keywords": ["Graft"],
            "oracle_text": "Graft 3 (This creature enters with three +1/+1 counters on it. Whenever another creature enters, you may move a +1/+1 counter from this creature onto it.)\n{1}: Target creature with a +1/+1 counter on it gains flying until end of turn."
        }).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
        let activated = compiled
            .abilities
            .iter()
            .find(|a| a.spec.activation.is_some())
            .unwrap();
        let crate::TargetSpecPredicate::ObjectMatching { predicate, .. } =
            &activated.spec.targets[0].predicate
        else {
            panic!("node target predicate")
        };
        let mut has_counter = false;
        predicate.visit(&mut |part| {
            has_counter |= matches!(
                part,
                vizier_rules::ObjectPredicate::CounterCount {
                    kind: Some(crate::CounterKind::PlusOnePlusOne),
                    comparison: vizier_rules::IntegerComparison::GreaterThan,
                    value: 0,
                }
            );
        });
        assert!(has_counter, "{predicate:?}");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).unwrap(),
            "Graft 3\n{1}: Target creature with a +1/+1 counter on it gains flying until end of turn."
        );
    }
}
