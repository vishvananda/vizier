//! Typed operative keywords whose complete procedures already exist in Vizier.

use crate::compiler::oracle_grammar::lowering::added_creature_type_name;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};

use crate::ability_spec::{activated_effects, ordinary_activation, static_effect_ast};
use crate::{
    AffinityQuality, CounterKind, EffectSpec, LandwalkLandQuality, ResolutionPaymentCostSpec,
};

use super::super::{casting, keywords::keyword_leaf};
use super::{Lowered, color, target_move::permanent_type, tokens::creature_subtype};

#[path = "compiler_oracle_grammar_mechanic_costs.rs"]
mod mechanic_costs;

pub(super) fn companion(condition: &ir::Operand) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, Operand};
    use vizier_content_magic::CompanionCondition as Condition;

    let ir::Operand::Term {
        family,
        form,
        operands,
    } = condition
    else {
        return None;
    };
    if family != "Companion" {
        return None;
    }
    let condition = match (form.as_str(), operands.as_slice()) {
        ("AllCardsPassFilter", [Operand::Filter(filter)]) => companion_all_cards(filter)?,
        (
            "NoCardPassesFilter",
            [Operand::Filter(Filter::State(ir::ObjectState::RepeatedManaSymbol))],
        ) => Condition::NoRepeatedManaSymbol,
        ("EachCardPassesFilter", [Operand::Filter(domain), Operand::Filter(test)]) => {
            companion_each_card(domain, test)?
        }
        (
            "EachCardPassesGroupFilter",
            [
                Operand::Filter(Filter::Not(domain)),
                Operand::Term {
                    family,
                    form,
                    operands,
                },
            ],
        ) if matches!(domain.as_ref(), Filter::CardType(CardType::Land))
            && family == "GroupFilter"
            && operands.is_empty() =>
        {
            match form.as_str() {
                "DifferentNames" => Condition::DistinctNonlandNames,
                "ShareACardType" => Condition::CommonNonlandCardType,
                _ => return None,
            }
        }
        ("IncreaseStartingDeckSize", [Operand::Number(ir::Expr::Constant(amount))]) => {
            Condition::AdditionalStartingCards(u32::try_from(*amount).ok()?)
        }
        _ => return None,
    };
    Some(crate::compiler_companion::companion(condition))
}

fn companion_all_cards(
    filter: &ir::ObjectFilter,
) -> Option<vizier_content_magic::CompanionCondition> {
    use ir::{Comparison, ObjectFilter as Filter};
    use vizier_content_magic::CompanionCondition as Condition;
    if let Filter::AnyOf(filters) = filter {
        let ([Filter::CardType(CardType::Land), test] | [test, Filter::CardType(CardType::Land)]) =
            filters.as_slice()
        else {
            return None;
        };
        return match companion_mana_value(test)? {
            (Comparison::SameParity, 1) => Some(Condition::OddNonlandManaValues),
            (Comparison::GreaterOrEqual, value) => Some(Condition::MinimumNonlandManaValue(value)),
            _ => None,
        };
    }
    matches!(companion_mana_value(filter)?, (Comparison::SameParity, 0))
        .then_some(Condition::EvenManaValues)
}

fn companion_each_card(
    domain: &ir::ObjectFilter,
    test: &ir::ObjectFilter,
) -> Option<vizier_content_magic::CompanionCondition> {
    use ir::ObjectFilter as Filter;
    use vizier_content_magic::CompanionCondition as Condition;
    match (domain, test) {
        (Filter::CardType(CardType::Creature), Filter::AnyOf(types)) => {
            let subtypes = ["Beast", "Cat", "Dinosaur", "Elemental", "Nightmare"];
            (types.len() == subtypes.len() && subtypes.iter().all(|expected| {
                types.iter().any(|kind| {
                    matches!(kind, Filter::Subtype(kind) if creature_subtype(kind) == Some(*expected))
                })
            }))
            .then_some(Condition::CreatureSubtypes)
        }
        (Filter::AnyOf(types), test) if super::search::all_permanent_types(types) => {
            if matches!(test, Filter::HasActivatedAbility(ir::ActivationFilter::Any)) {
                return Some(Condition::PermanentsHaveActivatedAbilities);
            }
            let (ir::Comparison::LessOrEqual, value) = companion_mana_value(test)? else {
                return None;
            };
            Some(Condition::MaximumPermanentManaValue(value))
        }
        _ => None,
    }
}

fn companion_mana_value(filter: &ir::ObjectFilter) -> Option<(&ir::Comparison, u32)> {
    let ir::ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = filter
    else {
        return None;
    };
    Some((comparison, u32::try_from(*value).ok()?))
}

pub(super) fn equipment_keyword(mechanic: ir::Mechanic) -> Option<Lowered> {
    match mechanic {
        ir::Mechanic::LivingWeapon => Some(crate::compiler_living_weapon::living_weapon()),
        ir::Mechanic::JobSelect => Some(crate::compiler_job_select::job_select()),
        ir::Mechanic::ForMirrodin => Some(crate::compiler_for_mirrodin::for_mirrodin()),
        _ => None,
    }
}

pub(super) fn keyword(keyword: &ir::Keyword) -> Option<Lowered> {
    match keyword_leaf(keyword) {
        ir::Keyword::Protection(quality) => protection(quality),
        ir::Keyword::Landwalk(filter) => landwalk(filter),
        ir::Keyword::Ward(cost) => Some(crate::compiler_ward::ward(ward_cost(cost)?)),
        ir::Keyword::Flanking => Some(crate::compiler_flanking::flanking()),
        ir::Keyword::Prowess => Some((
            crate::prowess_keyword(),
            "keyword.prowess",
            "keyword.prowess",
        )),
        _ => None,
    }
}

