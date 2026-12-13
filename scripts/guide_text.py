#!/usr/bin/env python3
"""Convert frozen guide HTML bodies to the committed Markdown guide text.

The input HTML is generated, small, and uses only headings, paragraphs and
simple tables. This module deliberately uses only the standard library so the
corpus equality test runs in the script-test environment.
"""

from __future__ import annotations

import argparse
import json
import re
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path
from typing import Iterable, Iterator

ROOT = Path(__file__).resolve().parents[1]
INVENTORY = ROOT / "html-frozen" / "inventory.json"

VOID_TAGS = {
    "area",
    "base",
    "br",
    "col",
    "embed",
    "hr",
    "img",
    "input",
    "link",
    "meta",
    "param",
    "source",
    "track",
    "wbr",
}
CONTAINER_TAGS = {"body", "div", "section"}
BLOCK_TAGS = {"h1", "h2", "h3", "h4", "h5", "h6", "p", "table", "a"}


@dataclass
class Node:
    tag: str
    attrs: dict[str, str] = field(default_factory=dict)
    children: list["Node | str"] = field(default_factory=list)


class TreeParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.root = Node("document")
        self.stack = [self.root]

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        node = Node(tag, {name: value or "" for name, value in attrs})
        self.stack[-1].children.append(node)
        if tag not in VOID_TAGS:
            self.stack.append(node)

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        node = Node(tag, {name: value or "" for name, value in attrs})
        self.stack[-1].children.append(node)

    def handle_endtag(self, tag: str) -> None:
        for index in range(len(self.stack) - 1, 0, -1):
            if self.stack[index].tag == tag:
                del self.stack[index:]
                return

    def handle_data(self, data: str) -> None:
        if data:
            self.stack[-1].children.append(data)


def parse_html(html: str) -> Node:
    parser = TreeParser()
    parser.feed(html)
    parser.close()
    return parser.root


def first_tag(node: Node, tag: str) -> Node | None:
    if node.tag == tag:
        return node
    for child in node.children:
        if isinstance(child, Node):
            found = first_tag(child, tag)
            if found is not None:
                return found
    return None


def raw_text(node: Node) -> str:
    parts: list[str] = []
    for child in node.children:
        if isinstance(child, str):
            parts.append(child)
        else:
            parts.append(raw_text(child))
    return "".join(parts)


