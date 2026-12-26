//! Validate keywords and enforce their printed order after node lowering.
use crate::{
    CompiledAbility, EffectSpec, FrameSyntax, FrameSyntaxSubject, LandwalkLandQuality, Layout,
    NormalizedCard,
};

pub(super) fn finish(
    card: &mut NormalizedCard,
    origins: &[FrameSyntax],
    faces: &[super::input::AstFace],
    abilities: &[CompiledAbility],
    kicker_costs: &[Option<crate::KickerCost<crate::ManaCostExpr>>],
    performed: &[&str],
) -> Result<(), &'static str> {
    let flags = origins.iter().filter_map(|origin| {
        let source = origin.value();
        if let FrameSyntaxSubject::Keyword(name) = &source.subject {
            Some((source.face_index, name.as_str()))
        } else {
            None
        }
    });
    // Node keywords have no frame syntax. Split cards and transform
    // cards both require checking declarations across the printed faces.
    let declarations = |keyword: &str| {
        flags
            .clone()
            .filter_map(|(index, name)| (name == keyword).then_some(index))
            .chain(
                faces
                    .iter()
                    .enumerate()
                    .filter_map(|(index, face)| face.declares(keyword).then_some(index)),
            )
            .collect::<Vec<_>>()
    };
    let fuse_faces = declarations("Fuse");
    let fuse_hint = card.keywords.iter().any(|keyword| keyword == "Fuse");
    match (card.layout, fuse_faces.as_slice(), fuse_hint) {
        (_, [], false) | (Layout::Split, [0, 1], _) => {}
        _ => return Err("Fuse requires a declaration on each split face"),
    }
    if declarations("Aftermath").into_iter().any(|face| {
        card.layout != Layout::Split
            || !card.faces[face]
                .type_line
                .card_types
                .iter()
                .any(|kind| matches!(kind.as_str(), "Instant" | "Sorcery"))
    }) {
        return Err("Aftermath requires a split spell face");
    }
    let day_faces = declarations("Daybound");
    let night_faces = declarations("Nightbound");
    match (card.layout, day_faces.as_slice(), night_faces.as_slice()) {
        (_, [], [])
        | (Layout::Transform, [0], [1])
        // Single-faced sources can establish the designation in a scenario.
        | (Layout::Normal, [0], [] | [0])
        | (Layout::Normal, [], [0]) => {}
        _ => return Err("Daybound and Nightbound require paired transform faces"),
    }
    let disturb = card
        .faces
        .first()
        .is_some_and(|face| face.disturb_cost.is_some());
    if disturb && card.layout != Layout::Transform {
        return Err("Disturb requires the front face of a transforming double-faced card");
    }
    if card
        .faces
        .first()
        .is_some_and(|face| face.converted_cast_cost.is_some())
        && (card.layout != Layout::Transform || card.faces.len() != 2)
    {
        return Err(
            "More Than Meets the Eye requires the front face of a transforming double-faced card",
        );
    }
    for (_, name) in flags {
        if !card.keywords.iter().any(|keyword| name == keyword) {
            card.keywords.push(name.to_owned());
        }
    }
    if abilities
        .iter()
        .any(|ability| ability.mechanic_id == "cost.teamwork")
        && !card.keywords.iter().any(|keyword| keyword == "Teamwork")
    {
        card.keywords.push("Teamwork".to_owned());
    }
    for keyword in &card.keywords {
        let repeatable = match keyword.as_str() {
            "Kicker" => false,
            "Multikicker" => true,
            "Meld" if card.layout == Layout::Meld => continue,
            _ => {
                // Only a keyword ability has rules meaning without its text
                // (rule 702.1). The node that performs an action or that an
                // ability word labels carries the whole meaning.
                if crate::compiler_keywords::is_keyword_ability(keyword)
                    && !performed.contains(&keyword.as_str())
                {
                    validate_keyword(keyword, origins, faces, abilities)?;
                }
                continue;
            }
        };
        if !kicker_costs
            .iter()
            .flatten()
            .any(|cost| cost.repeatable == repeatable)
        {
            return Err("Kicker metadata has no matching AST cost");
        }
    }
    Ok(())
}