pub(super) fn mechanic(
    mechanic: ir::Mechanic,
    cost: Option<&ir::Cost>,
    amount: Option<&ir::Expr>,
    filter: Option<&ir::ObjectFilter>,
    reminder: bool,
) -> Option<Lowered> {
    use ir::{Expr::Constant, Mechanic};

    Some(match (mechanic, cost, amount, filter) {
        (Mechanic::Hideaway, None, Some(Constant(count)), None) => {
            crate::compiler_hideaway::hideaway(u16::try_from(*count).ok()?)
        }
        (Mechanic::Haunt, None, None, None) => crate::compiler_haunt::haunt()?,
        (Mechanic::Increment, None, None, None) => crate::compiler_triggers::increment::increment(),
        (Mechanic::Tribute, None, Some(Constant(amount)), None) => {
            crate::compiler_tribute::tribute(u32::try_from(*amount).ok()?)
        }
        (Mechanic::Firebending, None, Some(amount), None) => mechanic_costs::firebending(amount)?,
        (Mechanic::Squad, Some(cost), None, None) => mechanic_costs::squad(cost)?,
        (Mechanic::WebSlinging, Some(cost), None, None) => (
            crate::compiler_web_slinging::web_slinging(casting::parsed_mana_cost(cost)?),
            "keyword.tapped_creature_return_cost",
            "web-slinging",
        ),
        (Mechanic::Saddle, None, Some(Constant(minimum)), None) => {
            let (ast, syntax, mechanic) =
                crate::compiler_saddle::saddle(u16::try_from(*minimum).ok()?);
            (
                ast,
                syntax,
                if reminder {
                    "object.saddle.reminder"
                } else {
                    mechanic
                },
            )
        }
        (Mechanic::Exalted, None, None, None) => (
            crate::exalted_keyword(),
            "keyword.exalted",
            "keyword.exalted",
        ),
        (Mechanic::Ingest, None, None, None) => crate::compiler_triggers::ingest::ingest(),
        (Mechanic::Provoke, None, None, None) => crate::compiler_triggers::provoke::provoke(),
        (Mechanic::LivingMetal, None, None, None) => crate::compiler_living_metal::living_metal(),
        (Mechanic::Amplify, None, Some(Constant(amount)), None) => {
            crate::compiler_amplify::amplify(u32::try_from(*amount).ok()?)
        }
        (Mechanic::BattleCry, None, None, None) => {
            crate::compiler_triggers::battle_cry::battle_cry()
        }
        (Mechanic::Evolve, None, None, None) => crate::compiler_triggers::evolve::evolve(),
        (Mechanic::Exploit, None, None, None) => crate::compiler_exploit::exploit(),
        (Mechanic::Extort, None, None, None) => crate::compiler_extort::extort(),
        (Mechanic::Persist, None, None, None) => crate::compiler_triggers::persist::persist(),
        (Mechanic::Dethrone, None, None, None) => (
            crate::compiler_triggers::dethrone::dethrone_keyword(),
            "keyword.dethrone",
            "keyword.dethrone",
        ),
        (Mechanic::Training, None, None, None) => (
            crate::compiler_triggers::training::training_keyword(),
            "keyword.training",
            "keyword.training",
        ),
        (Mechanic::Conspire, None, None, None) => crate::compiler_conspire::conspire(),
        (Mechanic::Casualty, None, Some(Constant(power)), None) => {
            crate::compiler_casualty::casualty(u16::try_from(*power).ok()?)
        }
        (Mechanic::Casualty, None, Some(ir::Expr::AnnouncedX), None) => {
            crate::compiler_casualty_variable::variable(false)
        }
        (Mechanic::CasualtyX, None, None, None) => {
            crate::compiler_casualty_variable::variable(true)
        }
        (Mechanic::Transmute, Some(cost), None, None) => {
            let activation = crate::ability_spec::ordinary_activation(fixed_mana(cost)?, false);
            crate::compiler_activated::transmute::transmute(
                crate::compiler_activated::cycling::hand_discard(activation),
            )
        }
        (Mechanic::Afterlife, None, Some(Constant(amount)), None) => {
            crate::compiler_afterlife::afterlife(u32::try_from(*amount).ok()?)
        }
        (Mechanic::Fabricate, None, Some(Constant(amount)), None) => {
            let (ast, syntax, mechanic) = crate::compiler_fabricate::fabricate(*amount)?;
            (
                ast,
                syntax,
                if reminder {
                    "keyword.fabricate.reminder"
                } else {
                    mechanic
                },
            )
        }
        (Mechanic::Riot, None, None, None) => crate::compiler_riot::riot(),
        (Mechanic::Dredge, None, Some(Constant(count)), None) => {
            crate::compiler_dredge::dredge(u32::try_from(*count).ok()?)
        }
        (
            Mechanic::Devour,
            None,
            Some(Constant(count)),
            Some(ir::ObjectFilter::CardType(CardType::Creature)),
        ) => crate::compiler_devour::devour(u32::try_from(*count).ok()?),
        (Mechanic::Enlist, None, None, None) => crate::compiler_enlist::enlist(),
        (Mechanic::Offspring, Some(cost), None, None) => (
            crate::compiler_offspring::offspring(fixed_mana(cost)?),
            "keyword.offspring",
            "offspring",
        ),
        (Mechanic::Ninjutsu, Some(cost), None, None) => {
            crate::compiler_ninjutsu::ninjutsu(casting::parsed_mana_cost(cost)?)
        }
        (Mechanic::Sunburst, None, None, None) => crate::compiler_sunburst::sunburst(),
        (Mechanic::Reinforce, Some(cost), Some(Constant(amount)), None) if *amount >= 0 => {
            crate::compiler_activated::reinforce::reinforce(*amount, fixed_mana(cost)?)
        }
        (Mechanic::Mentor, None, None, None) => {
            (crate::mentor_keyword(), "keyword.mentor", "keyword.mentor")
        }
        (Mechanic::Melee, None, None, None) => (
            crate::compiler_triggers::melee::melee_keyword(),
            "keyword.opponents_attacked_pump",
            "keyword.opponents_attacked_pump",
        ),
        (Mechanic::Afflict, None, Some(Constant(amount)), None) if *amount >= 0 => {
            crate::compiler_triggers::afflict::afflict(*amount)
        }
        (Mechanic::Rampage, None, Some(Constant(amount)), None) => (
            crate::rampage_keyword(*amount)?,
            "keyword.rampage",
            "keyword.rampage",
        ),
        (Mechanic::Soulshift, None, Some(Constant(maximum)), None) => {
            crate::compiler_triggers::soulshift::soulshift(u32::try_from(*maximum).ok()?)
        }
        (Mechanic::Soulbond, None, None, None) => crate::compiler_soulbond::pairing_trigger(),
        (Mechanic::Undying, None, None, None) => crate::compiler_undying::undying(),
        (Mechanic::Cascade, None, None, None) => crate::compiler_cascade::cascade(),
        (Mechanic::Myriad, None, None, None) => crate::compiler_myriad::myriad(),
        (Mechanic::Annihilator, None, Some(Constant(amount)), None) => (
            crate::compiler_annihilator::ability(u16::try_from(*amount).ok()?),
            "keyword.annihilator",
            "keyword.annihilator",
        ),
        (Mechanic::Mobilize, None, Some(Constant(amount)), None) => {
            crate::compiler_mobilize::mobilize(u16::try_from(*amount).ok()?)?
        }
        (Mechanic::Storm, None, None, None) => crate::compiler_storm::storm(),
        (Mechanic::Replicate, Some(cost), None, None) => {
            let cost = match cost.parts.as_slice() {
                [ir::CostPart::Energy(Constant(count))] if *count > 0 => {
                    vizier_content_magic::ReplicateCost::Energy(u16::try_from(*count).ok()?)
                }
                _ => vizier_content_magic::ReplicateCost::Mana(fixed_mana(cost)?),
            };
            crate::compiler_replicate::replicate(cost)
        }
        (Mechanic::Rebound, None, None, None) => crate::compiler_rebound::rebound(),
        (Mechanic::Plot, Some(cost), None, None) => {
            let cost = casting::parsed_mana_cost(cost)?;
            if cost.symbols.contains(&crate::ManaSymbol::Variable) {
                return None;
            }
            crate::compiler_plot::plot(cost)
        }
        (Mechanic::SplitSecond, None, None, None) => stack_rule(
            crate::StaticRuleEffect::SplitSecond,
            "static.split_second",
            "casting.split_second",
        ),
        (Mechanic::Foretell, Some(cost), None, None) => (
            activated_effects(
                ordinary_activation(explicit_zero_cost(cost)?, false),
                Vec::new(),
                Vec::new(),
                None,
            ),
            "keyword.foretell",
            "foretell",
        ),
        (Mechanic::Unearth, Some(cost), None, None) => crate::compiler_activated::unearth::unearth(
            ordinary_activation(explicit_zero_cost(cost)?, false),
        ),
        (Mechanic::Scavenge, Some(cost), None, None) => {
            crate::compiler_activated::scavenge::scavenge(casting::parsed_mana_cost(cost)?)
        }
        (Mechanic::Embalm, Some(cost), None, None) => {
            crate::compiler_embalm::embalm(fixed_mana(cost)?)
        }
        (Mechanic::Eternalize, Some(cost), None, None) => {
            crate::compiler_activated::eternalize::eternalize(casting::parsed_mana_cost(cost)?)
        }
        (Mechanic::Dash, Some(cost), None, None) => (
            crate::compiler_dash::dash(fixed_mana(cost)?),
            "keyword.dash",
            "dash",
        ),
        (Mechanic::Surge, Some(cost), None, None) => (
            crate::compiler_surge::surge(casting::parsed_mana_cost(cost)?),
            "keyword.surge",
            "surge",
        ),
        (Mechanic::Emerge, Some(cost), None, None) => (
            crate::compiler_emerge::ability(casting::parsed_mana_cost(cost)?),
            "keyword.emerge",
            "emerge",
        ),
        (Mechanic::Outlast, Some(cost), None, None) => (
            crate::compiler_outlast::outlast(explicit_zero_cost(cost)?),
            "keyword.outlast",
            "keyword.outlast",
        ),
        (Mechanic::Bushido, None, Some(Constant(amount)), None) if *amount >= 0 => {
            crate::compiler_triggers::bushido::bushido(*amount)
        }
        (Mechanic::Renown, None, Some(Constant(amount)), None) if *amount >= 0 => {
            let (ast, syntax, mechanic) = crate::compiler_renown::renown(*amount);
            (
                ast,
                syntax,
                if reminder {
                    "keyword.renown.reminder"
                } else {
                    mechanic
                },
            )
        }
        (Mechanic::Bloodthirst, None, Some(Constant(amount)), None) => {
            crate::compiler_bloodthirst::bloodthirst(Some(u32::try_from(*amount).ok()?))
        }
        (Mechanic::BloodthirstX, None, None, None) => {
            crate::compiler_bloodthirst::bloodthirst(None)
        }
        (Mechanic::Toxic, None, Some(Constant(amount)), None) => {
            crate::compiler_toxic::toxic(u32::try_from(*amount).ok()?)
        }
        (Mechanic::Affinity, None, None, Some(filter)) => {
            crate::compiler_affinity::affinity(affinity(filter)?)
        }
        (Mechanic::Echo, Some(cost), None, None) => crate::compiler_echo::echo(echo_cost(cost)?),
        (Mechanic::CumulativeUpkeep, Some(cost), None, None) => cumulative_upkeep(cost)?,
        (Mechanic::Morph | Mechanic::Megamorph | Mechanic::Disguise, Some(cost), None, None) => {
            face_down_keyword(mechanic, casting::parsed_mana_cost(cost)?)?
        }
        _ => return None,
    })
}

