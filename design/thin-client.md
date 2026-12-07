# Thin Browser Client

Status: implemented

## Goal

Build a browser client that can play the retained two-player slice without
embedding Magic rules in the browser. The client renders one player's
projection, presents choices supplied by the server, and submits intentions.
The match actor remains authoritative for legality, hidden information, turn
procedure, priority, costs, targets, and results.

This plan extends the boundaries in [Game State](game-state.md) and
[Client Network Protocol](network-protocol.md). It does not create a second
browser-specific game model.

## Authority boundary

| Browser owns | Server owns |
|---|---|
| Layout, animation, accessibility, and display preferences | Authoritative state and ordered rules execution |
| The last applied projection and optimistic UI markers | Viewer projection, redaction, and handle allocation |
| Draft input for an open choice | Available actions, required choices, and all legality checks |
| Editing stop preferences and requesting temporary yields | Applying stop policy at each priority grant |
| Asking for an automatic payment proposal | Mana production, restrictions, total-cost locking, and payment validation |

The browser may use server-supplied constraint hints to disable controls. Those
hints improve interaction but never establish legality. The server validates
every command and decision against the current transaction and state.

The client needs semantic display categories such as player, zone, card,
permanent, stack object, attacker, blocker, target, and mana source. It does not
need card-specific logic, timing rules, target predicates, layer evaluation, or
mana-payment rules.

## Browser state

Keep four kinds of state separate:

1. **Applied view:** the latest lobby view or complete match projection. A match
   view includes its projection epoch, state revision, and projected-event
   cursor.
2. **Open interaction:** one server-issued action offer, decision, or payment
   request, plus unsubmitted form input.
3. **Connection state:** handshake, content versions, sequence numbers,
   acknowledgements, reconnect token, and pending idempotent commands.
4. **Local preferences:** layout, accessibility, confirmations, and a cached
   copy of the server-acknowledged stop profile.

Do not reconstruct authoritative state from animation history. A snapshot can
replace the applied view at any time. Clear drafts and selected viewer handles
when their decision closes, their revision expires, or their projection epoch
changes.

## Testable client kernel

Put protocol and session behavior in a deterministic client kernel with no DOM,
WebSocket, wall clock, browser storage, or global state. Browser adapters feed
typed inputs to the kernel and carry out its ordered effects.

```text
server bytes -> bounded decode -> client reducer -> render model
UI intent    -> client reducer -> command encode -> client bytes
```

The kernel accepts:

- server frames and transport-open, close, and failure events;
- UI intentions that name an offered action or open decision;
- explicit clock observations for deadlines and reconnect scheduling; and
- content and persisted preference records supplied by adapters.

It returns a new client state and effects such as sending bytes, acknowledging
a cursor, persisting a stop profile, replacing the render model, or requesting
a reconnect. Tests provide fake transport, clock, content, and storage ports.

The kernel owns envelope validation, sequence and epoch handling, snapshot and
delta application, pending-command tracking, decision drafts, reconnect state,
stop-profile acknowledgement, and command construction. Pure selectors build a
semantic `RenderModel` from applied state. DOM code renders that model and maps
events back to UI intentions without branching on Magic rules or protocol
state.

## Projection contract

The first usable match projection must include:

- match and viewer identity, revision, event cursor, and projection epoch;
- turn occurrence, active player, phase, step, priority holder, and the cause
  of the current priority grant;
- public player facts, life totals, counters, mana the viewer may inspect, and
  terminal result with a typed reason;
- ordered visible contents and hidden counts for every relevant zone;
- visible object characteristics, counters, damage, status, controller,
  attachments, combat assignments, and stable viewer handles;
- stack order, object kind, controller, source when visible, announced modes,
  targets, divisions, and chosen values that the rules make public;
- current combat stage, attackers, defenders, blockers, damage ordering, and
  outstanding combat choices;
- pending required decision for this viewer; and
- action offers available to this viewer at this revision.

