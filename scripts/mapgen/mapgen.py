#!/usr/bin/env python3
"""Generate data/map.ron from the hand-drawn cell grid in grid.txt.

Each character in grid.txt is one board cell: a province symbol (see PROVINCES)
or "." for sea. Outlines are traced from the cells, land borders are cell edges
shared by two provinces. The Rust tests in crates/mockugan-data check the
result against the SPEC §5 border and coastal tables, so edit the grid, rerun,
then run cargo test.

Usage: scripts/mapgen/mapgen.py > data/map.ron
"""
import pathlib
import sys

CELL = 5  # board units per grid cell

REGIONS = [
    # id, name, landmass, blight
    ("shellwall", "Shellwall", "Mainland", False),
    ("high_coils", "High Coils", "Mainland", False),
    ("amber_plains", "Amber Plains", "Mainland", False),
    ("silkwood", "Silkwood", "Mainland", False),
    ("windsteppe", "Windsteppe", "Mainland", False),
    ("pilgrim_valley", "Pilgrim Valley", "Mainland", False),
    ("north_blight", "North Blight", "Mainland", True),
    ("south_blight", "South Blight", "Mainland", True),
    ("reedmarch", "Reedmarch", "Mainland", False),
    ("lantern_hills", "Lantern Hills", "Mainland", False),
    ("jade_isle", "Jade Isle", "JadeIsle", False),
]

PROVINCES = [
    # grid symbol, id, name, region, coastal, flowers, printed defense (SPEC §5)
    ("e", "coilspire", "Coilspire", "high_coils", False, 2, 2),
    ("f", "cloudstep", "Cloudstep", "high_coils", False, 1, 0),
    ("g", "thunder_gap", "Thunder Gap", "high_coils", False, 3, 0),
    ("D", "emberkeep", "Emberkeep", "lantern_hills", False, 2, 2),
    ("E", "inkstone", "Inkstone", "lantern_hills", False, 2, 0),
    ("F", "kitewatch", "Kitewatch", "lantern_hills", True, 1, 0),
    ("i", "pridehold", "Pridehold", "amber_plains", False, 2, 2),
    ("j", "goldfield", "Goldfield", "amber_plains", False, 2, 0),
    ("l", "riverbend", "Riverbend", "amber_plains", True, 2, 0),
    ("q", "hoofrest", "Hoofrest", "windsteppe", False, 2, 2),
    ("r", "longgrass", "Longgrass", "windsteppe", False, 3, 0),
    ("s", "dustwall", "Dustwall", "windsteppe", False, 1, 0),
    ("m", "webheart", "Webheart", "silkwood", False, 2, 2),
    ("n", "shadowfen", "Shadowfen", "silkwood", False, 3, 0),
    ("p", "mothglade", "Mothglade", "silkwood", False, 1, 0),
    ("z", "silverpond", "Silverpond", "reedmarch", True, 2, 2),
    ("C", "stillwater", "Stillwater", "reedmarch", True, 2, 0),
    ("A", "moonbridge", "Moonbridge", "reedmarch", True, 3, 0),
    ("a", "ironmouth", "Ironmouth", "shellwall", True, 2, 2),
    ("d", "watchfire", "Watchfire", "shellwall", False, 1, 0),
    ("W", "ironwood", "Ironwood", "shellwall", False, 3, 0),
    ("Y", "greyfield", "Greyfield", "shellwall", False, 2, 0),
    ("w", "cedar_road", "Cedar Road", "pilgrim_valley", False, 3, 0),
    ("u", "lotus_steps", "Lotus Steps", "pilgrim_valley", True, 2, 0),
    ("v", "bell_hollow", "Bell Hollow", "pilgrim_valley", True, 3, 0),
    ("x", "gravefen", "Gravefen", "north_blight", False, 0, 1),
    ("y", "ashmaw", "Ashmaw", "south_blight", True, 0, 1),
    ("H", "jade_gate", "Jade Gate", "jade_isle", True, 2, 0),
    ("I", "tidepearl", "Tidepearl", "jade_isle", True, 1, 0),
    ("J", "lighthouse", "Lighthouse", "jade_isle", True, 1, 0),
]


