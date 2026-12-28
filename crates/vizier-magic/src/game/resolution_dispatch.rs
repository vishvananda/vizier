use vizier_core::ObjectId;

use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    if matches!(effects, [ProgramEffect::ResolveDiscover { .. }])
        && let Some(outcome) = super::cascade::resolve_spell(engine, meta, spell_object, effects)
    {
        return Some(outcome);
    }
    if let Some(outcome) = super::coin_flip_life_stakes::begin_repeating_if_requested(
        engine,
        meta,
        spell_object,
        spell,
        effects,
    ) {
        return Some(outcome);
    }
    // Group discard can produce zero, one or several actions. The
    // group planner re-evaluates the complete program at each choice.
    if matches!(
        effects.first(),
        None | Some(ProgramEffect::CoreAction(
            CoreActionEffect::TargetHandDiscardByChooser { .. }
        ))
    ) && super::chosen_hand_discard::group::is_group(engine, spell_object)
    {
        return Some(super::chosen_hand_discard::resolve_chosen_discard(
            engine,
            meta,
            spell_object,
        ));
    }
    if let Some(ProgramEffect::CoreAction(CoreActionEffect::TargetHandDiscardByChooser {
        player,
        chooser,
        count,
        reveal: true,
        ..
    })) = effects.first()
    {
        return Some(super::chosen_hand_discard::resolve_spell(
            engine,
            meta,
            spell_object,
            spell,
            *player,
            *chooser,
            *count,
        ));
    }
    if let [effect] = effects
        && let Some(action) = effect.core_action()
    {
        match action {
            CoreActionEffect::TargetHandDiscardByChooser {
                player,
                chooser,
                count,
                ..
            } => {
                return Some(super::chosen_hand_discard::resolve_spell(
                    engine,
                    meta,
                    spell_object,
                    spell,
                    *player,
                    *chooser,
                    *count,
                ));
            }
            CoreActionEffect::LoseLifeDiscardAndSacrificeFraction { players, divisor } => {
                return Some(super::fractional_resource_sequence::resolve_spell(
                    engine,
                    meta,
                    spell_object,
                    spell,
                    players,
                    *divisor,
                ));
            }
            CoreActionEffect::EachPlayerMayDiscardUpToThenDamage {
                players,
                maximum,
                controller,
            } => {
                return Some(super::each_player_discard_up_to_damage::resolve_spell(
                    engine,
                    meta,
                    spell_object,
                    spell,
                    players,
                    *maximum,
                    *controller,
                ));
            }
            CoreActionEffect::EachPlayerMayPutPermanentFromHand {
                players,
                controller,
            } => {
                return Some(super::each_player_put_permanent::resolve_spell(
                    engine,
                    meta,
                    spell_object,
                    spell,
                    players,
                    *controller,
                ));
            }
            CoreActionEffect::OptionalTopCardAnte {
                players,
                life_total,
            } => {
                return Some(super::resolution_each_player_ante::begin(
                    engine,
                    meta,
                    spell_object,
                    players,
                    *life_total,
                ));
            }
            _ => {}
        }
    }
    match effects {
        [ProgramEffect::ControlPlayerToPlayChosenHandCard { player }] => Some(
            super::controlled_play::resolve_spell(engine, meta, spell_object, spell, *player),
        ),
        [ProgramEffect::EqualizeLandHandCreatureCounts { players, maximum }] => {
            Some(super::resource_equalization::resolve_spell(
                engine,
                meta,
                spell_object,
                spell,
                players,
                *maximum,
            ))
        }
        _ => None,
    }
}