Card presentation data is immutable content, not match state. A display
manifest keyed by card definition and cardpack hash supplies name, mana cost,
type line, rules text, and optional art references. The client must reject a
snapshot whose required content hashes were not negotiated.

Every selectable object uses a viewer-scoped handle. Raw object IDs never
cross the boundary. The projection must allocate handles for selectable cards
in non-battlefield zones, stack abilities, players, teams, emblems, and other
legal target kinds. A new projection epoch invalidates every old handle.

Start with full snapshots after committed actions. Add semantic deltas only
after snapshot interaction and reconnect tests pass. This keeps the first
client small without weakening the final protocol contract.

## Action and decision offers

The server sends two separate concepts:

- An **action offer** describes an optional action the player may begin now,
  such as playing a land, casting a spell, activating an ability, passing
  priority, taking a special action, or conceding.
- A **decision request** requires input for a procedure already in progress,
  such as choosing modes or targets, declaring attackers or blockers, dividing
  combat damage, or paying a cost.

An action offer contains an opaque offer ID, action kind, source handle when
applicable, short presentation data, parameter shape, priority-grant ID, and
expiry revision. The client submits the offer ID and requested parameters. It
does not manufacture an action from card text.

Offers may start a transaction instead of enumerating every possible result.
For example, one `Cast` offer starts casting; server decisions then collect a
cast method, modes, values, targets, divisions, and payment. This avoids a
Cartesian product of action offers.

Each decision request contains a stable decision ID, parent command ID,
decision revision, subject, answering authority, typed choice schema, legal
options, cancelability, and projection-safe context. A response names both the
decision ID and decision revision. A stale response cannot answer a newer
stage of the same transaction.

## Priority stops and yields

Priority automation cannot live only in the client. Passing priority advances
the rules procedure. A browser-only implementation would require a network
round trip for every skipped window, fail when a tab sleeps or disconnects,
and race against revisions after another player acts.

The client edits policy; the match actor evaluates it. Each player has a
private, versioned stop profile held by the match service beside the Magic
state. It is not a public game fact and does not enter the canonical Magic
state hash. The actor orders profile updates with match commands and snapshots
the acknowledged profile for reconnect and service recovery.

The first stop profile supports:

- stops for each phase or step on the player's own and opponents' turns;
- stop after another player takes a non-pass action;
- stop when the stack changes or an object resolves;
- stop when the player must make a decision or declaration;
- stop when an unknown action, choice, or policy kind appears; and
- an explicit setting to auto-pass a priority window with no useful action
  offers.

"Useful" is a server query, not a client guess. It includes currently legal
casts, activations, and special actions. It excludes mana abilities: mana is
only worth producing to pay for something, and anything payable appears in the
same window as its own cast or activation offer, so a window offering only mana
is a window with nothing to do.

A window with no useful action never stops, because passing is the only legal
action left there and a stop would ask the player to confirm they cannot act.
This outranks both configured phase stops and protected conditions, which
otherwise exist to stop in exactly that case. Required input still stops, and
disabling the setting restores a stop at every priority grant. A player may
still choose a profile that passes despite available actions.

A one-shot `YieldPriority` request covers familiar controls such as "pass until
my next main phase," "pass until end step," and "yield until the stack
changes." It creates a temporary policy with a typed endpoint. The endpoint
uses turn, phase, and step occurrence identity so extra turns, extra phases,
skipped steps, and repeated cleanup steps cannot satisfy the wrong yield.

The actor cancels a temporary yield when its endpoint is reached or a protected
condition occurs. Protected conditions include:

- another player takes a non-pass action when response stops are enabled;
- the stack changes when stack stops are enabled;
- the player receives a mandatory decision or combat declaration;
- the player updates the profile or cancels the yield;
- the game enters an unsupported policy state or ends; and
- reconnect or timeout policy requires manual control.

An opponent passing priority alone does not count as an opponent action for a
response stop. The profile may separately stop on the resulting resolution or
phase transition.