def read_grid(path):
    rows = [r for r in path.read_text().splitlines() if r]
    width = len(rows[0])
    if any(len(r) != width for r in rows):
        sys.exit("grid rows differ in length")
    symbol_to_id = {p[0]: p[1] for p in PROVINCES}
    owner = {}
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch == ".":
                continue
            if ch not in symbol_to_id:
                sys.exit(f"unknown symbol {ch!r} at {(x, y)}")
            owner[(x, y)] = symbol_to_id[ch]
    return width, len(rows), owner


def trace_outline(cells):
    """Clockwise (y down) outline of a 4-connected cell set without holes or pinch points."""
    next_vertex = {}
    for x, y in cells:
        if (x, y - 1) not in cells:
            next_vertex[(x, y)] = (x + 1, y)
        if (x + 1, y) not in cells:
            next_vertex[(x + 1, y)] = (x + 1, y + 1)
        if (x, y + 1) not in cells:
            next_vertex[(x + 1, y + 1)] = (x, y + 1)
        if (x - 1, y) not in cells:
            next_vertex[(x, y + 1)] = (x, y)
    start = min(next_vertex)
    loop = [start]
    vertex = next_vertex[start]
    while vertex != start:
        loop.append(vertex)
        vertex = next_vertex[vertex]
    if len(loop) != len(next_vertex):
        sys.exit("province has a hole, a pinch point or several parts")
    corners = []
    for i, here in enumerate(loop):
        before, after = loop[i - 1], loop[(i + 1) % len(loop)]
        collinear = before[0] == here[0] == after[0] or before[1] == here[1] == after[1]
        if not collinear:
            corners.append(here)
    return corners


def land_borders(owner):
    order = {p[1]: i for i, p in enumerate(PROVINCES)}
    pairs = set()
    for (x, y), a in owner.items():
        for neighbor in ((x + 1, y), (x, y + 1)):
            b = owner.get(neighbor)
            if b is not None and b != a:
                pairs.add(tuple(sorted((a, b), key=order.get)))
    return sorted(pairs, key=lambda e: (order[e[0]], order[e[1]]))


def emit(width, height, owner):
    cells = {}
    for cell, pid in owner.items():
        cells.setdefault(pid, set()).add(cell)
    out = [
        "// Generated by scripts/mapgen/mapgen.py from scripts/mapgen/grid.txt. Edit those, not this.",
        "// Coordinates are integer board units, y down. Outlines are rectilinear and clockwise",
        "// on screen. Outline edges on the board frame are land's end, not sea.",
        "(",
        f"    board: (width: {width * CELL}, height: {height * CELL}),",
        "    regions: [",
    ]
    for rid, name, landmass, blight in REGIONS:
        out.append(
            f'        (id: "{rid}", name: "{name}", landmass: {landmass}, blight: {str(blight).lower()}),'
        )
    out += ["    ],", "    provinces: ["]
    for _, pid, name, region, coastal, flowers, defense in PROVINCES:
        points = ", ".join(f"({x * CELL}, {y * CELL})" for x, y in trace_outline(cells[pid]))
        out += [
            "        (",
            f'            id: "{pid}",',
            f'            name: "{name}",',
            f'            region: "{region}",',
            f"            coastal: {str(coastal).lower()},",
            f"            flowers: {flowers},",
            f"            defense: {defense},",
            f"            outline: [{points}],",
            "        ),",
        ]
    out += ["    ],", "    land_borders: ["]
    out += [f'        ("{a}", "{b}"),' for a, b in land_borders(owner)]
    out += ["    ],", ")"]
    return "\n".join(out) + "\n"


def main():
    grid = pathlib.Path(__file__).with_name("grid.txt")
    sys.stdout.write(emit(*read_grid(grid)))


if __name__ == "__main__":
    main()
