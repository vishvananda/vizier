# Packet review

Base: `03f0acd254c9628400a811947b1f201eb4376231`.

All eight assigned cards compose existing casting, attachment, upkeep-trigger,
mana, additional-cost and temporary continuous-effect shapes. No production
representation, rules IR variant, serialized tag or rules-text shape changes.
The editor's attached-characteristics parser rewrite was removed: the compiler
and engine flying regressions pass with the base parser. The retained assertions
run through the accepted compiler keyword-contract and engine casting tests.

The canonical cases prove bestow and normal casting, attachment loss, intrinsic
and granted flying, upkeep loss in creature and Aura forms, flash, repeated
regeneration, target-only indestructibility and cleanup, repeated random-discard
pump and cleanup, sacrifice and draw, colored mana payment, immediate haste and
its expiration. Their IDs are `set.BNG.herald-of-torment`,
`set.BOK.blessing-of-leeches`, `set.ROE.deathless-angel`, `set.TMP.canyon-drake`,
`set.UDS.slinking-skirge`, `set.APC.helionaut`, `set.AKH.blighted-bat` and
`set.WAR.shriekdiver`. Per-card support shards link the existing generic foundation
proof, including `foundation.combat.flying_rejects_ground_blocker`,
`foundation.effects.attached_pump_keywords_rejects_ground_blocker` and
`foundation.mana.activated_random_discard_cost_requires_card` as negative cases.
The shared bestow owner is `crates/vizier-magic/src/game/bestow.rs`; attached
characteristics retain their owner in
`crates/vizier-content-magic-compiler/src/compiler_static/attached_characteristics.rs`.
The native regression checks checkpoint restoration at mode choice, target
choice and announcement, followed by resolution and the attached grant.

PlayerView recipient support is **unverified** at this base. This packet has no
exact report from the unified integration checkout covering both recipients,
serialized views and independent recipient roots. Native checkpoint and final
battlefield evidence do not certify PlayerView admission.
