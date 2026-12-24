#[path = "compiler_prepare_card.rs"]
mod prepare;
use prepare::prepare_card;
#[cfg(feature = "oracle-grammar")]
#[path = "oracle_frontend.rs"]
mod oracle_grammar;
#[cfg(feature = "oracle-grammar")]
pub(crate) use oracle_grammar::keyword_presentation;
#[cfg(feature = "oracle-grammar")]
pub use oracle_grammar::{OracleGrammarCompiler, OracleGrammarLoadError, OracleGrammarSnapshot};
#[path = "compiler_finish.rs"]
mod finish;
#[path = "compiler_frame_syntax.rs"]
pub(crate) mod frame_syntax;
pub use frame_syntax::{FrameSource, FrameSyntax, FrameSyntaxSubject};
#[path = "compiler_spell_cantrip.rs"]
pub(super) mod spell_cantrip;
pub use crate::compiler_types::{CompiledAbility, SourceDisplay, SourceToken, StructuredAbility};
pub use token_definitions::CompiledToken;
#[path = "compiler_basic_land_mana.rs"]
mod basic_land_mana;
#[path = "compiler_blank_text.rs"]
mod blank_text;
#[path = "compiler_composed_draw.rs"]
pub(crate) mod composed_draw;
#[path = "compiler_composed_targeted_counter.rs"]
pub(crate) mod composed_targeted_counter;
#[path = "compiler_composed_temporary_pump.rs"]
pub(super) mod composed_temporary_pump;
#[path = "compiler_link_group.rs"]
mod link_group;
#[path = "compiler_linked.rs"]
pub(super) mod linked;
#[path = "compiler_normalize_values.rs"]
mod normalize_values;
#[cfg(test)]
#[path = "compiler_spell_sequence.rs"]
pub(crate) mod spell_sequence;
#[path = "compiler_token_definitions.rs"]
mod token_definitions;
use crate::source::{CardSource, NormalizedCard};
use crate::{
    AbilityAst, CardCoverage, CoverageStatus, Diagnostic, EffectRecipient, EffectSpec, Layout,
    ManaColor, NumberExpr, NumberVariable, PermanentSelector, UnsupportedReason,
};
#[cfg(test)]
use crate::{CoverageReport, GrantedKeyword, KeywordConstraint, PermanentType};
pub use crate::{compiler_modal::CompiledMode, compiler_ruleset::default_ruleset};
use normalize_values::{normalize_destroy_values, normalize_optional_values};
use std::collections::BTreeSet;
#[cfg(test)]
use vizier_core::Hash256;

use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Program, ProgramKind, Ruleset};
#[must_use]
#[cfg(test)]
pub(crate) fn compiler_hash() -> Hash256 {
    crate::compiler_fingerprint::compiler_hash()
}
#[path = "compiler_input.rs"]
mod input;
#[cfg(test)]
pub(crate) use compile_oracle_fixture as compile_json_line;
pub use input::{CardCompilerInput, CompiledCard};

#[cfg(test)]
pub(crate) fn compile_oracle_fixture(
    input: &str,
    ruleset: &Ruleset,
) -> Result<CompiledCard, Box<CardCoverage>> {
    let source = serde_json::from_str(input)
        .map_err(|error| Box::new(invalid_json_coverage(&error, input.len())))?;
    CardCompilerInput::Oracle(source).compile(ruleset)
}
/// Compiles Oracle Grammar fixtures and retains each coverage result.
#[cfg(test)]
#[must_use]
pub(crate) fn audit_oracle_fixtures(input: &str, ruleset: &Ruleset) -> CoverageReport {
    CoverageReport::from_cards(
        input
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                compile_oracle_fixture(line, ruleset)
                    .map_or_else(|coverage| *coverage, |card| card.coverage)
            }),
    )
}
fn invalid_json_coverage(error: &serde_json::Error, length: usize) -> CardCoverage {
    CardCoverage {
        oracle_id: String::new(),
        local_id: None,
        layout: Layout::Normal,
        status: CoverageStatus::Unsupported,
        syntax_forms: BTreeSet::new(),
        mechanic_ids: BTreeSet::new(),
        required_capabilities: BTreeSet::new(),
        diagnostics: vec![Diagnostic {
            reason: UnsupportedReason::InvalidSource,
            face: None,
            ability: None,
            source_start: 0,
            source_end: length,
            detail: error.to_string(),
        }],
    }
}
fn finish_oracle_source(mut card: CompiledCard) -> Result<CompiledCard, Box<CardCoverage>> {
    crate::compiler_fuse::augment(&mut card)?;
    #[cfg(feature = "oracle-grammar")]
    if let input::InputProvenance::OracleGrammar(origins) = &mut card.provenance {
        origins.capture_final_frame(&card.card);
    }
    // Text-changing costs rewrite an inner compilation; retain its final source-owned output.
    card.ability_sources = input::AbilitySources::capture(&card.abilities, &card.tokens);
    card.frame_sources =
        input::FrameSources::capture(&card.card, &card.kicker_costs, &card.frame_syntax)
            .map_err(|error| input::source_failure(&card.coverage, error))?;
    Ok(card)
}