pub(in super::super) fn compound_keyword_text(ability: &ir::Ability) -> Option<String> {
    use ir::{
        Ability,
        Expr::Constant,
        Mechanic::{
            Afflict, Afterlife, Amplify, Annihilator, Bushido, Cascade, Dethrone, Devour, Dredge,
            Ingest, Myriad, Provoke, Riot, Soulshift, Toxic, Training,
        },
    };

    match super::without_presentation(ability) {
        Ability::Mechanic {
            mechanic: Devour,
            cost: None,
            amount: Some(Constant(n)),
            filter: Some(ir::ObjectFilter::CardType(CardType::Creature)),
        } => Some(format!("Devour {}", u32::try_from(*n).ok()?)),
        Ability::Mechanic {
            mechanic,
            cost: None,
            amount,
            filter: None,
        } => Some(match (mechanic, amount) {
            (Cascade, None) => "Cascade".into(),
            (Dethrone, None) => "Dethrone".into(),
            (Ingest, None) => "Ingest".into(),
            (Myriad, None) => "Myriad".into(),
            (Provoke, None) => "Provoke".into(),
            (Riot, None) => "Riot".into(),
            (Training, None) => "Training".into(),
            (Afflict, Some(Constant(n))) if *n >= 0 => format!("Afflict {n}"),
            (Afterlife, Some(Constant(n))) => format!("Afterlife {}", u32::try_from(*n).ok()?),
            (Amplify, Some(Constant(n))) => format!("Amplify {}", u32::try_from(*n).ok()?),
            (Annihilator, Some(Constant(n))) => format!("Annihilator {}", u16::try_from(*n).ok()?),
            (Bushido, Some(Constant(n))) if *n >= 0 => format!("Bushido {n}"),
            (Dredge, Some(Constant(n))) => format!("Dredge {}", u32::try_from(*n).ok()?),
            (Soulshift, Some(Constant(n))) => format!("Soulshift {}", u32::try_from(*n).ok()?),
            (Toxic, Some(Constant(n))) => format!("Toxic {}", u32::try_from(*n).ok()?),
            _ => return None,
        }),
        Ability::Keyword(flag) => match keyword_leaf(flag) {
            ir::Keyword::Flanking => Some("Flanking".into()),
            ir::Keyword::Prowess => Some("Prowess".into()),
            ir::Keyword::Protection(quality) => protection_keyword_text(quality),
            ir::Keyword::Ward(cost) => ward_keyword_text(cost),
            _ => None,
        },
        _ => None,
    }
}

