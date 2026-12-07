import test from 'node:test';
import assert from 'node:assert/strict';
import {progressCards, pipeline, packetStage, leadTime, throughput, LEGACY_HOLD, liveExecutions} from '../card-dashboard/status.mjs';

test('assigned progress excludes inventory and baseline without losing integrated cards', () => {
  const cards = ['Baseline','Unscheduled','Closed','Blocked','Validation'].map((phase,id)=>({id,phase,route:'staging'}));
  assert.deepEqual(progressCards([...cards,cards[2]]).map(c=>c.phase), ['Closed','Blocked','Validation']);
  assert.equal(progressCards(cards,true).length,5);
});

test('cards the retired route left unfinished are inventory, never live or blocked work', () => {
  const cards = [{id:1,phase:'Blocked'}, {id:2,phase:'Blocked',route:'staging'}, {id:3,phase:'Review'},
    {id:4,phase:'Closed'}, {id:5,phase:'Editing',route:'staging'}];
  assert.deepEqual(progressCards(cards).map(c=>[c.id,c.phase]), [[2,'Blocked'],[4,'Closed'],[5,'Editing']]);
  assert.deepEqual(progressCards(cards,true).filter(c=>c.phase===LEGACY_HOLD).map(c=>c.id), [1,3]);
});

test('one flow counts packets and cards per stage and how long the oldest has waited there', () => {
  const at = seconds => new Date(1e12 - seconds * 1000).toISOString();
  const packets = [{status:'candidate',cards:['a','b'],status_at:at(7200)}, {status:'candidate',cards:['c'],status_at:at(60)},
    {status:'reviewing',cards:['d'],status_at:at(30)}, {status:'review-failed',cards:['e']},
    {status:'released',stage:'delivered',cards:['f','g'],status_at:at(99999)}, {status:'released',stage:'superseded',cards:['h']}];
  const flow = Object.fromEntries(pipeline(packets, 1e12).map(s=>[s.key,s]));
  assert.deepEqual([flow['review-queue'].packets.length, flow['review-queue'].cards, flow['review-queue'].oldestSeconds], [2,3,7200]);
  assert.deepEqual([flow.reviewing.cards, flow.blocked.cards, flow.blocked.oldestSeconds], [1,1,null]);
  assert.deepEqual([flow.delivered.cards, flow.delivered.oldestSeconds], [2,null]);  // a delivery is not a wait
  assert.equal(packetStage(packets[5]), null);
  assert.equal(pipeline(null, 1e12).every(s=>s.packets.length===0), true);
});

test('lead time is the median of the latest deliveries and throughput averages whole days', () => {
  const packet = (admitted, delivered) => ({admitted_at:`2026-09-${admitted}T00:00:00+00:00`, delivered_at:delivered&&`2026-09-${delivered}T00:00:00+00:00`});
  const packets = [packet('01','02'), packet('01','04'), packet('01','08'), packet('01',null)];
  assert.deepEqual(leadTime(packets), {seconds:3*86400, samples:3});
  assert.deepEqual(leadTime(packets, 2), {seconds:5*86400, samples:2});  // only the two latest: 3 and 7 days
  assert.deepEqual(leadTime([]), {seconds:null, samples:0});
  const daily = [{day:'2026-09-10',cards:70}, {day:'2026-09-13',cards:6}, {day:'2026-09-19',cards:8}];
  assert.deepEqual(throughput(daily, Date.parse('2026-09-19T12:00:00Z')), {perDay:2, today:8, days:7});
  assert.deepEqual(throughput(null, Date.parse('2026-09-19T12:00:00Z')), {perDay:0, today:0, days:7});
});

test('live summary includes supervisor with runtime and current incident, not retired history', () => {
  const repair={status:'working',model:'Astra / low',last_poll:200,
    turn:{id:33,status:'running',started:100,activity_at:190,finished:null},
    incidents:[{scope:'lane:B',status:'running',reason:'Review limit'},
      {scope:'old',status:'parked',reason:'Old failure'}]};
  const rows=liveExecutions([{id:'worker'},{id:'stale',lane:{current:false}}],repair);
  assert.deepEqual(rows.map(r=>r.id),['repair-turn-33','worker']);
  assert.equal(rows[0].started_at,'1970-01-01T00:01:40.000Z');
  assert.equal(rows[0].activity_at,'1970-01-01T00:03:10.000Z');
  assert.equal(rows[0].stage,'lane:B: Review limit');
  assert.equal(liveExecutions([],repair).length,1);
  for(const turn of [{...repair.turn,status:'finished'}, {...repair.turn,finished:201}])
    assert.deepEqual(liveExecutions([],{...repair,turn}),[]);
  assert.deepEqual(liveExecutions([],null),[]);
  assert.equal(liveExecutions([],{...repair,poll_error:true})[0].poll_error,true);
});