At every priority grant, the server records a `PriorityContext` containing the
grant ID, holder, turn and step occurrence, active-player relation, stack
summary, available-action summary, and grant cause. It evaluates the pinned
profile against that context. If the profile authorizes a pass, the actor runs
the normal pass transition with policy ID and revision as provenance. It may
continue through several grants within a bounded work loop and send the next
observable stop as one snapshot or delta batch.

The engine must never silently remove priority windows. Replay and audit data
record each policy-authorized pass even when the browser does not render the
intermediate states. Priority automation pauses while that player has an open
command transaction or decision.

Disconnect behavior is a separate match-service policy. The safe default holds
at the next required stop until a timeout policy acts. A format may allow an
explicit auto-pass-until-reconnect setting, but the client cannot keep a match
moving after its connection disappears.

These yields are operational delegation of future pass choices. They do not
replace the rules engine's general shortcut and loop-negotiation model.

## Multiple targets

Variable values such as X use a server-owned typed decision before target
selection. Each request gives a variable ID and inclusive minimum and maximum.
The maximum is computed by the full payment planner, including mana abilities,
paid filters, restrictions, and spend-as permissions. The client renders the
range and returns typed `(variable, value)` selections; it does not estimate
affordability from visible mana totals. The chosen values remain visible on
the resulting stack object.

A target decision describes target occurrences and groups instead of exposing
one flat list. Each group carries:

- a target-group and occurrence ID;
- minimum and maximum counts;
- whether order or repeated selection matters;
- the current viewer-visible candidates, including players, teams, objects,
  and stack objects; and
- presentation hints for constraints such as "another," "different targets,"
  or a shared total.

The response preserves group identity, selection order, and any division
assigned to each target. The server validates target count, uniqueness,
cross-group constraints, division totals, current legality, and the existence
of a legal completion. Client constraint handling only prevents obvious bad
input.

Do not enumerate every combination. Independent groups can appear in one
request. When later candidates depend on earlier choices, the server issues an
ordered series of requests from the same casting transaction. The next request
contains candidates calculated from the committed earlier choices. Back or
cancel restarts from a server checkpoint when rollback remains legal.

The first UI should support one request with several independent groups and a
server round trip between dependent groups. Later protocol versions may add
decision-edit messages for lower-latency candidate refresh without moving
legality into the browser.

## Casting, activation, and mana payment

Casting and activation are resumable server transactions. The initial sequence
is:

```text
Begin cast or activation
  -> choose method, modes, values, and additional costs
  -> choose targets, ordering, and divisions
  -> server checks proposal legality and locks total cost
  -> activate eligible mana abilities
  -> pay the locked costs in legal order
  -> commit the stack object and staged events
  -> resume the turn procedure
```

Mana abilities used during this sequence do not require priority and do not use
the stack. The server exposes them inside a `ManaPaymentRequest`, not as normal
priority actions. Each payment offer identifies the source handle and ability,
possible output choices, projection-safe restriction text, and its effect on
the remaining locked cost.

The browser can ask the server for an automatic payment proposal. The server
returns one or more legal, deterministic plans with concise consequences, such
as life paid or restricted mana consumed. The player accepts a plan or
activates offered mana abilities manually. The browser never assumes that
color totals alone make a payment legal.

Activating a mana ability may open a nested server decision for its choices or
replacement effects. Its mana units retain source, restrictions, riders,
expiry, and payment provenance in authoritative state. The projection exposes
only the parts needed to explain the available payment choices.

The server marks whether the current transaction can be cancelled. It rolls
back the action and eligible nested mana actions before an information barrier.
After hidden or random information creates a barrier, the rules engine applies
its illegal-action procedure rather than accepting a generic client cancel.
Priority stop automation remains suspended until the transaction commits or
rolls back.

## Client implementation decision

The [Client Kernel Spike](client-kernel-spike.md) selected a Rust/WebAssembly
kernel with JavaScript adapters for WebSocket, DOM, timers, and browser storage.
The `vizier-client-core` crate compiles for the
native test target and `wasm32-unknown-unknown`. It contains projected public
messages, bounded `prost` codecs, the client reducer, and render-model
generation. It excludes `prost-reflect`, Text Format support, private snapshot
schemas, filesystem access, threads, RNG, and server domain types.

