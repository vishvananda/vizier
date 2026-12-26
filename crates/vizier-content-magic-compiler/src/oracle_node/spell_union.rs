//! Two disjoint target domains can share one resolution when the rules
//! imply the mode from the target: a choice of words or the setting of a
//! color belongs to resolution.
use super::chosen::{chosen_words, word_roles};
use super::frame::NodeBody;
use super::targets::{first_local_target, first_target, single_target, target_domain};
use super::vocabulary::fixed_color as color;
use crate::{ManaColor, TargetSpecPredicate, TextWordDomain};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(crate) enum Change {
    Words(TextWordDomain),
    Color(ManaColor),
}

pub(super) fn lower(
    announcement: &ir::Announcement,
    selection: &ir::ModeSelection,
    body: &ir::Program,
) -> Option<NodeBody> {
    use ir::{ModeMechanism, ModeRules};
    if !announcement.targets.is_empty()
        || !body.instructions.is_empty()
        || selection.budget.is_some()
        || !matches!(
            selection.count,
            ir::ModeCount {
                minimum: ir::Expr::Constant(1),
                maximum: ir::Expr::Constant(1)
            }
        )
        || !matches!(
            selection.rules,
            ModeRules {
                availability: ir::ModeAvailability::Any,
                acceptance: ir::ModeAcceptance::Required,
                targets: ir::ModeTargetPolicy::MayShare,
                repetition: ir::ModeRepetition::OnceEach,
                surcharge: None
            }
        )
    {
        return None;
    }
    let mut continuous = Vec::new();
    let (target, program) = match selection.mechanism {
        ModeMechanism::Implied => {
            let program = match implied(&selection.options)? {
                Change::Words(domain) => crate::compiler_effects::public_target_decision_program(
                    vizier_rules::ActionKind::ChooseTextWordSubstitution,
                    Some(domain as i64),
                ),
                Change::Color(value) => {
                    continuous
                        .push(crate::compiler_continuous_effect::captured_color_contribution());
                    crate::compiler_continuous_effect::color_resolution(value)
                }
            };
            (TargetSpecPredicate::SpellOrPermanent, program)
        }
        // A mode that a player chooses is an ordinary mode: the caster
        // announces it (rule 601.2b). "Counter target spell if it's blue"
        // and "Destroy target permanent if it's blue" are two such modes.
        ModeMechanism::Announced { .. } | ModeMechanism::AnnouncedShared { .. } => return None,
    };
    Some(NodeBody {
        targets: vec![crate::ability_spec::one(target)],
        continuous,
        ..NodeBody::from_program(program)
    })
}

fn single_operation(program: &ir::Program) -> Option<&ir::Operation> {
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    Some(operation)
}

/// "Change the text of target permanent by replacing all instances of one
/// color word with another or one basic land type with another": the two
/// options differ only in the family of the words, so one request offers both.
pub(super) fn either_word(announcement: &ir::Announcement, body: &ir::Program) -> Option<NodeBody> {
    let target = single_target(announcement)?;
    if !matches!(target.filter, ir::ObjectFilter::Any)
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let [
        ir::Instruction::ChooseOne {
            decider: ir::PlayerRef::AbilityController,
            options,
            offered: None,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [colors, lands] = options.as_slice() else {
        return None;
    };
    let ends = word_change(colors, TextWordDomain::Color)?;
    if word_change(lands, TextWordDomain::BasicLandType)? != ends {
        return None;
    }
    let operand = TextWordDomain::ColorOrBasicLandType as i64
        + if ends {
            TextWordDomain::ENDS_THIS_TURN
        } else {
            0
        };
    Some(NodeBody {
        targets: vec![crate::ability_spec::one(TargetSpecPredicate::Permanent)],
        ..NodeBody::from_program(crate::compiler_effects::public_target_decision_program(
            vizier_rules::ActionKind::ChooseTextWordSubstitution,
            Some(operand),
        ))
    })
}

/// One option that changes words of this family on the target. The result
/// says whether the change ends this turn.
fn word_change(option: &ir::Program, family: TextWordDomain) -> Option<bool> {
    let (domain, operation) = chosen_words(option)?;
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        duration,
        evaluation: ir::EffectEvaluation::Snapshot,
        changes,
    } = operation
    else {
        return None;
    };
    if domain != family || !first_target(objects) || !word_roles(changes, family) {
        return None;
    }
    if matches!(duration, ir::Duration::EndOfTurn) {
        return Some(true);
    }
    matches!(duration, ir::Duration::Indefinite).then_some(false)
}

pub(crate) fn implied(modes: &[ir::Mode]) -> Option<Change> {
    let ((spell, spell_target), (permanent, permanent_target)) = spell_and_permanent(modes)?;
    if !matches!(spell_target.filter, ir::ObjectFilter::Any)
        || !matches!(permanent_target.filter, ir::ObjectFilter::Any)
    {
        return None;
    }
    let (spell_changes, permanent_changes) = if let (Some(spell), Some(permanent)) =
        (single_operation(spell), single_operation(permanent))
    {
        (changes_spell(spell)?, changes_permanent(permanent)?)
    } else {
        let (spell_domain, spell) = chosen_words(spell)?;
        let (permanent_domain, permanent) = chosen_words(permanent)?;
        return (spell_domain == permanent_domain
            && word_roles(changes_spell(spell)?, spell_domain)
            && word_roles(changes_permanent(permanent)?, permanent_domain))
        .then_some(Change::Words(spell_domain));
    };
    let spell_color = set_color(spell_changes)?;
    (spell_color == set_color(permanent_changes)?).then_some(Change::Color(spell_color))
}

type Branch<'a> = (&'a ir::Program, &'a ir::TargetSpec);

fn spell_and_permanent(modes: &[ir::Mode]) -> Option<(Branch<'_>, Branch<'_>)> {
    let [spell, permanent] = modes else {
        return None;
    };
    if modes
        .iter()
        .any(|mode| mode.weight != 1 || mode.requires.is_some())
    {
        return None;
    }
    let spell_target = single_target(&spell.announcement)?;
    let permanent_target = single_target(&permanent.announcement)?;
    (target_domain(spell_target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
        && target_domain(
            permanent_target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ))
    .then_some((
        (&spell.body, spell_target),
        (&permanent.body, permanent_target),
    ))
}

fn changes_spell(operation: &ir::Operation) -> Option<&[ir::Change]> {
    let ir::Operation::ChangeSpell {
        subject: ir::SpellSubject::One(object),
        changes,
    } = operation
    else {
        return None;
    };
    first_local_target(object).then_some(changes)
}

fn changes_permanent(operation: &ir::Operation) -> Option<&[ir::Change]> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
        changes,
    } = operation
    else {
        return None;
    };
    first_target(objects).then_some(changes)
}

