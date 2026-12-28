#!/usr/bin/env python3
"""Generate the speaker portraits: a pixel head and shoulders, no background.

The game draws the picture frame and what is behind the face from the active UI
theme, so a portrait brings neither.

The base game's faces write under `assets/base/portraits/`; their SVG sources
live in `art/portraits/`. A mod that ships faces of its own writes them under
its own asset tree.

Three casts live here. The tutorial voices - the salvage chief, the ship's
voice, the harbour master, the merchant and the escort captain - are drawn for
the three tutorial stories. The training range's two voices - the player and Range
Control - are drawn for the game and nowhere else. The season one crew are
drawn FROM THE STORY: every skin, hair, coat and trim colour below is read out
of `nova_illustration.colors`, the same palette `gen-lore-portraits.py` renders
the encyclopedia portrait studies with, so a character who is repainted in the
book is repainted in the dialogue box by rerunning this script. What changes
between the two is the medium, not the person: 24 hard pixels a side instead of
a 600x720 study.
"""

from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from nova_illustration.colors import ELENA, JONAH, LEILA, NADIA, RINA, SAMIR, TOMAS
SOURCE_DIR = ROOT / "art" / "portraits"
BASE_DIR = ROOT / "assets" / "base" / "portraits"

GREEN = "#55d68b"
BRIGHT = "#c0ffd4"
DARK = "#183426"
BLUE = "#5fb7e0"


def rect(x: int, y: int, w: int, h: int, fill: str) -> str:
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}"/>'


def polygon(points: str, fill: str) -> str:
    return f'<polygon points="{points}" fill="{fill}"/>'


def person(
    skin: str,
    shadow: str,
    hair: str,
    uniform: str,
    uniform_shadow: str,
    eyes: str = BRIGHT,
) -> list[str]:
    return [
        rect(6, 25, 20, 4, uniform_shadow),
        rect(8, 22, 16, 6, uniform),
        polygon("8,22 12,20 20,20 24,22 21,25 11,25", uniform),
        rect(13, 19, 6, 4, shadow),
        rect(11, 8, 10, 12, skin),
        rect(10, 10, 2, 7, shadow),
        rect(20, 10, 2, 7, shadow),
        rect(12, 11, 3, 2, DARK),
        rect(17, 11, 3, 2, DARK),
        rect(13, 11, 1, 1, eyes),
        rect(18, 11, 1, 1, eyes),
        rect(15, 13, 2, 4, shadow),
        rect(14, 17, 4, 1, DARK),
        rect(15, 18, 3, 1, skin),
        rect(11, 7, 10, 2, hair),
    ]


# --- the season one crew -----------------------------------------------------
#
# One builder each, all through `crew()`. The small grid can hold about
# three facts about a face, so each portrait spends them on what the story
# already uses to tell these people apart at a glance: Rina's orange work coat,
# Samir's glasses, Leila's hair, Tomas's grey, Nadia's headset, Elena's
# jade collar.
# Everything else - skin, shadow, coat, trim - is the book's own colour.

def crew(
    palette,
    hair_shapes: list[str],
    extras: list[str] | None = None,
) -> list[str]:
    """One speaker: the shared head and this face's own marks.

    `hair_shapes` replaces the default cap so a silhouette reads before a
    feature does, and `extras` draws last so glasses and collars sit on top of
    the face rather than under it.
    """
    shapes = person(
        palette["skin"],
        palette["shadow"],
        palette["hair"],
        palette["coat"],
        palette["coat_shadow"],
        eyes=palette["eye"],
    )
    shapes += hair_shapes
    shapes.append(rect(13, 20, 6, 1, palette["shirt"]))
    shapes += extras or []
    return shapes


def jonah() -> list[str]:
    """The captain: a short crop, three days of stubble, and a collar bar."""
    return crew(
        JONAH,
        [
            rect(11, 6, 10, 3, JONAH["hair"]),
            rect(10, 7, 1, 3, JONAH["hair"]),
            rect(21, 7, 1, 3, JONAH["hair"]),
        ],
        [
            rect(11, 16, 3, 3, JONAH["stubble"]),
            rect(18, 16, 3, 3, JONAH["stubble"]),
            rect(13, 19, 6, 1, JONAH["stubble"]),
            rect(14, 17, 4, 1, DARK),
            rect(15, 18, 3, 1, JONAH["skin"]),
            rect(10, 22, 4, 1, JONAH["coat_light"]),
            rect(18, 22, 4, 1, JONAH["coat_light"]),
        ],
    )


