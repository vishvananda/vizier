# Comprehensive Rules: engine consequences

Based on the Comprehensive Rules effective **2026-08-07**. Numbered references
below are requirements for the implementation; prose after them is an
engineering interpretation. The engine should expose rule references in errors,
traces, and tests so a behavior can be audited after a rules update.

## 1. Rules are evaluated, not applied once

CR 101.1–101.3 establishes the priority of card text, prohibitions, and
impossible instructions. A legality check therefore cannot be a fixed list of
base rules: continuous effects can add permissions and restrictions, and a
restriction wins over a permission. Represent a decision as a query over base
rules plus current effects, with a structured explanation of each contributor.

CR 108.1 requires Oracle wording. Printed text is display/history only. The
rules release and cardpack hash are inseparable inputs to a match.

## 2. Cards, objects, identity, and characteristics

CR 109 distinguishes cards, copies, tokens, spells, permanents, abilities, and
emblems. CR 109.4 also makes controller meaningful mainly on the stack and
battlefield, with explicit exceptions. Do not put a nullable `controller` on a
universal card record and infer semantics from it; query the object's kind and
zone.

CR 400.7 says a zone change normally creates a new object, followed by a long
list of precise exceptions. Runtime identity must therefore be generational:
moving a physical card allocates a new `ObjectId`, while provenance links the
new object to the card and old event for last-known-information and rule-400.7
exceptions. Holding a bare pointer/index across a zone move is a correctness bug.

Base/copiable/current characteristics must be separate:

- printed or token-definition values;
- copy/merge and face-down values from layer 1;
- the continuously derived current characteristics after all layers;
- status (tapped, flipped, face up/down, phased in/out), counters, attachments,
  choices, and damage, which generally are not copied (CR 707.2).

## 3. Zones and information boundaries

CR 400.2 classifies library and hand as hidden even if currently revealed;
graveyard, battlefield, stack, exile, ante, and command are public except for
explicit face-down objects. CR 401–406 add per-zone ordering and visibility
rules. CR 406.3 even remembers which players may continue to inspect particular
face-down exiled cards.

Visibility is therefore object- and viewer-specific capability state, not a
single `is_public` boolean. A player view must reveal counts, public IDs, and
only the faces that viewer is entitled to know. Logs, crash reports, metrics,
spectators, reconnect snapshots, and rejected-command errors must use the same
projection layer; none may serialize authoritative state directly.

Ordered zones need explicit sequence semantics. Library randomization is an
engine event using the match RNG. “Bottom in a random order,” known top cards,
face-down exile piles, and simultaneous bottoming require stable groups without
leaking their internal order.

## 4. Priority and the turn machine

CR 500–514 defines phases, steps, turn-based actions, extra steps/turns, and the
unusual cleanup path. CR 117.3–117.4 gives priority to one player at a time; all
players passing in succession resolves the top stack object or advances the
step. A spell cast after retaining priority resets the pass sequence.

Model the game as a deterministic state machine with explicit
`Turn/Phase/Step/PriorityWindow` state. Never drive it from wall-clock callbacks.
A timeout submits a policy command (pass, choose default, or concede); the
kernel processes that command exactly like any other.

CR 514 can create another cleanup step if state-based actions occur or abilities
trigger, and players may then get priority. “Cleanup means no priority” is only
the common case.

## 5. Atomic actions, casting, and rollback

CR 601.2 and 602.2 define ordered casting/activation transactions: propose the
object, choose modes/alternatives/targets/divisions, check legality, determine
and lock total cost, activate mana abilities, pay completely, then declare the
spell/ability cast or activated. Choices made early can alter later costs and
legal targets. Triggers wait until the process completes.

Use a transaction plus undo journal. Query legal choices without mutating live
state; when a player commits a command, validate every step against the same
state revision, record reversible mutations, and publish only after completion.
CR 733.1 permits rollback of illegal actions but restricts reversal after some
library moves, shuffles, and reveals. The engine should prevent illegal
proposals before hidden/random information is exposed and surface a judge/admin
path for cases the rules do not safely rewind.