Release builds must:

- decode the maximum version-one snapshot and produce the same normalized
  render model as native kernel tests;
- encode commands that the Rust decoder maps to the same validated domain
  intention;
- pass the shared transcript suite in native Rust and through the WASM binding
  under Node;
- cross the JS/WASM boundary once per input and once per output instead of once
  per rendered object; and
- record compressed artifact size, cold initialization time, snapshot decode
  and apply time, boundary-copy cost, build steps, dependencies, and debugger
  behavior.

Keep the JS-facing ABI bulk-oriented and keep ownership of generated files in
the web build. Reconsider a full WASM client after measurements identify
CPU-bound client work or a reusable client rules engine.

## Transport and implementation shape

Use the binary Protobuf-over-secure-WebSocket protocol already selected in
[Client Network Protocol](network-protocol.md). Generate browser bindings from
the same schema used by Rust and verify shared byte fixtures. Do not create a
parallel JSON game protocol.

Keep the browser implementation small:

- native WebSocket adapter modules and checked-in WASM bindings;
- Vue components for presentation, per the framework decision below; and
- no general rules package and no card-text interpreter in the browser.

A JavaScript choice may add one Protobuf generator and its required runtime. A
Rust/WASM choice may add the binding tool and runtime needed for a bulk byte and
render-model ABI. Each new direct dependency must be justified against its
transitive dependency count.

## Framework decision

The client started framework-free, which suited a board that is a pure function
of `RenderModel`. A lobby, a deck builder, and a 3D battlefield are not: they
hold real unsubmitted state that no projection owns. `web/` therefore uses
**Vue** with **Vitest** and a DOM shim.

This was decided by porting the two-browser lobby to both Vue and Svelte and
measuring, rather than from reputation. Both handled the case that motivated
the change: an unsubmitted seat and deck surviving an incoming lobby view, the
bug that shipped when the same state was held by hand. The measurements that
separated them:

| | Svelte | Vue |
|---|---:|---:|
| Direct and transitive packages | 127 | 226 |
| Installed size | 74 MB | 95 MB |
| Cold test run | 2.19 s | 3.43 s |
| Warm test run | 2.18 s | 1.70 s |
| Lobby component | 48 lines | 57 lines |

Vue is chosen for the faster warm run, which is the cost paid on every save,
and for tooling that needed no configuration to work. Svelte required a test
plugin before a component would mount at all, and its function-binding syntax
failed silently until a test caught the wrong deck being submitted. Svelte is
the lighter framework and that cost is accepted deliberately.

The 3D wrapper did not decide this. A scene graph is built by a pure function
from a projection and asserted in Node against three.js core, with no renderer
and no GPU. That works identically under either framework, so Threlte and
TresJS differ only in how scenes are composed, not in whether they can be
tested.

### What the framework may own

The authority table above is unchanged. A component MAY hold layout state,
animation state, and draft input for an open choice. A component MUST NOT hold
authoritative state, decide legality, or derive a fact the projection does not
supply. The applied projection stays a value replaced whole on each update, and
is never mutated in place.

Pure selectors, protocol behavior, and component semantics MUST remain testable
under Node. A real-browser suite is reserved for behavior that depends on the
browser's layout, paint, hit-test, accessibility, or transport implementation.
It MUST consume typed `RenderModel` fixtures and server offers rather than
constructing a second presentation model for tests.

### Migration status

The port is complete. `web/` is a Vue single-page application in TypeScript:
components under `web/src/components/`, pure selectors under `web/src/lib/`,
and draft input in `web/src/composables/useDrafts.ts`. Every assertion the
hand-written modules carried moved with them, and `web/src/lib/model.ts`
mirrors the Rust `RenderModel` so projection drift fails the type check rather
than a browser.

