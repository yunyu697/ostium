import json, sys
d = json.load(open('/tmp/if.json'))
data = d.get('data') if isinstance(d, dict) else d
items = (data or {}).get('managed') or []
if not items:
    print('SHAPE_ERROR', json.dumps(data, ensure_ascii=False)[:300])
    sys.exit(2)
rows = []
for it in items:
    c = it.get('config') or {}
    rows.append('|'.join([
        str(c.get('name')),
        str(c.get('zone_type')),
        str(c.get('enable_in_boot')),
        str(c.get('vlan_parent')),
    ]))
for r in sorted(rows):
    print(r)