fn protection_keyword_text(quality: &ir::Protection) -> Option<String> {
    let ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter,
    } = quality
    else {
        return None;
    };
    let quality = match filter {
        ir::ObjectFilter::Color(kind) if !matches!(kind, ir::ManaColor::Colorless) => {
            crate::color_name(color(kind)?)
        }
        ir::ObjectFilter::CardType(CardType::Artifact) => "artifacts",
        _ => return None,
    };
    Some(format!("Protection from {quality}"))
}

fn ward_keyword_text(cost: &ir::Cost) -> Option<String> {
    Some(match ward_cost(cost)? {
        ResolutionPaymentCostSpec::Fixed(mana) => {
            let mana: String = mana.symbols.iter().map(crate::mana_symbol_text).collect();
            format!("Ward {mana}")
        }
        ResolutionPaymentCostSpec::Life { amount } => format!("Ward—Pay {amount} life"),
        ResolutionPaymentCostSpec::CollectEvidence {
            minimum_mana_value,
            reflexive: None,
        } => {
            format!("Ward—Collect evidence {minimum_mana_value}")
        }
        _ => return None,
    })
}

pub(in crate::compiler) fn compound(
    ability: &ir::Ability,
    equipment: bool,
) -> Option<Vec<Lowered>> {
    match ability {
        ir::Ability::WithPresentation { ability, .. } => compound(ability, equipment),
        ir::Ability::Triggered { .. } => haunt_payoff(ability, false),
        ir::Ability::Scoped {
            zones,
            condition: None,
            ability,
        } if zones.as_slice() == [ir::EventZone::Exile] => haunt_payoff(ability, true),
        ir::Ability::Static {
            kind: ir::StaticKind::ContinuesAfterLeaving(ir::Duration::EndOfTurn),
            affected: ir::EffectSubjects::Objects(objects),
            changes,
        } => super::land_types::lingering_artifact_animation(objects, changes),
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected:
                ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source))),
            changes,
        } if equipment && matches!(source.as_ref(), ir::ObjectRef::Source) => {
            let [
                ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
                ir::Change::Subtypes(ir::SubtypeEdit::Add(types)),
            ] = changes.as_slice()
            else {
                return None;
            };
            let [subtype] = types.as_slice() else {
                return None;
            };
            crate::compiler_static::pump_and_add_subtype(
                *power,
                *toughness,
                added_creature_type_name(subtype)?,
            )
        }
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Ravenous,
            cost: None,
            amount: None,
            filter: None,
        } => Some(crate::compiler_ravenous::ravenous()),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Reconfigure,
            cost: Some(cost),
            amount: None,
            filter: None,
        } if equipment => Some(crate::compiler_reconfigure::reconfigure(
            ordinary_activation(casting::parsed_mana_cost(cost)?, false),
        )),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Fading,
            cost: None,
            amount: Some(ir::Expr::Constant(amount)),
            filter: None,
        } => Some(crate::compiler_fading::fading(u32::try_from(*amount).ok()?)),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Graft,
            cost: None,
            amount: Some(ir::Expr::Constant(amount)),
            filter: None,
        } => Some(crate::compiler_graft::graft(u32::try_from(*amount).ok()?)),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Vanishing,
            cost: None,
            amount: None,
            filter: None,
        } => Some(crate::compiler_vanishing::vanishing(None)),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::VanishingEnters,
            cost: None,
            amount: Some(ir::Expr::Constant(amount)),
            filter: None,
        } => Some(crate::compiler_vanishing::vanishing(Some(
            u32::try_from(*amount).ok()?,
        ))),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Champion,
            cost: None,
            amount: None,
            filter: Some(filter),
        } => champion(filter),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Modular,
            cost: None,
            amount: Some(ir::Expr::Constant(amount)),
            filter: None,
        } => Some(crate::compiler_modular::modular(
            u32::try_from(*amount).ok()?,
        )),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Modular,
            cost: None,
            amount:
                Some(ir::Expr::ManaSpent {
                    object: ir::ObjectRef::Source,
                    filter:
                        ir::SpentManaFilter {
                            colors: None,
                            snow: false,
                        },
                    aggregation: ir::SpentManaAggregation::DistinctColors,
                }),
            filter: None,
        } => Some(crate::compiler_modular::modular_sunburst()),
        _ => None,
    }
}