fn validate_keyword(
    keyword: &str,
    origins: &[FrameSyntax],
    faces: &[super::input::AstFace],
    abilities: &[CompiledAbility],
) -> Result<(), &'static str> {
    // Frame syntax or a lowered ability declares a printed flag.
    let declared = |name: &str| {
        crate::compiler_keywords::has_intrinsic_origin(origins, name, None)
            || faces.iter().any(|face| face.declares(name))
    };
    let has_label = |ability: &CompiledAbility| {
        usize::try_from(ability.face_index)
            .ok()
            .and_then(|index| faces.get(index))
            .is_some_and(|face| face.has_keyword_at(keyword, ability.ordinal))
    };
    // An ability word has no rules meaning (rule 207.2c). Node lowering,
    // which displays the abilities it emits, lowers the whole labelled
    // ability, so its printed label witnesses the word.
    if abilities
        .iter()
        .any(|ability| ability.display.is_some() && has_label(ability))
    {
        return Ok(());
    }
    if abilities
        .iter()
        .any(|ability| executable_keyword(keyword, ability))
        || (keyword == "Landwalk"
            && [
                "Plainswalk",
                "Islandwalk",
                "Swampwalk",
                "Mountainwalk",
                "Forestwalk",
            ]
            .into_iter()
            .any(declared))
    {
        return Ok(());
    }
    let has_program = || {
        abilities
            .iter()
            .any(|ability| program_matches_keyword(keyword, ability))
    };
    let (validated, error) = match keyword {
        "Equip" => (
            abilities.iter().any(|ability| {
                ability
                    .spec
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.equip)
            }),
            "Equip has no admitted AST ability",
        ),
        "Crew" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "continuous.crew"),
            "Crew has no admitted AST ability",
        ),
        "Exhaust" | "Power-up" => (
            has_program(),
            "activation keyword has no matching AST limit",
        ),
        "Cipher" => (
            abilities
                .iter()
                .any(|ability| ability.spec.effects.contains(&EffectSpec::CipherEncode)),
            "Cipher has no admitted AST action",
        ),
        "Escalate" => (
            abilities.iter().any(|ability| {
                ability
                    .spec
                    .mode_choice
                    .as_ref()
                    .is_some_and(|choice| choice.extension.escalate.is_some())
            }),
            "Escalate has no admitted AST mode surcharge",
        ),
        "Enchant" => (has_program(), "Enchant has no admitted AST ability"),
        "Cycling" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "card_flow.cycling" | "card_flow.typecycling"
                )
            }),
            "Cycling has no admitted AST ability",
        ),
        "Forecast" => (
            has_program(),
            "Forecast has no admitted source reveal payment",
        ),
        "Teamwork" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "cost.teamwork"),
            "Teamwork has no admitted AST cost",
        ),
        keyword if crate::compiler_activated::typecycling::source_keyword(keyword) => (
            abilities
                .iter()
                .any(|ability| typecycling_keyword(keyword, ability)),
            "Typecycling metadata has no matching AST search",
        ),
        "Companion" => (
            has_program(),
            "Companion has no admitted AST deck condition",
        ),
        "Plot" => (
            crate::compiler_keywords::has_intrinsic_origin(origins, keyword, None)
                || abilities
                    .iter()
                    .any(crate::compiler_plot::plots_library_card),
            "Plot has no admitted AST casting action or plotted-card effect",
        ),
        "Sunburst" => (
            has_program(),
            "Sunburst has no admitted AST entry replacement",
        ),
        "Compleated" => (has_program(), "Compleated has no admitted AST declaration"),
        _ => (
            declared(keyword)
                // The finalizer strips imported grantable hints without an
                // intrinsic origin on a printed face.
                || crate::compiler_static::parse_granted_keyword(&keyword.to_ascii_lowercase())
                    .is_some(),
            "unsupported keyword data",
        ),
    };
    validated.then_some(()).ok_or(error)
}

fn typecycling_keyword(keyword: &str, ability: &CompiledAbility) -> bool {
    if ability.mechanic_id != "card_flow.typecycling" {
        return false;
    }
    if keyword == "Typecycling" {
        return true;
    }
    let choice = ability
        .spec
        .activation
        .as_ref()
        .and_then(|activation| activation.resolution_object_choice.as_ref());
    let Some(choice) = choice else {
        return false;
    };
    if keyword == "Landcycling" {
        use crate::{PermanentType, TargetSpecPredicate};
        return matches!(&choice.predicate, TargetSpecPredicate::ZoneCards {
            card_types, required_subtypes, ..
        } if card_types.as_slice() == [PermanentType::Land]
            || matches!(required_subtypes.as_slice(), [subtype] if matches!(
                subtype.as_str(), "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
            )));
    }
    keyword
        .strip_suffix("cycling")
        .and_then(crate::compiler_activated::typecycling::predicate)
        .is_some_and(|predicate| choice.predicate == predicate)
}

