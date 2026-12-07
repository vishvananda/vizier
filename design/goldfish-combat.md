# Goldfish Mode and Combat Board

Status: implemented

## Goal

Add a one-browser Goldfish mode and make combat readable on the board. The
same work must prove that the engine handles creature attacks, blocks, lethal
combat damage, player loss from combat, and Lightning Bolt damage to a
creature.

Normal two-browser play must keep its existing protocol and behavior.

## Locked decisions

### Goldfish uses two client sessions

One Goldfish page owns two independent `vizier-client-core` kernels, WebSocket
connections, connection IDs, resume tokens, stop profiles, and viewer
projections. One session claims Player A and the other claims Player B through
the existing local-seat protocol.

This design preserves viewer handles, redaction, command authority, sequence
cursors, and reconnect behavior. The browser keeps the two player projections
separate and creates no third game-state model. Goldfish mode belongs to the fixed
local development client and does not grant one production identity authority
over two players.

The lobby offers these launch modes:

- Two-browser mode keeps one seat and deck selector.
- Goldfish mode shows a deck selector for each seat and claims both seats from
  the same page. It defaults both seats to Green Bears for combat testing.

The adapter stores Goldfish connection and resume data under seat-specific
keys. A reload restores both sessions. If one seat claim fails, the page keeps
the successful session, reports the failed seat, and lets the user retry after
that seat becomes available.

### The shell selects one active view

The shell waits until both projections reach the same state revision before it
enables game input. It then selects the view that has authority for the next
input in this order:

1. an open target or payment decision;
2. a required declaration, including opening-hand, attacker, or blocker input;
3. the player who holds priority; and
4. the prior view while the server advances through input-free work.

Opening-hand choices use Player A first when both views offer a choice. The
shell ignores action offers from a session with a pending command. A transport
failure freezes input until both sessions regain an aligned revision.

The page sets `data-viewer-seat="a"` or `data-viewer-seat="b"` on its root and
uses two high-contrast background themes. A persistent header badge names the
active view, such as `Goldfish: Player A view`. The badge uses an ARIA live
region. The text badge carries the seat identity; color reinforces it.

### Board position follows controller

The client divides the battlefield into opponent-controlled and
viewer-controlled regions. The opponent region appears above the viewer
region. A control change moves the permanent on the next projection even when
the other player owns the card. Each projected permanent appears once.

Goldfish view changes preserve this relative layout: the selected viewer's
permanents appear below and the other player's permanents appear above.

```text
Opponent player and zones
Opponent-controlled battlefield
Defending blockers
Attacking creatures
Viewer-controlled battlefield
Viewer hand and player controls
```

### Combat lanes are presentation

Magic keeps attackers and blockers on the battlefield. The client derives the
two combat lanes from `VisibleCombat`; it does not add an authoritative attack
zone or send zone changes for combat movement.

Before declaration, candidates stay in their controller's battlefield region.
The UI may outline a draft selection. After the server commits attackers, the
client removes those handles from their home region and renders them in the
attacker lane. It does the same for committed blockers. Survivors return to
their controller region when the combat projection closes. Dead creatures
leave the board through the server's graveyard transition.

The attacker lane shows each attacker and defender. The blocker lane groups a
blocker with the attacker it blocks. The retained slice permits one attacker
per blocker. Multiple blockers and typed damage divisions extend the grouping
without a layout protocol change.

### Creature cards show effective stats

Each visible creature permanent shows current power and toughness in a
bottom-right badge. The browser uses the projected effective values, including
modifiers, rather than printed manifest values. Noncreature permanents omit the
badge. The badge remains visible in either battlefield region and both combat
lanes, and it exposes an accessible label such as `Power 2, toughness 2`.

Marked damage remains a separate visible fact. A card may show both `2/2` and
`2 damage` before the state-based-action result removes it.

## Rules work

The engine already records combat assignments, taps attackers, deals combat
damage, exposes attack and block offers, and lets damage spells target
creatures. Three corrections must land before the UI can claim combat support:

