export function clockState(readAt, receivedAt, now, live, error) {
  const age = Math.max(0, now - receivedAt);
  const reason = error ? 'Source unavailable' : !live ? 'Live updates paused' : age > 45000 ? 'Snapshot stale' : '';
  return {now: Date.parse(readAt) + (reason ? 0 : age), stale: Boolean(reason), reason};
}

// Cards the retired pre-staging route left unfinished are inventory for staging, not live work:
// nothing is editing, reviewing or blocking them, so they stay out of every flow count.
export const LEGACY_HOLD = 'Legacy hold';
const IDLE_PHASES = ['Baseline', 'Unscheduled', LEGACY_HOLD];

export function pipelineCards(cards) {
  return cards.map(card => card.route === 'staging' || [...IDLE_PHASES, 'Closed'].includes(card.phase)
    ? card : {...card, phase: LEGACY_HOLD});
}

export function progressCards(cards, inventory = false) {
  const unique = [...new Map(pipelineCards(cards).map(card => [card.id, card])).values()];
  return inventory ? unique : unique.filter(card => !IDLE_PHASES.includes(card.phase));
}

// One flow for packets and cards. A stage is where a packet is now; `phase` is what the card ledger calls it.
export const STAGES = [
  {key: 'queued', label: 'Queued', phase: 'Queued', test: p => p.status === 'queued'},
  {key: 'editing', label: 'Editing', phase: 'Editing', test: p => p.status === 'running'},
  {key: 'review-queue', label: 'Waiting for review', phase: 'Review', test: p => p.status === 'candidate'},
  {key: 'reviewing', label: 'Reviewing', phase: 'Review', test: p => p.status === 'reviewing'},
  {key: 'reviewed', label: 'Waiting for a batch', phase: 'Consolidation', test: p => p.status === 'reviewed'},
  {key: 'integrating', label: 'Integrating', phase: 'Consolidation', test: p => p.status === 'consolidating'},
  {key: 'blocked', label: 'Blocked', phase: 'Blocked', test: p => ['parked', 'review-failed'].includes(p.status)},
  {key: 'delivered', label: 'Delivered', phase: 'Closed', test: p => p.status === 'released' && p.stage === 'delivered'},
];

export function packetStage(packet) {
  return STAGES.find(stage => stage.test(packet))?.key ?? null;  // superseded and retired packets have none
}

const seconds = (from, to) => from && Number.isFinite(Date.parse(from)) ? Math.max(0, (to - Date.parse(from)) / 1000) : null;

export function pipeline(packets, now) {
  return STAGES.map(stage => {
    const members = (packets || []).filter(stage.test);
    const ages = stage.key === 'delivered' ? [] : members.map(p => seconds(p.status_at, now)).filter(v => v != null);
    // Cards per packet kind, largest first, so a stage says whether it holds harvest, template,
    // foundation or capability work rather than one undifferentiated count.
    const kinds = {};
    for (const p of members) kinds[p.kind || 'unrecorded'] = (kinds[p.kind || 'unrecorded'] || 0) + p.cards.length;
    return {...stage, packets: members, cards: members.reduce((n, p) => n + p.cards.length, 0),
      kinds: Object.fromEntries(Object.entries(kinds).sort((a, b) => b[1] - a[1])),
      oldestSeconds: ages.length ? Math.max(...ages) : null};
  });
}

const median = values => {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b), middle = (sorted.length - 1) / 2;
  return (sorted[Math.floor(middle)] + sorted[Math.ceil(middle)]) / 2;
};

// Admission to delivery for the most recently delivered packets: what a packet admitted today can expect.
export function leadTime(packets, count = 10) {
  const delivered = (packets || []).filter(p => p.delivered_at && p.admitted_at)
    .sort((a, b) => b.delivered_at.localeCompare(a.delivered_at)).slice(0, count);
  return {seconds: median(delivered.map(p => (Date.parse(p.delivered_at) - Date.parse(p.admitted_at)) / 1000)),
    samples: delivered.length};
}

export function throughput(daily, now, days = 7) {
  const start = new Date(now - (days - 1) * 86400000).toISOString().slice(0, 10), today = new Date(now).toISOString().slice(0, 10);
  const total = (daily || []).filter(d => d.day >= start && d.day <= today).reduce((n, d) => n + d.cards, 0);
  return {perDay: total / days, today: (daily || []).find(d => d.day === today)?.cards ?? 0, days};
}