fn haunt_payoff(ability: &ir::Ability, scoped_to_exile: bool) -> Option<Vec<Lowered>> {
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let haunted_dies = |event: &ir::EventSpec| {
        let ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects,
        } = event
        else {
            return false;
        };
        match objects {
            ir::ObjectFilter::State(ir::ObjectState::HauntedBySource) => true,
            ir::ObjectFilter::SameObject(ir::ObjectRef::HauntedBy(source)) => {
                scoped_to_exile && matches!(source.as_ref(), ir::ObjectRef::Source)
            }
            _ => false,
        }
    };
    let entry = match event {
        ir::EventSpec::AnyOf(events) if !scoped_to_exile => {
            let [first, second] = events.as_slice() else {
                return None;
            };
            ((haunted_dies(first) && super::is_source_entry(second))
                || (haunted_dies(second) && super::is_source_entry(first)))
            .then_some(true)?
        }
        event if haunted_dies(event) => false,
        _ => return None,
    };
    let target = super::single_announced_target(announcement)?;
    if let Some(ir::Operation::Discard {
        players,
        amount: ir::Expr::Constant(1),
        random: false,
    }) = super::single_operation(body)
    {
        if !entry
            && super::spell_program::plain_player(target)
            && super::spell_program::first_player(players)
        {
            return crate::compiler_haunt::chosen_discard_payoff();
        }
        return None;
    }
    if target.players.is_some() {
        return None;
    }
    if !entry
        && super::target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        && let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Destroy {
                        objects,
                        regeneration: true,
                    },
                ..
            },
            ir::Instruction::Effect {
                operation: rider, ..
            },
        ] = body.instructions.as_slice()
        && super::first_target(objects)
        && let Some((effect, super::tokens::Recipe::Creature, _)) =
            super::tokens::creation(rider, None)
        && matches!(&effect, crate::EffectSpec::CreateToken { token, .. } if token.entry_mode == crate::TokenEntryMode::Standard)
    {
        let predicate = super::target_move::destruction_filter(&target.filter)
            .or_else(|| super::spell_program::creature_filter(target))?;
        return crate::compiler_haunt::destruction_token_payoff(predicate, effect);
    }
    let ir::ObjectFilter::CardType(card_type) = &target.filter else {
        return None;
    };
    let ir::Operation::Destroy {
        objects,
        regeneration,
    } = super::single_operation(body)?
    else {
        return None;
    };
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !super::first_target(objects)
    {
        return None;
    }
    crate::compiler_haunt::destruction_payoff(
        entry,
        crate::TargetSpecPredicate::PermanentTypes(vec![permanent_type(card_type)?]),
        *regeneration,
    )
}

fn champion(filter: &ir::ObjectFilter) -> Option<Vec<Lowered>> {
    use ir::ObjectFilter;

    let alternatives = match filter {
        ObjectFilter::AnyOf(filters) => filters.as_slice(),
        alternative => std::slice::from_ref(alternative),
    };
    let mut types = Vec::new();
    let mut subtypes = Vec::new();
    for alternative in alternatives {
        match alternative {
            ObjectFilter::CardType(kind) => types.push(permanent_type(kind)?),
            ObjectFilter::Subtype(subtype) => {
                subtypes.push(super::target_move::permanent_subtype(subtype)?);
            }
            _ => return None,
        }
    }
    crate::compiler_champion::champion(types, subtypes)
}

pub(super) fn explicit_zero_cost(cost: &ir::Cost) -> Option<crate::ManaCostExpr> {
    let mut mana = casting::parsed_mana_cost(cost)?;
    if mana.symbols.as_slice() == [crate::ManaSymbol::Generic(0)] {
        mana.symbols.clear();
    }
    Some(mana)
}