/// # Errors
///
/// Returns complete coverage diagnostics for invalid structured input or IR.
pub fn compile_structured_card(
    source: CardSource,
    structured: &[StructuredAbility],
    ruleset: &Ruleset,
) -> Result<CompiledCard, Box<CardCoverage>> {
    #[cfg(feature = "oracle-grammar")]
    let declaration_source = source
        .oracle_text
        .iter()
        .chain(
            source
                .card_faces
                .iter()
                .filter_map(|face| face.oracle_text.as_ref()),
        )
        .any(|text| !text.trim().is_empty())
        .then(|| source.clone());
    let (mut card, mut coverage) = prepare_card(source)?;
    for restriction in structured
        .iter()
        .filter_map(|ability| crate::compiler_casting_timing::restriction_for_ast(&ability.ast))
    {
        card.casting_restrictions.insert(restriction);
    }
    let mut abilities = Vec::new();
    let mut identities = BTreeSet::new();
    #[cfg(feature = "oracle-grammar")]
    if let Some(source) = declaration_source.as_ref() {
        for compiled in oracle_grammar::structured_casting::bind(
            source,
            &mut card,
            structured,
            &mut coverage,
            ruleset,
        ) {
            oracle_grammar::node::record(&mut coverage, &mut abilities, compiled);
        }
    }
    crate::compiler_mutate::reject_structured_layout(&card, &mut coverage);
    crate::compiler_prototype::reject_structured_layout(&card, &mut coverage);
    #[cfg(not(feature = "oracle-grammar"))]
    for (index, face) in card.faces.iter().enumerate() {
        if !face.oracle_text.trim().is_empty() {
            reject_structured_text(
                &mut coverage,
                index,
                face.oracle_text.len(),
                "casting declarations require Oracle Grammar support",
            );
        }
    }
    for ability in structured {
        let Ok(face_index) = usize::try_from(ability.face_index) else {
            record_structured_error(&mut coverage, ability, "face index exceeds platform size");
            continue;
        };
        let Ok(ability_index) = usize::try_from(ability.ordinal) else {
            record_structured_error(
                &mut coverage,
                ability,
                "ability ordinal exceeds platform size",
            );
            continue;
        };
        if face_index >= card.faces.len() {
            record_structured_error(&mut coverage, ability, "ability references an unknown face");
            continue;
        }
        if !identities.insert((ability.face_index, ability.ordinal)) {
            record_structured_error(&mut coverage, ability, "duplicate ability ordinal");
            continue;
        }
        let ast = match normalize_structured_ast(&ability.ast) {
            Ok(ast) => ast,
            Err(detail) => {
                record_structured_error(&mut coverage, ability, detail);
                continue;
            }
        };
        let (syntax, mechanic) = crate::compiler_structured::structured_metadata(&ast);
        lower_and_record(
            LowerRequest {
                ast,
                syntax,
                mechanic,
                source: syntax.to_owned(),
                face: face_index,
                ability: ability_index,
            },
            ruleset,
            &mut abilities,
            &mut coverage,
        );
    }
    for (face_index, face) in card.faces.iter().enumerate() {
        basic_land_mana::lower_for_face(face, face_index, ruleset, &mut abilities, &mut coverage);
    }
    let kicker_costs = vec![None; card.faces.len()];
    crate::compiler_rebound::remove_lowered_keyword(&mut card, &abilities);
    finish::finish_card(
        card,
        abilities,
        kicker_costs,
        input::FrameInput::Structured,
        coverage,
        ruleset,
    )
}

