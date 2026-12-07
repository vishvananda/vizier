"""Stop future legacy generations while current owned work finishes normally."""

from contextlib import closing
import json
from pathlib import Path

import card_agent_store as store

EVENT = 'lane-stop-after-generation'


def boundary(db,lane_id,authority):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
                     "AND event_type=? AND json_extract(payload_json,'$.authority')=? ORDER BY id DESC LIMIT 1",
                     (lane_id,EVENT,authority)).fetchone()
    return json.loads(row[0]) if row else None


def require_generation(db,lane_id,generation,authority):
    value=boundary(db,lane_id,authority)
    if value and generation > value['generation']:
        raise ValueError('legacy intake stopped after generation '+str(value['generation']))


def held(db,lane_id,generation,authority):
    value=boundary(db,lane_id,authority)
    if value and generation >= value['generation']:
        return {'status':'held','lane_id':lane_id,'generation':generation,
                'reason':'legacy intake stopped after current generation','drain':value}
    return None


def request(database,lane_id,generation,authority,reason):
    from card_agent_lanes import require_lane
    if not isinstance(reason,str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('lane drain requires a bounded reason')
    if not Path(database).is_file():
        raise ValueError('lane drain requires an existing coordinator')
    with closing(store.connect(database)) as db,db:
        db.execute('BEGIN IMMEDIATE')
        require_lane(db,lane_id,generation,authority,include_paused=True)
        value={'authority':authority,'lane_id':lane_id,'generation':generation,'reason':reason.strip()}
        old=boundary(db,lane_id,authority)
        if old:
            if old != value:
                raise ValueError('lane already has a different retained drain boundary')
        else:
            store.record_event(db,'lane',lane_id,EVENT,value)
        return value
