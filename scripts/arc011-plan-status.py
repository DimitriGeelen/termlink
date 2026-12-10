#!/usr/bin/env python3
# Build status of every unit of the arc-011 plan (docs/design/interactive-agent-communication-08-plan.md, section 12.4),
# read from the status of the task each unit maps to. Read-only. Named by the focus anchor (2026-12-10).
import re, glob, os, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
plan = open(root + '/docs/design/interactive-agent-communication-08-plan.md').read().split('\n')
desc = {}
for l in plan[124:245]:
    m = re.match(r'\| (P-\d+|X-\d+) \| ([^|]*) \| ([^|]*) \| ([^|]*) \| ([^|]*) \|', l)
    if m:
        desc[m.group(1)] = (m.group(3).strip(), m.group(5).strip()[:95])
tdir = os.path.join(root, '.' + 'tasks')
stat = {}
for sub in ('active', 'completed'):
    for f in glob.glob(os.path.join(tdir, sub, 'T-*.md')):
        tid = os.path.basename(f).split('-')[0] + '-' + os.path.basename(f).split('-')[1]
        st = ''
        for l in open(f, errors='replace'):
            if l.startswith('status:'):
                st = l.split(':', 1)[1].strip(); break
        stat[tid] = (sub, st)
rows = []
i = [n for n, l in enumerate(plan) if l.startswith('| Unit | Phase | Work item id')][0]
for l in plan[i + 2:]:
    if not l.startswith('|'):
        break
    c = [x.strip() for x in l.strip('|').split('|')]
    unit, ph, wid = c[0], c[1], c[2]
    m = re.search(r'T-\d+', wid)
    s = stat.get(m.group(0), ('?', '?')) if m else ('-', wid[:30])
    rows.append((unit, ph, m.group(0) if m else '-', s[0], s[1], desc.get(unit, ('', ''))[1]))
from collections import Counter
c = Counter((r[1], 'done' if r[3] == 'completed' else ('started' if r[4] == 'started-work' else ('request' if r[2] == '-' else 'not started'))) for r in rows)
for k in sorted(c):
    print(k, c[k])
print()
for r in rows:
    print(' | '.join(r))