fn reject_structured_text(coverage: &mut CardCoverage, face: usize, end: usize, detail: &str) {
    coverage.diagnostics.push(Diagnostic {
        reason: UnsupportedReason::InvalidSource,
        face: Some(face),
        ability: None,
        source_start: 0,
        source_end: end,
        detail: format!(
            "structured behavior input cannot also supply Oracle behavior text: {detail}"
        ),
    });
}

/// A linked emblem already has verified command-zone programs.
pub(crate) fn compile_emblem_template(
    source: CardSource,
    abilities: Vec<CompiledAbility>,
    ruleset: &Ruleset,
) -> Result<CompiledCard, Box<CardCoverage>> {
    let (card, mut coverage) = prepare_card(source)?;
    for ability in &abilities {
        coverage.syntax_forms.insert(ability.syntax_form.clone());
        coverage.mechanic_ids.insert(ability.mechanic_id.clone());
        coverage
            .required_capabilities
            .extend(ability.program.required_capabilities.iter().copied());
    }
    finish::finish_card(
        card,
        abilities,
        vec![None],
        input::FrameInput::Structured,
        coverage,
        ruleset,
    )
}

fn normalize_structured_ast(ast: &AbilityAst) -> Result<AbilityAst, &'static str> {
    crate::compiler_resolution_number::validate_quantities(ast)?;
    crate::compiler_damage::validate_ast(ast)?;
    crate::compiler_hand_reset::validate_ast(ast)?;
    if let Some(composed) = normalize_composed_ast(ast) {
        return composed;
    }
    Ok(ast.clone())
}

