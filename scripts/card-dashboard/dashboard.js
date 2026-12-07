'use strict';
import {clockState, progressCards, liveExecutions, pipeline, packetStage, leadTime, throughput, STAGES, LEGACY_HOLD, cardImage, previewPosition, kindCards, packetKind, kindLabel, PACKET_KINDS, unlockSummary, heldSummary, executionLabel, modelName, roleRows} from './status.mjs';
const dashboardRevision = '__DASHBOARD_REVISION__';
// Served by the pipeline's own server, the page reads it directly. On vizier.fyi it reads the snapshot that
// server publishes to Meta, which can be older than the page: say so rather than imply it is live.
const hosted = location.pathname.startsWith('/workshop');
const snapshotUrl = hosted ? '/api/workshop/snapshot' : '/api/snapshot';
const PUBLISHER_SILENT_SECONDS = 180;
// A request that has not finished by then is abandoned; the next poll tries again.
const SNAPSHOT_TIMEOUT_MS = 20000;
// Card art goes through the app's own art cache: its service worker answers every request to Scryfall's file
// host from one shared cache, keyed by that URL. A player who has opened the game is already under it; one who
// came here first gets the same worker, registered exactly as the app registers it.
if(hosted&&'serviceWorker' in navigator) navigator.serviceWorker.register('/art-cache-sw.js',{scope:'/',updateViaCache:'none'}).catch(()=>{});
const $ = id => document.getElementById(id);
if(hosted) $('rail-mode').textContent = 'PUBLISHED SNAPSHOT';
let snapshot, repairSnapshot, integratorSnapshot, jobs = new Map(), charts = new Map(), refreshing = false, receivedAt = 0, sourceError = false;
const colors = ['#80b9ef','#71dfb5','#edc789','#ac9feb','#f29996','#7fcbd0','#a0b67a'];
const duration = seconds => seconds == null ? 'Unknown' : seconds < 60 ? `${Math.round(seconds)}s` : seconds < 3600 ? `${(seconds/60).toFixed(1)}m` : seconds < 86400 ? `${(seconds/3600).toFixed(1)}h` : `${(seconds/86400).toFixed(1)}d`;
const date = value => value ? new Date(value).toLocaleString() : 'Unrecorded';
const text = (tag, value, className) => { const node = document.createElement(tag); node.textContent = value; if(className) node.className = className; return node; };
const clear = id => $(id).replaceChildren();
const health = $('health');
let stagingData = null, stagingError = null, selectedStage = '', setCoverage = null;
// Keyrune names a set's symbol by its lowercased code; these sets have no symbol of their own there.
const SET_SYMBOL = {tsb: 'tsp', sum: '3ed'}, NO_SYMBOL = new Set(['g18']);
const count = value => value.toLocaleString();
const percent = (part, whole) => whole ? `${(100 * part / whole).toFixed(part === whole ? 0 : 1)}%` : '0%';
function setSymbol(code) {
  const key = code.toLowerCase(), node = document.createElement('i');
  node.className = NO_SYMBOL.has(key) ? 'ss' : `ss ss-fw ss-${SET_SYMBOL[key] || key}`;
  node.setAttribute('aria-hidden', 'true');
  return node;
}
function bar(part, whole, className) {
  const node = document.createElement('div'), fill = document.createElement('span');
  node.className = className; fill.style.width = whole ? `${100 * part / whole}%` : '0';
  node.append(fill); return node;
}
function renderCoverage() {
  const value = setCoverage;
  $('coverage-summary').hidden = !value;
  if (!value) return;
  $('coverage-verified').textContent = count(value.verified);
  $('coverage-cards').textContent = count(value.cards);
  $('coverage-fill').style.width = value.cards ? `${100 * value.verified / value.cards}%` : '0';
  $('coverage-fill').parentElement.setAttribute('aria-valuenow', value.cards ? (100 * value.verified / value.cards).toFixed(1) : '0');
  const complete = value.sets.filter(set => set.cards && set.verified === set.cards).length;
  $('coverage-note').textContent = `${percent(value.verified, value.cards)} of distinct cards across ${value.sets.length} imported sets · ${complete} sets complete · main ${value.commit.slice(0, 10)}`;
  $('coverage-set-count').textContent = `· ${value.sets.length} sets`;
  const order = {
    release: (a, b) => (b.released_at || '').localeCompare(a.released_at || '') || a.code.localeCompare(b.code),
    complete: (a, b) => (b.cards ? b.verified / b.cards : 0) - (a.cards ? a.verified / a.cards : 0) || b.verified - a.verified,
    remaining: (a, b) => (b.cards - b.verified) - (a.cards - a.verified),
    name: (a, b) => a.name.localeCompare(b.name)}[$('coverage-order').value];
  clear('coverage-table');
  [...value.sets].sort(order).forEach(set => {
    const row = document.createElement('tr'), name = document.createElement('td'), label = document.createElement('div');
    label.className = `set-name${set.cards && set.verified === set.cards ? ' set-done' : ''}`;
    label.append(setSymbol(set.code), text('span', set.name), text('span', set.code, 'code'));
    name.append(label); row.append(name);
    cell(row, set.released_at || '—');
    cell(row, `${count(set.verified)} / ${count(set.cards)} · ${percent(set.verified, set.cards)}`);
    const progress = document.createElement('td'); progress.append(bar(set.verified, set.cards, 'set-bar')); row.append(progress);
    $('coverage-table').append(row);
  });
}
$('coverage-order').addEventListener('change', renderCoverage);
// A link to the per-set counts (#coverage-sets) opens them.
if (location.hash === '#coverage-sets') $('coverage-sets').open = true;
$('diagnostics').addEventListener('toggle', () => { if ($('diagnostics').open) render(); });
function options(id, values) {
  const selected = $(id).value, label = $(id).options[0].textContent;
  $(id).replaceChildren(new Option(label, ''), ...values.map(value => new Option(value, value)));
  if(values.includes(selected)) $(id).value = selected;
}
function filteredCards(includePhase = true) {
  const query = $('search').value.toLowerCase();
  return progressCards(snapshot.cards, $('scope').value === 'all').filter(card => (!$('set').value || card.sets.includes($('set').value)) &&
    (!includePhase || !$('phase').value || card.phase === $('phase').value) &&
    (!query || `${card.name} ${card.jobs.join(' ')}`.toLowerCase().includes(query)));
}
function chart(id, type, labels, datasets, settings={}) {
  if ($(id).closest('[hidden]') || ($(id).closest('details') && !$('diagnostics').open)) return;
  charts.get(id)?.destroy(); charts.delete(id);
  const canvas = $(id), parent = canvas.parentNode;
  parent.querySelector('.chart-empty')?.remove();
  if(!window.Chart || !labels.length) {
    canvas.hidden = true;
    parent.append(text('div', window.Chart ? 'No recorded samples for this selection' : 'Chart library unavailable. All data remains in the tables.', 'chart-empty'));
    return;
  }
  canvas.hidden = false;
  charts.set(id, new Chart(canvas, {type, data:{labels,datasets}, options:{responsive:true,maintainAspectRatio:false,animation:false,
    plugins:{legend:{display:datasets.length>1,labels:{color:'#9baec0',boxWidth:9,font:{size:10}}}},
    scales:{x:{grid:{color:'#283545'},ticks:{color:'#9baec0',font:{size:10},maxRotation:25}},y:{beginAtZero:true,grid:{color:'#283545'},ticks:{color:'#9baec0',font:{size:10}}}},...settings}}));
}
function cell(row, value) { const node = text('td', value); row.append(node); return node; }
const money = value => value == null ? 'Unknown' : `$${value.toFixed(2)}`;
function renderCosts(cards) {
  const cost = snapshot.cost;
  if(!cost) return;
  const cardCosts = cards.filter(c=>c.cost?.estimated_usd != null), staging = cost.staging;
  const integrated = progressCards(snapshot.cards).filter(card=>card.phase==='Closed').length;
  const items = [
    ['Total estimated cost',money(cost.estimated_usd),'Every recorded attempt, including failed and in-flight work'],
    ['Editing and review',money(staging?.editors_usd),'Packet editors and reviewer-editors'],
    ['Integration',money(staging?.integration_usd),`${staging?.integration_sessions??0} integrator turns`],
    ['Earlier route',staging&&cost.estimated_usd!=null?money(Math.max(0,cost.estimated_usd-staging.editors_usd-staging.integration_usd)):'Unknown','The retired pre-staging lanes · no longer growing'],
    ['Per integrated card',integrated&&cost.estimated_usd!=null?money(cost.estimated_usd/integrated):'Unknown',`${integrated} integrated`],
    ['Usage coverage',`${cost.recorded_attempts} / ${cost.recorded_attempts+cost.unknown_attempts}`,`${cost.unknown_attempts} attempts without usage · ${cost.partial_attempts} partial`],
  ];
  clear('cost-metrics');
  items.forEach(([label,value,hint])=>{const node=text('article','','metric');node.append(text('span',label,'label'),text('strong',value),text('small',hint));$('cost-metrics').append(node);});
  const inherited=cost.inherited?.input_tokens?` ${(cost.inherited.input_tokens/1e6).toFixed(1)} M input tokens that ${cost.inherited.attempts} forked sessions inherited from their parents are not counted again.`:'';
  $('cost-coverage').textContent=`API list-price equivalent for each provider, not a Codex or Claude subscription bill. Attempts without recorded usage are excluded, not counted as zero; a template generator and a foundation packet's review run no model and cost nothing. Cached input and cache writes use their own rates; reasoning is included in output.${inherited}`;
  const models=[...cost.models].sort((a,b)=>b.estimated_usd-a.estimated_usd);
  chart('cost-chart','bar',models.map(m=>modelName(m.model)),[{label:'USD',data:models.map(m=>m.estimated_usd),backgroundColor:colors[2],borderRadius:4}]);
  const expensive=[...cardCosts].sort((a,b)=>b.cost.estimated_usd-a.cost.estimated_usd).slice(0,10);
  chart('card-cost-chart','bar',expensive.map(c=>c.name),[{label:'USD',data:expensive.map(c=>c.cost.estimated_usd),backgroundColor:colors[0],borderRadius:4}],{indexAxis:'y'});
  clear('cost-table');
  // Tokens no rate covers are unpriced, not free.
  models.forEach(model=>{const row=document.createElement('tr');[modelName(model.model),model.input_tokens.toLocaleString(),model.output_tokens.toLocaleString(),model.unpriced?'Unpriced':money(model.estimated_usd),cost.estimated_usd?`${(100*model.estimated_usd/cost.estimated_usd).toFixed(0)}%`:''].forEach(v=>cell(row,v));$('cost-table').append(row);});
  clear('role-table');
  roleRows(cost.roles, cost.estimated_usd).forEach(item=>{const row=document.createElement('tr');[item.role,item.model,item.attempts,item.median,item.usd,item.share].forEach(v=>cell(row,v));$('role-table').append(row);});
}
// Hovering anything that names cards shows their art: the app's default printing, straight from Scryfall.
let printings = new Map(), packetCards = new Map();  // the published copy names a delivered packet's cards only in the ledger
function art(node, ids) { const known = ids.filter(id=>printings.has(id)); if(known.length) node.dataset.art = known.join(' '); return node; }
function showArt(event) {
  const holder = event.target.closest?.('[data-art]'), layer = $('art-preview');
  if(!holder) { layer.hidden = true; return; }
  const ids = holder.dataset.art.split(' '), place = previewPosition(event.clientX, event.clientY, ids.length, {width:innerWidth,height:innerHeight});
  if(layer.dataset.art !== holder.dataset.art) {
    layer.dataset.art = holder.dataset.art;
    layer.replaceChildren(...ids.slice(0, place.shown).map(id=>{const image=document.createElement('img');image.src=cardImage(printings.get(id));image.alt='';image.decoding='async';image.onerror=()=>image.remove();return image;}));
  }
  layer.style.left = `${place.left}px`; layer.style.top = `${place.top}px`; layer.style.width = `${place.width}px`; layer.hidden = false;
}
document.addEventListener('pointermove', showArt);
['scroll','pointerdown','keydown'].forEach(name=>addEventListener(name, ()=>{$('art-preview').hidden = true;}, true));
function badge(value) { return text('span', value, `badge ${value.toLowerCase()}`); }
// A corpus-wide packet's cards come from several sets; an older reader names only the packet's.
const packetSets = packet => [...new Set(packet.card_sets?.length ? packet.card_sets : packet.set_code ? [packet.set_code] : [])].sort();
function selectable(row, id, action) { row.dataset.id=id; row.tabIndex=0; row.addEventListener('click',action); row.addEventListener('keydown',e=>{if(e.key==='Enter') action();}); }
function showJob(id, card) {
  const job = jobs.get(id), packet = stagingData?.packets.find(p=>p.id===id), body = $('detail-content'); body.replaceChildren();
  body.append(text('p',packet?'PACKET':'WORK RECORD','eyebrow'),text('h2',card?.name || packet?.cards.join(', ') || id || 'Unscheduled card'));
  if(!job&&!packet) { body.append(text('p',card?.phase==='Baseline'?'Already verified or historically delivered; not a new completion.':card?.phase===LEGACY_HOLD?'Left unfinished by the retired pre-staging route. It re-enters through staging admission; nothing is working on it now.':'No packet holds this card yet.')); if(card?.jobs.length)body.append(text('pre',JSON.stringify({historical_jobs:card.jobs},null,2))); $('detail').showModal(); return; }
  const stage = packet && STAGES.find(s=>s.key===packetStage(packet));
  body.append(text('p',packet?`${stage?.label||packet.stage||packet.status} · ${id}`:`${job.kind} · ${job.status} · ${id}`,'muted'));
  if(card?.shared_batch) body.append(text('p','This card shares its packet, timing and cost with the other cards in it.','notice'));
  const details = packet ? {cards:packet.cards, kind:packetKind(packet), registers:(packet.families||[]).join(', ')||null, unlocks:unlockSummary(packet), set:packetSets(packet).join(', '), grant:packet.open_grant?'open':'exact', status:packet.status, stage:packet.stage,
      admitted:date(packet.admitted_at), in_this_stage_since:date(packet.status_at), delivered:packet.delivered_at?date(packet.delivered_at):null,
      admission_to_delivery:packet.delivered_at?duration((Date.parse(packet.delivered_at)-Date.parse(packet.admitted_at))/1000):null,
      batch:packet.batch, blocked_reason:packet.parked_reason||null, attempts:packet.attempts, usage_coverage:packet.usage_coverage,
      current_model:packet.model?`${modelName(packet.model)}${packet.reasoning_effort?` / ${packet.reasoning_effort}`:''}`:packet.no_model?'no model':null,
      attempts_by_role:job?.attempts?.map(a=>{const e=a.execution||{};return `${e.profile} · ${e.not_launched?'failed before launch, no model':e.no_model?'no model':modelName(e.model)||'model not recorded'}${e.reasoning_effort&&!e.no_model?` / ${e.reasoning_effort}`:''}${a.started_at?` · ${date(a.started_at)}`:''}`;}),
      cost:packet.usage, cost_by_model:packet.usage_models, card_cost:card?.cost}
    : {created:date(job.created_at), closed:date(job.closed_at), closure:duration(job.closure_seconds), failure:job.failure_reason || null,
      card_cost:card?.cost, job_cost:job.cost, related_jobs:card?.jobs};
  body.append(text('pre',JSON.stringify(details,null,2))); $('detail').showModal();
}
function renderDiscovery(value) {
  clear('discovery-table');
  if(!value){$('discovery-count').textContent='';$('discovery-summary').textContent='Discovery is not configured on this dashboard.';$('discovery-fixes').textContent='';return;}
  const sweeps=value.sweeps||{}, families=value.families||[], fixes=value.fixes||[];
  $('discovery-count').textContent=`${value.family_count??families.length} issue famil${(value.family_count??families.length)===1?'y':'ies'}`;
  $('discovery-summary').textContent=`${sweeps.count||0} sweeps · ${(sweeps.games||0).toLocaleString()} games · ${(sweeps.failures||0).toLocaleString()} failures recorded`+
    (sweeps.last_age_seconds!=null?` · last sweep ${duration(sweeps.last_age_seconds)} ago`:'')+(value.base?` · base ${value.base}`:'')+(value.status&&value.status!=='ok'?` · ${value.status}`:'');
  families.forEach(f=>{const row=document.createElement('tr');
    cell(row,`${f.stage||'?'} · ${f.error_kind||'?'}${f.subject?` · ${f.subject}`:''}`);
    cell(row,f.source_card||'—');
    cell(row,f.occurrences.toLocaleString()+(f.resolved?` (${f.resolved} resolved)`:''));
    cell(row,f.reproduces===true?'reproduces':f.reproduces===false?'not seen':'not swept yet');
    cell(row,f.status||'');
    cell(row,f.fixes?.length?f.fixes.map(x=>`${x.packet} (${x.status}${x.resolution&&x.resolution!=='in flight'?' · '+x.resolution:''})`).join(', '):'none');
    row.classList.toggle('attention',f.reproduces===true&&!(f.fixes||[]).length);$('discovery-table').append(row);});
  if(!families.length){const row=document.createElement('tr');cell(row,'No failure has been recorded yet.').colSpan=6;$('discovery-table').append(row);}
  $('discovery-fixes').textContent=fixes.length?`${fixes.length} fix packet${fixes.length===1?'':'s'} made from sweep findings: ${fixes.map(x=>`${x.packet} · ${x.status}${x.resolution?' · '+x.resolution:''}${x.cards?.length?' · '+x.cards.join(', '):''}`).join('; ')}`:
    'No fix packet has been made from a sweep finding yet: the fix lane that turns families into Luna fix packets is the next stage of design/discovery-fix-lane.md.';
}
function renderExecutions() {
  if(!snapshot)return;
  const live = liveExecutions(snapshot.executions, repairSnapshot, integratorSnapshot);
  clear('active');$('active-count').textContent=`${live.length} running${live.some(j=>j.kind==='supervisor')?' · includes repair supervisor':''}`;
  live.forEach(job=>{
    const node=text('article','','worker execution');
    const clock=(tag,at,label,cls,elapsed=false)=>{const el=text(tag,'',cls);el.dataset.at=at||'';el.dataset.clock=label;if(elapsed)el.dataset.elapsed='true';return el;};
    node.dataset.expires=job.expires||'';node.dataset.heartbeat=job.heartbeat_at||'';
    node.dataset.supervisor=String(job.kind==='supervisor');node.dataset.pollError=String(Boolean(job.poll_error));
    const packet=stagingData?.packets.find(p=>p.id===job.job);
    node.append(art(text('strong',job.subject),packet?.oracle_ids||[]),clock('span',job.started_at,job.kind==='epoch-build'?'total build elapsed':'elapsed','runtime',true),
      text('small',`${executionLabel(job,packet)} · ${job.worker||'unassigned'}`),
      text('p',job.kind==='staging-reviewer'&&job.stage==='editing'?'reviewing':job.stage),text('small',job.job||job.id));
    if(job.blocked)node.classList.add('attention');
    node.append(text('small','','execution-health'));
    if(job.stage_started_at)node.append(clock('small',job.stage_started_at,'in current step',null,true));
    if(job.heartbeat_at)node.append(clock('small',job.heartbeat_at,'Heartbeat'));
    if(job.activity_at)node.append(clock('small',job.activity_at,'Activity last recorded'));
    if(job.job){const button=text('button','Details');button.onclick=()=>showJob(job.job);node.append(button);}
    $('active').append(node);
  });
  if(!live.length)$('active').append(text('p',`No card or supervisor execution is currently recorded. Supervisor: ${repairSnapshot?.status||'unknown'}. Waiting work is listed under Pipeline.`,'notice'));
  updateExecutionClocks();
}
function updateExecutionClocks() {
  if(!snapshot)return;
  // Advance from server time without remounting buttons or redrawing charts.
  const state=clockState(snapshot.read_at,receivedAt,Date.now(),$('live').checked,sourceError);
  const now=state.now;
  $('execution-title').textContent=state.stale?'Recorded at last update':'Running now';
  const age=at=>at?Math.max(0,(now-Date.parse(at))/1000):null;
  $('active').querySelectorAll('[data-clock]').forEach(el=>{const value=duration(age(el.dataset.at));el.textContent=el.dataset.elapsed?`${value} ${el.dataset.clock}`:`${el.dataset.clock} ${value} ago`;});
  $('active').querySelectorAll('.execution').forEach(el=>{
    const expired=el.dataset.expires&&Date.parse(el.dataset.expires)<now;
    // Deterministic workers renew at lease/4 (often 15 minutes), while local
    // editors report more often. Do not call a healthy long lease stalled.
    const leaseSeconds=(Date.parse(el.dataset.expires)-Date.parse(el.dataset.heartbeat))/1000;
    const stale=el.dataset.heartbeat&&(el.dataset.supervisor==='true'?age(el.dataset.heartbeat)>120:Number.isFinite(leaseSeconds)&&age(el.dataset.heartbeat)>Math.max(120,leaseSeconds/2));
    const probeFailed=el.dataset.pollError==='true';
    el.classList.toggle('attention',Boolean(state.stale||expired||stale||probeFailed));
    el.querySelector('.execution-health').textContent=state.stale?`${state.reason} · CURRENT STATUS UNKNOWN`:probeFailed?'SUPERVISOR PROBE FAILED':expired?'EXPIRED LEASE':stale?'HEARTBEAT OVERDUE':'';
  });
}
function render() {
  if(!snapshot) return;
  const cards = filteredCards();
  renderCosts(cards);
  renderExecutions();
  renderPipeline();
  const now = Date.parse(snapshot.read_at), packets = stagingData?.packets || [];
  const all = progressCards(snapshot.cards), integrated = all.filter(card=>card.phase==='Closed').length;
  const flow = pipeline(packets, now).filter(stage=>stage.key!=='delivered'), moving = flow.filter(stage=>stage.key!=='blocked');
  const rate = throughput(snapshot.daily, now), lead = leadTime(packets), spend = snapshot.cost?.estimated_usd;
  const harvested = kindCards(packets, 'harvest'), templated = kindCards(packets, 'template');
  const waiting = flow.filter(stage=>['review-queue','reviewed','queued','blocked'].includes(stage.key)&&stage.oldestSeconds!=null).sort((a,b)=>b.oldestSeconds-a.oldestSeconds)[0];
  const metricValues = [
    ['Integrated cards',integrated,`${rate.today} so far today (UTC) · engine integration, not production deployment`],
    ['Cards per day',rate.perDay.toFixed(1),`Average over the last ${rate.days} days`],
    ['In the pipeline',`${moving.reduce((n,s)=>n+s.cards,0)} cards`,moving.filter(s=>s.packets.length).map(s=>`${s.cards} ${s.label.toLowerCase()}`).join(' · ')||'Nothing admitted'],
    ['Harvested cards',harvested.delivered,harvested.packets?`${harvested.moving} more in ${harvested.packets} harvest packets · already compiled, verified by a case alone`:'No harvest packet yet · cards an earlier capability made compile'],
    ['Template cards',templated.delivered,templated.packets?`${templated.moving} more in ${templated.packets} template packets · cases generated from a proven foundation, no model`:'No template packet yet · cards a proven foundation covers'],
    ['Packet lead time',duration(lead.seconds),lead.samples?`Median admission → delivery, last ${lead.samples} delivered packets`:'No delivered packet yet'],
    ['Oldest wait',waiting?duration(waiting.oldestSeconds):'None',waiting?`${waiting.label} · ${waiting.packets.length} packets there`:'Nothing is waiting'],
    ['Spend per integrated card',integrated&&spend!=null?money(spend/integrated):'Unknown',`${money(spend)} total · includes failed and in-flight work`] ];
  clear('metrics'); metricValues.forEach(([label,value,hint])=>{const node=text('article','','metric');node.append(text('span',label,'label'),text('strong',value),text('small',hint));$('metrics').append(node);});
  const closed = cards.filter(card=>card.phase==='Closed'), timed = closed.filter(card=>card.closure_seconds!=null).map(c=>c.closure_seconds);
  const days=new Map(); all.filter(c=>c.phase==='Closed'&&c.closed_at).forEach(c=>{const day=c.closed_at.slice(0,10);days.set(day,(days.get(day)||0)+1);});
  const timeline=[...days].sort(([a],[b])=>a.localeCompare(b)), delivered=timeline.reduce((n,[,cards])=>n+cards,0);
  // The area starts from the cards implemented before the pipeline, so it ends at today's total: the verified cards
  // at main less those the pipeline integrated, or else the cards the ledger marks as the pre-pipeline baseline.
  const before=setCoverage?Math.max(0,setCoverage.verified-delivered):all.filter(c=>c.phase==='Baseline').length;
  let total=before; const points=timeline.map(([,n])=>total+=n);
  chart('progress-chart','line',[...(before?['Before pipeline']:[]),...timeline.map(([day])=>day)],[{data:[...(before?[before]:[]),...points],borderColor:colors[1],backgroundColor:'#71dfb516',fill:true,stepped:true,pointRadius:3}]);
  chart('daily-chart','bar',(snapshot.daily||[]).map(d=>d.day),[{data:(snapshot.daily||[]).map(d=>d.cards),backgroundColor:colors[1],borderRadius:4}]);
  const bounds=[3600,21600,86400,259200,604800,Infinity], labels=['<1h','1–6h','6–24h','1–3d','3–7d','7d+'];
  chart('closure-chart','bar',timed.length?labels:[],[{data:bounds.map((b,i)=>timed.filter(t=>t<b&&(i===0||t>=bounds[i-1])).length),backgroundColor:colors[1],borderRadius:4}]);
  const order=[...snapshot.phases,LEGACY_HOLD], label=phase=>phase==='Closed'?'Integrated':phase==='Consolidation'?'Integration':phase==='Baseline'?'Verified':phase;
  const sorting={name:(a,b)=>a.name.localeCompare(b.name),phase:(a,b)=>order.indexOf(a.phase)-order.indexOf(b.phase),age:(a,b)=>(a.phase==='Closed')-(b.phase==='Closed')||(a.phase==='Closed'?(b.closed_at||'').localeCompare(a.closed_at||''):(b.age_seconds??-1)-(a.age_seconds??-1)),closure:(a,b)=>(b.closure_seconds??-1)-(a.closure_seconds??-1),cost:(a,b)=>(b.cost?.estimated_usd??-1)-(a.cost?.estimated_usd??-1)};
  cards.sort(sorting[$('sort').value]);$('card-count').textContent=`· ${cards.length}`;clear('card-table');
  cards.forEach(card=>{const job=jobs.get(card.job_id),row=document.createElement('tr');art(cell(row,card.name),[card.id]);cell(row,card.sets.join(', '));const p=cell(row,'');p.append(text('span',label(card.phase),`badge ${card.phase.toLowerCase().replace(' ','-')}`));
    // A card this route never timed has no duration to report; 'Unknown' read as missing data on work that is done.
    const span=card.phase===LEGACY_HOLD?null:card.phase==='Closed'?card.closure_seconds:card.age_seconds;
    cell(row,span==null?'—':`${duration(span)}${card.shared_batch?' · packet':''}`);cell(row,`${money(card.cost?.estimated_usd)}${card.cost?.unknown_attempts||card.cost?.partial_attempts?' + unknown':''}`);
    const reason=card.phase===LEGACY_HOLD?'':job?.failure_reason||job?.waiting_on.join(', ')||'';cell(row,card.phase===LEGACY_HOLD?'Not in the pipeline':`${card.job_id||'Unscheduled'}${reason?` · ${reason}`:''}`);selectable(row,card.id,()=>showJob(card.job_id,card));$('card-table').append(row);});
  if(!cards.length){const row=document.createElement('tr');cell(row,'No card matches these filters.').colSpan=6;$('card-table').append(row);}
}
function renderPipeline() {
  ['pipeline-status','stages','batches','packet-table'].forEach(clear);
  if(stagingError)$('pipeline-status').append(text('p',`Staging status unavailable: ${stagingError}`,'notice'));
  const data=stagingData;
  if(!data){if(!stagingError)$('pipeline-status').append(text('p','No staging status has been read yet.','muted'));return;}
  const now=Date.parse(data.read_at||snapshot?.read_at)||Date.now(), query=$('search').value.toLowerCase();
  const lane=(title,value,detail,attention)=>{const node=text('article','','lane');node.classList.toggle('attention',Boolean(attention));node.append(text('strong',title),text('span',value));if(detail)node.append(text('small',detail));$('pipeline-status').append(node);return node;};
  const campaign=data.driver?.operations?.campaign, dispatch=data.driver?.operations?.dispatch, count=status=>data.packets.filter(p=>p.status===status).length;
  lane('Admission',data.paused?'paused by the owner':campaign?(campaign.ok?campaign.status:'error'):'no driver status',
    campaign?.error||campaign?.reason||(campaign?.cohort?`cohort ${campaign.cohort} admitted`:''),data.paused||campaign&&!campaign.ok);
  // Admission is bounded per integration lane; a lane at its bound is what holds a cohort at staging-capacity.
  const room=data.capacity, full=side=>side&&side.retained>=side.capacity;
  if(room)lane('Staging capacity',`${room.model.retained} / ${room.model.capacity} model lane`,
    `${room['cases-only'].retained} / ${room['cases-only'].capacity} cases-only lane${full(room.model)?' · model lane full':''}${full(room['cases-only'])?' · cases-only lane full':''}`,
    full(room.model)||full(room['cases-only']));
  lane('Packet workers',dispatch?(dispatch.ok?`${count('running')} editing · ${count('reviewing')} reviewing`:'dispatch error'):'no driver status',
    dispatch?.error||`${count('queued')} waiting for an editor · ${count('candidate')} waiting for a reviewer`,dispatch&&!dispatch.ok);
  const integ=data.integrator, integratorLane=(title,tick)=>lane(title,tick?.status||'no status',tick?[tick.batch?`batch ${tick.batch.slice(0,8)}`:'',tick.from?`from ${tick.from}`:'',tick.round?`round ${tick.round}`:'',
    tick.freeze_in_seconds!=null?`freezes in ${duration(tick.freeze_in_seconds)}`:'',tick.error||tick.reason||''].filter(Boolean).join(' · '):'',['blocked','tick-failed','step-failed'].includes(tick?.status));
  // With parallel lanes the cases-only lane reports its own tick beside the model lane's.
  integratorLane(integ?.cases_only_lane?'Integrator · model lane':'Integrator',integ);
  if(integ?.cases_only_lane)integratorLane('Integrator · cases-only lane',integ.cases_only_lane);
  // Families the registry holds get no packet, so their cards appear nowhere else in this view.
  const held=heldSummary(data.held_families);if(held)lane('Held families',held.value,held.detail).title=held.reasons;
  const cost=data.integration_cost, editorUsd=data.packets.reduce((sum,p)=>sum+(p.usage?.estimated_usd||0),0);
  $('pipeline-spend').textContent=`Editing and review ${money(editorUsd)} · integration ${cost?money(cost.estimated_usd):'$0.00'}${cost?.partial?' (partial)':''}`;
  const kind=$('kind').value;
  const matches=p=>(!$('set').value||packetSets(p).includes($('set').value))&&(!kind||(p.kind||'unrecorded')===kind)&&(!query||`${p.id} ${p.cards.join(' ')}`.toLowerCase().includes(query));
  const flow=pipeline(data.packets.filter(matches),now);
  flow.forEach(stage=>{const button=text('button','','phase');button.dataset.phase=stage.phase;button.setAttribute('aria-pressed',String(selectedStage===stage.key));
    button.append(text('span',stage.label),text('strong',`${stage.packets.length} / ${stage.cards}`),text('small',stage.oldestSeconds!=null?`oldest ${duration(stage.oldestSeconds)}`:stage.key==='delivered'?'packets / cards':'—'));
    // Which kinds of work sit in the stage: harvest and template cards were invisible here before (2026-09-23).
    button.append(text('small',Object.entries(stage.kinds).map(([k,n])=>`${n} ${kindLabel(k).split(' ·')[0].toLowerCase()}`).join(' · ')||' '));
    button.classList.toggle('attention',stage.key==='blocked'&&stage.packets.length>0);
    button.onclick=()=>{selectedStage=selectedStage===stage.key?'':stage.key;renderPipeline();};$('stages').append(button);});
  const open=data.batches.filter(b=>!['settled','scope-superseded','target-superseded','dissolved','drop-superseded'].includes(b.status));
  for(const batch of [...open,...data.batches.filter(b=>b.status==='settled').slice(0,3)]){
    const node=text('article','','worker execution');node.classList.toggle('attention',Boolean(batch.blocked));
    const cards=batch.packets.reduce((n,id)=>n+(data.packets.find(p=>p.id===id)?.cards.length||0),0);
    node.append(text('strong',`Batch ${batch.id.slice(0,8)} · ${batch.status}`),text('small',`${batch.packets.length} packets · ${cards} cards${batch.kind?` · ${batch.kind}`:''}${batch.lane==='cases-only'?' · cases-only lane':''} · round ${batch.rounds}${batch.frozen_at?` · frozen ${date(batch.frozen_at)}`:''}`));
    if(batch.last_event)node.append(text('small',`${batch.last_event} · ${date(batch.last_event_at)}${batch.frozen_at&&batch.status==='settled'?` · took ${duration((Date.parse(batch.last_event_at)-Date.parse(batch.frozen_at))/1000)}`:''}`));
    if(batch.blocked)node.append(text('p',`Blocked: ${batch.blocked_reason||'see integrator'}`,'lane-reason'));
    $('batches').append(node);
  }
  if(!$('batches').childElementCount)$('batches').append(text('p','No integration batch yet. The integrator freezes up to six reviewed packets once the oldest has waited, or sooner when nothing is editing.','muted'));
  const shown=flow.filter(stage=>selectedStage?stage.key===selectedStage:stage.key!=='delivered');
  $('packet-title').textContent=selectedStage?`Packets · ${shown[0].label}`:'Packets in flight';
  shown.forEach(stage=>[...stage.packets].sort((a,b)=>stage.key==='delivered'?(b.delivered_at||'').localeCompare(a.delivered_at||''):(a.status_at||'').localeCompare(b.status_at||'')).forEach(packet=>{
    const row=document.createElement('tr'),age=packet.status_at?(now-Date.parse(packet.status_at))/1000:null,models=[...new Set((packet.usage_models||[]).map(m=>modelName(m.model)).filter(Boolean))];
    const cardsCell=cell(row,packet.cards.join(', ')||packet.id);art(cardsCell,packet.oracle_ids||packetCards.get(packet.id)||[]);
    if(unlockSummary(packet))cardsCell.append(text('small',` · ${(packet.families||[]).join(', ')}: ${unlockSummary(packet)}`,'muted'));
    cell(row,packetSets(packet).join(', '));cell(row,'').append(text('span',packetKind(packet),`badge kind-${packet.kind||'unrecorded'}`));cell(row,'').append(text('span',stage.label,`badge ${stage.phase.toLowerCase()}`));
    cell(row,stage.key==='delivered'?`delivered ${date(packet.delivered_at)}`:duration(age));cell(row,packet.attempts||'—');cell(row,packet.usage?.estimated_usd!=null?money(packet.usage.estimated_usd):'—');
    cell(row,models.join(', ')||modelName(packet.model)||(packet.no_model?'no model':'—'));cell(row,packet.batch?packet.batch.slice(0,8):'—');
    if(packet.parked_reason)row.title=packet.parked_reason;
    row.classList.toggle('attention',stage.key==='blocked');selectable(row,packet.id,()=>showJob(packet.id));$('packet-table').append(row);}));
  if(!$('packet-table').childElementCount){const row=document.createElement('tr');cell(row,selectedStage?'No packet is in this stage.':'No packet is in flight.').colSpan=9;$('packet-table').append(row);}
}
async function refresh() {
  if(refreshing)return;refreshing=true;$('refresh').disabled=true;
  try {
    const response=await fetch(snapshotUrl,{cache:'no-store',signal:AbortSignal.timeout(SNAPSHOT_TIMEOUT_MS)});
    if(hosted&&response.status===401){location.assign(`/login?return=${encodeURIComponent(location.pathname)}`);return;}
    if(!response.ok)throw Error(response.status===404&&hosted?'no snapshot has been published yet':`HTTP ${response.status}`);const envelope=await response.json();
    const published=Number(response.headers.get('x-vizier-published-at')), silent=hosted&&Number.isFinite(published)&&published>0?Date.now()/1000-published:0;
    if(silent>PUBLISHER_SILENT_SECONDS)envelope.error=`The pipeline last published ${duration(silent)} ago. Its publisher is offline or asleep; this is the last snapshot it sent.`;
    sourceError=Boolean(envelope.error);
    integratorSnapshot=envelope.integrator;setCoverage=envelope.set_coverage||setCoverage;renderCoverage();renderDiscovery(envelope.discovery);
    stagingError=envelope.staging?.error||null;stagingData=envelope.staging?.data||stagingData;
    clear('repair-status');
    const repair=envelope.repair||{status:'not configured'}, panel=$('repair-status');
    repairSnapshot=repair;
    health.textContent=`Repair supervisor: ${repair.status}`;
    if(integratorSnapshot&&integratorSnapshot.status!=='not configured')health.textContent+=` · Integrator: ${integratorSnapshot.status}`;
    panel.append(text('strong',`${repair.model||'Repair agent'} · ${repair.status}`));
    if(repair.driver) panel.append(text('p',`Optimistic driver · ${repair.driver.status} · ${repair.driver.managed_packets} queued packets managed${repair.driver.reason?' · '+repair.driver.reason:''}`,'notice'));
    if(repair.rate_wait) panel.append(text('p',`Hourly turn limit · ${repair.rate_wait.recent_turns}/${repair.rate_wait.limit} starts · next eligible ${new Date(repair.rate_wait.retry_at*1000).toLocaleTimeString()}`,'notice'));
    if(repair.last_poll)panel.append(text('p',`Last checked ${new Date(repair.last_poll*1000).toLocaleTimeString()}${repair.poll_error?' · probe failed':''}`,'muted'));
    if(repair.turn){const t=repair.turn;panel.append(text('p',`Turn ${t.id} · ${t.status} · ${duration(t.elapsed_seconds)}${t.activity_at?` · last activity ${new Date(t.activity_at*1000).toLocaleTimeString()}`:''}`));if(t.summary)panel.append(text('p',t.summary));}
    (repair.incidents||[]).forEach(i=>panel.append(text('p',`${i.scope} · ${i.status} · attempt ${i.tries}/${i.limit||3} · ${i.reason}${i.status==='verifying'?` · retry eligible ${new Date(i.next_try*1000).toLocaleTimeString()}`:''}`,'notice')));
    if(repair.cleared_incidents)panel.append(text('p',`${repair.cleared_incidents} earlier incident${repair.cleared_incidents===1?' is':'s are'} no longer observed and need no action.`,'muted'));
    Object.entries(repair.capacity_waits||{}).forEach(([scope,wait])=>panel.append(text('p',`${scope} · ${wait.reason} · no repair attempt consumed`,'notice')));
    // A hosted page is versioned by the site's release, not by the publishing server's files.
    $('upgrade').hidden=hosted||!envelope.ui_revision||envelope.ui_revision===dashboardRevision;
    $('error').hidden=!envelope.error;$('error').textContent=envelope.error||'';
    $('connection').textContent=envelope.error?'Stale · source unavailable':`${envelope.source} · read-only`;
    if(envelope.data){if(snapshot?.read_at!==envelope.data.read_at)receivedAt=Date.now();snapshot=envelope.data;jobs=new Map(snapshot.jobs.map(job=>[job.id,job]));printings=new Map(snapshot.cards.filter(c=>cardImage(c.printing_id)).map(c=>[c.id,c.printing_id]));packetCards=new Map();snapshot.cards.forEach(c=>{if(c.job_id)packetCards.set(c.job_id,[...(packetCards.get(c.job_id)||[]),c.id]);});$('updated').textContent=`Updated ${date(snapshot.read_at)}`;
      options('set',[...new Set([...snapshot.cards.flatMap(c=>c.sets),...Object.keys(snapshot.inventory?.sets||{})])].sort());options('phase',snapshot.phases.filter(phase=>$('scope').value==='all'||phase!=='Unscheduled'));
      clear('notes');snapshot.notes.forEach(note=>$('notes').append(text('li',note)));
      const missing=Object.entries(snapshot.coverage).filter(([,available])=>!available).map(([key])=>key.replaceAll('_',' '));$('coverage').textContent=missing.length?`Historical coverage missing: ${missing.join(', ')}. These metrics are not reconstructed.`:'';render();}
  } catch(error){sourceError=true;updateExecutionClocks();$('error').hidden=false;$('error').textContent=`${hosted?'Snapshot':'Local dashboard connection'} failed: ${error.name==='TimeoutError'?`the request timed out after ${SNAPSHOT_TIMEOUT_MS/1000} s`:error.message}. Retaining the last view.`;$('connection').textContent='Offline';}
  finally{refreshing=false;$('refresh').disabled=false;}
}
['set','phase','sort','scope'].forEach(id=>$(id).addEventListener('change',()=>{if(id==='scope')$('phase').value='';render();}));$('search').addEventListener('input',render);$('refresh').onclick=refresh;$('close-detail').onclick=()=>$('detail').close();
setInterval(()=>{if($('live').checked&&!document.hidden)refresh();},15000);refresh();
setInterval(()=>{if(!document.hidden)updateExecutionClocks();},1000);
document.addEventListener('visibilitychange',()=>{if(!document.hidden&&$('live').checked)refresh();});
$('live').addEventListener('change',()=>{updateExecutionClocks();if($('live').checked)refresh();});
$('reload-dashboard').onclick=()=>location.reload();
