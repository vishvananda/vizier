//! Combat and end-step behavior for triggered abilities on player-attached Auras.
#[cfg(test)]
use crate::{AbilityAst, SourceTapCondition, TriggerSpec};
use crate::{
    AbilityKind, AbilitySpec, EffectSpec, TriggerControllerScope, TriggerEffect, TriggerEventKind,
    TriggerPlayer, TriggerStep, TriggerSubject,
};
use vizier_content_magic::attached_player_trigger_programs::{
    attached_player_life_draw_gain_program, each_draws_program,
    optional_attach_to_attacking_player_program,
};
use vizier_rules::Program;
#[cfg(test)]
pub(crate) fn assert_packet_contract() {
    tests::attached_end_step_draw_and_bidirectional_attack_sacrifice();
    tests::attack_life_draw_gain_and_optional_player_attachment();
    tests::compiles_assigned_archnemesis_oracle_text();
}

#[cfg(test)]
use vizier_rules::{DecisionKind, Operation, ProposalKind};

#[cfg(test)]
pub(crate) fn end_step_draw() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::AbilityController,
                    count: 1,
                },
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::ActivePlayer,
                    count: 1,
                },
            ],
        ),
        "trigger.attached_player_end_step_each_draws",
        "trigger.resolution_attached_player_and_controller_draw",
    )
}

#[cfg(test)]
pub(crate) fn sacrifice_on_attack_between() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            attack_trigger(TriggerSubject::AttacksAttachedOrSourcePlayer),
            vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        ),
        "trigger.attack_between_aura_controller_and_attached_player",
        "trigger.attack_between_aura_controller_and_attached_player",
    )
}

#[cfg(test)]
pub(crate) fn reattach_to_attacking_player() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            attack_trigger(TriggerSubject::PlayerAttacksSourceController),
            vec![EffectSpec::AttachSourceToTarget { optional: true }],
        ),
        "trigger.player_attacks_aura_controller_may_attach",
        "trigger.resolution_optional_attach_source_to_trigger_player",
    )
}

#[cfg(test)]
pub(crate) fn drain_attacked_player() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            attack_trigger(TriggerSubject::AttacksAttachedPlayer),
            vec![
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::LoseLife {
                        player: TriggerPlayer::DefendingPlayer,
                        amount: 2,
                    },
                },
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::AbilityController,
                    count: 1,
                },
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::GainLife {
                        player: TriggerPlayer::AbilityController,
                        amount: 2,
                    },
                },
            ],
        ),
        "trigger.attack_attached_player_life_draw_gain",
        "trigger.resolution_attached_player_loses_life_controller_draws_and_gains_life",
    )
}

#[cfg(test)]
fn attack_trigger(subject: TriggerSubject) -> TriggerSpec {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.event = TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = subject;
    trigger
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() || spec.duration.is_some() {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.controller_scope != TriggerControllerScope::Any
        || !trigger.additional_events.is_empty()
    {
        return None;
    }
    if trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::End)
        && trigger.subject == TriggerSubject::AttachedObject
        && spec.effects.as_slice()
            == [
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::AbilityController,
                    count: 1,
                },
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::ActivePlayer,
                    count: 1,
                },
            ]
    {
        return Some(each_draws_program());
    }
    if trigger.event == TriggerEventKind::AttackersDeclared
        && trigger.subject == TriggerSubject::AttacksAttachedPlayer
        && spec.effects.as_slice()
            == [
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::LoseLife {
                        player: TriggerPlayer::DefendingPlayer,
                        amount: 2,
                    },
                },
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::AbilityController,
                    count: 1,
                },
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::GainLife {
                        player: TriggerPlayer::AbilityController,
                        amount: 2,
                    },
                },
            ]
    {
        return Some(attached_player_life_draw_gain_program());
    }
    if trigger.event == TriggerEventKind::AttackersDeclared
        && trigger.subject == TriggerSubject::PlayerAttacksSourceController
        && spec.effects.as_slice() == [EffectSpec::AttachSourceToTarget { optional: true }]
    {
        return Some(optional_attach_to_attacking_player_program());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn attached_end_step_draw_and_bidirectional_attack_sacrifice() {
        let step = AbilitySpec::from_ast(&end_step_draw().0);
        let trigger = step.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::StepOrPhase);
        assert_eq!(trigger.step, Some(TriggerStep::End));
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert!(lower(&step).is_some());

        let attack = AbilitySpec::from_ast(&sacrifice_on_attack_between().0);
        let trigger = attack.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::AttackersDeclared);
        assert_eq!(
            trigger.subject,
            TriggerSubject::AttacksAttachedOrSourcePlayer
        );
        assert_eq!(
            attack.effects,
            [EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]
        );
    }

    pub(super) fn attack_life_draw_gain_and_optional_player_attachment() {
        let payoff = AbilitySpec::from_ast(&drain_attacked_player().0);
        let trigger = payoff.trigger.as_ref().unwrap();
        assert_eq!(trigger.subject, TriggerSubject::AttacksAttachedPlayer);
        let program = lower(&payoff).expect("composed attack resolution");
        assert!(program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                }
            )
        }));
        assert!(program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )
        }));

        let attach = AbilitySpec::from_ast(&reattach_to_attacking_player().0);
        let program = lower(&attach).expect("optional attachment resolution");
        assert!(program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Choose {
                    kind: DecisionKind::Boolean,
                    ..
                }
            )
        }));
        assert!(program.operations.iter().any(|operation| {
            matches!(operation, Operation::If { then_operations, .. }
            if then_operations.iter().any(|operation| matches!(
                operation,
                Operation::ApplyAction { kind: vizier_rules::ActionKind::AttachSourceToTarget, .. }
            )))
        }));
    }

    pub(super) fn compiles_assigned_archnemesis_oracle_text() {
        let source = serde_json::json!({
            "oracle_id": "c408717c-e07b-484f-9c81-5666595adf81",
            "name": "Archnemesis",
            "layout": "normal",
            "mana_cost": "{1}{U}{B}",
            "type_line": "Enchantment — Aura",
            "colors": ["B", "U"],
            "keywords": ["Enchant"],
            "oracle_text": "Enchant opponent\nWhenever you attack enchanted player, that player loses 2 life. You draw a card and gain 2 life.\nWhenever a player attacks you, you may attach this Aura to that player."
        }).to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let source: crate::CardSource = serde_json::from_str(&source).unwrap();
        let reader = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, compiled) = reader.compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node);
        let compiled = compiled.unwrap_or_else(|failure| {
            panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
        });
        assert_eq!(compiled.abilities.len(), 3);
        assert!(
            compiled.abilities.iter().any(|ability| {
                ability.program == optional_attach_to_attacking_player_program()
            })
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link card ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
}