fn normalize_composed_ast(ast: &AbilityAst) -> Option<Result<AbilityAst, &'static str>> {
    let mut normalized = match crate::compiler_token::normalize_ast(ast) {
        Some(Ok(ast)) => ast,
        Some(Err(error)) => return Some(Err(error)),
        None => ast.clone(),
    };
    let mana_kind_choices = match &mut normalized {
        AbilityAst::ActivatedEffects { activation, .. } if activation.mana_ability => {
            let choices = activation
                .mana_kind_choices
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();
            if choices.contains(&ManaColor::Colorless) {
                return Some(Err("mana color choice cannot include colorless"));
            }
            activation.mana_kind_choices = choices.into_iter().collect();
            activation.mana_kind_choices.clone()
        }
        _ => Vec::new(),
    };
    let targets = match &mut normalized {
        AbilityAst::ActivatedEffects { targets, .. } => Some(targets),
        AbilityAst::SpellEffects(spell) => Some(&mut spell.targets),
        AbilityAst::TriggeredEffects { .. } | AbilityAst::StaticEffects { .. } => None,
        AbilityAst::StaticGrantAbility { .. } => return None,
    };
    if let Some(targets) = targets
        && let Err(error) = normalize_target_predicates(targets)
    {
        return Some(Err(error));
    }
    if let Err(error) = normalize_trigger_filters(&mut normalized) {
        return Some(Err(error));
    }
    let effects = match &mut normalized {
        AbilityAst::ActivatedEffects { effects, .. }
        | AbilityAst::TriggeredEffects { effects, .. }
        | AbilityAst::StaticEffects { effects, .. } => effects,
        AbilityAst::SpellEffects(spell) => &mut spell.effects,
        AbilityAst::StaticGrantAbility { .. } => unreachable!("composed AST checked above"),
    };
    for effect in effects {
        match effect {
            crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                choices,
                ..
            }) => {
                if choices.is_empty()
                    || choices.iter().any(|choice| {
                        choice.is_empty() || choice.len() > usize::from(MAXIMUM_BOUNDED_ITEMS)
                    })
                {
                    return Some(Err("mana output is outside the bounded item limit"));
                }
                let discriminators = choices
                    .iter()
                    .map(|choice| choice[0])
                    .collect::<BTreeSet<_>>();
                if discriminators.len() != choices.len() {
                    return Some(Err("mana output choices need unique leading kinds"));
                }
                let expected_choices = choices.iter().map(|choice| choice[0]).collect::<Vec<_>>();
                if choices.len() > 1 && expected_choices != mana_kind_choices {
                    return Some(Err("mana choices must match the produced mana kinds"));
                }
                if choices.len() == 1 && !mana_kind_choices.is_empty() {
                    return Some(Err("fixed mana output must not register a kind choice"));
                }
            }
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                amount: NumberExpr::Constant(amount),
                ..
            }) if *amount <= 0 => return Some(Err("damage amount must be positive")),
            EffectSpec::TriggerPlayerChange {
                effect:
                    crate::TriggerEffect::GainLife { amount, .. }
                    | crate::TriggerEffect::MayGainLife { amount, .. },
            } if !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(amount) => {
                return Some(Err(
                    "triggered life gain is outside the bounded numeric vocabulary",
                ));
            }
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::LoseLife { amount, .. },
            } if !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(amount) => {
                return Some(Err(
                    "triggered life loss is outside the bounded numeric vocabulary",
                ));
            }
            EffectSpec::ScheduleEffect {
                unless_paid: Some((_, cost)),
                ..
            } if !(1..=u32::from(MAXIMUM_BOUNDED_ITEMS)).contains(cost) => {
                return Some(Err(
                    "scheduled cancellation cost is outside the bounded numeric vocabulary",
                ));
            }
            EffectSpec::Primitive(crate::EffectPrimitive::MassDamage { amount, .. })
                if !vizier_content_magic::mass_damage_program::admits_amount(amount) =>
            {
                return Some(Err("mass damage is outside the bounded numeric vocabulary"));
            }
            EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                permanent_types,
                players,
                ..
            }) => {
                if permanent_types.is_empty() && !*players {
                    return Some(Err("mass damage selector must include a recipient domain"));
                }
                *permanent_types = match normalize_optional_values(permanent_types) {
                    Ok(types) => types,
                    Err(error) => return Some(Err(error)),
                };
            }
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(amount),
                ..
            }) if !(0..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(amount) => {
                return Some(Err("life gain is outside the bounded numeric vocabulary"));
            }
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Variable(NumberVariable::Star),
                ..
            }) => return Some(Err("life gain is outside the bounded numeric vocabulary")),
            EffectSpec::Pump {
                power: NumberExpr::Variable(NumberVariable::Star) | NumberExpr::Add(_, _),
                ..
            }
            | EffectSpec::Pump {
                toughness: NumberExpr::Variable(NumberVariable::Star) | NumberExpr::Add(_, _),
                ..
            } => {
                return Some(Err(
                    "temporary power/toughness change is outside the numeric vocabulary",
                ));
            }
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                changes,
                ..
            }) if changes.values.iter().any(|value| {
                matches!(
                    value,
                    NumberExpr::Variable(NumberVariable::Star) | NumberExpr::Add(_, _)
                )
            }) =>
            {
                return Some(Err(
                    "temporary object-set power/toughness change is outside the numeric vocabulary",
                ));
            }
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                selection:
                    crate::MagicCharacteristicSetSelection {
                        attacking,
                        blocking,
                        ..
                    },
                ..
            }) if attacking == blocking && (*attacking || *blocking) => {
                return Some(Err(
                    "temporary object-set pump requires one combat role or all creatures",
                ));
            }
            EffectSpec::DestroyAll { selector, .. } => {
                let result = match selector {
                    PermanentSelector::CardTypes(permanent_types) => {
                        normalize_destroy_values(permanent_types).map(PermanentSelector::CardTypes)
                    }
                    PermanentSelector::CardTypesAtMostManaValue(permanent_types, maximum) => {
                        normalize_destroy_values(permanent_types).map(|types| {
                            PermanentSelector::CardTypesAtMostManaValue(types, *maximum)
                        })
                    }
                    PermanentSelector::CardTypesWithoutColor(permanent_types, color) => {
                        normalize_destroy_values(permanent_types)
                            .map(|types| PermanentSelector::CardTypesWithoutColor(types, *color))
                    }
                    PermanentSelector::BasicLandTypes(subtypes) => {
                        normalize_destroy_values(subtypes).map(PermanentSelector::BasicLandTypes)
                    }
                };
                *selector = match result {
                    Ok(selector) => selector,
                    Err(error) => return Some(Err(error)),
                };
            }
            EffectSpec::StaticSelectedPermanentEffects { selector, effects } => {
                if let Err(error) = normalize_static_selected(selector, effects) {
                    return Some(Err(error));
                }
            }
            _ => {}
        }
    }
    Some(Ok(normalized))
}

