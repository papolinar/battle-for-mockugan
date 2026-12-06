#!/usr/bin/env python3
"""Draws scripts/mapgen/grid.txt. Rectangle layout realizing the SPEC §5 border graph, then a seeded boundary jitter
that keeps the border set, coastal set, connectivity and simple outlines unchanged.

Usage (from scripts/mapgen): python3 draw_grid.py 300000 31 1.2 0.3
  (iterations, seed, jitter temperature, smoothing temperature). Then run mapgen.py.
"""
import collections, math, pathlib, random, sys
from spec_graph import pairs as ALL_SPEC_PAIRS, coastal as SPEC_COASTAL

SPEC_PAIRS = ALL_SPEC_PAIRS

S = 2  # scale factor
W0, H0 = 48, 33
W, H = W0 * S, H0 * S

R = [  # symbol, id, x0, x1, y0, y1 (inclusive, base grid)
 ("q","hoofrest",0,9,0,5),("f","cloudstep",10,13,0,5),("e","coilspire",14,19,0,5),
 ("D","emberkeep",20,25,0,5),("E","inkstone",26,30,0,5),("F","kitewatch",31,35,0,5),
 ("s","dustwall",0,4,6,15),("r","longgrass",5,7,6,11),("r","longgrass",5,8,12,13),
 ("j","goldfield",8,16,6,11),("g","thunder_gap",17,22,6,11),("l","riverbend",23,35,6,11),
 ("n","shadowfen",9,14,12,17),("i","pridehold",15,24,12,17),("z","silverpond",25,35,12,14),
 ("C","stillwater",25,35,15,18),("p","mothglade",5,8,14,19),("d","watchfire",0,4,16,24),
 ("m","webheart",9,24,18,19),("A","moonbridge",25,35,19,22),("W","ironwood",5,24,20,21),
 ("Y","greyfield",5,12,22,25),("Y","greyfield",13,19,26,26),("w","cedar_road",13,24,22,25),
 ("u","lotus_steps",25,38,23,25),
 ("a","ironmouth",5,12,26,30),("a","ironmouth",13,19,27,30),("a","ironmouth",20,29,29,30),
 ("v","bell_hollow",20,38,26,28),("v","bell_hollow",30,40,29,30),
 ("x","gravefen",0,4,25,27),("y","ashmaw",0,4,28,30),
 ("H","jade_gate",42,46,21,23),("I","tidepearl",42,43,24,27),("J","lighthouse",44,46,24,26),
]
SYM = {r[1]: r[0] for r in R}

owner = {}
for _, pid, x0, x1, y0, y1 in R:
    for y in range(y0 * S, (y1 + 1) * S):
        for x in range(x0 * S, (x1 + 1) * S):
            owner[(x, y)] = pid

def nbrs(c):
    x, y = c
    return ((x+1,y),(x-1,y),(x,y+1),(x,y-1))

def inside(c):
    return 0 <= c[0] < W and 0 <= c[1] < H

SEA = None
def own(c):
    return owner.get(c) if inside(c) else "FRAME"

def edge_stats():
    pair = collections.Counter(); coast = collections.Counter()
    for c, o in owner.items():
        for n in nbrs(c):
            m = own(n)
            if m is None: coast[o] += 1
            elif m != "FRAME" and m != o and (c < n):
                pair[frozenset((o, m))] += 1
    return pair, coast

def report():
    pair, coast = edge_stats()
    got = set(pair); cs = {p for p in coast}
    print("missing", [tuple(p) for p in SPEC_PAIRS - got])
    print("extra", [tuple(p) for p in got - SPEC_PAIRS])
    print("coastal missing", SPEC_COASTAL - cs, "extra", cs - SPEC_COASTAL)
    return got == SPEC_PAIRS and cs == SPEC_COASTAL

def traceable(cells):
    nv = {}
    for x, y in cells:
        if (x, y-1) not in cells: nv[(x, y)] = (x+1, y)
        if (x+1, y) not in cells: nv[(x+1, y)] = (x+1, y+1)
        if (x, y+1) not in cells: nv[(x+1, y+1)] = (x, y+1)
        if (x-1, y) not in cells: nv[(x, y+1)] = (x, y)
    start = min(nv); v = nv[start]; n = 1
    while v != start:
        v = nv[v]; n += 1
        if n > len(nv) + 1: return False
    return n == len(nv)

