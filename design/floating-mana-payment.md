# Floating mana is spent only as chosen, and a payment is made whole

Status: implemented

A player pays a cost with mana from their pool, and which mana is theirs to
choose (601.2g-h). The engine used to spend floating mana by itself, in the
order it entered the pool: every commit ran the whole pool through the
allocation ahead of anything its sources made, and a cost the pool alone
could pay committed with no prompt at all. So a generic cost could take the
red a later spell needed while colorless floated, and nobody could split
one unit -- Basalt Monolith's {C}{C}{C} -- between two spells by intent.

The payment prompt then answered one part at a time: a source, a floating
mana, a sacrifice, each a request, then a commit. Nothing in the rules asks
for that. A player activates their mana abilities and pays the total cost
(601.2g-h), and the engine spent nothing until the commit anyway. So a
payment is now made whole.

## The rule

- A payment names everything it spends, and is validated and committed at
  once: `ManaPaymentChoice::Pay(PaymentSelection)` carries the sources to
  activate, in order (what one makes can pay the costs of those after it),
  the special sources, the floating mana -- one index into the payer's pool
  for each mana, repeated to take more than one from a unit -- and the
  objects sacrificed for additional costs. A refused payment changes
  nothing and leaves the prompt as it was.
- `ManaPaymentChoice::AutoPay { sacrifices }` lets the engine plan the
  mana: floating mana before tapping anything, the least flexible first --
  restricted mana, then colorless before a color, then mana without snow --
  by what the mana is and never where it sits; then the sources that pay the
  rest. The payer names only the sacrifices, when the cost has any.
- Floating mana is spent only as named. The named mana, then what the named
  sources make, pays the sources' own costs and then the cost; the rest of
  the pool stays. Mana the cost has no use for cannot be named: every named
  mana must pay part of the cost, or of one alternative of it ("pay {B} or
  {3}"), with the sources' costs.
- A cost that takes no mana commits without asking; any other cost opens the
  prompt, even when floating mana could pay it.
- Every mana cost is asked for. A mana ability with a mana cost -- a
  Signet's {1} -- opens the payment prompt when it is activated (605.3b,
  602.2b), and adds its mana when the payment commits. An attack or block
  declaration that costs mana -- Brainwash's {3}, Hipparion's {1} -- opens
  it as the declaration is made (508.1h-j, 509.1d-f): the player may tap
  sources for it, which before this they could not, since mana empties
  between steps. An attacker without vigilance is tapped as it is declared
  and cannot pay; cancelling takes the declaration back.

## The protocol

The prompt (`ManaPaymentRequest`, the view's `VisibleManaPaymentDecision`)
offers sources, special sources, sacrifices and floating mana -- one offer a
floating mana -- in one namespace of offer ids. Its remaining cost is the
whole cost: the prompt no longer tracks a selection. A client answers with
`PAYMENT_CHOICE_KIND_PAY` and `payment_offer_ids` naming everything the
payment spends, sources in activation order; with `AUTO_PAY`, and the
sacrifices' offers when the cost has any; or with `CANCEL`. The kinds that
answered one part (`ACTIVATE_SOURCE`, `COMMIT`, `SACRIFICE`,
`SPEND_FLOATING`) are refused, and remain in the enum only so records
written before read back: each reads as its part paid whole.
`VisibleManaPaymentDecision::selection` maps offers to a payment, for the
server and the browser host alike. A mana ability's payment carries the
ability and the kind of mana it adds (`paid_mana_ability`); a declaration's
payment has its own subject (`combat_declaration`) and reads the
declaration from the command that opened it.

## Search

The search still walks a payment one part at a time -- floating mana
before any source, one unit a class (kind, snow, restriction) in
nondecreasing pool order, then one source a certified class once no
floating mana can pay what remains -- but it stages
the parts on its own copies of the position (`MagicEngine::stage_payment`,
never a command) and answers each complete payment with one
`SimulationActionKind::Pay` from the prompt, through production. A handle
names an object in one position only, so the walk carries each staged part
by object and names it again by the prompt's handles. A decision is one
step shorter for every part it pays, and a payment the rules ask for
outside an announcement -- an upkeep's "you may pay" -- is one decision
rather than one a part: the bot fast path. An attack or block that costs
mana is announced rather than answered in one step, so a bot never stops
between declaring and paying. The recipient payment planner (a client's
auto-tapper) spends floating mana as auto-pay would, walks the sources, and
proposes one payment; the live-dispatching prototype policy answers a
payment with whole payments.

The search spends floating mana before a source as auto-pay does, though a
payer may do otherwise. Offering a source for every mana floating mana
could pay multiplied a mana loop's payments at every step -- Basalt
Monolith's untap had four where it had one -- and took tutorial-23 from four
seconds to four minutes; the rule solves it in five again, and the sweep
24 of 24. A line that keeps floating mana for a later cost only it can pay
is not read, as it was not before the payer chose.

## The compliance runner

Most cases float mana and cast without naming which pays. The runner acts
as a client's auto-tapper: a prompt a cast, activation, special action or
combat declaration opens is paid automatically when floating mana alone
pays it in full, unless the next action pays by hand; any other prompt is
paid automatically unless the next action is a payment by its authority. A
case names a payment one line at a time -- `payment activate`, `payment
spend <kind> [from $source]`, `payment activate_special` -- and the runner
sends the lot as one payment at `payment commit`.

## What the frontend does

A full-control client chooses locally and sends one request:

- Keep the player's picks: sources (in the order picked), floating mana
  (one offer a mana), sacrifices. Picking does not talk to the server.
- Send `PAY` with every picked offer id in `payment_offer_ids` when the
  player confirms. A refused payment leaves the prompt open; show the
  refusal and let the player change the picks.
- The prompt's remaining cost is the whole cost; a running total, if shown,
  is the client's own sum of what the picked offers make.
- Show floating mana offers (`ManaPaymentRequest.floating`), which a
  payment needs to spend floating mana.
- "Pay automatically" is `AUTO_PAY`; a cost with sacrifices needs their
  offers in the same request, since the engine does not choose sacrifices.

## What is left

Drain Power still pays its target's source costs in pool order inside its
own prompt, which moves the whole pool anyway.