fn normalize_trigger_filters(ast: &mut AbilityAst) -> Result<(), &'static str> {
    let AbilityAst::TriggeredEffects { trigger, .. } = ast else {
        return Ok(());
    };
    if let Some(crate::TargetSpecPredicate::PermanentTypes(permanent_types)) =
        &mut trigger.object_filter
    {
        *permanent_types = normalize_destroy_values(permanent_types)?;
    }
    if let Some(crate::TriggerConditionSpec::NoPermanents { permanent_types }) =
        &mut trigger.intervening_condition
    {
        *permanent_types = normalize_destroy_values(permanent_types)?;
    }
    Ok(())
}

fn normalize_target_predicates(targets: &mut [crate::TargetSpec]) -> Result<(), &'static str> {
    for target in targets {
        match &mut target.predicate {
            crate::TargetSpecPredicate::PermanentTypes(permanent_types) => {
                *permanent_types = normalize_destroy_values(permanent_types)?;
            }
            crate::TargetSpecPredicate::SourceControllerZoneCards { card_types, .. }
            | crate::TargetSpecPredicate::SourceControllerZoneCardsWithColors {
                card_types, ..
            }
            | crate::TargetSpecPredicate::ZoneCards { card_types, .. }
            | crate::TargetSpecPredicate::TargetPlayerZoneCards { card_types, .. } => {
                *card_types = normalize_optional_values(card_types)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn normalize_static_selected(
    selector: &mut crate::StaticPermanentSelector,
    effects: &[crate::StaticPermanentEffect],
) -> Result<(), &'static str> {
    if !crate::compiler_static_color_effects::normalize_unrestricted_selector(selector, effects)? {
        selector.permanent_types =
            if selector.object_relation == crate::StaticObjectRelation::Source {
                normalize_optional_values(&selector.permanent_types)?
            } else {
                normalize_destroy_values(&selector.permanent_types)
                    .map_err(|_| "static permanent selector must include a card type")?
            };
    }
    selector.excluded_permanent_types =
        normalize_optional_values(&selector.excluded_permanent_types)?;
    if selector
        .excluded_permanent_types
        .iter()
        .any(|excluded| selector.permanent_types.contains(excluded))
    {
        return Err("static permanent selector cannot require and exclude one card type");
    }
    if effects.is_empty()
        || effects.len() > usize::from(MAXIMUM_BOUNDED_ITEMS)
        || effects
            .iter()
            .enumerate()
            .any(|(index, effect)| effects[..index].contains(effect))
    {
        return Err("static permanent effects must be nonempty, bounded, and unique");
    }
    Ok(())
}

fn record_structured_error(coverage: &mut CardCoverage, ability: &StructuredAbility, detail: &str) {
    coverage.diagnostics.push(Diagnostic {
        reason: UnsupportedReason::InvalidSource,
        face: usize::try_from(ability.face_index).ok(),
        ability: usize::try_from(ability.ordinal).ok(),
        source_start: 0,
        source_end: 0,
        detail: detail.to_owned(),
    });
}

pub(super) struct LowerRequest {
    pub(super) ast: AbilityAst,
    pub(super) syntax: &'static str,
    pub(super) mechanic: &'static str,
    pub(super) source: String,
    pub(super) face: usize,
    pub(super) ability: usize,
}

pub(super) fn lower_resolution_programs(
    spec: &crate::AbilitySpec,
) -> Result<
    (
        Program,
        Option<crate::compiler_schedule::ScheduledLink>,
        Vec<Program>,
    ),
    String,
> {
    if crate::compiler_flash_cleanup::scheduled(spec) {
        return Ok((
            lower_spec(spec),
            Some(crate::compiler_schedule::cleanup_sacrifice_link()),
            Vec::new(),
        ));
    }
    if let Some(primary) = crate::compiler_aura_reincarnation::lower(spec) {
        return Ok((primary, None, Vec::new()));
    }
    if let Some(primary) = crate::compiler_licid::lower(spec) {
        return Ok((primary, None, Vec::new()));
    }
    if let Some(primary) = crate::compiler_cost_only::lower(spec) {
        return Ok((primary, None, Vec::new()));
    }
    if let Some(primary) = crate::compiler_ninjutsu::lower(spec) {
        return Ok((primary, None, Vec::new()));
    }
    if let Some((primary, continuous_programs)) =
        crate::compiler_schedule::first_strike_payment_program(spec)
    {
        return Ok((primary, None, continuous_programs));
    }
    Ok(match crate::compiler_schedule::analyze_checked(spec)? {
        Some(crate::compiler_schedule::ScheduledPlan {
            primary,
            linked,
            continuous_programs,
        }) => (primary, Some(linked), continuous_programs),
        None => (lower_spec(spec), None, {
            let primary = crate::compiler_coven::primary_spec(spec)
                .or_else(|| crate::compiler_teamwork::primary(spec))
                .or_else(|| crate::compiler_prowl_riders::primary(spec))
                .or_else(|| spell_cantrip::primary_spec(spec))
                .or_else(|| composed_temporary_pump::primary_spec(spec))
                .or_else(|| crate::compiler_temporary_control_role::primary(spec))
                .or_else(|| crate::compiler_role_composed::primary(spec))
                .or_else(|| crate::compiler_learn::primary_spec(spec))
                .or_else(|| crate::compiler_amass_composed::primary_spec(spec))
                .or_else(|| crate::compiler_investigate_set::primary_spec(spec))
                .or_else(|| crate::compiler_investigate_rider::primary_spec(spec))
                .or_else(|| crate::compiler_ordered_zones::surveil::composed::primary_spec(spec));
            let spec = primary.as_ref().unwrap_or(spec);
            let contributions = crate::compiler_continuous_effect::contributions(spec);
            if contributions.is_empty() {
                crate::compiler_random::continuous_contributions(spec)
            } else {
                contributions
            }
        }),
    })
}

#[path = "compiler_lowering_pipeline.rs"]
mod lowering_pipeline;
pub(super) fn lower_and_record(
    request: LowerRequest,
    ruleset: &Ruleset,
    abilities: &mut Vec<CompiledAbility>,
    coverage: &mut CardCoverage,
) {
    let (face, ability) = (request.face, request.ability);
    let mut compiler = lowering_pipeline::Compiler {
        ruleset,
        abilities,
        coverage,
    };
    if let Err(error) = vizier_content_text::compilation::lower_and_record(&mut compiler, request) {
        invalid_ir(coverage, face, ability, error.error);
    }
}

/// Records that an ability lowered to IR the ruleset cannot admit.
pub(super) fn invalid_ir(coverage: &mut CardCoverage, face: usize, ability: usize, detail: String) {
    coverage.diagnostics.push(Diagnostic {
        reason: UnsupportedReason::InvalidIr,
        face: Some(face),
        ability: Some(ability),
        source_start: 0,
        source_end: 0,
        detail,
    });
}

/// Verifies an ability against the ruleset its own cardpack will carry.
///
/// A pack registers a native only when one of its cards calls it, so a program
/// that calls one is verified against the base ruleset extended with exactly
/// that contract. Every other ability borrows the base ruleset unchanged.
pub(crate) fn cardpack_ruleset<'a>(
    ruleset: &'a Ruleset,
    program: &vizier_rules::Program,
) -> Result<std::borrow::Cow<'a, Ruleset>, vizier_rules::RulesetError> {
    let missing = program
        .required_capabilities
        .iter()
        .filter(|capability| !ruleset.capabilities().contains(capability))
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if missing.is_empty() {
        return Ok(std::borrow::Cow::Borrowed(ruleset));
    }
    let mut builder = ruleset.to_builder();
    for capability in missing {
        match capability {
            vizier_rules::Capability::NativeMechanic(operation_id) => {
                let descriptor = vizier_content_magic::native::descriptor(operation_id).ok_or(
                    vizier_rules::RulesetError::MissingCapability(
                        vizier_rules::Capability::NativeMechanic(operation_id),
                    ),
                )?;
                builder.register_native(operation_id, descriptor.signature())?;
            }
            vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::VentureIntoDungeon
                | vizier_rules::ActionKind::RevealedDraw,
            ) => {
                return Err(vizier_rules::RulesetError::MissingCapability(capability));
            }
            vizier_rules::Capability::CoreAction(_) => builder.provide_capability(capability),
            _ => return Err(vizier_rules::RulesetError::MissingCapability(capability)),
        }
    }
    builder.freeze().map(std::borrow::Cow::Owned)
}