pub(super) fn program_matches_keyword(keyword: &str, ability: &CompiledAbility) -> bool {
    let spec = &ability.spec;
    match keyword {
        "Enchant" => spec.effects.as_slice() == [EffectSpec::AuraAttachment],
        "Forecast" => spec.additional_costs.iter().any(|cost| {
            matches!(
                cost,
                crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::ForecastReveal { .. }
                )
            )
        }),
        "Power-up" | "Exhaust" => spec.activation.as_ref().is_some_and(|activation| {
            matches!(
                (keyword, activation.tracking),
                ("Power-up", crate::ActivationTracking::PowerUp)
                    | ("Exhaust", crate::ActivationTracking::Exhaust)
            )
        }),
        "Regenerate" | "Heal" => spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::Regenerate { .. })),
        "Amass" => spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::Amass { .. })),
        "Companion" => {
            vizier_content_magic::decode_companion(&ability.program).is_some()
                || spec.effects.iter().any(|effect| {
                    matches!(
                        effect,
                        EffectSpec::StaticEffectDiscardMayTopdeck(
                            crate::StaticRuleEffect::Companion(_)
                        )
                    )
                })
        }
        "Manifest" => spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::Manifest { .. })),
        "Manifest dread" => spec.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::Manifest {
                    source: crate::ability_spec::ManifestSource::Dread,
                    ..
                }
            )
        }),
        "Sunburst" => crate::compiler_sunburst::is_sunburst(ability),
        "Compleated" => ability.program == vizier_content_magic::compleated::program(),
        _ => false,
    }
}