1. Add `controlled_since` to permanent state as specified in
   [Chapter 3](mtg-data-model/chapter-3-card-types.md#permanent-state). The
   attack query rejects a creature unless its controller has controlled it
   since that controller's latest turn began. A later haste capability can
   override this query.
2. Add the central state-based-action boundary described in
   [Reconciliation](mtg-data-model/reconciliation.md#events-and-provenance).
   The first supported permanent checks move creatures with toughness zero or
   less, or lethal marked damage, to their owners' graveyards. The engine
   discovers results from one pre-batch state, commits simultaneous deaths, and
   repeats until no supported check applies.
3. Route spell and combat damage through the same damage and state-based-action
   sequence. Remove Lightning Bolt's private lethal-creature move. The engine
   runs state-based actions after spell resolution and after combat damage,
   before it grants priority.

For the retained slice, blocked creatures deal their power to each other at
the same time. An attacker that a creature blocks deals no player damage
because the slice has no trample. Unblocked attackers reduce the defending
player's life, and the existing life-total state-based result ends the game at
zero or less life.

The event stream must retain damage, simultaneous zone transitions, last known
information, and the final result so production replay reaches the same hash.

## Browser structure

Split the browser adapter before adding a second session:

- `ClientSession` owns one kernel, socket, transport effects, and storage
  namespace.
- `GameShell` owns launch mode, the Player A and Player B sessions, revision
  alignment, active-view selection, and the visible render model.
- Pure board-layout selectors partition permanents by controller and combat
  assignment.
- DOM functions render the selected model and send intentions through its
  session.

Keep active-view selection and board partitioning free of DOM and WebSocket
access. Node tests can then validate them without a browser or new package.

## Test plan

### Engine rules

Add deterministic tests for these cases:

- A Grizzly Bears that entered the battlefield this turn cannot attack. The
  same object can attack after its controller begins a later turn and keeps
  control of it.
- One Grizzly Bears attacks and another blocks. Both mark two damage and move
  to their owners' graveyards in one state-based-action batch. Neither player
  loses life.
- An unblocked Grizzly Bears deals two damage to the defending player.
- A Green Bears versus Green Bears game reaches a life-total terminal result
  through attacks alone when the defending player chooses no blockers.
- Lightning Bolt targets a Grizzly Bears, marks three damage, and moves it to
  its owner's graveyard. The spell moves to its owner's graveyard, player life
  stays unchanged, and the old creature handle no longer resolves.
- Replay from the initial state reproduces each combat and Bolt result.

Command tests reject tapped, summoning-sick, duplicate, stale, and
wrong-controller attackers or blockers. They also reject block assignments to
objects outside the current combat.

### Projection and client kernel

Projection tests assert that both viewers receive the same public combat
assignments under different viewer handles. Render-model tests cover current
power, toughness, damage, controller, attack assignment, and block assignment.
They also prove that the opponent hand remains redacted during Goldfish play;
each kernel receives its own projection and no facts from the other hand.

Pure Node tests cover:

- active-view selection at opening hands, priority, target decisions, payment,
  attack declarations, and block declarations;
- revision skew, pending commands, reconnect, and terminal state;
- controller-relative battlefield partitioning;
- combat-lane extraction with no duplicate handles; and
- Player A and Player B theme and badge selection.

Use Node's built-in test runner and plain data fixtures. Do not add a DOM
framework or browser test dependency for these cases.

### Match contracts and browser smoke

Add actor-harness drivers that choose nonempty attacker and blocker sets. Run
Green Bears versus Green Bears through a blocking trade and through an
attack-only terminal game. Run Red Bolts versus Green Bears through a Bolt cast
that kills a creature. Each driver uses the normal client-kernel commands and
server offers.

The live adapter check starts one server and performs both flows:

1. One Goldfish page selects Green Bears for both seats, swaps views for
   priority and declarations, blocks one Bear with another, then finishes a
   game through unblocked attacks.
2. Two browser tabs start Red Bolts versus Green Bears and cast Lightning Bolt
   on a Bear.

The check confirms the active-view badge and background, opponent-above-viewer
battlefield order, attacker and blocker lanes, bottom-right `2/2` badges,
graveyard movement, typed terminal result, reconnect, and empty browser error
logs.

## Implementation phases

1. **Correct creature combat rules.** Add control history, summoning-sickness
   validation, a state-based-action fixpoint, simultaneous lethal deaths, and
   shared spell and combat damage handling.
2. **Add browser-free combat contracts.** Extend engine, replay, projection,
   client-kernel, and actor-harness tests with the Bears trade, attack-only
   game, and Bolt-on-Bear scenarios.
3. **Refactor the browser shell.** Extract one-session transport ownership,
   add the two-session Goldfish coordinator, namespace persisted state, and add
   pure Node tests for view selection and revision alignment.
4. **Build the combat board.** Split the battlefield by controller, add
   attacker and blocker lanes, render effective power and toughness, and add
   the active-view themes and text badge.
5. **Prove both launch modes.** Run the browser-free gate, the one-page
   Goldfish combat game, and the two-tab Bolt-on-Bear check. Record results in
   this document and keep the normal two-browser terminal scenario green.

## Validation results

Validation completed on 2026-08-23.

- `scripts/test-thin-client.sh` passed strict workspace Clippy, all Rust tests,
  the release WASM build and ABI check, 12 Node browser-module tests, and syntax
  checks for each browser module.
- The Rust rules tests cover summoning sickness, invalid declarations,
  simultaneous Bear deaths, unblocked damage, an attack-only terminal game,
  Bolt killing a Bear, stale viewer handles, projection, and replay.
- The two-kernel server harness completed a Green mirror with a blocking trade
  and combat-only loss. Its Red versus Green case targeted a Bear with Bolt and
  kept both players at 20 life.
- A live Goldfish page ran Green Bears versus Green Bears. Player authority
  changed the badge and `data-viewer-seat` theme, the board kept the opponent
  above the viewer, and combat placed three attackers and one blocker in their
  lanes with `2/2` labels. Combat moved one Bear from each player to the
  displayed graveyards. Later attacks ended the game by life total. Reloading
  restored both sessions and the terminal projection.
- Two live browser tabs ran Red Bolts versus Green Bears. The Red client chose
  a Bear from the projected target options and paid during casting. The Bear
  and Bolt appeared in their owners' graveyards, and both life totals remained
  20. The Goldfish page and both normal tabs reported no browser errors.

## Exit gate

A developer can open one browser, select Goldfish mode, choose Green Bears for
both seats, and play both sides through a combat-only terminal result. The page
changes its theme and names the selected player whenever input authority moves.

The board places opponent-controlled permanents above viewer-controlled
permanents. Committed attackers and blockers occupy the combat lanes without
leaving the authoritative battlefield or appearing twice. Creature permanents
show effective power and toughness.

Browser-free tests prove summoning sickness, attacker and blocker validation,
simultaneous lethal combat deaths, unblocked player damage, attack-only loss,
Bolt killing a Bear, viewer redaction, Goldfish view selection, replay, and
reconnect. The existing two-browser game remains playable.

## Deferred work

- First strike, double strike, trample, deathtouch, vigilance, menace, flying,
  reach, banding, multi-block damage order, planeswalker and battle defenders,
  and multiplayer combat.
- Attack arrows, card art, and animation moved to Board Presentation and Card
  Art, in the hosted service.
- Drag-and-drop declaration and mobile combat layout.
- Production accounts that control more than one player. Goldfish stays a
  local development and testing mode.