// Display names for the models the pipeline binds. Keep in step with card_agent_dashboard_repair.MODEL_NAMES.
export const MODEL_NAMES = {
  'gpt-6-sol': 'GPT-6 Sol', 'gpt-6.1-sol': 'GPT-6.1 Sol', 'gpt-6-luna': 'GPT-6 Luna', 'gpt-6-astra': 'GPT-6 Astra',
  'gpt-5.6-sol': 'GPT-5.6 Sol', 'gpt-5.6-terra': 'GPT-5.6 Terra', 'gpt-5.6-luna': 'GPT-5.6 Luna',
  'claude-opus-5-5': 'Claude Opus 5.5', 'claude-opus-5': 'Claude Opus 5', 'claude-fable-5-1': 'Claude Fable 5.1',
  'claude-sonnet-5': 'Claude Sonnet 5', 'claude-haiku-4-5': 'Claude Haiku 4.5',
};

/** A model's display name; a dated Claude id takes its family's name, and an unknown id is shown as it is. */
export function modelName(model) {
  if (!model) return model;
  return MODEL_NAMES[model] ?? MODEL_NAMES[model.replace(/-\d{8}$/, '')] ?? model;
}

/** Who is running and on what. A role that runs no model is not a model left unrecorded. */
export function executionLabel(job, packet) {
  if (job.no_model) return job.role;
  if (!job.model && packet?.no_model) return 'Template generator · no model';
  return `${job.role} · ${modelName(job.model) || 'Model not yet recorded'}${job.effort ? ` / ${job.effort}` : ''}`;
}

export function liveExecutions(executions, repair, integrator) {
  const rows = [...(executions || []), ...(integrator?.executions || [])]
    .filter(job => job.lane?.current !== false);
  const turn = repair?.turn;
  if (turn?.status !== 'running' || turn.finished != null) return rows;
  const iso = seconds => Number.isFinite(seconds) ? new Date(seconds * 1000).toISOString() : null;
  return [{id: `repair-turn-${turn.id}`, kind: 'supervisor', role: 'repair supervisor',
    subject: `Repair supervisor · turn ${turn.id}`, model: repair.model,
    worker: 'local persistent agent', started_at: iso(turn.started),
    activity_at: iso(turn.activity_at), heartbeat_at: iso(repair.last_poll),
    stage: (repair.incidents || []).filter(i => i.status === 'running')
      .map(i => `${i.scope}: ${i.reason}`).join(' · ') || repair.status,
    poll_error: Boolean(repair.poll_error)}, ...rows];
}

// The browser client's rule: a public file URL derived from the printing UUID.
const PRINTING = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/;
export function cardImage(printingId) {
  const id = typeof printingId === 'string' ? printingId.toLowerCase() : '';
  return PRINTING.test(id) ? `https://cards.scryfall.io/normal/front/${id[0]}/${id[1]}/${id}.jpg` : null;
}

// Where a preview of `count` cards fits: under the pointer's row when there is room, else above it,
// never over the text being read and never outside the viewport.
// A packet holds up to eight cards, and a cycle of siblings goes out whole, so a fixed four hid the rest of
// what the row was about. Show as many as the viewport really fits, wrapping into rows.
export function previewPosition(x, y, count, viewport, card = {width: 244, height: 340, gap: 8}) {
  const margin = 8, fit = (span, size) => Math.max(1, Math.floor((span - 2 * margin + card.gap) / (size + card.gap)));
  const columns = Math.min(Math.max(1, count), fit(viewport.width, card.width));
  const rows = Math.min(Math.ceil(Math.max(1, count) / columns), fit(viewport.height - 28, card.height));
  const shown = Math.min(Math.max(1, count), columns * rows);
  const width = Math.min(shown, columns) * card.width + (Math.min(shown, columns) - 1) * card.gap;
  const height = Math.ceil(shown / columns) * card.height + (Math.ceil(shown / columns) - 1) * card.gap;
  const below = y + 28 + height <= viewport.height - margin;
  return {left: Math.max(margin, Math.min(x + 18, viewport.width - width - margin)),
    top: below ? y + 28 : Math.max(margin, y - 28 - height), shown, width};
}

