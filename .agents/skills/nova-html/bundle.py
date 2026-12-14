#!/usr/bin/env python3
"""Build a standalone Nova report from the report.html template."""

import argparse
import base64
import html
import re
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit


POLICY = (
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; '
    "script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; "
    'font-src data:; base-uri \'none\'; form-action \'none\'">'
)
CSS_TAG = '<link rel="stylesheet" href="report.css">'
JS_START = '<script src="report.js">'
JS_TAG = JS_START + '</script>'
IMAGE_TYPES = {
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".webp": "image/webp",
    ".svg": "image/svg+xml",
}


def data_url(path, media_type):
    return f"data:{media_type};base64," + base64.b64encode(path.read_bytes()).decode("ascii")


def image_url(folder, src):
    if src.startswith("data:image/"):
        return src
    url = urlsplit(src)
    relative = Path(unquote(url.path))
    if not url.path or url.scheme or url.netloc or url.query or url.fragment or relative.is_absolute():
        raise ValueError(f"use a local relative image path: {src}")
    path = (folder / relative).resolve()
    if not path.is_relative_to(folder):
        raise ValueError(f"image is outside the source folder: {src}")
    media_type = IMAGE_TYPES.get(path.suffix.lower())
    if media_type is None:
        raise ValueError(f"unsupported image format: {src}")
    return data_url(path, media_type)


class Images(HTMLParser):
    def __init__(self, source, folder):
        super().__init__(convert_charrefs=False)
        self.folder = folder
        self.line_starts = [0, *(m.end() for m in re.finditer("\n", source))]
        self.replacements = []
        self.feed(source)
        self.close()

    def handle_starttag(self, tag, attrs):
        raw = self.get_starttag_text()
        values = dict(attrs)
        if "srcset" in values or tag in {"source", "video", "audio", "object", "embed", "iframe", "base"}:
            raise ValueError(f"unsupported template resource: <{tag}>")
        if (tag == "link" and raw != CSS_TAG) or ("src" in values and tag not in {"img", "script"}):
            raise ValueError(f"unsupported template resource: <{tag}>")
        if tag == "script" and "src" in values and raw != JS_START:
            raise ValueError("only the template report.js can be inlined")
        if tag != "img":
            return
        src = values.get("src")
        if not src or len(attrs) != len(values):
            raise ValueError("each image needs one nonempty src and no duplicate attributes")
        values["src"] = image_url(self.folder, src)
        encoded = "".join(f' {key}="{html.escape(value, quote=True)}"' if value is not None else f" {key}"
                          for key, value in values.items())
        line, column = self.getpos()
        start = self.line_starts[line - 1] + column
        self.replacements.append((start, start + len(raw), f"<img{encoded}>"))


def replace_once(source, marker, value):
    if source.count(marker) != 1:
        raise ValueError(f"expected exactly one template marker: {marker}")
    return source.replace(marker, value, 1)


def bundle(path, game_font):
    folder = path.resolve().parent
    source = path.read_text(encoding="utf-8")
    for start, end, value in reversed(Images(source, folder).replacements):
        source = source[:start] + value + source[end:]

    css = (folder / "report.css").read_text(encoding="utf-8")
    js = (folder / "report.js").read_text(encoding="utf-8")
    if re.search(r"</style\b|@import\b|url\s*\(", css, re.IGNORECASE) or re.search(r"</script\b", js, re.IGNORECASE):
        raise ValueError("shared CSS must not load other resources; CSS and JS must be safe to inline")

    notice = ""
    if game_font:
        root = Path(__file__).resolve().parents[3]
        font = data_url(root / "assets/fonts/SGr-IosevkaTerm-Medium.ttf", "font/ttf")
        license_text = (root / "credits/licenses/Iosevka_OFL-1.1.md").read_text(encoding="utf-8")
        notice = f"<!-- Embedded Nova font:\n{license_text}\n-->\n"
        css = ('@font-face { font-family: "Nova Report Mono"; '
               f'src: url("{font}") format("truetype"); font-display: swap; }}\n' + css)

    source = replace_once(source, "<!-- standalone-policy -->", POLICY)
    source = replace_once(source, CSS_TAG, f"{notice}<style>\n{css}</style>")
    return replace_once(source, JS_TAG, f"<script>\n{js}</script>")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game-font", action="store_true", help="embed the project font and its OFL notice")
    parser.add_argument("source", type=Path, help="HTML source, next to report.css, report.js, and images")
    parser.add_argument("output", type=Path, help="new standalone HTML file")
    args = parser.parse_args()
    try:
        output = bundle(args.source, args.game_font)
        with args.output.open("x", encoding="utf-8") as handle:
            handle.write(output)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
