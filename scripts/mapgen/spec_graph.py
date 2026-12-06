"""Parses the SPEC §5 land-border and coastal tables (used by draw_grid.py)."""
import pathlib
import re
spec = open(pathlib.Path(__file__).resolve().parents[2] / "SPEC.md").read()
sec = spec[spec.index('### Land borders'):spec.index('Coastal (')]
slug = lambda n: n.strip().lower().replace(' ', '_')
pairs = set()
for line in sec.splitlines():
    m = re.match(r'\| ([A-Z][^|]*?) \| (.*) \|$', line)
    if not m or m.group(1) == 'Province': continue
    if '/' in m.group(1):
        names = [slug(n) for n in m.group(1).split('/')]
        for i in range(3):
            for j in range(i+1,3): pairs.add(frozenset((names[i],names[j])))
        continue
    a = slug(m.group(1))
    for b in m.group(2).split(','):
        b = slug(re.sub(r'\(.*?\)', '', b))
        pairs.add(frozenset((a,b)))
# symmetry check
listed = {}
for line in sec.splitlines():
    m = re.match(r'\| ([A-Z][^|/]*?) \| (.*) \|$', line)
    if not m or m.group(1)=='Province': continue
    listed[slug(m.group(1))] = {slug(re.sub(r'\(.*?\)','',b)) for b in m.group(2).split(',')}
asym = [(a,b) for a in listed for b in listed[a] if b in listed and a not in listed[b]]
coastal = {slug(n) for n in spec[spec.index('):', spec.index('Coastal (')) + 2:].split('.')[0].split(',')}
if __name__ == '__main__':
    print(len(pairs), 'pairs; asym', asym, '; coastal', len(coastal), sorted(coastal))