Vite builds to `web/dist/`, which the gateway serves. The WASM kernel, card
manifest, and card art stay unbundled under `web/` and are fetched by absolute
path. `scripts/check-web.sh` runs the type check, Vitest, the persistent-Chrome
hit-test suite, and the production build. `scripts/verify.sh` calls it.

Add a small server executable that hosts immutable client assets and content,
authenticates a local development seat, terminates the WebSocket, and forwards
typed messages to one match actor. HTTP and connection code cannot access
authoritative `MagicState` directly; it receives projected messages from the
actor boundary.

## Fixed local game launch

The development server exposes one fixed two-seat lobby per process. A browser
opening the game URL sees three controls:

1. a choice between Player A and Player B;
2. a choice between bundled deck presets; and
3. a join button that submits the seat and preset together.

The client bundle contains these presentation manifests:

| Preset ID | Display name | Main deck |
|---|---|---|
| `red_bolts_v1` | Red Bolts | 20 Mountain, 40 Lightning Bolt |
| `green_bears_v1` | Green Bears | 20 Forest, 40 Grizzly Bears |
| `gruul_bolts_bears_v1` | Bolts and Bears | 12 Mountain, 12 Forest, 18 Lightning Bolt, 18 Grizzly Bears |
| `cardpack_playtest_v1` | Unlimited Playtest | One copy of every verified Unlimited card |

A preset names cards and copies; it is not limited to one land and one spell.
The two-colour preset exercises removal and creatures from the same deck, so a
single seat can both attack and answer an attacker.

The Unlimited playtest source is generated from the `verified` rows in
`compliance/coverage/sets/2ED.conf`. Each verified card definition appears
exactly once. Compiled-but-unverified cards and synthetic test definitions are
excluded. The browser presentation manifest is generated from the built
cardpack artifact, so it also includes linked token definitions. Promoting a
card and running
`scripts/update-unlimited-candidates.sh` refreshes the source, reviewed cardpack
evidence, immutable artifact, and browser manifest together. Verification
rejects stale generated content. If either seat selects this
preset, the match uses the playtest format and both players have unlimited
access to white, blue, black, red, green, and colorless nonsnow mana. Generic is
a cost requirement, not a kind of mana; the normal payment path satisfies it
from any of those kinds. Casting and activation still follow the engine's
normal legality, cost, decision, and payment paths. Payment records identify the
typed playtest format rule as the mana source, and the projected pool tells
clients to display an infinity marker. Snow costs still require mana from a
snow source.

Either seat may choose any preset or submit a client-authored custom deck.
`LocalSeatClaim` carries a preset-or-custom oneof. A custom deck is a repeated
list of card definition IDs, the same IDs used by `card-manifest.json` and game
projections. Repeated IDs represent copies. The negotiated cardpack hash fixes
their meaning without sending names or full card records. This additive public
schema is protocol 1.1; the existing preset selection retains wire tag 2.

The boundary accepts a nonempty custom list of at most 1,000 cards and the
server verifies that every ID exists in the negotiated cardpack. It does not
enforce a minimum deck size, copy count, sideboard, colours, banned or
restricted cards, or other construction rules. For a deliberately short deck,
the opening hand is capped by the smaller library. An ante card enables the
ante setup automatically; the playtest preset remains the only selection that
enables unlimited mana.

The WASM kernel exposes this as the `claim_seat_with_custom_deck` intent with
`cards: number[]`. Preset claims retain the existing `claim_seat` intent. The
server echoes a custom list only in its owner's lobby seat view, so a reconnect
can restore a deck-builder selection without revealing it to the opponent.
Unknown presets, content-hash mismatches, oversized decks, and unsupported
definition IDs are rejected before the seat is claimed.

The lobby service claims a seat atomically and ties it to the connection's
local session and resume token. It rejects a second claim for an occupied seat.
A waiting browser receives a private lobby view that shows seat occupancy and
its own selected preset or custom deck. It does not receive another player's
deck or connection token.