fn set_color(changes: &[ir::Change]) -> Option<ManaColor> {
    let [
        ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        },
    ] = changes
    else {
        return None;
    };
    let [value] = colors.as_slice() else {
        return None;
    };
    let value = color(value)?;
    (value != ManaColor::Colorless).then_some(value)
}

pub(crate) fn controller_filter(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    )
}

pub(crate) fn white_enchantment_without_upkeep(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as Filter;
    let Filter::AllOf(filters) = filter else {
        return false;
    };
    filters.len() == 4
        && filters.iter().any(|filter| matches!(filter, Filter::CardType(CardType::Enchantment)))
        && filters.iter().any(|filter| matches!(filter, Filter::Color(ir::ManaColor::White)))
        && filters.iter().any(|filter| matches!(filter, Filter::Not(inner)
            if matches!(inner.as_ref(), Filter::HasKeywordFamily(ir::KeywordFamily::CumulativeUpkeep))))
        && filters.iter().any(controller_filter)
}

pub(super) enum Granted<'a> {
    Ability(&'a ir::Ability),
    Keyword(&'a ir::Keyword),
}

/// The same choice may precede an ability grant to the locked permanent.
/// Lower the granted trigger independently, then bind its definition when
/// the compiler assigns the printed ability its ordinal.
pub(super) fn grant<'a>(
    announcement: &ir::Announcement,
    body: &'a ir::Program,
) -> Option<(NodeBody, Granted<'a>)> {
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    if let ir::ObjectFilter::Subtype(subtype) = &target.filter
        && let Some(op) = single_operation(body)
        && let Some([ir::Change::GrantKeyword(keyword @ ir::Keyword::Protection(_))]) =
            super::rampage::temporary_target_changes(op)
    {
        let subtype = super::vocabulary::permanent_subtype_name(subtype)?;
        let mut resolution =
            NodeBody::from_program(crate::compiler_continuous_effect::target_resolution(
                crate::EffectDuration::UntilEndOfTurn,
            ));
        resolution.targets.push(crate::ability_spec::one(
            TargetSpecPredicate::PermanentSubtype(subtype.to_owned()),
        ));
        return Some((resolution, Granted::Keyword(keyword)));
    }
    if !white_enchantment_without_upkeep(&target.filter) {
        return None;
    }
    let (domain @ TextWordDomain::Color, operation) = chosen_words(body)? else {
        return None;
    };
    let [replacement, ir::Change::GrantAbility(granted)] = changes_permanent(operation)? else {
        return None;
    };
    if !word_roles(std::slice::from_ref(replacement), domain)
        || !matches!(
            granted.as_ref(),
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::CumulativeUpkeep,
                ..
            }
        )
    {
        return None;
    }
    Some((
        NodeBody {
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::WhiteEnchantmentWithoutCumulativeUpkeep,
            )],
            ..NodeBody::from_program(crate::compiler_effects::text_change_and_grant(domain))
        },
        Granted::Ability(granted),
    ))
}

#[test]
fn text_change_grants_the_upkeep_to_the_target_only() {
    use super::CompilePath;
    let card = serde_json::from_str(
        include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl")
            .lines()
            .find(|row| row.contains("3354c3d3-5713-4139-beb2-4fa17f6b47d9"))
            .unwrap(),
    )
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let compiled = result.unwrap();
    let [activation, upkeep] = compiled.abilities.as_slice() else {
        panic!("printed ability and one grant");
    };
    assert!(activation.intrinsic);
    assert!(!upkeep.intrinsic);
    assert_eq!(
        activation.continuous_programs,
        [crate::compiler_static::targeted_grant_ability_program(
            upkeep.ordinal,
            false
        )]
    );
}