pub(super) fn executable_keyword(keyword: &str, ability: &CompiledAbility) -> bool {
    if matches!(keyword, "Adapt" | "Convert")
        && vizier_content_magic::convert_adapt_program::decode(&ability.program).is_some()
    {
        return true;
    }
    if crate::compiler_activation_word::is_count_word(keyword, &ability.mechanic_id) {
        return true;
    }
    let name = match ability.mechanic_id.as_str() {
        "continuous.threshold_static_modifier"
        | "continuous.threshold_static_modifier_leading"
        | "continuous.threshold_static_modifier_leading_all_color" => "Threshold",
        "continuous.descend_static_modifier" | "continuous.descend_additional_blocker_limit" => {
            "Descend"
        }
        "protection.from_color"
        | "protection.from_artifacts"
        | "protection.from_instants"
        | "protection.from_multicolored"
        | "protection.from_quality" => "Protection",
        "ward.counter_unless_paid" => "Ward",
        "craft.return_transformed" => "Craft",
        "echo.pay_or_sacrifice" => "Echo",
        "cost.reduction.affinity" => "Affinity",
        "upkeep.cumulative_payment"
        | "upkeep.cumulative_life_payment"
        | "upkeep.cumulative_sacrifice_land_payment" => "Cumulative upkeep",
        "bloodthirst.entry_counters" => "Bloodthirst",
        "keyword.fading.upkeep" => "Fading",
        "trigger.upkeep_remove_time_counter" => "Vanishing",
        "toxic.combat_damage_poison" => "Toxic",
        "explore" => "Explore",
        "keyword.attack_other_power" => "Battle cry",
        "keyword.afterlife" => "Afterlife",
        "keyword.annihilator" => "Annihilator",
        "amplify.entry" => "Amplify",
        "keyword.blocked_defender_life_loss" => "Afflict",
        "keyword.bushido" => "Bushido",
        "keyword.champion_entry" => "Champion",
        "keyword.evolve" => "Evolve",
        "keyword.exploit" => "Exploit",
        "keyword.enlist" => "Enlist",
        "keyword.exalted" => "Exalted",
        "keyword.extort" => "Extort",
        "keyword.fabricate" | "keyword.fabricate.reminder" => "Fabricate",
        "keyword.flanking" => "Flanking",
        "keyword.graft.move" => "Graft",
        "keyword.ingest" => "Ingest",
        "keyword.living_weapon" => "Living weapon",
        "keyword.job_select" => "Job select",
        "keyword.for_mirrodin" => "For Mirrodin!",
        "hideaway" => "Hideaway",
        "keyword.haunt" => "Haunt",
        "keyword.ravenous.draw" => "Ravenous",
        "continuous.living_metal" => "Living metal",
        "keyword.mentor" => "Mentor",
        "keyword.modular.death" => "Modular",
        "combat.ninjutsu" => "Ninjutsu",
        "keyword.opponents_attacked_pump" => "Melee",
        "keyword.persist" => "Persist",
        "keyword.soulshift" => "Soulshift",
        "keyword.soulbond" => "Soulbond",
        "keyword.dethrone" => "Dethrone",
        "keyword.training" => "Training",
        "keyword.casualty" => "Casualty",
        "keyword.demonstrate" => "Demonstrate",
        "keyword.conspire" => "Conspire",
        "card_flow.transmute" => "Transmute",
        "card_flow.transfigure" => "Transfigure",
        "keyword.fortify" => "Fortify",
        "keyword.gravestorm" => "Gravestorm",
        "keyword.prowess" => "Prowess",
        "keyword.provoke" => "Provoke",
        "keyword.firebending" => "Firebending",
        "keyword.increment" => "Increment",
        "tribute.entry" => "Tribute",
        "keyword.compleated.entry" => "Compleated",
        "squad" => "Squad",
        "web-slinging" => "Web-slinging",
        "keyword.rampage" => "Rampage",
        "keyword.reinforce" => "Reinforce",
        "keyword.renown" | "keyword.renown.reminder" => "Renown",
        "keyword.undying" => "Undying",
        "riot.entry" => "Riot",
        "keyword.unleash.entry" | "keyword.unleash.block" => "Unleash",
        "devour.entry" => "Devour",
        "dredge.draw_replacement" => "Dredge",
        "attachment.reconfigure_attach" => "Reconfigure",
        "offspring" => "Offspring",
        "casting.cascade" => "Cascade",
        "keyword.ripple" => "Ripple",
        "keyword.myriad" => "Myriad",
        "trigger.attacking_token_batch_delayed_sacrifice" => "Mobilize",
        "card_flow.recruit" => "Recruit",
        "support" | "continuous.temporary_control_untap_haste"
            if ability.syntax_form.starts_with("keyword.support.")
                || ability.syntax_form == "spell.support_temporary_control" =>
        {
            "Support"
        }
        "trigger.alliance" => "Alliance",
        "trigger.flurry" => "Flurry",
        "trigger.valiant" => "Valiant",
        "morbid.trigger" => "Morbid",
        "counter.bolster" | "counter.bolster.reminder" => "Bolster",
        "object.amass" | "object.amass.reminder" => "Amass",
        "layout.saga_read_ahead" => "Read ahead",
        "object.endure" | "object.endure.reminder" => "Endure",
        "object.incubate" => "Incubate",
        "object.saddle" | "object.saddle.reminder" => "Saddle",
        "casting.discover" => "Discover",
        "trigger.survival" => "Survival",
        "trigger.repartee" => "Repartee",
        "lieutenant.trigger" | "continuous.lieutenant" => "Lieutenant",
        "keyword.storm" => "Storm",
        "keyword.replicate" => "Replicate",
        "casting.rebound" => "Rebound",
        "casting.plot" => "Plot",
        "casting.split_second" => "Split second",
        "foretell" => "Foretell",
        "card_flow.unearth" => "Unearth",
        "keyword.scavenge" => "Scavenge",
        "card_flow.embalm" => "Embalm",
        "card_flow.eternalize" => "Eternalize",
        "keyword.encore" => "Encore",
        "dash" => "Dash",
        "blitz" => "Blitz",
        "warp" => "Warp",
        "emerge" => "Emerge",
        "keyword.outlast" => "Outlast",
        "keyword.backup" => "Backup",
        "surge" => "Surge",
        "casting.impending" => "Impending",
        "morph" => "Morph",
        "megamorph" => "Megamorph",
        "disguise" => "Disguise",
        "combat.landwalk_land_quality"
        | "combat.landwalk_subtype"
        | "combat.snow_landwalk_subtype" => {
            if keyword == "Landwalk" {
                return true;
            }
            return match ability.spec.effects.as_slice() {
                [EffectSpec::LandwalkLandQuality(quality)] => {
                    keyword
                        == match quality {
                            LandwalkLandQuality::Legendary => "Legendary landwalk",
                            LandwalkLandQuality::Nonbasic => "Nonbasic landwalk",
                            LandwalkLandQuality::Snow => "Snow landwalk",
                        }
                }
                [EffectSpec::StaticLandwalkSubtype { subtype }] => {
                    keyword == format!("{subtype}walk")
                }
                [EffectSpec::SnowLandwalkSubtype { subtype }] => {
                    keyword == format!("Snow {subtype}walk")
                }
                _ => false,
            };
        }
        _ => return false,
    };
    name.eq_ignore_ascii_case(keyword)
}