pub(crate) fn resolution_payment_effect_program(
    spec: &crate::AbilitySpec,
    effects: impl FnOnce(&crate::ResolutionPaymentSpec) -> &[crate::EffectSpec],
) -> Option<vizier_rules::Program> {
    let effects = effects(spec.resolution_payment.as_ref()?).to_vec();
    if effects.is_empty() {
        return None;
    }
    let mut branch = spec.clone();
    branch.effects = effects;
    Some(lower_spec(&branch))
}

fn verify_supporting_programs<'a>(
    ruleset: &Ruleset,
    mut programs: impl Iterator<Item = &'a Program>,
) -> Result<(), vizier_rules::RulesetError> {
    programs.try_for_each(|program| ruleset.verify(program).map(|_| ()))
}

fn record_required_capabilities(
    coverage: &mut CardCoverage,
    primary: &Program,
    condition: Option<&Program>,
    payment_preparation: Option<&Program>,
    payment_alternate: Option<&Program>,
    continuous: &[Program],
    modes: &[CompiledMode],
) {
    let programs = std::iter::once(primary)
        .chain(condition)
        .chain(payment_preparation)
        .chain(payment_alternate)
        .chain(continuous)
        .chain(modes.iter().map(|mode| &mode.program))
        .chain(modes.iter().flat_map(|mode| &mode.continuous_programs));
    coverage
        .required_capabilities
        .extend(programs.flat_map(|program| program.required_capabilities.iter().copied()));
}