Costs are typed values, not an integer. Alternative and additional costs,
increases, reductions, hybrid/Phyrexian choices, X, convoke-like payments,
nonmana costs, restricted mana, and Trinisphere's final adjustment must remain
distinguishable. Record the payment provenance because later effects ask what
mana was spent or whether a cost was paid.

## 6. Stack, targets, and resolution

CR 405 defines a single ordered stack shared by spells and non-card abilities.
Mana abilities normally do not use it. CR 608.2 checks every target on
resolution: only when all targets for every occurrence of “target” are illegal
does the entire object fail to resolve. Otherwise legal targets are affected,
illegal ones are skipped where relevant, and nontargeted instructions still
happen.

Resolution follows the written instruction as a whole, can request choices and
mana abilities, and can cast spells while another object is resolving (CR
608.2g). The resolver must therefore be resumable: emit a typed `Decision`,
persist a continuation, accept only a legal answer from the designated player,
then resume. It must not block a worker thread or smuggle priority into a
mid-resolution decision.

## 7. Events, triggers, and last known information

Treat each rule action as a typed event with source, affected objects, cause,
controller, values, and before/after facts. CR 603 requires triggered abilities
to observe events but wait until the next priority point. Multiple triggers use
APNAP ordering (603.3b), intervening-if clauses check both when triggering and
on resolution (603.4), and delayed triggers retain specific source/controller
semantics (603.7).

Last known information is a snapshot of the relevant object's characteristics
immediately before it left the expected zone, not a stale live handle. Leaves-
the-battlefield triggers often look backward, while “put into a graveyard from
anywhere” triggers may look from the destination. The trigger compiler must
declare which observation point it needs.

## 8. State-based actions are a fixpoint

CR 704.3 performs all applicable state-based actions simultaneously as one
event, repeats checks until stable, queues waiting triggers, checks again, and
only then gives priority. CR 704.4 means they do not interrupt resolution. The
list includes loss conditions, token/copy cleanup, zero toughness, lethal and
deathtouch destruction, zero loyalty/defense, legend/world/Role rules, illegal
attachments, counter cancellation, Sagas, dungeons, battles, speed, and
variant-specific actions.

Implement one central fixpoint function. Individual card handlers must never
call a convenient subset such as “kill zero-toughness creatures.” Instrument
iterations and impose a diagnostic watchdog that reports a reproducible trace;
do not resolve a nonconverging engine bug by inventing a game outcome.

## 9. Continuous effects, layers, dependency, and timestamps

CR 613 derives current characteristics continuously:

1. copy/merge, then face-down modifications;
2. control;
3. text;
4. type;
5. color;
6. abilities;
7. power/toughness: characteristic-defining, set/base, modify/counters, switch.

Within a layer, characteristic-defining abilities, timestamps, and dependency
can change order. Dependency must be reevaluated after each applied effect (CR
613.8c). Parts of one effect may apply in multiple layers and continue to the
same object set even if an earlier part removes the generating ability (CR
613.6). Attach, face-change, transform, counter, and simultaneous-entry events
have special timestamp rules.

Store continuous effects as declarative selectors and transformations with
source, duration, timestamp, layers, and dependency read/write sets. A derived
characteristic evaluator builds the applicable effect order per query. Cache
only with an explicit dependency epoch; mutation invalidates affected queries.
The unoptimized evaluator remains available as a correctness oracle.

## 10. Replacement and prevention effects

CR 614–616 modifies an event before it happens. A replacement applies at most
once to the same event, and the modified event can make other replacements
newly applicable. When multiple effects compete, the affected player or
object's controller/owner chooses, but self-replacements, control-changing
entry effects, copy-entry effects, and back-face entry effects have priority
classes (616.1a–e). Prevention is related but preserves its own shield and
unpreventable-damage rules.