def connected(cells):
    if not cells: return False
    start = next(iter(cells)); seen = {start}; st = [start]
    while st:
        for n in nbrs(st.pop()):
            if n in cells and n not in seen:
                seen.add(n); st.append(n)
    return len(seen) == len(cells)

def sea_ok():
    sea = {(x, y) for x in range(W) for y in range(H) if (x, y) not in owner}
    # every sea cell reaches the east or south board edge
    start = [c for c in sea if c[0] == W-1 or c[1] == H-1]
    seen = set(start); st = list(start)
    while st:
        for n in nbrs(st.pop()):
            if n in sea and n not in seen:
                seen.add(n); st.append(n)
    return len(seen) == len(sea)

def jitter(iters, seed, temp):
    rng = random.Random(seed)
    pair, coast = edge_stats()
    cells = collections.defaultdict(set)
    for c, o in owner.items(): cells[o].add(c)
    area0 = {o: len(cs) for o, cs in cells.items()}
    boundary = [c for c in owner]
    accepted = 0
    for it in range(iters):
        c = (rng.randrange(W), rng.randrange(H))
        n = rng.choice(nbrs(c))
        if not inside(n): continue
        a, b = owner.get(c), owner.get(n)
        if a == b: continue
        if c[0] < 2 or c[1] < 2 or c[1] >= H - 2: continue  # keep land's end and bottom margin
        if a is not None and a.startswith(("jade", "tide", "light")) or (b is not None and b.startswith(("jade","tide","light"))):
            continue
        # energy: perimeter change + area drift
        def perim_delta():
            d = 0
            for m in nbrs(c):
                o = own(m)
                if o == "FRAME": continue
                d += (o != b) - (o != a)
            return d
        da = 0.0
        for o, sign in ((a, -1), (b, 1)):
            if o is None: continue
            cur = len(cells[o]); new = cur + sign
            da += ((new - area0[o])**2 - (cur - area0[o])**2) / area0[o]
        dE = perim_delta() + 0.5 * da
        if dE > 0 and rng.random() > math.exp(-dE / temp): continue
        # apply tentatively and check invariants
        new_pair = pair.copy(); new_coast = coast.copy()
        for m in nbrs(c):
            o = own(m)
            if o == "FRAME": continue
            for who, sign in ((a, -1), (b, 1)):
                if who is None:
                    if o is not None: new_coast[o] += sign
                elif o is None: new_coast[who] += sign
                elif o != who: new_pair[frozenset((who, o))] += sign
        new_pair = +new_pair; new_coast = +new_coast
        if set(new_pair) != SPEC_PAIRS or set(new_coast) != SPEC_COASTAL: continue
        if b is None: del owner[c]
        else: owner[c] = b
        ok = True
        if a is not None:
            cells[a].discard(c); ok = len(cells[a]) > 0.6 * area0[a] and connected(cells[a]) and traceable(cells[a])
        if ok and b is not None:
            cells[b].add(c); ok = traceable(cells[b])
        if ok and (a is None or b is None): ok = sea_ok()
        if not ok:
            if a is None: del owner[c]
            else: owner[c] = a
            if a is not None: cells[a].add(c)
            if b is not None: cells[b].discard(c)
            continue
        pair, coast = new_pair, new_coast
        accepted += 1
    return accepted

def show(f=sys.stdout):
    for y in range(H):
        f.write("".join(SYM[owner[(x, y)]] if (x, y) in owner else "." for x in range(W)) + "\n")

if __name__ == "__main__":
    assert report(), "base layout wrong"
    if len(sys.argv) > 1:
        acc = jitter(int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3]))
        acc2 = jitter(int(sys.argv[1]), int(sys.argv[2]) + 1, float(sys.argv[4]))
        print("accepted", acc, acc2)
        assert report()
    show()
    with open(pathlib.Path(__file__).with_name("grid.txt"), "w") as f: show(f)
