"""Draws the game client's art: assets/atlas-0.png to -2.png and icons.png.

    python scripts/draw-art.py            (needs Pillow and numpy)

The three sheets are alike but for what moves: rotors, flags, waves, fire.
The game shows one after the other. A sheet holds the units from the front,
the units from behind, then everything else in cells twice as wide and high,
each in the order of UNITS and OTHERS at the end; `Picture` in
crates/neowar-client/src/art.rs lists them in the same order. icons.png holds
the units, buildings and camps small, for the game's windows. Every picture
stands with the middle of its footprint on the same point of its cell. The
result is committed, so a build does not need Python.

Coordinates are those of the island: x to the lower right and y to the lower
left, in tiles from the middle of the footprint, and z upwards in pixels.
"""

import math
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

# In pixels of the game at its normal zoom. art.rs holds the same numbers.
CELL_WIDTH, CELL_HEIGHT, GROUND = 132, 116, 82
COLUMNS = 7
FRAMES = 3
# Sheet pixels to a game pixel, and how much larger it is first drawn.
DETAIL, SMOOTH = 2, 4
# A picture on the sheet for the windows is this wide and high.
ICON = 64

GREEN, BLUE, GREY = (92, 140, 74), (62, 112, 180), (146, 152, 170)
GOLD, RED, SAND = (214, 166, 72), (190, 64, 50), (214, 194, 140)
STONE, WOOD, DARK = (196, 186, 160), (150, 112, 72), (54, 56, 54)
WHITE, GLASS, STEEL = (226, 228, 230), (74, 112, 140), (120, 128, 136)
WATER, GRASS = (74, 138, 170), (122, 160, 92)


def shade(color, factor):
    return tuple(min(255, int(part * factor)) for part in color)