def leila() -> list[str]:
    """The chief engineer: the volume of hair the study gives her, and pockets."""
    return crew(
        LEILA,
        [
            rect(9, 4, 14, 5, LEILA["hair"]),
            rect(8, 7, 2, 9, LEILA["hair"]),
            rect(22, 7, 2, 9, LEILA["hair"]),
            rect(10, 6, 5, 1, LEILA["hair_line"]),
        ],
        [
            rect(9, 23, 4, 3, LEILA["coat_light"]),
            rect(19, 23, 4, 3, LEILA["coat_light"]),
            rect(10, 24, 2, 1, LEILA["coat_shadow"]),
            rect(20, 24, 2, 1, LEILA["coat_shadow"]),
        ],
    )


def tomas() -> list[str]:
    """The pilot: hair going grey at the temples, and a flight collar zip."""
    return crew(
        TOMAS,
        [
            rect(11, 6, 10, 3, TOMAS["hair"]),
            rect(10, 7, 1, 4, TOMAS["hair_line"]),
            rect(21, 7, 1, 4, TOMAS["hair_line"]),
            rect(11, 6, 4, 1, TOMAS["hair_line"]),
        ],
        [
            rect(15, 21, 2, 7, TOMAS["coat_light"]),
            rect(9, 24, 3, 1, TOMAS["coat_light"]),
            rect(20, 24, 3, 1, TOMAS["coat_light"]),
        ],
    )


def rina() -> list[str]:
    """Work operations: braided hair, and the one orange coat in the chapter."""
    return crew(
        RINA,
        [
            rect(10, 5, 12, 4, RINA["hair"]),
            rect(12, 5, 1, 4, RINA["hair_line"]),
            rect(15, 5, 1, 4, RINA["hair_line"]),
            rect(18, 5, 1, 4, RINA["hair_line"]),
            rect(9, 8, 1, 4, RINA["hair"]),
            rect(22, 8, 1, 4, RINA["hair"]),
        ],
        [
            rect(8, 23, 5, 4, RINA["shirt"]),
            rect(19, 23, 5, 4, RINA["shirt"]),
            rect(15, 21, 2, 7, RINA["coat_light"]),
            rect(9, 24, 3, 1, RINA["coat_shadow"]),
            rect(20, 24, 3, 1, RINA["coat_shadow"]),
        ],
    )


def samir() -> list[str]:
    """Systems and first aid: the glasses first, the armband second."""
    return crew(
        SAMIR,
        [
            rect(10, 5, 12, 4, SAMIR["hair"]),
            rect(9, 7, 1, 4, SAMIR["hair"]),
            rect(22, 7, 1, 4, SAMIR["hair"]),
            rect(11, 5, 2, 1, SAMIR["hair_line"]),
            rect(16, 5, 2, 1, SAMIR["hair_line"]),
        ],
        [
            rect(11, 10, 5, 4, SAMIR["glasses"]),
            rect(16, 11, 1, 1, SAMIR["glasses"]),
            rect(17, 10, 5, 4, SAMIR["glasses"]),
            rect(12, 11, 3, 2, DARK),
            rect(18, 11, 3, 2, DARK),
            rect(13, 11, 1, 1, SAMIR["eye"]),
            rect(19, 11, 1, 1, SAMIR["eye"]),
            rect(9, 23, 4, 1, BRIGHT),
            rect(10, 24, 2, 2, BRIGHT),
        ],
    )