pub(super) fn scoped_stack(ability: &ir::Ability) -> Option<Lowered> {
    use ir::ObjectFilter as Filter;

    if let Some(lowered) =
        cast_control(ability).or_else(|| super::payment::source_cast_sacrifice(ability))
    {
        return Some(lowered);
    }
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Spell,
                scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
                filter,
            }),
        changes,
    } = ability
    else {
        return None;
    };
    if !matches!(
        changes.as_slice(),
        [ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Counter
        ))]
    ) {
        return None;
    }
    match filter {
        Filter::SameObject(ir::ObjectRef::Source) => Some(stack_rule(
            crate::StaticRuleEffect::SpellCantBeCountered,
            "static.spell_cant_be_countered",
            "counter.prevention",
        )),
        Filter::AllOf(filters) if controller_creature_spells(filters) => Some((
            crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::ControllerCreatureSpellsCantBeCountered,
            )),
            "static.controller_creature_spells_cant_be_countered",
            "counter.prevention",
        )),
        _ => None,
    }
}

/// The unscoped printed static is active on its battlefield source; only its
/// affected spells are in the stack. Do not reuse the self-spell branch here.
pub(super) fn battlefield_controller_creature_spells(ability: &ir::Ability) -> Option<Lowered> {
    let lowered = scoped_stack(ability)?;
    (lowered.1 == "static.controller_creature_spells_cant_be_countered").then_some(lowered)
}

fn controller_creature_spells(filters: &[ir::ObjectFilter]) -> bool {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    matches!(
        filters,
        [
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        ] | [
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            Filter::CardType(CardType::Creature),
        ]
    )
}

fn cast_control(ability: &ir::Ability) -> Option<Lowered> {
    use crate::{
        BasePowerToughnessValue, EffectPlayer, EffectPrimitive, EffectRecipient, NumberExpr,
    };
    use ir::{
        Change, Expr::Constant, Instruction::Effect, ObjectFilter, ObjectRef, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };

    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: One(AbilityController),
                spells: ObjectFilter::SameObject(ObjectRef::Source),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let target = super::lone_target_slot(announcement)?;
    if !super::creature_permanent(target) || target.players.is_some() {
        return None;
    }
    let target = super::ordered_objects::bounded_group(
        &target.count,
        crate::AbilityKind::Triggered,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
    )?;
    let each_opponent = target.chooser == crate::TargetChooser::AbilityControllerForEachOpponent;
    if !each_opponent && (target.minimum, target.maximum) != (1, 1) {
        return None;
    }
    let selected = |objects: &ir::ObjectSet| {
        if each_opponent {
            matches!(objects, ir::ObjectSet::Targets(ir::TargetSlot(0)))
        } else {
            super::first_target(objects)
        }
    };
    let [
        Effect {
            operation: gain, ..
        },
        Effect {
            operation:
                Operation::SetTapped {
                    objects: untapped,
                    tapped: false,
                },
            ..
        },
        Effect {
            operation: modify, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        target_modifications(gain, selected),
        Some([Change::SetController(AbilityController)])
    ) || !selected(untapped)
    {
        return None;
    }
    let mut effects = vec![
        EffectSpec::SetController {
            recipient: EffectRecipient::Target,
            controller: EffectPlayer::AbilityController,
        },
        EffectSpec::SetTapped {
            recipient: EffectRecipient::Target,
            tapped: false,
        },
    ];
    let changes = target_modifications(modify, selected)?;
    let grants = if each_opponent {
        changes
    } else {
        let [
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
            grants @ ..,
        ] = changes
        else {
            return None;
        };
        effects.push(EffectSpec::Primitive(
            EffectPrimitive::SetBaseCharacteristics {
                value: BasePowerToughnessValue::Fixed {
                    power: NumberExpr::Constant(*power),
                    toughness: Some(NumberExpr::Constant(*toughness)),
                },
                recipient: EffectRecipient::Target,
            },
        ));
        grants
    };
    let mut annihilator = false;
    for grant in grants {
        effects.push(match grant {
            Change::GrantKeyword(keyword) => EffectSpec::GrantKeyword {
                recipient: EffectRecipient::Target,
                keyword: super::super::keywords::granted_flag(keyword)?,
            },
            Change::GrantAbility(ability)
                if !annihilator
                    && matches!(
                        ability.as_ref(),
                        ir::Ability::Mechanic {
                            mechanic: ir::Mechanic::Annihilator,
                            ..
                        }
                    ) =>
            {
                let ir::Ability::Mechanic {
                    mechanic,
                    cost,
                    amount,
                    filter,
                } = ability.as_ref()
                else {
                    return None;
                };
                let (granted, syntax, mechanic) = self::mechanic(
                    *mechanic,
                    cost.as_ref(),
                    amount.as_ref(),
                    filter.as_ref(),
                    false,
                )?;
                annihilator = true;
                EffectSpec::GiveAbility {
                    recipient: EffectRecipient::Target,
                    granted: Box::new(granted),
                    granted_syntax: syntax,
                    granted_mechanic: mechanic,
                    granted_ability_ordinal: 0,
                }
            }
            _ => return None,
        });
    }
    annihilator.then(|| crate::compiler_annihilator_control::cast_control(target, effects))
}

fn target_modifications(
    operation: &ir::Operation,
    selected: impl FnOnce(&ir::ObjectSet) -> bool,
) -> Option<&[ir::Change]> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    selected(objects).then_some(changes)
}

pub(super) fn conditional_stack(
    ability: &ir::Ability,
    condition: &ir::Condition,
) -> Option<Lowered> {
    let condition @ crate::EffectCondition::SourceCountAtLeast {
        count: crate::CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
        minimum: 2,
    } = super::conditions::lower(condition)?
    else {
        return None;
    };
    let (crate::AbilityAst::StaticEffects { mut effects, .. }, _, _) = scoped_stack(ability)?
    else {
        return None;
    };
    Some((
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::Conditional {
                condition,
                effect: Box::new(effects.pop()?),
                otherwise: None,
            },
            vec![crate::AbilityZone::Stack],
        ),
        "static.spell_mastery",
        "spell_mastery.static",
    ))
}