def clean_text(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def node_text(node: Node) -> str:
    return clean_text(raw_text(node))


def colspan(node: Node) -> int:
    try:
        return max(1, int(node.attrs.get("colspan", "1")))
    except ValueError:
        return 1


def table_rows(table: Node) -> list[list[tuple[str, int]]]:
    rows: list[list[tuple[str, int]]] = []
    for row in (child for child in table.children if isinstance(child, Node) and child.tag == "tr"):
        cells: list[tuple[str, int]] = []
        for cell in row.children:
            if isinstance(cell, Node) and cell.tag in {"td", "th"}:
                cells.append((node_text(cell), colspan(cell)))
        rows.append(cells)
    return rows


Block = tuple[str, Node]


def iter_blocks(node: Node, path: str) -> Iterator[Block]:
    for child in node.children:
        if isinstance(child, str):
            if child.strip():
                raise ValueError(f"{path}: stray text inside {node.tag}: {child.strip()[:40]!r}")
            continue
        if child.tag in CONTAINER_TAGS:
            yield from iter_blocks(child, path)
        elif child.tag in BLOCK_TAGS:
            yield child.tag, child
        elif child.tag in {"head", "html"}:
            continue
        else:
            raise ValueError(f"{path}: unsupported block tag <{child.tag}> inside <{node.tag}>")


def guide_blocks(html: str, path: str) -> list[Block]:
    document = parse_html(html)
    body = first_tag(document, "body")
    if body is None:
        raise ValueError(f"{path}: no body")
    return list(iter_blocks(body, path))


def escape_literal(text: str, *, table_cell: bool = False) -> str:
    """Escape every Markdown construct the source does not mean.

    The source guide HTML has no emphasis or Markdown list markup: bullets and
    numbers are already part of its paragraphs. Escaping keeps the rendered
    words literal while the heading/table structure remains Markdown.
    """

    text = text.replace("\\", "\\\\")
    for char in "`*_[]<>":
        text = text.replace(char, "\\" + char)
    if table_cell:
        text = text.replace("|", "\\|")
    text = re.sub(r"^#", r"\\#", text)
    text = re.sub(r"^([+-])(?=\s)", r"\\\1", text)
    text = re.sub(r"^(\d{1,9})([.)])", r"\1\\\2", text)
    text = re.sub(r"^>", r"\\>", text)
    return text


def markdown_table(table: Node) -> str:
    source_rows = table_rows(table)
    expanded: list[list[str]] = []
    for row in source_rows:
        cells: list[str] = []
        for text, span in row:
            cells.append(escape_literal(text, table_cell=True) if text else "")
            cells.extend([""] * (span - 1))
        expanded.append(cells)
    width = max((len(row) for row in expanded), default=0)
    if width == 0:
        return ""
    expanded = [row + [""] * (width - len(row)) for row in expanded]

    def line(row: Iterable[str]) -> str:
        return "| " + " | ".join(row) + " |"

    lines = [line(expanded[0]), line(["---"] * width)]
    lines.extend(line(row) for row in expanded[1:])
    return "\n".join(lines)


def markdown_guide(html: str, path: str = "<guide>") -> str:
    blocks: list[str] = []
    for tag, node in guide_blocks(html, path):
        if tag in {"h1", "h2", "h3", "h4", "h5", "h6"}:
            level = int(tag[1])
            text = node_text(node)
            if text:
                blocks.append("#" * level + " " + escape_literal(text))
        elif tag == "table":
            table = markdown_table(node)
            if table:
                blocks.append(table)
        else:
            text = node_text(node)
            if text:
                blocks.append(escape_literal(text))
    return "\n\n".join(blocks).rstrip() + "\n"


def html_plain_blocks(html: str, path: str = "<guide>") -> list[str]:
    """The guide body's text units in reading order, with table cells as units."""

    units: list[str] = []
    for tag, node in guide_blocks(html, path):
        if tag == "table":
            for row in table_rows(node):
                units.extend(text for text, _span in row if text)
        else:
            text = node_text(node)
            if text:
                units.append(text)
    return units


def markdown_unescape(text: str) -> str:
    return re.sub(r"\\([\\`*_{}\[\]()#+\-.!|>])", r"\1", text)


def split_table_row(line: str) -> list[str]:
    if not (line.startswith("|") and line.endswith("|")):
        raise ValueError("not a Markdown table row")
    cells: list[str] = []
    current: list[str] = []
    escaped = False
    for char in line[1:-1]:
        if escaped:
            current.append("\\" + char)
            escaped = False
        elif char == "\\":
            escaped = True
        elif char == "|":
            cells.append(markdown_unescape("".join(current).strip()))
            current = []
        else:
            current.append(char)
    cells.append(markdown_unescape("".join(current).strip()))
    return cells


def is_table_separator(line: str) -> bool:
    return bool(re.fullmatch(r"\s*\|(?:\s*:?-+:?\s*\|)+\s*", line))


def markdown_plain_blocks(markdown: str) -> list[str]:
    """Text units of the restricted Markdown format written by markdown_guide."""

    units: list[str] = []
    for raw_line in markdown.splitlines():
        line = raw_line.strip()
        if not line or is_table_separator(line):
            continue
        heading = re.match(r"^(#{1,6})\s+(.*)$", line)
        if heading:
            text = markdown_unescape(heading.group(2).strip())
            if text:
                units.append(text)
        elif line.startswith("|") and line.endswith("|"):
            units.extend(cell for cell in split_table_row(line) if cell)
        else:
            text = markdown_unescape(line)
            if text:
                units.append(text)
    return units


def inventory_entries() -> list[dict[str, object]]:
    data = json.loads(INVENTORY.read_text(encoding="utf-8"))
    bundles = data.get("bundles")
    if not isinstance(bundles, list):
        raise ValueError("html-frozen inventory has no bundles list")
    return bundles


def convert_all(root: Path = ROOT) -> list[Path]:
    written: list[Path] = []
    for entry in inventory_entries():
        frozen_slug = str(entry["frozen_slug"])
        form_id = str(entry["form_id"])
        files = entry.get("files", [])
        html_path = root / "html-frozen" / frozen_slug / "guide.html"
        markdown_path = root / "rules" / "forms" / form_id / "guide.md"
        if "guide.html" in files:
            html = html_path.read_text(encoding="utf-8")
            markdown = markdown_guide(html, str(html_path))
            markdown_path.write_text(markdown, encoding="utf-8")
            written.append(markdown_path)
        elif markdown_path.exists():
            raise ValueError(f"{markdown_path}: guide.md without a guide.html source")
    return written


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["convert"], nargs="?", default="convert")
    args = parser.parse_args()
    if args.command == "convert":
        written = convert_all()
        print(f"converted {len(written)} guide.md files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
