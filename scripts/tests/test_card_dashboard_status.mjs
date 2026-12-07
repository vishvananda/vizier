import {test} from 'node:test';
import assert from 'node:assert/strict';
import {clockState, liveExecutions, previewPosition, executionLabel, unlockSummary, heldSummary} from '../card-dashboard/status.mjs';

test('fresh clocks advance; disconnected or paused clocks cannot imply liveness', () => {
  const timestamp = '2026-09-08T12:00:00Z', sample = Date.parse(timestamp);
  assert.deepEqual(clockState(timestamp, 1000, 2000, true, false), {now: sample+1000, stale: false, reason: ''});
  for (const [now,live,error,reason] of [[47000,true,false,'Snapshot stale'],[2000,false,false,'Live updates paused'],[2000,true,true,'Source unavailable']]) {
    assert.deepEqual(clockState(timestamp,1000,now,live,error), {now:sample,stale:true,reason});
  }
});

test('local integrator activity appears alongside current workers and the supervisor', () => {
  const worker = {id:'worker', lane:{current:true}};
  const integrator = {id:'integrator-batch-1', kind:'staging-integrator', model:'gpt-6-astra', effort:'xhigh'};
  const repair = {turn:{id:7, status:'running', started:100}, model:'opus'};
  const rows = liveExecutions([worker, {id:'stale', lane:{current:false}}], repair,
    {status:'running', executions:[integrator]});
  assert.deepEqual(rows.slice(1), [worker, integrator]);
  assert.equal(rows[0].kind, 'supervisor');
  assert.deepEqual(liveExecutions([worker], null, {status:'idle', executions:[]}), [worker]);
});

test('the art preview shows every card a packet holds, wrapping to fit the viewport', () => {
  const desktop = {width: 2560, height: 1440};
  // Eight cards fit across a wide screen: none is hidden.
  assert.equal(previewPosition(10, 10, 8, desktop).shown, 8);
  // A narrow window wraps instead of dropping the rest.
  const laptop = previewPosition(10, 10, 8, {width: 1280, height: 1600});
  assert.equal(laptop.shown, 8);
  assert.ok(laptop.width <= 1280 - 16);
  // It never claims to show more than it was asked for, and always shows at least one.
  assert.equal(previewPosition(10, 10, 1, desktop).shown, 1);
  assert.equal(previewPosition(10, 10, 0, desktop).shown, 1);
  // A viewport too short for two rows still shows a full row and stays on screen.
  const short = previewPosition(10, 10, 8, {width: 1280, height: 420});
  assert.equal(short.shown, 5);
  assert.ok(short.top >= 8);
});

test('a template editor reads as running no model, not as an unrecorded one', () => {
  const editor = {role:'Luna staging editor', model:null, job:'leg-class-1'};
  assert.equal(executionLabel(editor, {id:'leg-class-1', no_model:true}), 'Template generator · no model');
  assert.equal(executionLabel(editor, {id:'leg-class-1'}), 'Luna staging editor · Model not yet recorded');
  assert.equal(executionLabel({role:'Packet reviewer-editor', model:'gpt-5.6-sol', effort:'high'}, {no_model:true}),
    'Packet reviewer-editor · GPT-5.6 Sol / high');
});

test('GPT-6 and Opus 5.5 read by name, and an unknown id is shown as it is', async () => {
  const {modelName} = await import('../card-dashboard/status.mjs');
  assert.equal(modelName('gpt-6-sol'), 'GPT-6 Sol');
  assert.equal(modelName('gpt-6-luna'), 'GPT-6 Luna');
  assert.equal(modelName('gpt-6-astra'), 'GPT-6 Astra');
  assert.equal(modelName('gpt-5.6-sol'), 'GPT-5.6 Sol');
  assert.equal(modelName('claude-opus-5-5'), 'Claude Opus 5.5');
  assert.equal(modelName('claude-haiku-4-5-20251001'), 'Claude Haiku 4.5');
  assert.equal(modelName('~deepseek/deepseek-flash-latest'), '~deepseek/deepseek-flash-latest');
  assert.equal(executionLabel({role: 'Sol foundation editor', model: 'gpt-6-sol', effort: 'high'}, {}),
    'Sol foundation editor · GPT-6 Sol / high');
});

test('a foundation packet reviewed without a model says so rather than naming a missing model', () => {
  const review = {role: 'Reviewed without a model (foundation editor)', model: null, effort: null, no_model: true};
  assert.equal(executionLabel(review, {no_model: true}), 'Reviewed without a model (foundation editor)');
  assert.equal(executionLabel(review, {}), 'Reviewed without a model (foundation editor)');
});

test('cost by role lists staging roles with model and effort before the retired route', async () => {
  const {roleRows} = await import('../card-dashboard/status.mjs');
  const rows = roleRows([
    {role: 'luna-edit', model: 'gpt-5.6-luna', route: 'earlier', attempts: 9, estimated_usd: 50},
    {role: 'Sol foundation editor', model: 'gpt-6-sol', effort: 'high', route: 'staging', attempts: 2, failed: 1,
     p50: 1800, estimated_usd: 4},
    {role: 'Reviewed without a model (foundation editor)', model: 'No model', route: 'staging', attempts: 2,
     estimated_usd: 0},
    {role: 'Packet reviewer', model: 'Unrecorded model', route: 'staging', attempts: 1, unrecorded_attempts: 1,
     estimated_usd: 0},
    {role: 'Integrator', model: 'gpt-6-sol', route: 'staging', attempts: null, estimated_usd: 11}], 100);
  assert.deepEqual(rows.map(row => row.role), ['Integrator', 'Sol foundation editor',
    'Reviewed without a model (foundation editor)', 'Packet reviewer', 'luna-edit · earlier route']);
  assert.deepEqual(rows[1], {role: 'Sol foundation editor', model: 'GPT-6 Sol / high', attempts: '2 (1 failed)',
    median: '30.0m', usd: '$4.00', share: '4%'});
  assert.equal(rows[2].usd, '$0.00 · runs no model');
  assert.equal(rows[3].usd, '$0.00 + 1 without usage');
  assert.equal(rows[0].attempts, '—');
});

test('a held family shows its name and card count; its reason is only the lane tooltip', () => {
  const reason = 'planeswalkers are not implemented';
  const packet = {unlocks: {cards: 1, template: 0, model: 1, waiting_on: {}, held: {'trample-over-planeswalkers': reason}}};
  assert.equal(unlockSummary(packet), 'trample-over-planeswalkers held · unlocks 1 card');
  assert.equal(unlockSummary({unlocks: {cards: 2, template: 0, model: 2, waiting_on: {}}}), 'unlocks 2 cards');
  assert.equal(heldSummary([]), null);
  assert.deepEqual(heldSummary([{family: 'trample-over-planeswalkers', reason, cards: 1, sample: ['Thrasta']}]),
    {value: '1 card not planned', detail: 'trample-over-planeswalkers (1)', reasons: `trample-over-planeswalkers: ${reason}`});
});