The second successful seat claim starts the game without matchmaking or a
separate ready step. The server expands preset selections, uses custom lists
directly, and shuffles each library through the match RNG. It creates the
two-player `MagicState` with each player at
20 life, and hands both connections to the normal snapshot and decision flow.
Match setup chooses the starting player and opens any required opening-hand
decisions.

Before game creation, a disconnected waiting client retains its claim through
the existing short reconnect window. The server releases the claim when that
window expires. After game creation, the normal match reconnect policy applies.
Restarting the development server clears the fixed lobby.

A player may also leave. The lobby holds one match per process, so leaving ends
the match and releases both seats rather than freeing only the leaver's. The
server drops the match actor, every seat claim, and every connection record,
then closes the open sockets so the other player learns the match ended instead
of holding a board that no longer exists. Each client reconnects into the empty
lobby: a resume token naming the finished match is rejected, and a client whose
resume is rejected discards the token and starts over rather than stalling on an
error it cannot clear.

## Browser-free testing

The normal client test command must not launch a browser. It runs these layers:

| Layer | Runner | Coverage |
|---|---|---|
| Wire conformance | Rust plus native kernel or Node | Shared valid, malformed, bounded, and unknown-field Protobuf vectors |
| Kernel unit tests | Native Rust or Node | Reducer transitions, effects, command construction, and render selectors |
| Protocol transcripts | Native Rust or Node | Handshake, snapshot, delta, acknowledgement, rejection, decision, and reconnect sequences |
| Match contract | Rust actor harness plus retained transcripts | Commands emitted by the kernel and resulting per-viewer server envelopes |
| WASM ABI, if selected | Node | Module loading, byte ownership, errors, and equality with native kernel results |

Retained transcripts must cover duplicate and missing messages, projection-epoch
replacement, stale handles and revisions, content mismatch, local seat claims,
seat conflicts, preset selection, lobby-to-match handoff, disconnect during a
decision, idempotent resend, stop-profile updates, temporary yields, automatic
passes, multiple target groups, dependent target choices, manual mana ability
activation, automatic payment proposals, transaction cancellation, and terminal
results. Two-viewer transcripts assert that one client receives no private fact
from the other player's view.

Render-model tests assert semantic controls, labels, selection state, available
actions, required decisions, focus destination, and disabled reasons. They do
not compare screenshots or serialized DOM trees.

A small browser smoke suite covers the adapter boundary: module loading, binary
WebSocket frames, fixed-lobby seat and preset selection, DOM event wiring,
keyboard focus, accessibility roles, basic layout at supported viewport sizes,
reconnect after a real socket closes, and one complete Red Bolts versus Green
Bears game. These tests may use a headless browser. Keep game rules, protocol
edge cases, and scenario combinations in the browser-free suites.

## Implementation steps

1. **Select the client kernel.** Implement the common kernel interface, compare
   the JavaScript and Rust/WASM spikes, record measurements, and choose one
   protocol and session implementation. Keep DOM and WebSocket adapters in
   JavaScript.
2. **Freeze the thin-client schema.** Extend projected snapshots with turn,
   combat, visible-zone, typed-result, handle, and content fields. Add action
   offers, typed decision schemas, priority context, stop profiles, temporary
   yields, target groups, mana-payment requests, local lobby views, seat claims,
   and preset selections to the domain boundary and Protobuf schema.
3. **Implement projection queries.** Produce every viewer-visible field and
   action offer from the server. Replace raw encoded object IDs with scoped
   handles and add redaction and stale-handle tests.
4. **Build the client kernel and harness.** Implement bounded decoding, the
   reducer, render selectors, command encoding, fake ports, shared vectors, and
   retained transcript tests before adding DOM code.
5. **Implement stop execution.** Store versioned private profiles in the match
   service, evaluate them at every priority grant, run policy passes through
   normal transitions, and preserve provenance through replay and recovery.
6. **Complete decision transactions.** Generalize target decisions for several
   groups and add the mana-ability and payment stages to casting and
   activation. Keep all candidate and payment computation on the server.