def nadia() -> list[str]:
    """Gantry's mate: shoulder-length hair, a headset and a gold trim."""
    return crew(
        NADIA,
        [
            rect(10, 5, 12, 4, NADIA["hair"]),
            rect(9, 8, 2, 8, NADIA["hair"]),
            rect(21, 8, 2, 8, NADIA["hair"]),
            rect(11, 5, 6, 1, NADIA["hair_line"]),
        ],
        [
            rect(8, 22, 16, 1, NADIA["trim"]),
            rect(15, 23, 2, 5, NADIA["trim"]),
            rect(22, 9, 2, 6, GREEN),
            rect(23, 15, 1, 3, BLUE),
        ],
    )


def elena() -> list[str]:
    """Baikal's dispatcher: grey in the hair, and a jade collar."""
    return crew(
        ELENA,
        [
            rect(10, 5, 12, 4, ELENA["hair"]),
            rect(9, 6, 1, 5, ELENA["hair"]),
            rect(22, 6, 1, 5, ELENA["hair"]),
            rect(11, 5, 4, 1, ELENA["hair_light"]),
            rect(17, 6, 4, 1, ELENA["hair_light"]),
        ],
        [
            rect(11, 21, 4, 3, ELENA["coat_light"]),
            rect(17, 21, 4, 3, ELENA["coat_light"]),
            rect(13, 23, 6, 2, ELENA["shirt"]),
            rect(8, 26, 16, 1, BLUE),
        ],
    )


def player() -> list[str]:
    return [
        rect(7, 25, 18, 4, "#245c3d"),
        polygon("8,24 11,20 21,20 24,24 22,28 10,28", "#347951"),
        polygon("10,8 13,5 19,5 22,8 23,18 20,22 12,22 9,18", "#8fb69b"),
        polygon("11,9 13,7 19,7 21,9 21,16 19,19 13,19 11,16", "#0b2b1c"),
        rect(12, 10, 8, 5, "#123f2d"),
        polygon("12,10 20,10 18,12 13,12", GREEN),
        rect(13, 11, 4, 1, BRIGHT),
        rect(9, 11, 2, 6, GREEN),
        rect(21, 11, 2, 6, GREEN),
        rect(14, 22, 4, 5, DARK),
    ]


def range_control() -> list[str]:
    s = person("#8a7f55", "#5b5a3e", "#2b2f2a", "#2f6d8a", "#224d63")
    s += [
        rect(10, 7, 12, 2, "#2b2f2a"),
        rect(9, 8, 3, 5, "#2b2f2a"),
        rect(20, 8, 3, 5, "#2b2f2a"),
        rect(8, 9, 2, 8, GREEN),
        rect(22, 9, 2, 8, GREEN),
        rect(19, 16, 5, 1, GREEN),
        rect(23, 16, 1, 3, BRIGHT),
        rect(13, 23, 6, 1, BRIGHT),
        rect(10, 26, 12, 1, BLUE),
    ]
    return s


# --- the tutorial voices ------------------------------------------------------
#
# Five speakers of the three tutorial stories. Each has one outline no other
# face has, because over the TAB interface a face is only 84 px wide.


def adler() -> list[str]:
    """The salvage chief: a welding mask pushed up, and a heavy ochre coat."""
    s = person("#c08a62", "#8f6143", "#5a4a3a", "#b5832e", "#7a5518")
    s += [
        polygon("8,10 9,5 23,5 24,10 21,11 11,11", "#6f7a80"),
        rect(11, 6, 10, 3, "#1c2529"),
        rect(12, 7, 8, 1, "#f0b542"),
        rect(12, 12, 3, 1, DARK),
        rect(17, 12, 3, 1, DARK),
        rect(11, 16, 10, 4, "#5a4a3a"),
        rect(14, 17, 4, 1, DARK),
        rect(6, 23, 4, 6, "#d6a347"),
        rect(22, 23, 4, 6, "#d6a347"),
    ]
    return s


def wick() -> list[str]:
    """The ship's own voice: a square machine head with one amber eye."""
    return [
        rect(9, 25, 14, 4, "#3a4146"),
        rect(13, 21, 6, 5, "#272d31"),
        rect(7, 9, 18, 13, "#8b969c"),
        rect(7, 20, 18, 2, "#5d676d"),
        rect(5, 12, 2, 6, "#5d676d"),
        rect(25, 12, 2, 6, "#5d676d"),
        rect(10, 11, 12, 7, "#1a2023"),
        rect(14, 12, 4, 5, "#e8912d"),
        rect(15, 13, 2, 3, "#ffe0a3"),
        rect(20, 6, 1, 3, "#5d676d"),
        rect(19, 5, 3, 2, "#e8912d"),
        rect(11, 19, 10, 1, "#1a2023"),
    ]


