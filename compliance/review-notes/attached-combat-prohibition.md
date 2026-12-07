# Attached combat prohibition recipient review

Base: `a9543c364d1a1a6bf4eb6f79d4d83c115d757a54`.

Oracle recognition composes the existing `StaticSelectedPermanentEffects`
attached-creature selector with `RestrictAttacking` and `RestrictBlocking`.
The existing Magic continuous-effect and combat legality owners evaluate both;
there is no new IR variant, wire representation, zone visibility, continuation,
or shared procedure. Rendering adds the combined two-restriction sentence.
The family is classified `none` as assigned because this clause is not a
registered whole-text class shape.

Native and PlayerView each passed all eleven cases below with zero failures,
unsupported cases or engine faults. Both runs used the same built
`target/debug/vizier-compliance-adapter`, the same materialized corpus and
canonical source preparation from the job helper. PlayerView used
`--adapter-arg=--player-view`; batch transport and four jobs were used for both.
The PlayerView adapter wire-round-trips both recipients, checks independent
recipient roots, and binds issued actions and payments without native fallback.
The cases exercise Aura casting, targeting, attachment and combat decisions;
the source-removal case also exercises resolution and the zone-change boundary.
The negative cases reject attacking, blocking and enchanting a noncreature;
unattached subjects remain eligible. Requirements cannot override prohibitions.

The source hashes below bind this report to the tested source. Full runner
reports are retained at `/tmp/vizier-d63d-native.json` and
`/tmp/vizier-d63d-player-view.json` for this attempt. Process CPU timings are
retained below; these are correctness runs under the job's local budget.

| Case | Native CPU seconds | PlayerView CPU seconds |
|---|---:|---:|
| `foundation.combat.attached_combat_prohibition_ends_with_source` | 20.805 | 21.483 |
| `foundation.combat.attached_combat_prohibition_other_attacker` | 20.864 | 23.280 |
| `foundation.combat.attached_combat_prohibition_other_blocker` | 21.455 | 21.014 |
| `foundation.combat.attached_combat_prohibition_overrides_requirements` | 22.007 | 25.101 |
| `foundation.combat.attached_combat_prohibition_rejects_attack` | 5.123 | 0.463 |
| `foundation.combat.attached_combat_prohibition_rejects_block` | 0.127 | 0.661 |
| `foundation.combat.attached_combat_prohibition_rejects_noncreature` | 0.008 | 5.042 |
| `set.ACR.detained-by-legionnaires` | 6.591 | 10.672 |
| `set.FUT.bound-in-silence` | 6.802 | 10.851 |
| `set.MIR.pacifism` | 6.512 | 10.207 |
| `set.RIX.luminous-bonds` | 6.452 | 10.276 |

| Source | SHA-256 |
|---|---|
| `crates/vizier-content-magic-compiler/src/compiler_static/attached_combat_prohibition.rs` | `0ff9042286a4d7ad3e419b8f9575323ff3f12e04c49f64ba726a739f8a5dcb40` |
| `crates/vizier-content-magic-compiler/src/compiler_static.rs` | `c7638a4b0b46c22c048f0799c16502021d6105374c7ddc6cfe12f8d9bfd1d246` |
| `crates/vizier-content-magic-compiler/src/compiler_static_tests.rs` | `478a53033f522b63a4405a04124198385a9fa9d1d92d04d301c0b92a55e38c29` |
| `crates/vizier-content-magic/src/rules_text/static_selected_attached_lock_render.rs` | `dc5d47f19745ce4c698464f8dcf3dcc0228bc1521212837a29f34188ffda86c5` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-ends-with-source.check` | `ab5768e29c54005c2972ea69623424c0e54f02a2549aecf3559fe7d39de36753` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-ends-with-source.mtg` | `ecc8d42bff540f7ef114946d218d492809964fc95d6eab649ae9763a46e53bd6` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-other-attacker.check` | `b80d1a64bf740ddc8a77849930280e4b4c7193f014fdcdfdf277644b28055231` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-other-attacker.mtg` | `0b76ae4b6b5a2c9036b700b13c3a316a96b4961d1449070eac1ccf528364aec2` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-other-blocker.check` | `24e6a104b3e47cb4855523f502e5fb03991791d0d3e8f1d2d9f38b6d7673ed96` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-other-blocker.mtg` | `6c33e0f682835a14a3de5a46aa9584cc5dbf99a8e72b9fc91a3bd480fe21ac86` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-overrides-requirements.check` | `36bf2a2a179628735893a4fad58ebee23074861670083f3258b95bf6711f36bb` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-overrides-requirements.mtg` | `de9e9f1b08f939800b695ddc2b1eb43e6e3a62c87deb3f0993d5e17fe3426a18` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-rejects-attack.check` | `5ccf1eaf7169f6fb70baad92bd86f3622e59410f3e4b563fbc276319eb860ee0` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-rejects-attack.mtg` | `6024151a046cc085206ba0d1e63321a68a2470416404664c96cd634a22b86e63` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-rejects-block.check` | `5ccf1eaf7169f6fb70baad92bd86f3622e59410f3e4b563fbc276319eb860ee0` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-rejects-block.mtg` | `7c1d009c70691e931e80b2972737ead2ae212a0d6ec66907d749c1bb5c5274c6` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-rejects-noncreature.check` | `5ccf1eaf7169f6fb70baad92bd86f3622e59410f3e4b563fbc276319eb860ee0` |
| `compliance/cases/foundation/03-combat/attached-combat-prohibition-rejects-noncreature.mtg` | `8a984baca085f28d75ae19db7b98fb58d15e67bcd95473acd350fc03c31218f7` |
| `compliance/cases/sets/ACR/detained-by-legionnaires.mtg` | `554177ba34ca55eeb7791b24e784febd8b1fa07779a26e9066a4ff0aa7165ab6` |
| `compliance/cases/sets/ACR/detained-by-legionnaires.check` | `36bf2a2a179628735893a4fad58ebee23074861670083f3258b95bf6711f36bb` |
| `compliance/cases/sets/FUT/bound-in-silence.mtg` | `e97b5963d12007c70ec4dd247fe9c4618673eae69a242b7a6744bf371eae77d4` |
| `compliance/cases/sets/FUT/bound-in-silence.check` | `36bf2a2a179628735893a4fad58ebee23074861670083f3258b95bf6711f36bb` |
| `compliance/cases/sets/MIR/pacifism.mtg` | `e92d23db2d2a89bab82b81e3d096b159f135cbf4fca32fb3b52a88e590f53233` |
| `compliance/cases/sets/MIR/pacifism.check` | `36bf2a2a179628735893a4fad58ebee23074861670083f3258b95bf6711f36bb` |
| `compliance/cases/sets/RIX/luminous-bonds.mtg` | `fd7c4475f8cc42a78c218500f2fc9a07a4ef5d8cdb3afd571b77efb6d6dc6be5` |
| `compliance/cases/sets/RIX/luminous-bonds.check` | `36bf2a2a179628735893a4fad58ebee23074861670083f3258b95bf6711f36bb` |