pub(super) fn plotted_damage(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Object {
                event: ir::ObjectEvent::Plotted,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let (crate::AbilityAst::SpellEffects(spell), _, _) = super::damage::spell(
        super::single_announced_target(announcement)?,
        super::single_operation(body)?,
    )?
    else {
        return None;
    };
    crate::compiler_plot::plotted_damage(spell)
}

fn stack_rule(
    rule: crate::StaticRuleEffect,
    syntax: &'static str,
    mechanic: &'static str,
) -> Lowered {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(rule),
            vec![crate::AbilityZone::Stack],
        ),
        syntax,
        mechanic,
    )
}

fn face_down_keyword(mechanic: ir::Mechanic, cost: crate::ManaCostExpr) -> Option<Lowered> {
    let (syntax, mechanic, effect) = match mechanic {
        ir::Mechanic::Morph => ("keyword.morph", "morph", None),
        ir::Mechanic::Megamorph => (
            "keyword.megamorph",
            "megamorph",
            Some(EffectSpec::TurnSourceFaceUpWithPlusOneCounter),
        ),
        ir::Mechanic::Disguise => (
            "keyword.disguise",
            "disguise",
            Some(EffectSpec::turn_source_face_up()),
        ),
        _ => return None,
    };
    Some((
        activated_effects(
            ordinary_activation(cost, false),
            Vec::new(),
            effect.into_iter().collect(),
            None,
        ),
        syntax,
        mechanic,
    ))
}

fn protection(quality: &ir::Protection) -> Option<Lowered> {
    let ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter,
    } = quality
    else {
        return None;
    };
    let (effect, syntax, mechanic) = match filter {
        ir::ObjectFilter::Color(kind) if !matches!(kind, ir::ManaColor::Colorless) => (
            EffectSpec::StaticProtectionFromColor(
                vizier_content_magic::PermanentSetColor::Constant(color(kind)?),
            ),
            "keyword.protection_from_color",
            "protection.from_color",
        ),
        ir::ObjectFilter::CardType(CardType::Artifact) => (
            EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::ProtectionFromArtifacts,
            ),
            "keyword.protection_from_artifacts",
            "protection.from_artifacts",
        ),
        ir::ObjectFilter::CardType(CardType::Instant) => (
            EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::ProtectionFromInstants,
            ),
            "keyword.protection_from_instants",
            "protection.from_instants",
        ),
        _ => return None,
    };
    Some((static_effect_ast(effect), syntax, mechanic))
}

fn landwalk(mut filter: &ir::ObjectFilter) -> Option<Lowered> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Not, Subtype, Supertype};
    if let AllOf(filters) = filter
        && let [Type(CardType::Land), qualification] | [qualification, Type(CardType::Land)] =
            filters.as_slice()
    {
        filter = qualification;
    }
    let quality = match filter {
        Supertype(SuperType::Legendary) => LandwalkLandQuality::Legendary,
        Supertype(SuperType::Snow) => LandwalkLandQuality::Snow,
        Not(inner) if matches!(inner.as_ref(), Supertype(SuperType::Basic)) => {
            LandwalkLandQuality::Nonbasic
        }
        Subtype(kind) if basic_land_label(kind).is_none() => {
            return Some((
                static_effect_ast(EffectSpec::StaticLandwalkSubtype {
                    subtype: land_label(kind)?.to_owned(),
                }),
                "keyword.landwalk_subtype",
                "combat.landwalk_subtype",
            ));
        }
        AllOf(filters) => {
            let ([Supertype(SuperType::Snow), Subtype(kind)]
            | [Subtype(kind), Supertype(SuperType::Snow)]) = filters.as_slice()
            else {
                return None;
            };
            return Some((
                static_effect_ast(EffectSpec::SnowLandwalkSubtype {
                    subtype: basic_land_label(kind)?.to_owned(),
                }),
                "keyword.snow_landwalk_subtype",
                "combat.snow_landwalk_subtype",
            ));
        }
        _ => return None,
    };
    Some((
        static_effect_ast(EffectSpec::LandwalkLandQuality(quality)),
        "keyword.landwalk_land_quality",
        "combat.landwalk_land_quality",
    ))
}

pub(super) fn basic_land_label(kind: &SubType) -> Option<&'static str> {
    Some(match kind {
        SubType::Plains => "Plains",
        SubType::Island => "Island",
        SubType::Swamp => "Swamp",
        SubType::Mountain => "Mountain",
        SubType::Forest => "Forest",
        _ => return None,
    })
}

pub(super) fn land_label(kind: &SubType) -> Option<&'static str> {
    match kind {
        SubType::Cave => Some("Cave"),
        SubType::Desert => Some("Desert"),
        SubType::Gate => Some("Gate"),
        SubType::Lair => Some("Lair"),
        SubType::Locus => Some("Locus"),
        SubType::Mine => Some("Mine"),
        SubType::PowerPlant => Some("Power-Plant"),
        SubType::Sphere => Some("Sphere"),
        SubType::Tower => Some("Tower"),
        SubType::Town => Some("Town"),
        SubType::Urzas => Some("Urza's"),
        kind => basic_land_label(kind),
    }
}

fn affinity(filter: &ir::ObjectFilter) -> Option<AffinityQuality> {
    Some(match filter {
        ir::ObjectFilter::CardType(kind) => AffinityQuality::PermanentType(permanent_type(kind)?),
        ir::ObjectFilter::Token => AffinityQuality::Tokens,
        ir::ObjectFilter::Subtype(SubType::Equipment) => {
            AffinityQuality::Subtype("Equipment".into())
        }
        ir::ObjectFilter::Subtype(kind) => AffinityQuality::Subtype(
            land_label(kind)
                .or_else(|| creature_subtype(kind))?
                .to_owned(),
        ),
        _ => return None,
    })
}