#[path = "compiler_numeric_effect.rs"]
pub(crate) mod numeric_effect;
#[cfg(test)]
pub(crate) use numeric_effect::assert_goblin_grenade_compiles_and_renders;
pub(crate) use numeric_effect::lower_one_effect_spec;
#[allow(
    clippy::wildcard_imports,
    reason = "the private compiler shard preserves established crate-local entry points"
)]
pub(super) use numeric_effect::*;
#[cfg(test)]
#[path = "compiler_aura_tests.rs"]
mod aura_tests;
#[cfg(test)]
#[path = "compiler_characteristic_tests.rs"]
mod characteristic_tests;
#[cfg(test)]
#[path = "compiler_combat_role_tests.rs"]
mod combat_role_tests;
#[cfg(test)]
#[path = "compiler_delayed_trigger_tests.rs"]
mod delayed_trigger_tests;
#[cfg(test)]
#[path = "compiler_enchant_player_tests.rs"]
mod enchant_player_tests;
#[cfg(test)]
#[path = "compiler_magemark_tests.rs"]
pub(crate) mod magemark_tests;
#[cfg(test)]
#[path = "compiler_packet_artifact_assertions.rs"]
mod packet_artifact;
#[cfg(test)]
pub(crate) use packet_artifact::assert_packet_artifact_round_trip;

#[cfg(test)]
#[path = "compiler_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "compiler_token_tests.rs"]
mod token_tests;
#[cfg(test)]
#[path = "compiler_trigger_card_tests.rs"]
mod trigger_card_tests;
#[cfg(test)]
#[path = "compiler_trigger_tests.rs"]
mod trigger_tests;
#[cfg(test)]
#[path = "compiler_upkeep_composition_tests.rs"]
mod upkeep_composition_tests;

#[cfg(test)]
#[path = "compiler_keyword_origin_tests.rs"]
mod keyword_origin_tests;

#[cfg(test)]
#[path = "compiler_frame_syntax_tests.rs"]
mod frame_syntax_tests;

#[path = "compiler_keyword_procedures.rs"]
pub(crate) mod keyword_procedures;
#[cfg(test)]
include!("compiler_attached_contract_tests.rs");

#[cfg(test)]
#[path = "compiler_venture_render_tests.rs"]
pub(crate) mod venture_render_tests;