def ines() -> list[str]:
    """The harbour master: a high white bun, and a wide red shawl."""
    s = person("#d8a988", "#a97a5e", "#e4e6e2", "#a8323a", "#74202a")
    s += [
        rect(12, 5, 8, 3, "#e4e6e2"),
        rect(13, 5, 6, 1, "#ffffff"),
        rect(9, 7, 14, 3, "#e4e6e2"),
        rect(9, 9, 2, 5, "#c3c8c4"),
        rect(21, 9, 2, 5, "#c3c8c4"),
        polygon("4,29 6,22 12,20 16,25 20,20 26,22 28,29", "#a8323a"),
        polygon("12,20 16,25 20,20 18,20 16,22 14,20", "#e06a5c"),
        rect(9, 15, 1, 2, "#f0c04a"),
        rect(22, 15, 1, 2, "#f0c04a"),
    ]
    return s


def marlow() -> list[str]:
    """The merchant: a wide hat over a dark face, and a plum coat."""
    s = person("#7a4e35", "#573524", "#2a1b16", "#6c3f7d", "#472754")
    s += [
        rect(5, 8, 22, 2, "#3f2549"),
        rect(10, 5, 12, 3, "#56326a"),
        rect(10, 7, 12, 1, "#e2b64c"),
        rect(12, 16, 8, 1, "#2a1b16"),
        polygon("12,20 16,28 20,20", "#e9dcc0"),
        rect(15, 23, 2, 2, "#e2b64c"),
    ]
    return s


def sade() -> list[str]:
    """The escort captain: a tall crest of teal hair, and a pale scarf."""
    s = person("#a06a48", "#744930", "#a06a48", "#2b3550", "#1a2136")
    s += [
        polygon("13,9 13,5 19,5 20,7 19,9", "#2fc4b2"),
        rect(15, 5, 2, 4, "#8df0e2"),
        rect(18, 9, 1, 5, "#e8d9c4"),
        rect(9, 20, 14, 3, "#e6e9ec"),
        rect(19, 22, 4, 6, "#e6e9ec"),
        rect(19, 26, 4, 1, "#2fc4b2"),
        rect(7, 24, 5, 2, "#2fc4b2"),
    ]
    return s


PORTRAITS = {
    "player": (BASE_DIR, player),
    "range-control": (BASE_DIR, range_control),
    "jonah": (BASE_DIR, jonah),
    "leila": (BASE_DIR, leila),
    "tomas": (BASE_DIR, tomas),
    "rina": (BASE_DIR, rina),
    "samir": (BASE_DIR, samir),
    "nadia": (BASE_DIR, nadia),
    "elena": (BASE_DIR, elena),
    "adler": (BASE_DIR, adler),
    "wick": (BASE_DIR, wick),
    "ines": (BASE_DIR, ines),
    "marlow": (BASE_DIR, marlow),
    "sade": (BASE_DIR, sade),
}


def svg(shapes: list[str]) -> str:
    body = "\n  ".join(shapes)
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="480" height="480" '
        # The shoulders end on the bottom edge, so they stand on the frame.
        'viewBox="4 5 24 24" shape-rendering="crispEdges">\n  '
        + body
        + "\n</svg>\n"
    )


def main() -> None:
    SOURCE_DIR.mkdir(parents=True, exist_ok=True)
    for name, (asset_dir, build) in PORTRAITS.items():
        asset_dir.mkdir(parents=True, exist_ok=True)
        source = SOURCE_DIR / f"{name}.svg"
        output = asset_dir / f"{name}.png"
        source.write_text(svg(build()), encoding="utf-8")
        subprocess.run(
            ["magick", "-background", "none", str(source), str(output)],
            check=True,
        )
        print(output.relative_to(ROOT))


if __name__ == "__main__":
    main()