7. **Add the browser gateway and shell.** Serve static assets and the content
   manifest, host the fixed local lobby, negotiate a socket, apply snapshots,
   acknowledge cursors, and reconnect without exposing private state.
8. **Build the playable board.** Render players, zones, battlefield, combat,
   stack, life, mana, priority, and terminal result. Drive every control from
   action offers or decision requests. Add the stop grid, pass and yield
   controls, multi-target selection, and mana-payment panel.
9. **Prove the vertical slice.** Run both retained complete-game scenarios
   through the browser-free kernel and match-contract harness. Add a scenario
   with multiple targets and a cast that activates mana abilities during
   payment. Exercise manual priority, phase and response stops, temporary
   yields, reconnect, stale responses, and hidden-information redaction. Run
   one already-created match through two browser sessions as the adapter smoke
   test.
10. **Complete two-browser game launch.** Bundle the Red Bolts and Green Bears
    manifests, implement Player A and Player B seat claims, map preset IDs to
    canonical server decks, and start the match after both claims succeed. Test
    the waiting state, seat conflict, reconnect window, setup handoff, and match
    completion. The final manual check starts one development server, opens the
    same URL in two browsers, selects a distinct seat and a preset in each, and
    plays the resulting game to a terminal result.

## Exit gate

Two browser clients can complete a game from setup to a typed terminal result
without direct state mutation or card-specific browser code. A player can act
at every priority grant when automation is disabled, use stops and temporary
yields without repeated pass clicks, select all targets of supported spells and
abilities, and activate mana abilities while paying a cast or activation cost.

Protocol fixtures prove Rust/browser compatibility. Browser-free contract tests
prove that server validation rejects stale offers, handles, decisions, target
sets, and payment plans; reconnect restores the same view and stop profile;
policy passes remain replayable; and neither client learns the other player's
private facts.

The full automated suite runs in one command and covers the client kernel,
shared wire vectors, retained transcripts, match contracts, and Chrome hit
testing. The browser suite contains adapter, accessibility, layout, and
one-game smoke tests rather than duplicating the protocol scenario matrix.

A developer can start one server and open the same game URL in two browsers.
One browser claims Player A and the other claims Player B. Each chooses Red
Bolts or Green Bears. The second claim starts a game with the selected decks,
and both browsers can play that game through a typed win or loss result.

## Implementation result

Phases 1 through 10 are implemented for the retained card and rules slice. Run
the complete gate with:

```sh
./scripts/test-thin-client.sh
```

The gate runs strict workspace Clippy, every Rust test, the release WASM build,
the Node ABI test, the Vue checks, and Chrome hit tests. Match-contract tests
drive Red Bolts versus Red Bolts and Red Bolts versus Green Bears to terminal
state through two native client kernels. Other retained tests cover grouped
targets, manual and automatic mana payment, stop policies and yields, reconnect
during an open decision, stale input, seat conflicts, hidden-information
redaction, and embedded gateway assets.

Start the live client with `cargo run -p vizier-server`, then open
`http://127.0.0.1:3000/` in two browser tabs or windows. On 2026-08-23, the
manual adapter check claimed Player A with Red Bolts and Player B with Green
Bears, played through targeting and automatic mana payment, and reached the
same life-total result on turn 7. Player A rendered a typed win, Player B
rendered the corresponding loss, reconnect restored the terminal projection,
and neither browser logged a warning or error.

## Deferred work

- Animation and art delivery moved to Board Presentation and Card Art, in the
  hosted service.
- Sound, deck building, deck legality, matchmaking, spectators, and mobile
  layout.
- Optimistic rules execution in the browser. Presentation-only anticipation is
  allowed, but the server result always replaces it.
- Delta compression and client-side action prediction until snapshot behavior
  and measured traffic justify them.
- Rust ownership of DOM rendering and WebSocket transport until a measured
  client workload justifies a full WASM client.
- A general card-text interpreter in the client. Imported card definitions
  supply presentation; compiled server behavior supplies rules.