class Pen:
    """Draws one picture, `scale` of a whole cell large.

    From the front a later shape covers an earlier one. `turn` is -1 for a
    picture seen from behind; the order would be wrong there, so then the
    nearer shape covers the farther one, pixel by pixel.
    """

    def __init__(self, scale=1, frame=0, phase=0, turn=1):
        self.k = DETAIL * SMOOTH
        self.scale, self.frame, self.turn = scale, frame, turn
        # From -1 to 1 and back over the frames, for what moves slowly.
        self.sway = math.sin(math.tau * frame / FRAMES + phase)
        # Raises everything drawn from here on.
        self.lift = 0
        self.wide, self.high = int(CELL_WIDTH * scale), int(CELL_HEIGHT * scale)
        self.image = Image.new("RGBA", (self.wide * self.k, self.high * self.k))
        self.draw = ImageDraw.Draw(self.image)
        self.near = np.full((self.high * self.k, self.wide * self.k), -np.inf)

    def at(self, x, y, z=0):
        x, y = x * self.turn, y * self.turn
        return (
            (self.wide / 2 + (x - y) * 32) * self.k,
            (GROUND * self.scale + (x + y) * 16 - z - self.lift) * self.k,
        )

    def paint(self, shape, color, points, bias=0.0):
        """Draws `shape(draw, fill)`, which lies in the plane of `points`."""
        if self.turn == 1:
            shape(self.draw, color)
            return
        mask = Image.new("L", self.image.size)
        shape(ImageDraw.Draw(mask), 255)
        # How near a point is, along the line of sight, is x + y.
        spots = np.array([self.at(*point) for point in points])
        depths = np.array([(x + y) * self.turn for x, y, *_ in points])
        middle, depth = spots.mean(axis=0), depths.mean()
        slope = np.linalg.lstsq(spots - middle, depths - depth, rcond=1e-6)[0]
        rows, columns = np.indices(self.near.shape)
        near = depth + bias + (columns - middle[0]) * slope[0] + (rows - middle[1]) * slope[1]
        shown = (np.array(mask) > 0) & (near >= self.near - 0.004)
        self.near[shown] = near[shown]
        pixels = np.array(self.image)
        pixels[shown] = (*color, 255)[:4]
        self.image = Image.fromarray(pixels)
        self.draw = ImageDraw.Draw(self.image)

    def face(self, points, color):
        spots = [self.at(*point) for point in points]
        self.paint(lambda draw, fill: draw.polygon(spots, fill=fill), color, points)

    def line(self, start, end, width, color):
        spots, width = [self.at(*start), self.at(*end)], max(1, round(width * self.k))
        self.paint(lambda draw, fill: draw.line(spots, fill=fill, width=width), color, [start, end], 0.03)

    def oval(self, place, wide, high, color):
        """An upright ellipse; radii in pixels. On the ground it lies flat."""
        x, y = self.at(*place)
        wide, high = wide * self.k, high * self.k
        box = [x - wide, y - high, x + wide, y + high]
        flat = place[2] == 0
        points = [(place[0] + a, place[1] + b, 0) for a, b in ((0, 0), (1, 0), (0, 1))] if flat else [place]
        self.paint(lambda draw, fill: draw.ellipse(box, fill=fill), color, points, 0 if flat else 0.15)

    def ball(self, place, radius, color):
        self.oval(place, radius, radius, shade(color, 0.72))
        x, y, z = place
        self.oval((x - 0.02, y, z + radius * 0.2), radius * 0.78, radius * 0.76, color)

    def shadow(self, reach_x, reach_y=None):
        reach_y = reach_y or reach_x
        off = 0.07
        self.face(
            [
                (off - reach_x, off - reach_y),
                (off + reach_x, off - reach_y),
                (off + reach_x, off + reach_y),
                (off - reach_x, off + reach_y),
            ],
            (0, 0, 0, 70),
        )

    def box(self, x0, y0, z0, x1, y1, z1, color, top=1.15):
        x, y = (x1, y1) if self.turn == 1 else (x0, y0)
        self.face([(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)], shade(color, 0.82))
        self.face([(x, y0, z0), (x, y1, z0), (x, y1, z1), (x, y0, z1)], shade(color, 0.6))
        self.face([(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], shade(color, top))

    def drum(self, x, y, z0, z1, radius, color, top=1.15):
        """A standing cylinder; its radius in tiles."""
        wide, high = radius * 45, radius * 22.5
        px, py = self.at(x, y, z0)
        qy = self.at(x, y, z1)[1]
        k = self.k
        self.oval((x, y, z0), wide, high, shade(color, 0.6))
        for a, b, light in ((px - wide * k, px, 0.82), (px, px + wide * k, 0.6)):
            wall = [a, qy, b, py]
            self.paint(lambda draw, fill: draw.rectangle(wall, fill=fill), shade(color, light), [(x, y, z0)], radius)
        foot = [px - wide * k, py - high * k, px + wide * k, py + high * k]
        self.paint(lambda draw, fill: draw.pieslice(foot, 90, 180, fill=fill), shade(color, 0.82), [(x, y, z0)], 0.15)
        self.oval((x, y, z1), wide, high, shade(color, top))

    def gable(self, x0, y0, z0, x1, y1, z1, roof, wall):
        """A roof whose ridge runs along x."""
        middle = (y0 + y1) / 2
        self.face([(x0, y0, z0), (x1, y0, z0), (x1, middle, z1), (x0, middle, z1)], shade(roof, 1.15))
        self.face([(x0, y1, z0), (x1, y1, z0), (x1, middle, z1), (x0, middle, z1)], roof)
        self.face([(x1, y0, z0), (x1, y1, z0), (x1, middle, z1)], shade(wall, 0.6))

    def vault(self, x0, y0, z0, x1, y1, rise, roof, end):
        """A round roof whose length runs along x."""
        steps, middle, reach = 14, (y0 + y1) / 2, (y1 - y0) / 2
        rim = [
            (middle - reach * math.cos(math.pi * i / steps), z0 + rise * math.sin(math.pi * i / steps))
            for i in range(steps + 1)
        ]
        for i, (a, b) in enumerate(zip(rim, rim[1:])):
            light = 1.2 - 0.5 * i / steps
            self.face([(x0, a[0], a[1]), (x1, a[0], a[1]), (x1, b[0], b[1]), (x0, b[0], b[1])], shade(roof, light))
        self.face([(x1, y, z) for y, z in rim], shade(end, 0.6))

    def left(self, y, x0, z0, x1, z1, color):
        """A panel on a wall that faces the lower left."""
        self.face([(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)], color)

    def right(self, x, y0, z0, y1, z1, color):
        """A panel on a wall that faces the lower right."""
        self.face([(x, y0, z0), (x, y1, z0), (x, y1, z1), (x, y0, z1)], color)

    def flag(self, x, y, z0, z1, color):
        self.line((x, y, z0), (x, y, z1), 1.4, (66, 66, 66))
        self.face([(x, y, z1), (x + 0.28 + 0.03 * self.sway, y, z1 - 3 + 2 * self.sway), (x, y, z1 - 8)], color)

    def finish(self):
        return self.image.resize((self.wide * DETAIL, self.high * DETAIL), Image.LANCZOS)


# ---- Army, facing the lower right ----


def soldier(p, x, y, kneeling=False):
    drop = 4 if kneeling else 0
    p.oval((x, y, 0), 4.5, 2.2, (0, 0, 0, 80))
    p.box(x - 0.05, y - 0.07, 0, x + 0.05, y + 0.07, 6 - drop, (60, 62, 54))
    p.box(x - 0.06, y - 0.09, 6 - drop, x + 0.06, y + 0.09, 14 - drop, GREEN)
    p.oval((x, y, 17 - drop), 3, 3, (222, 184, 146))
    p.oval((x, y, 18.6 - drop), 3.5, 2.5, shade(GREEN, 0.72))


def soldiers(p):
    for x, y in ((-0.2, -0.12), (0.16, -0.18), (0, 0.2)):
        soldier(p, x, y)
        p.line((x + 0.05, y + 0.05, 10), (x + 0.24, y + 0.02, 12), 1.7, (40, 40, 40))


def gun_team(p):
    p.shadow(0.34, 0.26)
    soldier(p, -0.26, -0.16, True)
    p.box(-0.08, -0.12, 0, 0.12, 0.14, 5, (96, 90, 64))
    p.face([(0.1, -0.24, 2), (0.1, 0.24, 2), (0.06, 0.24, 15), (0.06, -0.24, 15)], shade(GREEN, 1.05))
    p.line((0.0, 0, 8), (0.52, 0, 15), 3.2, (44, 48, 44))
    soldier(p, -0.24, 0.2, True)


def wheels(p, spots, y, radius=4.2):
    y *= p.turn
    for x in spots:
        p.oval((x, y, radius - 0.4), radius, radius, (34, 34, 34))
        p.oval((x, y, radius - 0.4), radius * 0.45, radius * 0.45, (120, 120, 112))


def armored_car(p):
    p.shadow(0.36, 0.22)
    p.box(-0.36, -0.18, 4, 0.36, 0.18, 11, GREEN)
    p.box(-0.3, -0.15, 11, 0.12, 0.15, 17, shade(GREEN, 1.08))
    p.right(0.12, -0.1, 12.5, 0.1, 15.5, GLASS)
    p.left(0.15, -0.2, 12.5, 0.02, 15.5, GLASS)
    p.box(-0.16, -0.07, 17, 0.02, 0.07, 20, shade(GREEN, 0.95))
    p.line((0.02, 0, 19), (0.3, 0, 19), 1.7, (40, 44, 40))
    wheels(p, (-0.24, 0.02, 0.27), 0.2)


def tracks(p, reach, y, high):
    p.box(-reach, y - 0.08, 0, reach, y + 0.08, high, DARK)


def tank(p):
    p.shadow(0.36, 0.28)
    tracks(p, 0.35, -0.2, 6)
    p.box(-0.36, -0.2, 3, 0.36, 0.2, 10, GREEN)
    tracks(p, 0.35, 0.21, 6)
    p.box(-0.2, -0.15, 10, 0.12, 0.15, 16, shade(GREEN, 1.12))
    p.line((0.12, 0, 13), (0.56, 0, 13), 3, shade(GREEN, 0.5))


def heavy_tank(p):
    olive = (112, 122, 70)
    p.shadow(0.42, 0.34)
    tracks(p, 0.42, -0.26, 8)
    p.box(-0.42, -0.24, 4, 0.42, 0.24, 12, olive)
    tracks(p, 0.42, 0.27, 8)
    p.box(-0.3, -0.2, 12, 0.16, 0.2, 19, shade(olive, 1.1))
    p.box(-0.2, -0.1, 19, -0.02, 0.1, 22, olive)
    for y in (-0.08, 0.09):
        p.line((0.16, y, 16), (0.64, y, 17), 3, shade(olive, 0.5))
    p.line((-0.28, -0.16, 19), (-0.28, -0.16, 31), 0.9, (50, 50, 50))


def launcher(p):
    p.shadow(0.42, 0.2)
    p.box(-0.42, -0.16, 5, 0.42, 0.16, 9, shade(GREEN, 0.85))
    p.box(0.16, -0.16, 9, 0.42, 0.16, 18, GREEN)
    p.right(0.42, -0.12, 12, 0.12, 16, GLASS)
    p.left(0.16, 0.22, 12, 0.36, 16, GLASS)
    # Four tubes, raised towards the front.
    for y in (-0.12, -0.04, 0.04, 0.12):
        p.line((-0.42, y, 13), (0.1, y, 25), 4.2, shade(WHITE, 0.98 - y))
        p.oval((0.1, y, 25), 2.3, 2.3, RED)
    wheels(p, (-0.3, -0.06, 0.28), 0.18, 4.6)


def mech(p):
    steel = (118, 132, 104)
    p.shadow(0.3)
    for y in (-0.2, 0.2):
        p.box(-0.12, y - 0.09, 0, 0.2, y + 0.09, 4, DARK)
        p.box(-0.06, y - 0.06, 4, 0.08, y + 0.06, 17, shade(steel, 0.85))
    p.box(-0.18, -0.24, 16, 0.18, 0.24, 31, steel)
    p.right(0.18, -0.12, 22, 0.12, 27, GOLD)
    p.box(-0.1, -0.1, 31, 0.1, 0.1, 36, shade(steel, 1.1))
    p.right(0.1, -0.07, 33, 0.07, 35.5, RED)
    for y in (-0.32, 0.32):
        p.box(-0.1, y - 0.07, 20, 0.1, y + 0.07, 30, shade(steel, 0.95))
        p.line((0.08, y, 23), (0.46, y, 21), 4, shade(steel, 0.45))


# ---- Navy, each on its own square of water ----


def water(p):
    p.face([(-0.47, -0.47), (0.47, -0.47), (0.47, 0.47), (-0.47, 0.47)], WATER)
    move = 0.07 * p.sway
    p.line((-0.34 + move, 0.38), (0.1 + move, 0.38), 1.1, (164, 208, 222))
    p.line((-0.1 - move, -0.38), (0.24 - move, -0.38), 1.1, (150, 198, 214))
    # The ship on it rises and falls.
    p.lift = 0.7 * p.sway


def hull(p, back, front, wide, high, color):
    """A hull with a pointed bow; `front` is where the sides end."""
    bow, side = front + 0.24, wide * p.turn
    p.face([(back, side, 0), (front, side, 0), (front, side, high), (back, side, high)], shade(color, 0.8))
    p.face([(front, side, 0), (bow - 0.05, 0, 0), (bow, 0, high + 1), (front, side, high)], shade(color, 0.6))
    if p.turn == -1:
        p.face([(back, -wide, 0), (back, wide, 0), (back, wide, high), (back, -wide, high)], shade(color, 0.6))
    deck = [(back, -wide), (front, -wide), (bow, 0), (front, wide), (back, wide)]
    p.face([(x, y, high + (1 if y == 0 else 0)) for x, y in deck], shade(color, 1.22))


def gun(p, x, z, reach=0.17, size=0.06):
    p.box(x - size, -size, z, x + size, size, z + 4.5, shade(STEEL, 0.9))
    p.line((x + size, 0, z + 3), (x + size + reach, 0, z + 4), 1.8, (48, 54, 66))


def patrol_boat(p):
    water(p)
    hull(p, -0.32, 0.12, 0.13, 6, BLUE)
    p.box(-0.18, -0.08, 6, 0.0, 0.08, 13, WHITE)
    p.right(0.0, -0.06, 9, 0.06, 12, GLASS)
    p.line((-0.1, 0, 13), (-0.1, 0, 19), 1.1, (70, 70, 80))


def frigate(p):
    water(p)
    hull(p, -0.4, 0.2, 0.16, 8, BLUE)
    p.box(-0.24, -0.1, 8, 0.02, 0.1, 17, WHITE)
    p.right(0.02, -0.08, 12, 0.08, 15.5, GLASS)
    p.line((-0.1, 0, 17), (-0.1, 0, 26), 1.3, (70, 70, 80))
    gun(p, 0.16, 8)


def cruiser(p):
    water(p)
    hull(p, -0.46, 0.24, 0.18, 9, shade(BLUE, 0.92))
    p.box(-0.4, -0.09, 9, -0.26, 0.09, 14, STEEL)
    p.box(-0.22, -0.12, 9, 0.06, 0.12, 17, WHITE)
    p.box(-0.16, -0.08, 17, 0.0, 0.08, 23, WHITE)
    p.right(0.06, -0.1, 12, 0.1, 15.5, GLASS)
    p.line((-0.08, 0, 23), (-0.08, 0, 32), 1.3, (70, 70, 80))
    p.line((-0.08, -0.12, 28), (-0.08, 0.12, 28), 1.1, (70, 70, 80))
    gun(p, 0.2, 9)


def battleship(p):
    water(p)
    navy = (64, 80, 118)
    hull(p, -0.5, 0.28, 0.21, 11, navy)
    gun(p, -0.38, 11, 0.12, 0.07)
    p.box(-0.26, -0.13, 11, 0.02, 0.13, 20, STEEL)
    p.box(-0.2, -0.09, 20, -0.04, 0.09, 28, STEEL)
    p.right(0.02, -0.1, 14, 0.1, 17.5, GOLD)
    p.drum(-0.2, 0, 20, 30, 0.05, DARK)
    p.line((-0.08, 0, 28), (-0.08, 0, 38), 1.4, (60, 60, 70))
    gun(p, 0.1, 11, 0.2, 0.08)
    gun(p, 0.28, 11, 0.2, 0.07)


def submarine(p):
    water(p)
    dark = (56, 78, 104)
    p.line((-0.42, 0, 3), (0.4, 0, 3), 9.5, shade(dark, 0.75))
    p.oval((0.4, 0, 3), 4.9, 4.7, shade(dark, 0.75))
    p.oval((-0.42, 0, 3), 4.9, 4.7, shade(dark, 0.75))
    p.line((-0.42, 0, 5.4), (0.4, 0, 5.4), 4, shade(dark, 1.2))
    p.box(-0.12, -0.05, 6, 0.12, 0.05, 15, dark)
    p.line((0.02, 0, 15), (0.02, 0, 22), 1.3, DARK)
    p.line((0.02, 0, 22), (0.09, 0, 22), 1.3, DARK)
    p.face([(-0.42, 0, 4), (-0.5, 0, 4), (-0.52, 0, 13), (-0.44, 0, 13)], dark)


def carrier(p):
    water(p)
    hull(p, -0.5, 0.3, 0.2, 9, shade(BLUE, 0.85))
    deck = (92, 98, 108)
    p.box(-0.5, -0.27, 9, 0.44, 0.27, 12, deck, 1.1)
    p.line((-0.42, 0.06, 12), (0.38, 0.06, 12), 1.1, WHITE)
    p.box(-0.12, -0.25, 12, 0.08, -0.13, 23, WHITE)
    p.right(0.08, -0.24, 17, -0.14, 20.5, GLASS)
    p.line((-0.02, -0.19, 23), (-0.02, -0.19, 31), 1.2, (70, 70, 80))
    for x in (-0.36, -0.12, 0.14):
        p.face([(x + 0.13, 0.17, 13), (x - 0.03, 0.25, 13), (x, 0.17, 13), (x - 0.03, 0.09, 13)], WHITE)


# ---- Air force, each a little above its shadow ----


def flat(p, points, z, color):
    p.face([(x, y, z) for x, y in points], color)


def air_shadow(p, points):
    p.face(points, (0, 0, 0, 70))


def rotor(p, x, y, z, reach, width, turn, color):
    """One blade through (x, y), turned by `turn` degrees."""
    a, b = reach * math.cos(math.radians(turn)), reach * math.sin(math.radians(turn))
    p.line((x - a, y - b, z), (x + a, y + b, z), width, color)


def drone(p):
    air_shadow(p, [(-0.3, -0.3), (0.3, -0.3), (0.3, 0.3), (-0.3, 0.3)])
    for x, y in ((-0.26, -0.26), (0.26, -0.26), (-0.26, 0.26), (0.26, 0.26)):
        p.line((0, 0, 12), (x, y, 13), 1.8, shade(GREY, 0.6))
        p.oval((x, y, 14), 7, 3.2, (200, 206, 220, 190))
        rotor(p, x, y, 14, 0.14, 1, 60 * p.frame + 90 * x, shade(GREY, 0.75))
        p.oval((x, y, 14), 1.4, 1, DARK)
    p.box(-0.1, -0.09, 8, 0.12, 0.09, 14, GREY)
    p.oval((0.14, 0.05, 9), 2, 2, RED)


def helicopter(p):
    air_shadow(p, [(0.4, 0), (0, 0.18), (-0.5, 0.03), (-0.5, -0.03), (0, -0.18)])
    body = (124, 134, 120)
    p.line((-0.1, 0, 13), (-0.52, 0, 16), 3.2, shade(body, 0.8))
    p.face([(-0.46, 0, 15), (-0.54, 0, 15), (-0.58, 0, 24), (-0.52, 0, 24)], shade(body, 0.9))
    skid = 0.16 * p.turn
    p.line((-0.12, skid, 4), (0.24, skid, 4), 1.4, DARK)
    p.line((0.06, skid, 4), (0.06, skid * 0.6, 9), 1.2, DARK)
    p.box(-0.18, -0.11, 7, 0.14, 0.11, 18, body)
    p.face([(0.14, -0.11, 7), (0.34, 0, 8), (0.14, 0.11, 7), (0.14, 0.11, 18)], shade(GLASS, 0.8))
    p.face([(0.14, -0.11, 18), (0.34, 0, 8), (0.14, 0.11, 18)], shade(GLASS, 1.35))
    p.line((0, 0, 18), (0, 0, 23), 1.8, DARK)
    for turn in (0, 90):
        rotor(p, 0, 0, 23, 0.48, 1.8, turn + 30 * p.frame - 24, (70, 74, 84))


def fuselage(p, back, front, wide, z, color):
    if p.turn == -1:
        p.face([(back, -wide, z - 2), (back, wide, z - 2), (back, wide, z + 4), (back, -wide, z + 2.5)], shade(color, 0.55))
    wide *= p.turn
    p.face([(front, 0, z), (front - 0.3, wide, z - 2), (back, wide, z - 2), (back, wide, z + 2.5)], shade(color, 0.68))
    p.face(
        [(front, 0, z), (front - 0.3, wide, z + 1), (back, wide, z + 2), (back, -wide, z + 4), (front - 0.3, -wide, z + 4)],
        shade(color, 1.28),
    )


def fin(p, x, y, z, high, color):
    p.face([(x + 0.18, y, z), (x, y, z), (x - 0.05, y, z + high), (x + 0.02, y, z + high)], shade(color, 0.86))


def propeller(p):
    paint = (132, 142, 132)
    air_shadow(p, [(0.36, 0), (0.1, 0.44), (-0.08, 0.44), (-0.4, 0), (-0.08, -0.44), (0.1, -0.44)])
    z = 9
    flat(p, [(0.14, 0), (0.14, -0.48), (-0.06, -0.48), (-0.08, 0)], z, shade(paint, 1.2))
    flat(p, [(-0.3, 0), (-0.32, -0.18), (-0.42, -0.18), (-0.42, 0)], z + 2, shade(paint, 1.15))
    fuselage(p, -0.42, 0.4, 0.07, z, paint)
    flat(p, [(0.14, 0.05), (0.14, 0.48), (-0.06, 0.48), (-0.08, 0.05)], z, shade(paint, 1.05))
    flat(p, [(-0.3, 0.04), (-0.32, 0.18), (-0.42, 0.18), (-0.42, 0.04)], z + 2, paint)
    p.oval((0.04, 0.32, z), 2.6, 1.5, RED)
    p.face([(0.12, 0, z + 4), (-0.08, 0.05, z + 3), (-0.08, -0.05, z + 6)], GLASS)
    fin(p, -0.42, 0, z + 3, 8, paint)
    p.oval((0.42, 0, z), 2, 9, (210, 214, 224, 150))
    turn = math.radians(60 * p.frame + 20)
    a, b = 0.06 * math.cos(turn), 9 * math.sin(turn)
    p.line((0.42, -a, z - b), (0.42, a, z + b), 1.3, (120, 124, 134))
    p.oval((0.42, 0, z), 1.8, 1.8, RED)


def jet(p):
    air_shadow(p, [(0.42, 0), (-0.2, 0.4), (-0.36, 0), (-0.2, -0.4)])
    p.lift = 0.8 * p.sway
    z = 8
    flat(p, [(0.12, 0), (-0.2, -0.46), (-0.4, -0.46), (-0.3, 0)], z, shade(GREY, 1.2))
    fuselage(p, -0.44, 0.54, 0.08, z, GREY)
    flat(p, [(0.12, 0.05), (-0.2, 0.46), (-0.4, 0.46), (-0.3, 0.05)], z, shade(GREY, 1.04))
    p.face([(0.3, 0, z + 3), (0.06, 0.05, z + 2), (0.06, -0.05, z + 5)], GLASS)
    fin(p, -0.44, 0, z + 3, 10, GREY)
    p.oval((-0.45, 0.03, z), 2.6 + 0.5 * p.sway, 2.6 + 0.5 * p.sway, (238, 150, 60))


def bomber(p):
    paint = (112, 124, 112)
    air_shadow(p, [(0.46, 0), (0.0, 0.5), (-0.2, 0.5), (-0.46, 0), (-0.2, -0.5), (0.0, -0.5)])
    p.lift = 0.8 * p.sway
    z = 10
    flat(p, [(0.16, 0), (-0.02, -0.56), (-0.16, -0.56), (-0.12, 0)], z, shade(paint, 1.2))
    flat(p, [(-0.36, 0), (-0.42, -0.24), (-0.52, -0.24), (-0.52, 0)], z + 2, shade(paint, 1.15))
    for y in (-0.38, -0.2):
        p.line((-0.02, y, z), (0.16, y, z), 3.6, shade(paint, 0.62))
    fuselage(p, -0.52, 0.52, 0.1, z, paint)
    flat(p, [(0.16, 0.07), (-0.02, 0.56), (-0.16, 0.56), (-0.12, 0.07)], z, shade(paint, 1.05))
    flat(p, [(-0.36, 0.05), (-0.42, 0.24), (-0.52, 0.24), (-0.52, 0.05)], z + 2, paint)
    for y in (0.22, 0.4):
        p.line((-0.02, y, z), (0.16, y, z), 3.6, shade(paint, 0.62))
    p.face([(0.38, 0, z + 3), (0.2, 0.06, z + 2), (0.2, -0.06, z + 5)], GLASS)
    fin(p, -0.52, 0, z + 3, 12, paint)


def stealth(p):
    black = (72, 78, 96)
    wing = [(0.42, 0), (0.06, 0.58), (-0.1, 0.56), (-0.06, 0.32), (-0.26, 0.16), (-0.14, 0)]
    whole = wing + [(x, -y) for x, y in reversed(wing[1:-1])]
    air_shadow(p, [(x, y) for x, y in whole])
    p.lift = 0.8 * p.sway
    z = 9
    flat(p, whole, z - 2, shade(black, 0.6))
    flat(p, [(x, -y) for x, y in wing], z, shade(black, 1.35))
    flat(p, wing, z, shade(black, 1.02))
    p.face([(0.26, 0, z + 1), (0.02, 0.1, z), (-0.16, 0, z + 5), (0.02, -0.1, z + 1)], shade(black, 1.6))
    p.face([(0.24, 0, z + 2), (0.1, 0.05, z + 2), (0.1, -0.05, z + 4)], GOLD)


# ---- Buildings; those of one tile reach 0.45, those of two 0.92 ----


def windows(p, x0, x1, y1, z, count, color=GLASS, high=6):
    """The same row of windows on both walls of a square block."""
    step = (x1 - x0) / count
    for i in range(count):
        a, b = x0 + step * (i + 0.25), x0 + step * (i + 0.75)
        p.left(y1, a, z, b, z + high, color)
        p.right(x1, a, z, b, z + high, shade(color, 0.72))


def pad(p, color=(150, 150, 140)):
    p.shadow(0.94)
    p.box(-0.93, -0.93, 0, 0.93, 0.93, 3, color)


def hq(p):
    pad(p, STONE)
    p.box(-0.86, -0.86, 3, 0.86, 0.86, 14, STONE)
    p.left(0.86, -0.16, 3, 0.16, 11, (80, 70, 58))
    windows(p, -0.8, 0.86, 0.86, 7, 6, high=4)
    p.box(-0.56, -0.56, 14, 0.5, 0.5, 32, shade(STONE, 1.05))
    windows(p, -0.5, 0.5, 0.5, 20, 3)
    p.box(-0.56, -0.56, 32, 0.5, 0.5, 35, GOLD)
    p.flag(-0.3, -0.3, 35, 56, RED)


def camp(p):
    pad(p, (156, 136, 96))
    for x, y in ((-0.45, -0.45), (0.42, -0.45), (-0.45, 0.42)):
        p.box(x - 0.36, y - 0.26, 3, x + 0.36, y + 0.26, 5, (120, 110, 78))
        p.gable(x - 0.36, y - 0.3, 5, x + 0.36, y + 0.3, 20, GREEN, shade(GREEN, 0.9))
        p.right(x + 0.36, y - 0.05, 5, y + 0.05, 13, (40, 44, 34))
    p.drum(0.42, 0.44, 3, 5, 0.16, (110, 100, 90))
    p.oval((0.42, 0.44, 9 + p.sway), 3.5 - 0.3 * p.sway, 5.5 + p.sway, (232, 130, 50))
    p.oval((0.42, 0.44, 8), 1.9, 3.3 - 0.6 * p.sway, (250, 206, 96))
    p.flag(0.82, -0.8, 3, 28, GREEN)


def barracks(p):
    wall = (170, 150, 112)
    p.shadow(0.44)
    p.box(-0.42, -0.38, 0, 0.42, 0.38, 13, wall)
    p.gable(-0.46, -0.42, 13, 0.46, 0.42, 25, GREEN, wall)
    p.left(0.38, -0.1, 0, 0.1, 9, (74, 60, 44))
    p.left(0.38, -0.34, 5, -0.2, 9, GLASS)
    p.left(0.38, 0.2, 5, 0.34, 9, GLASS)


def shipyard(p):
    pad(p)
    p.face([(-0.86, -0.1, 3), (0.93, -0.1, 3), (0.93, 0.86, 3), (-0.86, 0.86, 3)], WATER)
    p.box(-0.86, -0.86, 3, 0.7, -0.24, 17, (150, 160, 172))
    p.gable(-0.9, -0.9, 17, 0.74, -0.2, 27, BLUE, (150, 160, 172))
    # A hull on the stocks, and the crane over it.
    hull_at = [(-0.6, 0.2), (0.3, 0.2), (0.62, 0.4), (0.3, 0.6), (-0.6, 0.6)]
    p.face([(-0.6, 0.6, 3), (0.3, 0.6, 3), (0.3, 0.6, 12), (-0.6, 0.6, 12)], shade(RED, 0.82))
    p.face([(0.3, 0.6, 3), (0.58, 0.4, 3), (0.62, 0.4, 13), (0.3, 0.6, 12)], shade(RED, 0.6))
    p.face([(x, y, 12) for x, y in hull_at], (196, 176, 150))
    p.line((-0.72, 0.1, 3), (-0.72, 0.1, 46), 2.6, GOLD)
    p.line((-0.72, 0.1, 44), (0.3, 0.4, 44), 2.2, GOLD)
    p.line((0.1, 0.34, 44), (0.1, 0.34, 20), 0.9, (60, 60, 60))


def dock(p):
    p.shadow(0.46)
    p.face([(-0.46, -0.46), (0.46, -0.46), (0.46, 0.46), (-0.46, 0.46)], WATER)
    p.box(-0.46, -0.46, 0, 0.46, -0.12, 6, (150, 150, 140))
    p.box(-0.46, -0.12, 0, -0.22, 0.46, 6, WOOD)
    p.box(-0.38, -0.4, 6, 0.0, -0.18, 16, BLUE)
    p.left(-0.18, -0.28, 6, -0.12, 13, (50, 60, 76))
    p.line((0.26, -0.3, 6), (0.26, -0.3, 30), 2.2, GOLD)
    p.line((0.26, -0.3, 29), (0.26, 0.26, 29), 1.8, GOLD)
    p.line((0.26, 0.16, 29), (0.26, 0.16, 13), 0.9, (60, 60, 60))
    p.box(0.17, 0.07, 6, 0.35, 0.25, 13, RED)


def airfield(p):
    pad(p, (128, 140, 104))
    p.face([(-0.93, -0.14, 3), (0.93, -0.14, 3), (0.93, 0.5, 3), (-0.93, 0.5, 3)], (84, 88, 94))
    for x in (-0.8, -0.44, -0.08, 0.28, 0.64):
        p.line((x, 0.18, 3), (x + 0.18, 0.18, 3), 1.6, WHITE)
    p.box(-0.86, -0.84, 3, 0.1, -0.34, 14, (170, 174, 184))
    windows_left = ((-0.76, -0.56), (-0.48, -0.28), (-0.2, 0.0))
    for a, b in windows_left:
        p.left(-0.34, a, 7, b, 11, GLASS)
    p.box(0.42, -0.76, 3, 0.7, -0.48, 30, STONE)
    p.box(0.34, -0.84, 30, 0.78, -0.4, 39, GLASS)
    p.box(0.32, -0.86, 39, 0.8, -0.38, 42, GREY)
    p.flag(-0.76, 0.76, 3, 18, (232, 130, 50))


def hangar(p):
    p.shadow(0.45)
    p.box(-0.44, -0.42, 0, 0.44, 0.42, 4, (150, 154, 164))
    p.vault(-0.44, -0.42, 4, 0.44, 0.42, 21, GREY, (170, 174, 184))
    p.right(0.44, -0.26, 0, 0.26, 15, (52, 58, 70))
    p.right(0.44, -0.02, 0, 0.02, 15, (96, 102, 116))


def hospital(p):
    pad(p)
    p.box(-0.82, -0.82, 3, 0.8, 0.8, 14, WHITE)
    windows(p, -0.76, 0.8, 0.8, 7, 6, high=4)
    p.box(-0.6, -0.6, 14, 0.36, 0.36, 28, WHITE)
    windows(p, -0.56, 0.36, 0.36, 18, 3)
    for box in ((-0.2, -0.44, -0.04, 0.2), (-0.44, -0.2, 0.2, -0.04)):
        x0, y0, x1, y1 = box
        p.face([(x0, y0, 28), (x1, y0, 28), (x1, y1, 28), (x0, y1, 28)], RED)
    p.left(0.8, -0.14, 3, 0.14, 11, shade(RED, 0.9))


def repair_center(p):
    pad(p)
    wall = (176, 164, 146)
    p.box(-0.84, -0.84, 3, 0.36, 0.5, 18, wall)
    for i in range(3):
        x = -0.84 + i * 0.4
        p.face([(x, 0.5, 18), (x + 0.4, 0.5, 18), (x, 0.5, 28)], shade(wall, 0.82))
        p.face([(x, -0.84, 28), (x, 0.5, 28), (x + 0.4, 0.5, 18), (x + 0.4, -0.84, 18)], shade((206, 120, 62), 1.1))
    for a in (-0.7, -0.16):
        p.left(0.5, a, 3, a + 0.4, 14, (62, 66, 72))
        p.left(0.5, a, 12, a + 0.4, 14, GOLD)
    p.drum(0.62, -0.6, 3, 20, 0.17, STEEL)
    # A great spanner lying in the yard.
    p.line((0.0, 0.74, 4), (0.66, 0.74, 4), 3.4, (214, 218, 224))
    p.oval((0.7, 0.74, 4), 5.4, 3.4, (214, 218, 224))
    p.oval((0.75, 0.74, 4), 2.4, 1.5, (160, 160, 150))


def tech_center(p):
    pad(p, (176, 184, 190))
    p.box(-0.82, -0.82, 3, 0.82, 0.3, 17, (206, 212, 220))
    for i in range(5):
        p.left(0.3, -0.74 + i * 0.31, 7, -0.52 + i * 0.31, 13, (84, 170, 190))
    p.right(0.82, -0.7, 7, 0.18, 13, shade((84, 170, 190), 0.72))
    p.drum(-0.2, -0.26, 17, 21, 0.42, (206, 212, 220))
    x, y = p.at(-0.2, -0.26, 21)
    k = p.k
    p.draw.pieslice([x - 18 * k, y - 19 * k, x + 18 * k, y + 19 * k], 180, 360, fill=(84, 150, 176))
    p.oval((-0.2, -0.26, 21), 18, 9, (84, 150, 176))
    p.draw.pieslice([x - 13 * k, y - 16 * k, x + 4 * k, y + 8 * k], 180, 290, fill=(150, 206, 220))
    p.line((0.56, -0.5, 17), (0.56, -0.5, 42), 1.6, DARK)
    p.ball((0.56, -0.5, 43), 3, shade(RED, 1 + 0.35 * p.sway))
    for x in (-0.5, 0.1, 0.62):
        p.ball((x, 0.62, 8), 5, GRASS)


def command_center(p):
    pad(p)
    olive = (118, 124, 92)
    p.box(-0.84, -0.84, 3, 0.84, 0.84, 12, olive)
    p.left(0.84, -0.18, 3, 0.18, 10, (50, 52, 44))
    p.box(-0.5, -0.5, 12, 0.5, 0.5, 25, shade(olive, 1.08))
    p.left(0.5, -0.42, 17, 0.42, 21, GOLD)
    p.right(0.5, -0.42, 17, 0.42, 21, shade(GOLD, 0.72))
    p.drum(0, 0, 25, 27, 0.3, (90, 94, 74))
    p.oval((0, 0, 27), 9.5, 4.8, (212, 212, 196))
    p.oval((0, 0, 27), 7.6, 3.8, (90, 94, 74))
    p.line((-0.06, 0.06, 27), (0.06, -0.06, 27), 1.7, (212, 212, 196))
    p.flag(-0.68, -0.68, 12, 42, GOLD)
    p.line((0.7, -0.7, 12), (0.7, -0.7, 36), 1.2, DARK)


def communication_center(p):
    p.shadow(0.42)
    p.box(-0.4, -0.4, 0, 0.4, 0.4, 11, (176, 182, 186))
    p.left(0.4, -0.3, 4, 0.1, 8, GLASS)
    p.right(0.4, -0.3, 4, 0.3, 8, shade(GLASS, 0.72))
    # A dish on a mast, looking to the upper right.
    p.line((-0.02, 0, 11), (-0.02, 0, 24), 3, DARK)
    x, y = p.at(0.02, 0, 30)
    dish = Image.new("RGBA", p.image.size)
    k = p.k
    pen = ImageDraw.Draw(dish)
    pen.ellipse([x - 14 * k, y - 8 * k, x + 14 * k, y + 8 * k], fill=shade(WHITE, 0.72))
    pen.ellipse([x - 13 * k, y - 8 * k, x + 13 * k, y + 5 * k], fill=WHITE)
    pen.line([(x, y - k), (x, y - 13 * k)], fill=DARK, width=round(1.4 * k))
    pen.ellipse([x - 2 * k, y - 15 * k, x + 2 * k, y - 11 * k], fill=shade(RED, 1 + 0.35 * p.sway))
    p.image.alpha_composite(dish.rotate(-28, Image.BICUBIC, center=(x, y)))


def special_force_center(p):
    pad(p, (112, 112, 108))
    black = (78, 80, 90)
    p.box(-0.84, -0.84, 3, 0.84, 0.84, 9, shade(black, 0.9))
    p.box(-0.7, -0.7, 9, 0.62, 0.62, 25, black)
    p.left(0.62, -0.6, 17, 0.52, 20, RED)
    p.right(0.62, -0.6, 17, 0.52, 20, shade(RED, 0.72))
    p.left(0.62, -0.2, 9, 0.14, 15, (30, 30, 34))
    star = []
    for i in range(10):
        reach = 0.44 if i % 2 == 0 else 0.18
        turn = math.pi * i / 5 - 3 * math.pi / 4
        star.append((-0.04 + reach * math.cos(turn), -0.04 + reach * math.sin(turn), 25))
    p.face(star, GOLD)
    for x, y in ((0.74, -0.74), (-0.74, 0.74)):
        p.box(x - 0.1, y - 0.1, 9, x + 0.1, y + 0.1, 28, shade(black, 1.15))
        p.box(x - 0.14, y - 0.14, 28, x + 0.14, y + 0.14, 32, RED)


def mint(p):
    p.shadow(0.42)
    p.box(-0.42, -0.42, 0, 0.42, 0.42, 3, STONE)
    p.box(-0.34, -0.34, 3, 0.34, 0.34, 16, shade(STONE, 0.92))
    for i in (-0.26, -0.06, 0.14):
        p.left(0.34, i, 3, i + 0.1, 16, WHITE)
        p.right(0.34, i, 3, i + 0.1, 16, shade(WHITE, 0.78))
    p.box(-0.4, -0.4, 16, 0.4, 0.4, 19, STONE)
    for z in (19, 22.5, 26):
        p.drum(0, 0, z, z + 3, 0.2, GOLD, 1.2)
    p.oval((0, 0, 29), 5, 2.5, GOLD)


# ---- Bandits, and what stands on the world map ----


def tents(p, cloth):
    for x, y in ((-0.18, -0.16), (0.16, 0.12)):
        top = (x, y, 21)
        p.face([(x - 0.24, y + 0.2, 0), (x + 0.22, y + 0.2, 0), top], shade(cloth, 0.95))
        p.face([(x + 0.22, y + 0.2, 0), (x + 0.22, y - 0.2, 0), top], shade(cloth, 0.62))
        p.face([(x - 0.06, y + 0.2, 0), (x + 0.07, y + 0.2, 0), (x, y + 0.12, 11)], shade(cloth, 0.25))
    p.flag(-0.18, -0.16, 20, 33, (40, 36, 36))


def bandits(p):
    p.shadow(0.42)
    tents(p, RED)


def islet(p, size=0.44):
    """The ground everything on the map stands on: sand, then grass."""
    p.oval((0, 0, -3), size * 45, size * 23, (50, 78, 96))
    p.oval((0, 0, -1), size * 43, size * 21, shade(SAND, 0.8))
    p.oval((0, 0, 1), size * 43, size * 21, SAND)
    p.oval((0, 0, 2), size * 34, size * 16, GRASS)


def pirates(p):
    # A ship under black sails.
    p.oval((0, 0, -1), 22 + 0.6 * p.sway, 9 + 0.3 * p.sway, (98, 150, 176))
    p.lift = 0.7 * p.sway
    p.face([(-0.36, 0.12, 0), (0.24, 0.12, 0), (0.28, 0.12, 9), (-0.42, 0.12, 13)], shade(WOOD, 0.75))
    p.face([(0.24, 0.12, 0), (0.4, 0, 0), (0.52, 0, 12), (0.28, 0.12, 9)], shade(WOOD, 0.55))
    p.face([(-0.42, 0.12, 13), (0.28, 0.12, 9), (0.52, 0, 12), (0.28, -0.12, 9), (-0.42, -0.12, 13)], shade(WOOD, 1.15))
    for x, high in ((-0.22, 38), (0.12, 34)):
        p.line((x, 0, 10), (x, 0, high), 1.7, shade(WOOD, 0.6))
        p.face([(x, -0.2, high - 3), (x, 0.2, high - 3), (x + 0.07, 0.24, 15), (x + 0.07, -0.24, 15)], (50, 48, 54))
    p.oval((-0.16, 0, 25), 3.2, 3, WHITE)
    p.line((-0.16, 0.05, 21), (-0.16, -0.05, 21), 2.2, WHITE)
    p.flag(-0.22, 0, 38, 46, RED)


def own_island(p):
    islet(p, 0.7)
    p.box(-0.3, -0.3, 2, 0.24, 0.24, 13, STONE)
    windows(p, -0.26, 0.24, 0.24, 6, 2, high=4)
    p.box(-0.32, -0.32, 13, 0.26, 0.26, 16, GOLD)
    p.flag(-0.06, -0.06, 16, 34, GOLD)
    p.ball((0.36, -0.2, 7), 4.4, GREEN)
    p.ball((-0.3, 0.36, 7), 4.4, GREEN)


def other_island(p):
    islet(p, 0.7)
    p.box(-0.3, -0.3, 2, 0.24, 0.24, 13, (168, 160, 152))
    windows(p, -0.26, 0.24, 0.24, 6, 2, high=4)
    p.box(-0.32, -0.32, 13, 0.26, 0.26, 16, RED)
    p.flag(-0.06, -0.06, 16, 34, RED)
    p.ball((0.36, -0.2, 7), 4.4, GREEN)


def gold_node(p):
    islet(p)
    p.face([(-0.3, 0.2, 1), (0.2, 0.2, 1), (0.02, 0, 21), (-0.18, -0.06, 18)], (136, 126, 116))
    p.face([(0.2, 0.2, 1), (0.28, -0.2, 1), (0.02, 0, 21)], (98, 90, 84))
    p.face([(-0.12, 0.2, 1), (0.06, 0.2, 1), (0.04, 0.17, 9), (-0.1, 0.17, 9)], (46, 40, 36))
    for x, y in ((0.2, 0.26), (0.3, 0.16), (0.27, 0.25)):
        p.ball((x, y, 3), 3.4, (240, 194, 70))


def food_node(p):
    islet(p)
    p.box(-0.28, -0.26, 1, 0.0, 0.0, 9, (186, 84, 60))
    p.gable(-0.3, -0.29, 9, 0.02, 0.03, 16, (150, 60, 46), (186, 84, 60))
    for i in range(4):
        y = 0.08 + i * 0.075
        for j in range(5):
            x = -0.22 + j * 0.1 - i * 0.03
            p.line((x, y, 2), (x, y, 8), 1.7, (230, 196, 84))
    for x, y in ((0.18, -0.22), (0.28, -0.08)):
        p.ball((x, y, 6), 4, (96, 150, 66))


def oil_node(p):
    islet(p)
    metal = (92, 78, 128)
    foot = ((-0.2, -0.2), (0.2, -0.2), (0.2, 0.2), (-0.2, 0.2))
    for x, y in foot:
        p.line((x, y, 1), (x * 0.2, y * 0.2, 31), 1.9, metal)
    for part, z in ((0.72, 11), (0.45, 21)):
        ring = [(x * part, y * part, z) for x, y in foot]
        for a, b in zip(ring, ring[1:] + ring[:1]):
            p.line(a, b, 1.4, metal)
    p.ball((0, 0, 33), 3, (150, 110, 214))
    p.oval((0.02, 0.02, 2), 5, 2.6, (40, 34, 52))
    p.drum(0.3, 0.12, 1, 8, 0.08, (150, 110, 214))


def crystal(p, x, y, high, wide, color):
    p.face([(x - wide, y + wide, 1), (x, y + wide * 0.5, high), (x, y + wide, 0)], shade(color, 1.25))
    p.face([(x, y + wide, 0), (x, y + wide * 0.5, high), (x + wide, y, 1)], shade(color, 0.8))


def gems_node(p):
    islet(p)
    cyan = (76, 196, 206)
    crystal(p, -0.14, -0.12, 20, 0.1, cyan)
    crystal(p, 0.12, -0.12, 24, 0.12, cyan)
    crystal(p, 0.0, 0.1, 15, 0.11, cyan)


def pearls_node(p):
    islet(p)
    shell = (226, 170, 176)
    p.oval((0, -0.06, 12), 13, 10, shade(shell, 0.85))
    for x in (-8, -4, 0, 4, 8):
        a, b = p.at(0, -0.06, 4), p.at(0, -0.06, 20 - abs(x) * 0.5)
        p.draw.line([a, (b[0] + x * p.k, b[1])], fill=shade(shell, 1.1), width=p.k)
    p.oval((0, 0.04, 5), 13, 5.5, shade(shell, 0.7))
    p.oval((0, 0.02, 7), 11.5, 4.2, (250, 226, 226))
    p.ball((0, 0.02, 10), 5, (248, 248, 252))


def plate(p):
    """The white plate under a number; the game tints and stretches it."""
    x, y = p.at(0, 0)
    k = p.k
    p.draw.rounded_rectangle([x - 14 * k, y - 8 * k, x + 14 * k, y + 8 * k], radius=8 * k, fill=(255, 255, 255))


def flash(p):
    """Where units merged; the game grows and fades it."""
    x, y = p.at(0, 0)
    for reach, width, color in ((34, 7, (255, 206, 92, 230)), (24, 4, (255, 250, 224, 255))):
        points = []
        for i in range(24):
            far = (reach if i % 6 == 0 else reach * 0.72) if i % 3 == 0 else width
            turn = math.tau * i / 24
            points.append((x + far * math.sin(turn) * p.k, y - far * math.cos(turn) * p.k))
        p.draw.polygon(points, fill=color)


def smoke(p):
    """Where a camp fell; the game raises, grows and fades it."""
    for x, y, radius, light in ((-15, 1, 10, 0.72), (14, 2, 11, 0.7), (-6, 10, 12, 0.84), (9, 13, 10, 0.88), (0, -1, 12, 0.8), (1, 21, 8, 0.95)):
        a, b = p.at(0, 0, y)
        k = p.k
        p.draw.ellipse(
            [a + (x - radius) * k, b - radius * k, a + (x + radius) * k, b + radius * k],
            fill=(*shade((222, 214, 204), light), 235),
        )


UNITS = [
    soldiers, gun_team, armored_car, tank, launcher, heavy_tank, mech,
    patrol_boat, frigate, cruiser, battleship, submarine, carrier,
    drone, helicopter, propeller, jet, bomber, stealth,
]  # fmt: skip
OTHERS = [
    hq, camp, barracks, shipyard, dock, airfield, hangar, hospital, repair_center,
    tech_center, command_center, communication_center, special_force_center, mint,
    bandits, pirates, own_island, other_island,
    gold_node, food_node, oil_node, gems_node, pearls_node,
    plate, flash, smoke,
]  # fmt: skip


def draw_sheet(frame):
    """Units in half cells: two rows from the front, two from behind."""
    wide, high = CELL_WIDTH * DETAIL, CELL_HEIGHT * DETAIL
    rows = 2 + -(-len(OTHERS) // COLUMNS)
    sheet = Image.new("RGBA", (COLUMNS * wide, rows * high))
    for index, picture in enumerate(UNITS):
        for turn, down in ((1, 0), (-1, 2)):
            pen = Pen(0.5, frame, index, turn)
            picture(pen)
            drawn = pen.finish()
            left, top, right, bottom = drawn.getbbox()
            fits = left > 0 and top > 0 and right < drawn.width and bottom < drawn.height
            assert fits, f"{picture.__name__} does not fit its half cell"
            row, column = divmod(index, COLUMNS * 2)
            sheet.paste(drawn, (column * wide // 2, (row + down) * high // 2))
    for index, picture in enumerate(OTHERS):
        pen = Pen(1, frame, index)
        picture(pen)
        row, column = divmod(index, COLUMNS)
        sheet.paste(pen.finish(), (column * wide, (row + 2) * high))
    path = Path(__file__).parent.parent / "assets" / f"atlas-{frame}.png"
    sheet.save(path, optimize=True)
    return f"{path}: {sheet.width}x{sheet.height}, {path.stat().st_size // 1024} KB"


def draw_icons():
    """Units, then the others up to the islands, trimmed and all as large."""
    pictures = [(picture, 0.5) for picture in UNITS]
    pictures += [(picture, 1) for picture in OTHERS[: OTHERS.index(other_island) + 1]]
    sheet = Image.new("RGBA", (COLUMNS * ICON, -(-len(pictures) // COLUMNS) * ICON))
    for index, (picture, scale) in enumerate(pictures):
        pen = Pen(scale, 0, index)
        picture(pen)
        drawn = pen.finish()
        drawn = drawn.crop(drawn.getbbox())
        # A pixel is left free all round, so that neighbours never show.
        by = (ICON - 2) / max(drawn.size)
        size = [max(1, round(side * by)) for side in drawn.size]
        drawn = drawn.resize(size, Image.Resampling.LANCZOS)
        row, column = divmod(index, COLUMNS)
        corner = (column * ICON + (ICON - size[0]) // 2, row * ICON + (ICON - size[1]) // 2)
        sheet.paste(drawn, corner)
    path = Path(__file__).parent.parent / "assets" / "icons.png"
    sheet.save(path, optimize=True)
    return f"{path}: {sheet.width}x{sheet.height}, {path.stat().st_size // 1024} KB"


if __name__ == "__main__":
    print(draw_icons())
    with ProcessPoolExecutor(FRAMES) as pool:
        for line in pool.map(draw_sheet, range(FRAMES)):
            print(line)