test('card art uses the app\'s printing URL rule and a preview stays inside the viewport', async () => {
  const {cardImage, previewPosition} = await import('../card-dashboard/status.mjs');
  assert.equal(cardImage('84F2C8F5-8e11-4639-b7de-00e4a2cbabee'),
    'https://cards.scryfall.io/normal/front/8/4/84f2c8f5-8e11-4639-b7de-00e4a2cbabee.jpg');
  for (const bad of [null, '', 'not-a-uuid', '84f2c8f5-8e11-4639-b7de-00e4a2cbabee/../x', 7]) assert.equal(cardImage(bad), null);
  const viewport = {width: 1400, height: 800};
  assert.deepEqual(previewPosition(100, 400, 1, viewport), {left: 118, top: 428, shown: 1, width: 244});   // under the row being read
  assert.deepEqual(previewPosition(1300, 700, 4, viewport), {left: 392, top: 332, shown: 4, width: 1000}); // no room below or right: above, pulled left
  // Five fit across this viewport and two rows fit down it, so nine cards are all shown rather than four.
  const nine = previewPosition(100, 5, 9, viewport);
  assert.equal(nine.shown, 9);
  assert.ok(nine.left + nine.width <= viewport.width - 8 && nine.top >= 8);
  assert.equal(previewPosition(100, 200, 1, {width: 1400, height: 300}).top, 8);
});

test('harvested cards count delivered and moving harvest packets and nothing else', async () => {
  const {kindCards} = await import('../card-dashboard/status.mjs');
  const packets = [{kind:'harvest',status:'released',stage:'delivered',cards:['a','b','c']}, {kind:'harvest',status:'reviewing',cards:['d','e']},
    {kind:'harvest',status:'released',stage:'superseded',cards:['f']}, {kind:'capability',status:'released',stage:'delivered',cards:['g']},
    {kind:'template',status:'released',stage:'delivered',cards:['h']}];
  assert.deepEqual(kindCards(packets, 'harvest'), {delivered:3, moving:2, packets:3});
  assert.deepEqual(kindCards(null, 'harvest'), {delivered:0, moving:0, packets:0});
});

test('each pipeline stage says which kinds of work it holds', async () => {
  const {pipeline, kindLabel} = await import('../card-dashboard/status.mjs');
  const packets = [{kind:'harvest',status:'queued',cards:['a','b'],status_at:'2026-09-23T00:00:00Z'},
    {kind:'foundation',status:'queued',cards:['c'],status_at:'2026-09-23T00:00:00Z'},
    {kind:'harvest',status:'queued',cards:['d'],status_at:'2026-09-23T00:00:00Z'},
    {kind:'template',status:'released',stage:'delivered',cards:['e','f','g']}];
  const flow = Object.fromEntries(pipeline(packets, 1e12).map(s=>[s.key,s]));
  assert.deepEqual(flow.queued.kinds, {harvest:3, foundation:1});
  assert.deepEqual(Object.keys(flow.queued.kinds), ['harvest','foundation']);   // largest first
  assert.deepEqual(flow.delivered.kinds, {template:3});
  assert.deepEqual(flow.editing.kinds, {});
  assert.equal(kindLabel('foundation'), 'Foundation · Sol');
  assert.equal(kindLabel(undefined), 'Unrecorded');
});

test('a foundation packet says what its landing releases', async () => {
  const {unlockSummary} = await import('../card-dashboard/status.mjs');
  assert.equal(unlockSummary({kind:'harvest'}), null);
  assert.equal(unlockSummary({unlocks:{cards:38, template:30, model:8, waiting_on:{lifelink:3, flash:1}}}),
    'unlocks 38 cards · 30 as templates, no model · 8 through editor packets · 4 more also wait on lifelink, flash');
  assert.equal(unlockSummary({unlocks:{cards:1, template:0, model:1, waiting_on:{}}}), 'unlocks 1 card');
  // A family the planner discovered from shared compiler gaps says so.
  assert.equal(unlockSummary({discovered:['equip'], unlocks:{cards:597, template:0, model:597, waiting_on:{}}}),
    'discovered family · unlocks 597 cards');
});

test('template packets are counted and named as their own no-model lane', async () => {
  const {kindCards, packetKind} = await import('../card-dashboard/status.mjs');
  const packets = [{kind:'template',status:'released',stage:'delivered',cards:['a','b']}, {kind:'template',status:'candidate',cards:['c']},
    {kind:'capability',status:'running',cards:['d']}, {kind:'harvest',status:'released',stage:'delivered',cards:['e']}];
  assert.deepEqual(kindCards(packets, 'template'), {delivered:2, moving:1, packets:2});
  assert.equal(packetKind(packets[0]), 'Template · no model');
  assert.equal(packetKind(packets[2]), 'Capability');
  assert.equal(packetKind({}), 'Unrecorded');
});