// What each packet kind is called on the page. A harvest packet verifies cards an earlier capability already
// made compile. A template packet's editor generates its cards' cases from a proven foundation and runs no model,
// so it is a lane of its own rather than a capability the page cannot tell apart.
// A foundation packet builds a shared rule (and a keyword's class template) on Sol; the pipeline shows it apart
// from the consumer packets its registration releases.
export const PACKET_KINDS = {capability: 'Capability', harvest: 'Harvest', template: 'Template · no model',
  foundation: 'Foundation · Sol', discovery: 'Discovery fix · Luna'};
export const kindLabel = kind => PACKET_KINDS[kind] || kind || 'Unrecorded';

/** What a foundation packet's landing releases, as one line; null when the packet registers nothing. */
export function unlockSummary(packet) {
  const u = packet?.unlocks;
  if (!u) return null;
  const waiting = Object.entries(u.waiting_on || {});
  const held = Object.entries(u.held || {});
  const parts = [`unlocks ${u.cards} card${u.cards === 1 ? '' : 's'}`];
  // A held family is planned nowhere; say so first. The owner's reason is in the pipeline lane's tooltip.
  if (held.length) parts.unshift(held.map(([family]) => `${family} held`).join(' · '));
  if (u.template) parts.push(`${u.template} as templates, no model`);
  if (u.model && u.template) parts.push(`${u.model} through editor packets`);
  if (waiting.length) parts.push(`${waiting.reduce((n, [, c]) => n + c, 0)} more also wait on ${waiting.slice(0, 2).map(([f]) => f).join(', ')}${waiting.length > 2 ? '…' : ''}`);
  // A family the planner discovered from shared compiler gaps, which this packet registers.
  if (packet.discovered?.length) parts.unshift('discovered family');
  return parts.join(' · ');
}
/** The pipeline lane for families the registry holds: each family and its card count; the reasons are the tooltip. */
export function heldSummary(held) {
  if (!held?.length) return null;
  const cards = held.reduce((n, family) => n + family.cards, 0);
  return {value: `${cards} card${cards === 1 ? '' : 's'} not planned`,
    detail: held.map(family => `${family.family} (${family.cards})`).join(' · '),
    reasons: held.map(family => `${family.family}: ${family.reason}`).join('\n')};
}
export const packetKind = packet => PACKET_KINDS[packet?.kind] || packet?.kind || 'Unrecorded';

/** Cards in packets of one kind: those delivered, and those still moving through the pipeline. */
export function kindCards(packets, kind) {
  const mine = (packets || []).filter(packet => packet.kind === kind);
  const cards = list => list.reduce((count, packet) => count + (packet.cards || []).length, 0);
  const delivered = mine.filter(packet => packet.status === 'released' && packet.stage === 'delivered');
  const moving = mine.filter(packet => packet.status !== 'released');
  return {delivered: cards(delivered), moving: cards(moving), packets: mine.length};
}

const span = seconds => seconds == null ? '—' : seconds < 60 ? `${Math.round(seconds)}s`
  : seconds < 3600 ? `${(seconds / 60).toFixed(1)}m` : `${(seconds / 3600).toFixed(1)}h`;

/** Cost by role, as table cells: the staging roles first, then the retired route's. */
export function roleRows(roles, total) {
  return [...(roles || [])]
    .sort((a, b) => (a.route === 'earlier') - (b.route === 'earlier') || (b.estimated_usd || 0) - (a.estimated_usd || 0))
    .map(row => {
      const free = row.model === 'No model' || String(row.model).startsWith('No model');
      const usd = `$${(row.estimated_usd || 0).toFixed(2)}`;
      return {
        role: row.route === 'earlier' ? `${row.role} · earlier route` : row.role,
        model: free ? row.model : `${modelName(row.model)}${row.effort ? ` / ${row.effort}` : ''}`,
        attempts: row.attempts == null ? '—' : `${row.attempts}${row.failed ? ` (${row.failed} failed)` : ''}`,
        median: span(row.p50),
        usd: row.model === 'No model (failed before launch)' ? `${usd} · never launched`
          : free ? `${usd} · runs no model` : row.unrecorded_attempts ? `${usd} + ${row.unrecorded_attempts} without usage` : usd,
        share: total ? `${(100 * (row.estimated_usd || 0) / total).toFixed(0)}%` : '',
      };
    });
}