pub(super) fn fixed_mana(cost: &ir::Cost) -> Option<crate::ManaCostExpr> {
    let mana = casting::parsed_mana_cost(cost)?;
    (!mana.symbols.contains(&crate::ManaSymbol::Variable)).then_some(mana)
}

pub(super) fn cumulative_upkeep(cost: &ir::Cost) -> Option<Lowered> {
    use ResolutionPaymentCostSpec::{
        PerSourceCounter, PerSourceCounterAndLife, PerSourceCounterLife, PerSourceCounterPlacement,
    };
    use ir::{CostPart, Expr::Constant, ObjectSet};

    let counter = CounterKind::Age;
    let positive = |value| u16::try_from(value).ok().filter(|amount| *amount > 0);
    let (payment, syntax, mechanic) = match cost.parts.as_slice() {
        [CostPart::Life(Constant(amount))] => (
            PerSourceCounterLife {
                counter,
                amount: positive(*amount)?,
            },
            "keyword.cumulative_upkeep_life",
            "upkeep.cumulative_life_payment",
        ),
        [CostPart::Mana(symbols), CostPart::Life(Constant(life))] => {
            let cost = casting::parsed_mana_symbols(symbols)?;
            if cost.symbols.contains(&crate::ManaSymbol::Variable) {
                return None;
            }
            (
                PerSourceCounterAndLife {
                    cost,
                    counter,
                    life: positive(*life)?,
                },
                "keyword.cumulative_upkeep",
                "upkeep.cumulative_payment",
            )
        }
        [CostPart::PutCounters(placements)] => {
            let [
                ir::CounterPlacement {
                    recipients: ir::Recipients::Objects(ObjectSet::One(ir::ObjectRef::Source)),
                    kind,
                    amount: Constant(amount),
                    selection: None,
                },
            ] = placements.as_slice()
            else {
                return None;
            };
            (
                PerSourceCounterPlacement {
                    counter,
                    placed_counter: super::permanents::counter(kind)?,
                    amount: positive(*amount)?,
                },
                "keyword.cumulative_upkeep",
                "upkeep.cumulative_payment",
            )
        }
        [
            CostPart::Sacrifice {
                objects:
                    ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        kind: ir::ObjectKind::Permanent,
                        filter: ir::ObjectFilter::CardType(CardType::Land),
                    },
                choose: Some(ir::Count::Exactly(Constant(1))),
            },
        ] => return Some(crate::compiler_source_counters::cumulative_upkeep_sacrifice_land()),
        _ => (
            PerSourceCounter {
                cost: fixed_mana(cost)?,
                counter,
            },
            "keyword.cumulative_upkeep",
            "upkeep.cumulative_payment",
        ),
    };
    Some((
        crate::compiler_source_counters::cumulative_upkeep_payment_ast(
            payment,
            counter,
            true,
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn ward_cost(cost: &ir::Cost) -> Option<ResolutionPaymentCostSpec> {
    use ir::{CostPart, Expr::Constant};
    Some(match cost.parts.as_slice() {
        [CostPart::Life(Constant(amount))] => ResolutionPaymentCostSpec::Life {
            amount: u16::try_from(*amount).ok().filter(|amount| *amount > 0)?,
        },
        [
            CostPart::Keyword {
                action: ir::CostKeyword::CollectEvidence,
                amount: Some(Constant(amount)),
            },
        ] => ResolutionPaymentCostSpec::CollectEvidence {
            minimum_mana_value: u16::try_from(*amount).ok().filter(|amount| *amount > 0)?,
            reflexive: None,
        },
        _ => ResolutionPaymentCostSpec::Fixed(fixed_mana(cost)?),
    })
}

fn echo_cost(cost: &ir::Cost) -> Option<ResolutionPaymentCostSpec> {
    Some(match cost.parts.as_slice() {
        [
            ir::CostPart::Sacrifice {
                objects:
                    ir::ObjectSet::Zone {
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        filter: ir::ObjectFilter::CardType(CardType::Land),
                    },
                choose: Some(ir::Count::Exactly(ir::Expr::Constant(2))),
            },
        ] => crate::compiler_echo::sacrifice_two_lands(),
        [
            ir::CostPart::Discard {
                count: ir::Expr::Constant(1),
                filter: ir::ObjectFilter::Any,
                random: false,
            },
        ] => ResolutionPaymentCostSpec::DiscardCards { count: 1 },
        _ => ResolutionPaymentCostSpec::Fixed(fixed_mana(cost)?),
    })
}

#[cfg(test)]
mod battlefield_creature_counter_tests {
    use super::*;

    #[test]
    fn exact_rhythm_stack_filter_and_controller_mutants() {
        let original: serde_json::Value =
            serde_json::from_str(include_str!("testdata/rhythm-stack-static-v239.json")).unwrap();
        let lower = |value: serde_json::Value| {
            battlefield_controller_creature_spells(&serde_json::from_value(value).unwrap())
        };
        assert!(lower(original.clone()).is_some());
        let mut other_type = original.clone();
        other_type["args"]["affected"]["Objects"]["args"]["filter"]["args"][0]["args"] =
            "Artifact".into();
        assert!(lower(other_type).is_none());
        let mut other_controller = original.clone();
        other_controller["args"]["affected"]["Objects"]["args"]["filter"]["args"][1]["args"] =
            serde_json::json!({"kind":"All"});
        assert!(lower(other_controller).is_none());
        let mut self_spell = original;
        self_spell["args"]["affected"]["Objects"]["args"]["filter"] =
            serde_json::json!({"kind":"SameObject","args":{"kind":"Source"}});
        assert!(lower(self_spell).is_none());
    }
}