Use an `EventProposal` distinct from a committed event. Recompute eligible
effects after each choice, mark the exact effect instance as consumed for that
proposal, and allow nested events only where CR 616.1g permits. “Instead” must
not be implemented as an ordinary trigger on the stack.

## 11. Damage and combat

CR 506–511 defines attackers, blockers, attacking players/planeswalkers/battles,
first/double strike steps, and simultaneous damage. Current CR 510.1 allows the
controller to divide damage among multiple blockers/blocked attackers subject
to the complete assignment's legality; old damage-assignment-order assumptions
must not be retained.

CR 120.4 processes damage in four stages: excess-damage modification,
replacement/prevention and damage triggers, results (life, poison, loyalty,
defense, marked damage, wither/infect, lifelink), then occurrence. Damage,
life loss, counters, and destruction are not interchangeable events. Trample
plus deathtouch uses lethal assignment rules; indestructible changes
destruction, not lethal assignment.

## 12. Copies, faces, components, and unusual layouts

CR 707–722 cannot be represented by a single `front/back` flag:

- copy values exclude most continuous modifications but include earlier copy
  effects and specified exceptions;
- face-down values are themselves copiable (708);
- split, flip, transforming/modal double-faced, meld, Saga, Adventure, Class,
  Attraction, Prototype, Case, Omen, Station, and Preparation objects each have
  zone-dependent characteristic rules;
- a melded permanent is one object represented by two cards (712.4);
- Adventure exile permission and Omen's shuffle replacement follow the spell
  created from one face;
- Preparation creates a copy in exile tied to a designation and source
  permanent;
- merged permanents have ordered components and top-component characteristics,
  yet component cards separate when leaving the battlefield (730).

Use a `Representation` sum type and explicit component list. Track which face or
alternative characteristics a spell used, and distinguish designations from
statuses, counters, and abilities.

## 13. Loops, endings, restarts, and subgames

CR 104.4b makes a mandatory unbreakable loop a draw, while CR 732 handles
optional loops through declared finite shortcuts. Detect cycles using a
canonical rules-state fingerprint plus pending continuation and priority state;
then ask for the permitted choice/iteration count. Network repetition is not
proof of a rules loop.

CR 724's “end the turn” exiles the entire stack, performs state-based actions
without priority, skips to cleanup, and has special trigger handling. It is not
ordinary phase advancement. CR 727 restarts the game while carrying a defined
set of cards, and CR 729 creates a nested game with separate zones.
Represent both as match-level transitions, not card-script hacks.

Win/loss prohibitions are checked whenever a win/loss or state-based action is
proposed. Concession remains unconditional under CR 101.1/104.3a, including
while another player controls the conceding player's turn.

## 14. Multiplayer and Commander

Turn order and APNAP order are rings over participating players/teams, not
two-player branches. CR 800.4 defines an ordered, immediate sequence when a
player leaves: owned objects leave, control effects end, certain stack objects
cease, remaining controlled objects are exiled, and the turn may continue with
no active player. Every effect/decision must tolerate participants leaving.

CR 723 allows one player to control another's game decisions and see the
controlled player's in-game information, while leaving objects under their
normal controllers and reserving concession to the player. This temporarily
changes authorization and view projection, not account identity.

Commander requires persistent card designation independent of current object
identity; per-commander/per-defending-player combat-damage totals; a command-zone
cast counter for tax (903.8); owner choices on zone movement (903.9); and the
Commander-specific state-based actions in 704.6. Commander rules are a ruleset
module, while the live banned list is format policy.

## 15. Extensibility boundary

Do not make other CCGs pretend to use Magic's stack, layers, zones, or priority.
The reusable kernel supplies deterministic IDs, transactions, decisions,
events, RNG, visibility projections, replay, and actor isolation. A `GameRules`
implementation supplies its own state schema, legal-command generator,
transition reducer, terminal conditions, view projection, deck validation, and
content compiler. Magic-specific CR concepts live in the Magic crate.
