"""Compare dynamic print values by committed sheet cell.

The matcher iterates the same committed fillable cell list used by native fill.
For each cell it collects every oracle and native glyph whose ink center lies
inside the transformed cell box, reconstructs the full cell string (including
spaces implied by horizontal glyph gaps in text cells), and compares those full
strings. It never searches for a value elsewhere on the page. Ink outside every
committed cell is paired positionally and unmatched native or oracle glyphs are
reported as extra or missing. Money equivalences are limited to committed money
or split-cent fields: one trailing integer .00 form, or a ● in the declared
decimal position without realigning any other glyph.
"""

import argparse
import csv
import json
import math
import os
import re
import sys
from concurrent.futures import ProcessPoolExecutor, as_completed

import pymupdf as fitz

EXPECTED_PYMUPDF = "1.26.0"
if getattr(fitz, "__version__", None) != EXPECTED_PYMUPDF:
    raise RuntimeError(
        f"compare_values.py requires PyMuPDF {EXPECTED_PYMUPDF}, "
        f"got {getattr(fitz, '__version__', 'unknown')}"
    )

# Comb groups have wide physical separations; ordinary letter and word spacing
# in the print faces is much narrower. Splitting at this gap keeps TIN
# groups, RDO groups, branches, amounts and free text as separate candidates.
COMB_SPLIT_GAP_PT = 12.0
BASELINE_CLUSTER_PT = 2.2
PASS_DISTANCE_PT = 1.0


def norm(text):
    return "".join(text.split())


def repo_root():
    return os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def read_json_if_exists(path):
    if not os.path.exists(path):
        return None
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def transformed_rect(rect, matrix):
    a, b, c, d, e, f = matrix
    x = a * rect["x"] + c * rect["y"] + e
    y = b * rect["x"] + d * rect["y"] + f
    return {
        "x0": x,
        "y0": y,
        "x1": x + a * rect["w"] + c * rect["h"],
        "y1": y + b * rect["w"] + d * rect["h"],
    }


def load_money_writer_keys():
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "money_writer_keys.json")
    return read_json_if_exists(path) or {}


def normalized_rect(rect):
    return {
        "x0": min(rect["x0"], rect["x1"]),
        "y0": min(rect["y0"], rect["y1"]),
        "x1": max(rect["x0"], rect["x1"]),
        "y1": max(rect["y0"], rect["y1"]),
    }


def transformed_slot_rect(slot, matrix):
    return normalized_rect(transformed_rect(slot, matrix))


def transformed_comb_slots(cell, matrix, input_only=False):
    return [
        transformed_slot_rect(slot, matrix)
        for slot in cell.get("comb_slots") or []
        if not input_only or slot.get("input") is not None
    ]


def committed_decimal_slot_rect(cell, matrix):
    """Return the inputless decimal slot before two usable centavo slots."""
    slots = sorted(
        cell.get("comb_slots") or [], key=lambda slot: slot.get("index", -1)
    )
    for slot in slots:
        if slot.get("input") is not None:
            continue
        following = [
            item for item in slots if item.get("index", -1) > slot.get("index", -1)
        ]
        if len(following) >= 2 and all(
            item.get("input") is not None for item in following[:2]
        ):
            return transformed_slot_rect(slot, matrix)
    return None


def sheet_cell_regions(sheet):
    """Return committed fillable cell boxes in output-PDF coordinates.

    Money status and decimal positions come only from committed metadata:
    writer_cells.money_joins, or the checked-in money_writer_keys.json writer-key
    list for money combs not represented as joins. Comb slot shape never decides
    whether a cell is money.
    """
    entries = {}
    output_page = 0
    for paper in sheet.get("papers", []):
        for page in paper.get("pages", []):
            matrix = page.get("transform", [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
            for cell in page.get("cells", []):
                if cell.get("field_kind"):
                    entries[cell.get("id", "")] = {
                        "cell": cell,
                        "matrix": matrix,
                        "page": output_page,
                    }
            output_page += 1

    money_cell_ids = set()
    decimal_ranges = {}
    cent_ranges = {}
    for join in sheet.get("writer_cells", {}).get("money_joins", []):
        for cells in join.get("cells", []):
            ids = [
                cells.get(key)
                for key in ("peso_html_id", "cent_html_id", "decimal_html_id")
                if cells.get(key)
            ]
            money_cell_ids.update(ids)
            peso = entries.get(cells.get("peso_html_id"))
            cent = entries.get(cells.get("cent_html_id"))
            decimal = entries.get(cells.get("decimal_html_id"))
            if cent is not None:
                cent_slots = transformed_comb_slots(
                    cent["cell"], cent["matrix"], input_only=True
                )
                cent_ranges[cells.get("peso_html_id")] = cent_slots or [
                    transformed_slot_rect(cent["cell"], cent["matrix"])
                ]
            if decimal is not None:
                decimal_ranges[decimal["cell"]["id"]] = transformed_slot_rect(
                    decimal["cell"], decimal["matrix"]
                )
            elif peso is not None and cent is not None:
                committed_decimal = committed_decimal_slot_rect(
                    cent["cell"], cent["matrix"]
                )
                if committed_decimal is not None:
                    decimal_ranges[peso["cell"]["id"]] = committed_decimal
                else:
                    peso_rect = transformed_slot_rect(peso["cell"], peso["matrix"])
                    cent_rect = transformed_slot_rect(cent["cell"], cent["matrix"])
                    if peso_rect["x1"] <= cent_rect["x0"]:
                        decimal_ranges[peso["cell"]["id"]] = {
                            "x0": peso_rect["x1"],
                            "y0": max(peso_rect["y0"], cent_rect["y0"]),
                            "x1": cent_rect["x0"],
                            "y1": min(peso_rect["y1"], cent_rect["y1"]),
                        }

    explicit = load_money_writer_keys().get(sheet.get("slug", ""), {})
    for entry in entries.values():
        cell = entry["cell"]
        writer_key = cell.get("writer_key", "")
        if writer_key not in explicit:
            continue
        money_cell_ids.add(cell.get("id", ""))
        slots = cell.get("comb_slots") or []
        slot = next(
            (item for item in slots if item.get("index") == explicit[writer_key]), None
        )
        if slot is not None:
            decimal_ranges[cell.get("id", "")] = transformed_slot_rect(
                slot, entry["matrix"]
            )
            cent_ranges[cell.get("id", "")] = [
                transformed_slot_rect(item, entry["matrix"])
                for item in slots
                if item.get("index") in {explicit[writer_key] + 1, explicit[writer_key] + 2}
            ]

    grouped_ids = set()
    regions = []
    for join in sheet.get("writer_cells", {}).get("money_joins", []):
        for join_index, cells in enumerate(join.get("cells", [])):
            ids = [
                cells.get(key)
                for key in ("peso_html_id", "cent_html_id", "decimal_html_id")
                if cells.get(key) and cells.get(key) in entries
            ]
            if not ids:
                continue
            group_entries = [entries[cell_id] for cell_id in ids]
            pages = {entry["page"] for entry in group_entries}
            if len(pages) != 1:
                continue
            rects = [
                transformed_slot_rect(entry["cell"], entry["matrix"])
                for entry in group_entries
            ]
            grouped_ids.update(ids)
            peso_id = cells.get("peso_html_id")
            regions.append(
                {
                    "page": group_entries[0]["page"],
                    "id": peso_id or ids[0],
                    "writer_key": join.get("writer_key", ""),
                    "field_kind": "comb"
                    if any(entry["cell"].get("field_kind") == "comb" for entry in group_entries)
                    else "text",
                    "money": True,
                    "decimal_range": decimal_ranges.get(peso_id)
                    or decimal_ranges.get(cells.get("decimal_html_id")),
                    "cent_ranges": cent_ranges.get(peso_id, []),
                    "member_cells": ids,
                    "x0": min(rect["x0"] for rect in rects),
                    "y0": min(rect["y0"] for rect in rects),
                    "x1": max(rect["x1"] for rect in rects),
                    "y1": max(rect["y1"] for rect in rects),
                }
            )

    for cell_id, entry in entries.items():
        if cell_id in grouped_ids:
            continue
        cell = entry["cell"]
        rect = transformed_slot_rect(cell, entry["matrix"])
        regions.append(
            {
                "page": entry["page"],
                "id": cell_id,
                "writer_key": cell.get("writer_key", ""),
                "field_kind": cell.get("field_kind"),
                "money": cell_id in money_cell_ids,
                "decimal_range": decimal_ranges.get(cell_id),
                "cent_ranges": cent_ranges.get(cell_id, []),
                **rect,
            }
        )
    return regions


def artifact_sheet_scope(slug):
    """Return the committed sheet-cell scope used by the comparator."""
    sheet = read_json_if_exists(os.path.join(repo_root(), "sheets", f"{slug}.json"))
    if not sheet:
        return {"regions": []}
    return {"regions": sheet_cell_regions(sheet)}


def artifact_filled_sheet_scope(cell_scope_dir, stem, slug):
    """Return the exact filled cell layout emitted by the native generator.

    The sidecar is generated from the same ``FilledSheet`` as the native PDF,
    so continuation, band and overlay cells are compared as committed cells
    rather than as unscoped ink. Static sheet data remains the fallback for
    focused unit tests that do not run the generator.
    """
    if cell_scope_dir:
        sidecar = read_json_if_exists(os.path.join(cell_scope_dir, f"{stem}.cells.json"))
        if sidecar:
            return {"regions": sheet_cell_regions(sidecar)}
    return artifact_sheet_scope(slug)

def omitted_text_values(artifact):
    return list(dict.fromkeys(artifact.get("text_values_missing", [])))


def included_text_values(artifact):
    omitted = set(omitted_text_values(artifact))
    return [value for value in artifact["text_values"] if value not in omitted]


def numericish(text):
    return any(ch.isdigit() for ch in text) and not any(ch.isalpha() for ch in text)


def extract_segments(pdf_path):
    doc = fitz.open(pdf_path)
    segments = []
    for page_index, page in enumerate(doc):
        chars = []
        for block_index, block in enumerate(page.get_text("rawdict")["blocks"]):
            for block_line_index, line in enumerate(block.get("lines", [])):
                for span_index, span in enumerate(line.get("spans", [])):
                    source = (block_index, block_line_index, span_index)
                    for char_index, char in enumerate(span.get("chars", [])):
                        glyph = char["c"]
                        if glyph.isspace():
                            continue
                        x, y = char["origin"]
                        chars.append(
                            {
                                "c": glyph,
                                "x": x,
                                "y": y,
                                "bbox": tuple(char["bbox"]),
                                "source": source,
                                "source_index": char_index,
                            }
                        )
        chars.sort(key=lambda char: (char["y"], char["x"]))
        clusters = []
        for char in chars:
            if not clusters or abs(char["y"] - clusters[-1]["ymean"]) > BASELINE_CLUSTER_PT:
                clusters.append({"chars": [char], "ys": [char["y"]], "ymean": char["y"]})
            else:
                clusters[-1]["chars"].append(char)
                clusters[-1]["ys"].append(char["y"])
                clusters[-1]["ymean"] = sum(clusters[-1]["ys"]) / len(clusters[-1]["ys"])
        ordinal = 0
        for line_index, cluster in enumerate(clusters):
            ordered = sorted(cluster["chars"], key=lambda char: char["x"])
            current = []
            previous = None
            for char in ordered:
                if previous is not None and char["bbox"][0] - previous["bbox"][2] > COMB_SPLIT_GAP_PT:
                    if current:
                        segments.append(make_segment(current, page_index, ordinal, line_index))
                        ordinal += 1
                    current = []
                current.append(char)
                previous = char
            if current:
                segments.append(make_segment(current, page_index, ordinal, line_index))
                ordinal += 1
    doc.close()
    segments.sort(key=lambda seg: (seg["page"], seg["y"], seg["x"]))
    return segments


def make_segment(chars, page_index, ordinal, line_index):
    return {
        "page": page_index,
        "ordinal": ordinal,
        "line_index": line_index,
        "chars": chars,
        "seq": "".join(char["c"] for char in chars),
        "x": chars[0]["x"],
        "y": sum(char["y"] for char in chars) / len(chars),
    }


def occurrence(segment, start, length):
    selected = segment["chars"][start : start + length]
    return {
        "page": segment["page"],
        "ordinal": segment["ordinal"],
        "index": start,
        "x": selected[0]["x"],
        "end_x": max(char["bbox"][2] for char in selected),
        "y": sum(char["y"] for char in selected) / len(selected),
        "segment": segment["seq"],
        "chars": selected,
    }


# Extracted PDF text often omits space glyphs and adjacent input fields can
# therefore be concatenated in `seq`. Character classes alone cannot tell a
# token boundary from a comb digit in these runs. Boundary checks combine the
# value alphabet with the physical gap pattern: a same-pitch digit run is a
# continuation, while a visibly different gap ends the token.
def token_continuation(char, numeric_needle):
    if numeric_needle:
        return char.isdigit()
    return char.isalnum()


def char_gap(left, right):
    return right["bbox"][0] - left["bbox"][2]


def similar_gap(inner, boundary):
    return abs(inner - boundary) <= max(0.75, 0.25 * max(abs(inner), abs(boundary), 1.0))


def internally_continuous_numeric(segment, start, length, needle):
    if not numericish(needle) or length < 3:
        return True
    chars = segment["chars"]
    gaps = [
        char_gap(chars[index], chars[index + 1])
        for index in range(start, start + length - 1)
        if chars[index]["c"].isdigit() and chars[index + 1]["c"].isdigit()
    ]
    return all(similar_gap(left, right) for left, right in zip(gaps, gaps[1:]))


def geometric_continuation(segment, boundary_index, start, end, before):
    chars = segment["chars"]
    length = end - start
    if length < 2:
        return True
    if before:
        boundary_gap = char_gap(chars[boundary_index], chars[start])
        inner_gap = char_gap(chars[start], chars[start + 1])
    else:
        boundary_gap = char_gap(chars[end - 1], chars[boundary_index])
        inner_gap = char_gap(chars[end - 2], chars[end - 1])
    return similar_gap(inner_gap, boundary_gap)


def token_boundaries(segment, start, length, needle):
    sequence = segment["seq"]
    end = start + length
    numeric_needle = numericish(needle)
    if not internally_continuous_numeric(segment, start, length, needle):
        return False
    if start > 0 and token_continuation(sequence[start - 1], numeric_needle):
        if geometric_continuation(segment, start - 1, start, end, before=True):
            return False
    if end < len(sequence) and token_continuation(sequence[end], numeric_needle):
        if geometric_continuation(segment, end, start, end, before=False):
            return False
    return True



def whole_printed_token(segment, start, length):
    """Return the maximal ink-connected token around a direct printed hit.

    Proportional glyphs touch or nearly touch inside a token. Comb slots have a
    wider but uniform x advance, so the whole slot run is one token; a visibly
    larger advance is a field or word boundary. The comparison is deliberately
    token-wide rather than a probe-specific leading/trailing character check.
    """
    chars = segment["chars"]
    end = start + length
    advances = [
        chars[index + 1]["x"] - chars[index]["x"] for index in range(start, end - 1)
    ]
    positive_advances = [advance for advance in advances if advance > 0.5]
    pitch = median_number(positive_advances)
    inner_gaps = [
        char_gap(chars[index], chars[index + 1]) for index in range(start, end - 1)
    ]
    comb_like = bool(positive_advances) and all(
        similar_gap(pitch, advance) for advance in positive_advances
    ) and all(gap > 0.5 for gap in inner_gaps)

    def connected(left_index, right_index):
        gap = char_gap(chars[left_index], chars[right_index])
        if gap < 0.25:
            return True
        if not comb_like:
            return False
        advance = chars[right_index]["x"] - chars[left_index]["x"]
        return similar_gap(pitch, advance)

    left = start
    while left > 0 and connected(left - 1, left):
        left -= 1
    right = end
    while right < len(chars) and connected(right - 1, right):
        right += 1
    return "".join(char["c"] for char in chars[left:right])


def search_segments(candidates, needle):
    found = []
    for segment in candidates:
        sequence = segment["seq"]
        start = 0
        while True:
            index = sequence.find(needle, start)
            if index < 0:
                break
            if token_boundaries(segment, index, len(needle), needle):
                item = occurrence(segment, index, len(needle))
                item["whole_token"] = whole_printed_token(segment, index, len(needle))
                found.append(item)
            start = index + 1
    return found


def alnum_text(text):
    return "".join(char for char in text if char.isalnum())


def alnum_view(segment):
    chars = []
    dropped = []
    for raw_index, char in enumerate(segment["chars"]):
        if char["c"].isalnum():
            copied = dict(char)
            copied["punct_before"] = "".join(dropped)
            copied["raw_index"] = raw_index
            chars.append(copied)
            dropped = []
        else:
            dropped.append(char["c"])
    if not chars:
        return None
    view = dict(segment)
    view["chars"] = chars
    view["seq"] = "".join(char["c"] for char in chars)
    view["raw_seq"] = segment["seq"]
    view["trailing_punct"] = "".join(dropped)
    return view


SIGNIFICANT_NUMERIC_PUNCTUATION = set(".,%()+/")
SIGNIFICANT_BOUNDARY_SIGNS = set("+-")


def significant_punctuation(text, boundary=None):
    kept = []
    for char in text:
        if char in SIGNIFICANT_NUMERIC_PUNCTUATION:
            kept.append(char)
        elif char in SIGNIFICANT_BOUNDARY_SIGNS and boundary in {"leading", "trailing"}:
            kept.append(char)
    return "".join(kept)


def punctuation_positions(text):
    leading = ""
    internal = {}
    pending = ""
    alnum_index = 0
    for char in text:
        if char.isspace():
            continue
        if char.isalnum():
            filtered = significant_punctuation(
                pending, "leading" if alnum_index == 0 else None
            )
            if alnum_index == 0:
                leading = filtered
            else:
                internal[alnum_index] = filtered
            alnum_index += 1
            pending = ""
        else:
            pending += char
    trailing = significant_punctuation(pending, "trailing")
    return leading, internal, trailing


def candidate_punctuation(segment, start, length):
    chars = segment["chars"]
    end = start + length
    leading = significant_punctuation(chars[start].get("punct_before", ""), "leading")
    internal = {
        index - start: significant_punctuation(chars[index].get("punct_before", ""))
        for index in range(start + 1, end)
    }
    if end < len(chars):
        after = chars[end].get("punct_before", "")
        trailing = significant_punctuation(after)
    else:
        after = segment.get("trailing_punct", "")
        trailing = significant_punctuation(after, "trailing")
    return leading, internal, trailing, after


def punctuation_compatible(segment, start, length, original_needle):
    expected_leading, expected_internal, expected_trailing = punctuation_positions(
        original_needle
    )
    actual_leading, actual_internal, actual_trailing, _ = candidate_punctuation(
        segment, start, length
    )
    for index in range(1, length):
        if expected_internal.get(index, "") != actual_internal.get(index, ""):
            return False
    if expected_leading:
        if expected_leading != actual_leading:
            return False
    elif any(char in actual_leading for char in "+-("):
        return False
    if expected_trailing:
        return expected_trailing == actual_trailing
    if numericish(original_needle):
        return not actual_trailing
    return not any(char in actual_trailing for char in "%+-()")


def alphanumeric_end_boundary(segment, start, length, after_punctuation):
    chars = segment["chars"]
    end = start + length
    if end >= len(chars):
        return True
    if after_punctuation:
        return True
    if source_changed(chars[end - 1], chars[end]):
        return True
    boundary_gap = char_gap(chars[end - 1], chars[end])
    if boundary_gap < 2.0:
        return False
    if length < 2:
        return True
    inner_gap = char_gap(chars[end - 2], chars[end - 1])
    return not similar_gap(inner_gap, boundary_gap)


def source_changed(left, right):
    return left.get("source") != right.get("source")


def date_or_year_text(text):
    if not text.isdigit():
        return False
    if len(text) == 4:
        return 1900 <= int(text) <= 2199
    if len(text) in {6, 8}:
        month = int(text[:2])
        day = int(text[2:4])
        return 1 <= month <= 12 and 1 <= day <= 31
    return False


def digit_run_bounds(sequence, start, end):
    left = start
    while left > 0 and sequence[left - 1].isdigit():
        left -= 1
    right = end
    while right < len(sequence) and sequence[right].isdigit():
        right += 1
    return left, right


def printed_form_token(segment, start, length, needle, original_needle=None):
    """Accept a value in the printed input geometry without treating ordinary
    proportional substrings as independent tokens.

    WebKit prints many inputs letter-by-letter. PDF extraction removes the
    whitespace/comb separation but keeps the wide pitch, and table/browser input
    boundaries are still visible in the original text-span structure. Money may
    also be split either side of a preprinted decimal mark. The alphanumeric
    view only finds candidates: decimal/grouping punctuation, percent signs,
    signs and parentheses must agree with the source value, and alphanumeric
    candidates need a real end boundary. Those are printed forms of the value,
    not arbitrary substring permission.
    """
    if original_needle is None:
        original_needle = needle
    sequence = segment["seq"]
    chars = segment["chars"]
    end = start + length
    if not chars or end > len(chars):
        return False
    _, _, _, after_punctuation = candidate_punctuation(segment, start, length)
    if not punctuation_compatible(segment, start, length, original_needle):
        return False
    alphabetic_continuation = end < len(chars) and chars[end]["c"].isalpha()
    if (
        any(char.isalpha() for char in original_needle) or alphabetic_continuation
    ) and not alphanumeric_end_boundary(segment, start, length, after_punctuation):
        return False
    if token_boundaries(segment, start, length, needle):
        return True

    before = start > 0
    after = end < len(chars)
    start_unit = not before or source_changed(chars[start - 1], chars[start])
    end_unit = not after or source_changed(chars[end - 1], chars[end])
    punctuation_start = bool(chars[start].get("punct_before"))
    punctuation_end = bool(after and chars[end].get("punct_before"))
    punctuation_inside = any(
        chars[index + 1].get("punct_before") for index in range(start, end - 1)
    )

    inner_gaps = [
        char_gap(chars[index], chars[index + 1]) for index in range(start, end - 1)
    ]
    positive_gaps = [gap for gap in inner_gaps if gap > 0.5]
    wide_input = bool(positive_gaps) and (
        sorted(positive_gaps)[len(positive_gaps) // 2] >= 2.5 or max(positive_gaps) >= 8.0
    )
    uniform_comb = False
    if len(positive_gaps) >= max(1, min(2, len(inner_gaps) - 1)):
        median_gap = sorted(positive_gaps)[len(positive_gaps) // 2]
        uniform_comb = median_gap >= 4.0 and all(
            abs(gap - median_gap) <= 2.5 for gap in positive_gaps
        )

    if numericish(needle):
        if punctuation_inside or punctuation_start or punctuation_end:
            return True
        run_start, run_end = digit_run_bounds(sequence, start, end)
        run_length = run_end - run_start
        if uniform_comb and run_length >= 9 and len(needle) in {3, 4, 5, 9, 11, 12, 13, 14}:
            return True
        if uniform_comb and date_or_year_text(needle):
            return True
        if uniform_comb and len(needle) <= 2:
            relative = start - run_start
            run_text = sequence[run_start:run_end]
            # Date combs are one printed unit even when the manifest carries
            # their month/day atomic inputs separately (MM/DD/YYYY or MM/YYYY).
            if run_length in {6, 8} and relative in {0, 2, 4, 6}:
                return True
            # Extraction can append the following item number to an MM/YYYY
            # comb without a separating space; the date prefix is still the
            # printed unit.
            if (
                len(needle) == 2
                and relative == 0
                and len(run_text) >= 6
                and run_text[:6].isdigit()
                and 1 <= int(run_text[:2]) <= 12
                and 1900 <= int(run_text[2:6]) <= 2199
            ):
                return True
            # Some annual forms preprint or split the century digits, so the
            # two-digit year input is the suffix of a four-digit year comb.
            if (
                len(needle) == 2
                and len(run_text) >= 4
                and relative == 2
                and run_text[:4].isdigit()
                and 1900 <= int(run_text[:4]) <= 2199
                and needle == run_text[2:4]
            ):
                return True
        if inner_gaps and positive_gaps:
            median_gap = sorted(positive_gaps)[len(positive_gaps) // 2]
            if max(inner_gaps) >= 8.0 and max(inner_gaps) - median_gap >= 4.0:
                return True
        return bool(start_unit and end_unit and not before and not after)

    if start_unit:
        return True
    if wide_input or uniform_comb:
        return True
    return bool(punctuation_inside and start_unit and end_unit)


def search_printed_form_segments(candidates, needle, original_needle=None):
    found = []
    for original in candidates:
        segment = alnum_view(original)
        if segment is None:
            continue
        sequence = segment["seq"]
        start = 0
        while True:
            index = sequence.find(needle, start)
            if index < 0:
                break
            if printed_form_token(segment, index, len(needle), needle, original_needle):
                item = occurrence(segment, index, len(needle))
                raw_start = segment["chars"][index].get("raw_index")
                raw_end = segment["chars"][index + len(needle) - 1].get("raw_index")
                if isinstance(raw_start, int) and isinstance(raw_end, int):
                    item["whole_token"] = whole_printed_token(
                        original, raw_start, raw_end - raw_start + 1
                    )
                found.append(item)
            start = index + 1
    return found


def joined_line_segments(segments):
    grouped = {}
    for segment in segments:
        grouped.setdefault((segment["page"], segment["line_index"]), []).append(segment)
    lines = []
    for (page, line_index), parts in grouped.items():
        chars = []
        for part in sorted(parts, key=lambda item: item["x"]):
            chars.extend(part["chars"])
        chars.sort(key=lambda char: char["x"])
        if not chars:
            continue
        lines.append(
            {
                "page": page,
                "ordinal": 100000 + line_index,
                "line_index": line_index,
                "chars": chars,
                "seq": "".join(char["c"] for char in chars),
                "x": chars[0]["x"],
                "y": sum(char["y"] for char in chars) / len(chars),
            }
        )
    return lines


def dedupe_occurrences(found):
    unique = {}
    for item in found:
        key = (item["page"], round(item["x"], 2), round(item["y"], 2))
        unique.setdefault(key, item)
    return list(unique.values())


def find_single(segments, value):
    needle = norm(value)
    if not needle:
        return []
    direct = search_segments(segments, needle)
    if direct:
        return dedupe_occurrences(direct)
    joined = joined_line_segments(segments)
    direct = search_segments(joined, needle)
    if direct:
        return dedupe_occurrences(direct)
    printed_needle = alnum_text(needle)
    if not printed_needle:
        return []
    printed = search_printed_form_segments(segments, printed_needle, needle)
    printed.extend(search_printed_form_segments(joined, printed_needle, needle))
    return dedupe_occurrences(printed)


def find_occurrences(segments, value):
    parts = [norm(part) for part in value.splitlines() if norm(part)]
    if len(parts) <= 1:
        return find_single(segments, value)
    first = find_single(segments, parts[0])
    matches = []
    for candidate in first:
        current = candidate
        chain = [candidate]
        complete = True
        for part in parts[1:]:
            continuations = [
                item
                for item in find_single(segments, part)
                if item["page"] == current["page"]
                and 2.0 < item["y"] - current["y"] < 20.0
                and abs(item["x"] - current["x"]) < 60.0
            ]
            if not continuations:
                complete = False
                break
            current = min(
                continuations,
                key=lambda item: abs(item["x"] - current["x"])
                + abs(item["y"] - current["y"]),
            )
            chain.append(current)
        if complete:
            matched = dict(candidate)
            matched["line_occurrences"] = chain
            matches.append(matched)
    return dedupe_occurrences(matches)


def occurrence_lines(item):
    return item.get("line_occurrences") or [item]


def pair_metrics(left, right):
    left_lines = occurrence_lines(left)
    right_lines = occurrence_lines(right)
    page_delta = 0
    distance = 0.0
    dx = dy = 0.0
    oracle_page = left["page"] + 1
    native_page = right["page"] + 1
    oracle_x = left["x"]
    oracle_y = left["y"]
    native_x = right["x"]
    native_y = right["y"]
    for index in range(max(len(left_lines), len(right_lines))):
        if index >= len(left_lines) or index >= len(right_lines):
            page_delta += 1
            distance = max(distance, 1000.0)
            continue
        left_line = left_lines[index]
        right_line = right_lines[index]
        line_page_delta = abs(left_line["page"] - right_line["page"])
        page_delta = max(page_delta, line_page_delta)
        if left_line["page"] == right_line["page"]:
            line_dx = right_line["x"] - left_line["x"]
            line_dy = right_line["y"] - left_line["y"]
            line_distance = math.hypot(line_dx, line_dy)
        else:
            line_dx = line_dy = 0.0
            line_distance = 1000.0
        if line_distance >= distance:
            distance = line_distance
            dx = line_dx
            dy = line_dy
            oracle_page = left_line["page"] + 1
            native_page = right_line["page"] + 1
            oracle_x = left_line["x"]
            oracle_y = left_line["y"]
            native_x = right_line["x"]
            native_y = right_line["y"]
    cost = distance + page_delta * 1000.0
    return {
        "cost": cost,
        "oracle_page": oracle_page,
        "native_page": native_page,
        "oracle_x": oracle_x,
        "oracle_y": oracle_y,
        "native_x": native_x,
        "native_y": native_y,
        "dx": dx,
        "dy": dy,
        "distance": distance,
    }


def flattened_page_chars(segments):
    pages = {}
    for segment in segments:
        pages.setdefault(segment["page"], []).extend(segment["chars"])
    for chars in pages.values():
        chars.sort(key=lambda char: (char["y"], char["x"]))
    return pages


def glyph_intersects_region(char, region, tolerance=0.0):
    x0, y0, x1, y1 = char["bbox"]
    x = (x0 + x1) / 2.0
    y = (y0 + y1) / 2.0
    return (
        region["x0"] - tolerance <= x <= region["x1"] + tolerance
        and region["y0"] - tolerance <= y <= region["y1"] + tolerance
    )


def chars_in_region(chars, region, tolerance=0.0):
    return [char for char in chars if glyph_intersects_region(char, region, tolerance)]



def region_area(region):
    return max(0.0, region["x1"] - region["x0"]) * max(
        0.0, region["y1"] - region["y0"]
    )


def glyph_region_owner(char, candidates):
    """Choose the one committed cell that owns a glyph in overlapping geometry."""
    x0, y0, x1, y1 = char["bbox"]
    x = (x0 + x1) / 2.0
    y = (y0 + y1) / 2.0

    def priority(region):
        center_x = (region["x0"] + region["x1"]) / 2.0
        center_y = (region["y0"] + region["y1"]) / 2.0
        keyed_or_money = bool(region.get("writer_key")) or bool(region.get("money"))
        return (
            not keyed_or_money,
            not bool(region.get("money")),
            math.hypot(x - center_x, y - center_y),
            region_area(region),
            region["id"],
        )

    return min(candidates, key=priority)


def assign_chars_to_regions(chars, regions):
    """Assign every in-cell glyph to exactly one committed cell.

    Sheet extraction can contain alias cells with the same geometry as a keyed
    money cell, and adjacent amount rows can overlap by a fraction of a point.
    Ownership is deterministic: keyed/money cells beat unkeyed aliases, then
    the nearest cell center wins. A glyph is never scored in two cells.
    """
    assigned = {region["id"]: [] for region in regions}
    for char in chars:
        candidates = [region for region in regions if glyph_intersects_region(char, region)]
        if not candidates:
            continue
        owner = glyph_region_owner(char, candidates)
        assigned[owner["id"]].append(char)
    return assigned


def median_number(values):
    values = sorted(values)
    if not values:
        return 0.0
    middle = len(values) // 2
    if len(values) % 2:
        return values[middle]
    return (values[middle - 1] + values[middle]) / 2.0


def infer_text_lines(chars):
    chars = sorted(chars, key=lambda char: (char["y"], char["x"]))
    clusters = []
    for char in chars:
        if not clusters or abs(char["y"] - clusters[-1]["ymean"]) > BASELINE_CLUSTER_PT:
            clusters.append({"chars": [char], "ys": [char["y"]], "ymean": char["y"]})
        else:
            clusters[-1]["chars"].append(char)
            clusters[-1]["ys"].append(char["y"])
            clusters[-1]["ymean"] = sum(clusters[-1]["ys"]) / len(clusters[-1]["ys"])
    return [sorted(cluster["chars"], key=lambda char: char["x"]) for cluster in clusters]


def cell_content(chars, region):
    """Build the full visible string in one committed cell.

    PDF extraction does not emit space glyphs. In text cells a sufficiently
    wide horizontal ink gap is represented as a space; fixed comb slot pitch is
    not a word space.
    """
    if not chars:
        return {"text": "", "glyphs": []}
    if region.get("field_kind") == "comb":
        lines = [sorted(chars, key=lambda char: char["x"])]
    else:
        lines = infer_text_lines(chars)
    pieces = []
    glyphs = []
    for line_index, line in enumerate(lines):
        if line_index:
            pieces.append("\n")
        heights = [(char["bbox"][3] - char["bbox"][1]) for char in line]
        space_threshold = max(0.8, median_number(heights) * 0.12)
        previous = None
        for char in line:
            if (
                previous is not None
                and region.get("field_kind") != "comb"
                and char["bbox"][0] - previous["bbox"][2] > space_threshold
            ):
                pieces.append(" ")
            pieces.append(char["c"])
            glyphs.append(
                {
                    "c": char["c"],
                    "x": char["x"],
                    "y": char["y"],
                    "line": line_index,
                    "bbox": char["bbox"],
                }
            )
            previous = char
    return {"text": "".join(pieces), "glyphs": glyphs}


def positional_metrics(oracle_content, native_content):
    glyphs_left = oracle_content["glyphs"]
    glyphs_right = native_content["glyphs"]
    worst = {"dx": 0.0, "dy": 0.0, "distance": 0.0}
    if len(glyphs_left) != len(glyphs_right):
        return worst
    for left, right in zip(glyphs_left, glyphs_right):
        dx = right["x"] - left["x"]
        dy = right["y"] - left["y"]
        distance = math.hypot(dx, dy)
        if distance > worst["distance"]:
            worst = {
                "dx": dx,
                "dy": dy,
                "distance": distance,
                "oracle_x": left["x"],
                "oracle_y": left["y"],
                "native_x": right["x"],
                "native_y": right["y"],
            }
    return worst


NUMERIC_MONEY_SHORT_RE = re.compile(r"^[+-]?\d[\d,]*$")


def numeric_money_short(text):
    return bool(NUMERIC_MONEY_SHORT_RE.fullmatch(text))


def glyph_inside_slot(glyph, slot):
    return (
        slot["x0"] - 0.75 <= glyph["x"] <= slot["x1"] + 0.75
        and slot["y0"] - 2.5 <= glyph["y"] <= slot["y1"] + 2.5
    )


def declared_decimal_details(content, region):
    """Canonicalize a money cell's declared decimal mark, positionally.

    A valid preprinted bullet becomes ``.`` in the canonical string but is not
    a positional ink glyph. Any bullet outside the committed decimal slot, or
    more than one bullet in it, makes the cell ineligible for equivalence.
    Positions are indexed without the decimal separator so a printed dot and a
    preprinted bullet align the integer and cent digits they separate.
    """
    decimal_range = region.get("decimal_range")
    canonical = []
    entries = []
    decimal_index = None
    decimal_from_bullet = False
    valid = True
    for glyph in content["glyphs"]:
        char = glyph["c"]
        canonical_index = len(canonical)
        if char == "●":
            in_slot = decimal_range is not None and (
                decimal_range["x0"] - 0.75 <= glyph["x"] <= decimal_range["x1"] + 0.75
                and decimal_range["y0"] - 2.5 <= glyph["y"] <= decimal_range["y1"] + 2.5
            )
            if not in_slot or decimal_index is not None:
                valid = False
            else:
                decimal_index = canonical_index
                decimal_from_bullet = True
                canonical.append(".")
                continue
        canonical.append(char)
        entries.append((canonical_index, glyph))
    text = "".join(canonical)
    if decimal_index is None and len(text) >= 4 and text[-3] == ".":
        decimal_index = len(text) - 3
    if decimal_index is not None and not decimal_from_bullet:
        decimal_entries = [
            glyph for canonical_index, glyph in entries if canonical_index == decimal_index
        ]
        if decimal_range is None or len(decimal_entries) != 1 or not glyph_inside_slot(
            decimal_entries[0], decimal_range
        ):
            valid = False
    logical_positions = {}
    logical_index = 0
    for canonical_index, glyph in entries:
        if canonical_index == decimal_index:
            continue
        logical_positions[logical_index] = glyph
        logical_index += 1
    return {
        "text": text,
        "valid": valid,
        "glyphs": [glyph for _, glyph in entries],
        "entries": entries,
        "logical_positions": logical_positions,
        "decimal_index": decimal_index,
        "decimal_from_bullet": decimal_from_bullet,
    }


def equivalent_positions(oracle_details, native_details):
    shared = set(oracle_details["logical_positions"]) & set(
        native_details["logical_positions"]
    )
    if not shared:
        return False
    for index in shared:
        oracle_glyph = oracle_details["logical_positions"][index]
        native_glyph = native_details["logical_positions"][index]
        if oracle_glyph["c"] != native_glyph["c"]:
            return False
        distance = math.hypot(
            native_glyph["x"] - oracle_glyph["x"],
            native_glyph["y"] - oracle_glyph["y"],
        )
        if distance > PASS_DISTANCE_PT:
            return False
    return True


def added_zero_decimal_glyphs_in_slots(details, region):
    """Position-check the decimal mark and two added cent zeros.

    The trailing-.00 equivalence is positional, not textual permission: an
    added printed point must occupy the declared decimal slot and the two added
    zeros must occupy the two committed cent slots in order.
    """
    text = details["text"]
    if len(text) < 4 or not text.endswith(".00"):
        return False
    decimal_range = region.get("decimal_range")
    cent_ranges = sorted(region.get("cent_ranges") or [], key=lambda slot: slot["x0"])
    if decimal_range is None or len(cent_ranges) != 2:
        return False
    decimal_entries = [
        glyph
        for canonical_index, glyph in details["entries"]
        if canonical_index == details["decimal_index"]
    ]
    if details.get("decimal_from_bullet"):
        decimal_in_slot = not decimal_entries
    else:
        decimal_in_slot = len(decimal_entries) == 1 and glyph_inside_slot(
            decimal_entries[0], decimal_range
        )
    if not decimal_in_slot:
        return False
    cent_entries = [
        glyph
        for canonical_index, glyph in details["entries"]
        if canonical_index in {len(text) - 2, len(text) - 1}
    ]
    return len(cent_entries) == 2 and all(
        glyph["c"] == "0" and glyph_inside_slot(glyph, slot)
        for glyph, slot in zip(cent_entries, cent_ranges)
    )


def trailing_zero_decimal_equivalent(oracle_details, native_details, region):
    def check(short_details, long_details):
        short = short_details["text"]
        return (
            numeric_money_short(short)
            and long_details["text"] == short + ".00"
            and added_zero_decimal_glyphs_in_slots(long_details, region)
        )

    return check(oracle_details, native_details) or check(native_details, oracle_details)


def money_cell_equivalent(oracle_content, native_content, region):
    if not region.get("money"):
        return False
    oracle_details = declared_decimal_details(oracle_content, region)
    native_details = declared_decimal_details(native_content, region)
    if not oracle_details["valid"] or not native_details["valid"]:
        return False
    oracle_text = oracle_details["text"]
    native_text = native_details["text"]
    if oracle_text != native_text and not trailing_zero_decimal_equivalent(
        oracle_details, native_details, region
    ):
        return False
    return equivalent_positions(oracle_details, native_details)


def compare_cell_content(oracle_content, native_content, region):
    result = {
        "cell": region["id"],
        "writer_key": region.get("writer_key", ""),
        "page": region["page"] + 1,
        "oracle_text": oracle_content["text"],
        "native_text": native_content["text"],
        "money": bool(region.get("money")),
    }
    if oracle_content["text"] == native_content["text"]:
        metrics = positional_metrics(oracle_content, native_content)
        result.update(metrics)
        result["status"] = (
            "misplaced" if metrics.get("distance", 0.0) > PASS_DISTANCE_PT else "pass"
        )
    elif money_cell_equivalent(oracle_content, native_content, region):
        result.update({"dx": 0.0, "dy": 0.0, "distance": 0.0})
        result["status"] = "pass"
    else:
        result.update({"dx": None, "dy": None, "distance": None})
        result["status"] = "missing"
    return result


def committed_cell_assignments(pages, regions):
    assigned = {}
    regions_by_page = {}
    for region in regions:
        regions_by_page.setdefault(region["page"], []).append(region)
    for page, page_regions in regions_by_page.items():
        assigned.update(assign_chars_to_regions(pages.get(page, []), page_regions))
    return assigned


def compare_committed_cells(oracle_pages, native_pages, regions):
    results = {}
    oracle_assignments = committed_cell_assignments(oracle_pages, regions)
    native_assignments = committed_cell_assignments(native_pages, regions)
    for region in regions:
        results[region["id"]] = compare_cell_content(
            cell_content(oracle_assignments.get(region["id"], []), region),
            cell_content(native_assignments.get(region["id"], []), region),
            region,
        )
    return results


def glyph_is_inside_any_region(char, page_regions):
    return any(glyph_intersects_region(char, region) for region in page_regions)


def glyph_brief(char):
    return {"char": char["c"], "x": round(char["x"], 2), "y": round(char["y"], 2)}


def compare_outside_cell_ink(oracle_pages, native_pages, regions):
    pages = sorted(set(oracle_pages) | set(native_pages))
    regions_by_page = {}
    for region in regions:
        regions_by_page.setdefault(region["page"], []).append(region)
    unmatched_oracle = []
    unmatched_native = []
    match_lookup = {}
    matched = 0
    for page in pages:
        page_regions = regions_by_page.get(page, [])
        oracle_chars = [
            char
            for char in oracle_pages.get(page, [])
            if not glyph_is_inside_any_region(char, page_regions)
        ]
        native_chars = [
            char
            for char in native_pages.get(page, [])
            if not glyph_is_inside_any_region(char, page_regions)
        ]
        native_by_char = {}
        for index, char in enumerate(native_chars):
            native_by_char.setdefault(char["c"], []).append((index, char))
        used = set()
        for oracle_char in oracle_chars:
            best = None
            for native_index, native_char in native_by_char.get(oracle_char["c"], []):
                if native_index in used:
                    continue
                dx = native_char["x"] - oracle_char["x"]
                dy = native_char["y"] - oracle_char["y"]
                distance = math.hypot(dx, dy)
                if distance > PASS_DISTANCE_PT:
                    continue
                key = (distance, abs(dx), abs(dy), native_index)
                if best is None or key < best[0]:
                    best = (key, native_index)
            if best is None:
                unmatched_oracle.append({"page": page + 1, **glyph_brief(oracle_char)})
            else:
                used.add(best[1])
                native_char = native_chars[best[1]]
                dx = native_char["x"] - oracle_char["x"]
                dy = native_char["y"] - oracle_char["y"]
                key = (
                    page,
                    round(oracle_char["x"], 3),
                    round(oracle_char["y"], 3),
                    oracle_char["c"],
                )
                match_lookup.setdefault(key, []).append(
                    {
                        "dx": dx,
                        "dy": dy,
                        "distance": math.hypot(dx, dy),
                        "native_x": native_char["x"],
                        "native_y": native_char["y"],
                    }
                )
                matched += 1
        for native_index, native_char in enumerate(native_chars):
            if native_index not in used:
                unmatched_native.append({"page": page + 1, **glyph_brief(native_char)})
    return {
        "_match_lookup": match_lookup,
        "matched": matched,
        "missing": len(unmatched_oracle),
        "extra": len(unmatched_native),
        "missing_examples": unmatched_oracle[:50],
        "extra_examples": unmatched_native[:50],
    }


def outside_cell_segments(segments, regions):
    """Return line segments made only from glyphs outside committed cells."""
    regions_by_page = {}
    for region in regions:
        regions_by_page.setdefault(region["page"], []).append(region)
    filtered = []
    ordinal = 0
    for segment in segments:
        chars = [
            char
            for char in segment["chars"]
            if not glyph_is_inside_any_region(
                char, regions_by_page.get(segment["page"], [])
            )
        ]
        if not chars:
            continue
        copied = dict(segment)
        copied["chars"] = chars
        copied["seq"] = "".join(char["c"] for char in chars)
        copied["x"] = chars[0]["x"]
        copied["y"] = sum(char["y"] for char in chars) / len(chars)
        copied["ordinal"] = ordinal
        ordinal += 1
        filtered.append(copied)
    return filtered


def flow_occurrence_positional_metrics(oracle_occurrence, match_lookup):
    """Score oracle flow ink against positionally paired outside-cell native ink.

    This deliberately does not search the native PDF for the value. Native ink
    outside committed cells has already been paired glyph-for-glyph by character
    and position; the row only reports whether the oracle occurrence's glyphs
    are present in that pairing.
    """
    total = 0
    missing = 0
    max_distance = 0.0
    worst = None
    for line in occurrence_lines(oracle_occurrence):
        for glyph in line.get("chars", []):
            total += 1
            key = (
                line["page"],
                round(glyph["x"], 3),
                round(glyph["y"], 3),
                glyph["c"],
            )
            matches = match_lookup.get(key) or []
            if not matches:
                missing += 1
                continue
            match = min(matches, key=lambda item: item["distance"])
            if match["distance"] >= max_distance:
                max_distance = match["distance"]
                worst = {
                    "oracle_page": line["page"] + 1,
                    "native_page": line["page"] + 1,
                    "oracle_x": glyph["x"],
                    "oracle_y": glyph["y"],
                    "native_x": match["native_x"],
                    "native_y": match["native_y"],
                    "dx": match["dx"],
                    "dy": match["dy"],
                    "distance": match["distance"],
                }
    if worst is None:
        worst = {
            "oracle_page": oracle_occurrence["page"] + 1,
            "native_page": oracle_occurrence["page"] + 1,
            "distance": 0.0,
        }
    return total, missing, max_distance, worst


def normalized_cell_text(text):
    return "".join(text.split())


def is_subsequence(needle, haystack):
    if not needle:
        return False
    position = 0
    for char in haystack:
        if char == needle[position]:
            position += 1
            if position == len(needle):
                return True
    return False


def cell_occurrence_segments(content, region):
    """Build line segments for value lookup inside one committed cell only."""
    glyphs = sorted(content.get("glyphs", []), key=lambda char: (char["y"], char["x"]))
    lines = []
    if region.get("field_kind") == "comb" and glyphs:
        lines = [{"y": sum(char["y"] for char in glyphs) / len(glyphs), "chars": glyphs}]
    else:
        for glyph in glyphs:
            if not lines or abs(glyph["y"] - lines[-1]["y"]) > 2.0:
                lines.append({"y": glyph["y"], "chars": [glyph]})
            else:
                line = lines[-1]
                line["chars"].append(glyph)
                line["y"] = sum(char["y"] for char in line["chars"]) / len(line["chars"])
    segments = []
    for line_index, line in enumerate(lines):
        chars = sorted(line["chars"], key=lambda char: char["x"])
        if not chars:
            continue
        segments.append(
            {
                "page": region["page"],
                "ordinal": line_index,
                "line_index": line_index,
                "chars": chars,
                "seq": "".join(char["c"] for char in chars),
                "x": chars[0]["x"],
                "y": sum(char["y"] for char in chars) / len(chars),
            }
        )
    return segments


def value_hits_in_cells(value, oracle_contents, regions):
    """Return committed oracle cells that can account for a manifest value.

    Cell comparison itself is authoritative. This lookup is only for row
    reporting; preprinted captions can share a wide cell box, so a subsequence
    is accepted when the value is not a contiguous substring.
    """
    needle = normalized_cell_text(value)
    if not needle:
        return []
    hits = []
    for region in regions:
        haystack = normalized_cell_text(
            oracle_contents.get(region["id"], {"text": ""})["text"]
        )
        contiguous = needle in haystack
        if not (contiguous or is_subsequence(needle, haystack)):
            continue
        content = oracle_contents.get(region["id"], {"text": "", "glyphs": []})
        segments = cell_occurrence_segments(content, region)
        # Cell comparison is authoritative; this lookup only attributes a
        # manifest value to the cell(s) already known to contain its ink.
        # Alphabetic schedule captions can carry a printed ordinal prefix.
        # A standalone zero can also be the integer part of a printed zero
        # money cell; that narrow form is not a substring search inside a
        # larger number.
        zero_money_form = bool(region.get("money")) and needle == "0" and haystack in {"0", "000", "0.00", "0●00"}
        alpha_caption = any(char.isalpha() for char in value) and needle in haystack
        if not find_occurrences(segments, value) and not (zero_money_form or alpha_caption):
            continue
        coverage = len(needle) / max(1, len(haystack))
        hits.append(
            (
                0 if haystack == needle else 1 if contiguous else 2,
                -coverage,
                region["page"],
                region["y0"],
                region["x0"],
                region,
            )
        )
    hits.sort(key=lambda item: item[:5])
    return [item[5] for item in hits]

def compare_sample(job):
    if len(job) == 7:
        stem, slug, values, oracle_pdf, native_pdf, base_pages, sheet_scope = job
    else:
        stem, slug, values, oracle_pdf, native_pdf, base_pages = job
        sheet_scope = {}
    regions = sheet_scope.get("regions", [])
    oracle_segments = extract_segments(oracle_pdf)
    native_segments = extract_segments(native_pdf) if os.path.exists(native_pdf) else []
    oracle_pages = flattened_page_chars(oracle_segments)
    native_pages = flattened_page_chars(native_segments)

    oracle_assignments = committed_cell_assignments(oracle_pages, regions)
    oracle_contents = {
        region["id"]: cell_content(oracle_assignments.get(region["id"], []), region)
        for region in regions
    }
    cell_results = compare_committed_cells(oracle_pages, native_pages, regions)
    outside = compare_outside_cell_ink(oracle_pages, native_pages, regions)
    outside_match_lookup = outside.pop("_match_lookup")
    outside_oracle_segments = outside_cell_segments(oracle_segments, regions)

    rows = []
    counts = {"pass": 0, "misplaced": 0, "missing": 0, "oracle_unmatched": 0}
    duplicate_seen = {}
    for value in values:
        hits = value_hits_in_cells(value, oracle_contents, regions)
        duplicate_seen[value] = duplicate_seen.get(value, 0) + 1
        row = {
            "stem": stem,
            "slug": slug,
            "value": value,
            "oracle_occurrences": len(hits),
            "native_occurrences": len(hits),
            "zone": "base",
        }
        if not hits:
            oracle_flow = find_occurrences(outside_oracle_segments, value)
            row["oracle_occurrences"] = len(oracle_flow)
            if not oracle_flow:
                row["status"] = "oracle_unmatched"
                row["native_occurrences"] = 0
                counts[row["status"]] += 1
                row["matched_occurrences"] = 0
                row["missing_occurrences"] = 1
            else:
                occurrence_metrics = [
                    flow_occurrence_positional_metrics(item, outside_match_lookup)
                    for item in oracle_flow
                ]
                missing_occurrences = sum(1 for _, missing, _, _ in occurrence_metrics if missing)
                row["native_occurrences"] = len(oracle_flow) - missing_occurrences
                row["matched_occurrences"] = row["native_occurrences"]
                row["missing_occurrences"] = missing_occurrences
                if missing_occurrences:
                    row["status"] = "missing"
                    row["oracle_page"] = oracle_flow[0]["page"] + 1
                else:
                    worst = max(
                        (metrics[3] for metrics in occurrence_metrics),
                        key=lambda item: item.get("distance", 0.0),
                    )
                    row.update(worst)
                    row["status"] = (
                        "misplaced" if worst.get("distance", 0.0) > PASS_DISTANCE_PT else "pass"
                    )
                row["zone"] = "strip" if row.get("oracle_page", 1) - 1 >= base_pages else "base"
                counts[row["status"]] += 1
        elif duplicate_seen[value] > len(hits):
            row["status"] = "missing"
            counts[row["status"]] += 1
            row["matched_occurrences"] = 0
            row["missing_occurrences"] = 1
        else:
            ordinal = duplicate_seen[value]
            selected_hits = hits if ordinal == 1 else [hits[ordinal - 1]]
            selected = [(hit, cell_results[hit["id"]]) for hit in selected_hits]
            missing_hits = [(hit, cell) for hit, cell in selected if cell["status"] == "missing"]
            misplaced_hits = [(hit, cell) for hit, cell in selected if cell["status"] == "misplaced"]
            if missing_hits:
                hit, cell = missing_hits[0]
                row["status"] = "missing"
            elif misplaced_hits:
                hit, cell = max(
                    misplaced_hits,
                    key=lambda item: item[1].get("distance") or 0.0,
                )
                row["status"] = "misplaced"
            else:
                hit, cell = max(
                    selected,
                    key=lambda item: item[1].get("distance") or 0.0,
                )
                row["status"] = "pass"
            row["native_occurrences"] = sum(
                1 for item in hits if cell_results[item["id"]]["native_text"]
            )
            row["sheet_cell"] = ",".join(item["id"] for item in selected_hits)
            row["writer_key"] = hit.get("writer_key", "")
            row["oracle_page"] = hit["page"] + 1
            row["native_page"] = hit["page"] + 1
            row["zone"] = "strip" if hit["page"] >= base_pages else "base"
            row["oracle_cell_text"] = cell["oracle_text"]
            row["native_cell_text"] = cell["native_text"]
            row["matched_occurrences"] = len(selected) - len(missing_hits)
            row["missing_occurrences"] = len(missing_hits)
            for key in ("oracle_x", "oracle_y", "native_x", "native_y", "dx", "dy", "distance"):
                if key in cell:
                    row[key] = cell[key]
            counts[row["status"]] += 1
        rows.append(row)

    cell_totals = {"pass": 0, "misplaced": 0, "missing": 0}
    for result in cell_results.values():
        cell_totals[result["status"]] += 1
    return {
        "stem": stem,
        "slug": slug,
        "rows": rows,
        "counts": counts,
        "cell_results": list(cell_results.values()),
        "cell_totals": cell_totals,
        "outside_cells": outside,
    }

def median(values):
    values = sorted(values)
    if not values:
        return None
    middle = len(values) // 2
    if len(values) % 2:
        return values[middle]
    return (values[middle - 1] + values[middle]) / 2.0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("oracle_dir")
    parser.add_argument("native_dir")
    parser.add_argument("blank_manifest")
    parser.add_argument("--csv", required=True)
    parser.add_argument("--json", required=True)
    parser.add_argument("--workers", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    parser.add_argument("--cell-scope-dir")
    args = parser.parse_args()

    manifest_path = os.path.join(args.oracle_dir, "manifest.json")
    with open(manifest_path, encoding="utf-8") as handle:
        manifest = json.load(handle)
    with open(args.blank_manifest, encoding="utf-8") as handle:
        blank = json.load(handle)
    base_pages = {entry["slug"]: entry["pages"] for entry in blank["artifacts"]}

    jobs = []
    excluded = []
    for artifact in manifest["artifacts"]:
        stem = artifact["stem"]
        omitted = omitted_text_values(artifact)
        if omitted:
            excluded.append({"stem": stem, "slug": artifact["slug"], "values": omitted})
        jobs.append(
            (
                stem,
                artifact["slug"],
                included_text_values(artifact),
                os.path.join(args.oracle_dir, artifact["pdf_file"]),
                os.path.join(args.native_dir, f"{stem}.pdf"),
                base_pages.get(artifact["slug"], 10**6),
                artifact_filled_sheet_scope(args.cell_scope_dir, stem, artifact["slug"]),
            )
        )

    reports = []
    with ProcessPoolExecutor(max_workers=args.workers) as pool:
        futures = [pool.submit(compare_sample, job) for job in jobs]
        for future in as_completed(futures):
            reports.append(future.result())
    reports.sort(key=lambda report: report["stem"])

    rows = [row for report in reports for row in report["rows"]]
    totals = {"pass": 0, "misplaced": 0, "missing": 0, "oracle_unmatched": 0}
    cell_totals = {"pass": 0, "misplaced": 0, "missing": 0}
    outside_totals = {"matched": 0, "missing": 0, "extra": 0}
    for report in reports:
        for key in totals:
            totals[key] += report["counts"][key]
        for key in cell_totals:
            cell_totals[key] += report["cell_totals"][key]
        for key in outside_totals:
            outside_totals[key] += report["outside_cells"][key]

    zone_stats = {}
    for zone in ("base", "strip"):
        misplaced = [
            row for row in rows if row["status"] == "misplaced" and row.get("zone") == zone
        ]
        zone_stats[zone] = {
            "misplaced": len(misplaced),
            "median_dx": median([row["dx"] for row in misplaced]),
            "median_dy": median([row["dy"] for row in misplaced]),
        }

    misplaced_rows = [row for row in rows if row["status"] == "misplaced"]
    page_counts = {}
    for row in misplaced_rows:
        key = (row["stem"], row["slug"], row.get("oracle_page"))
        page_counts[key] = page_counts.get(key, 0) + 1
    misplaced_pages = [
        {"stem": stem, "slug": slug, "oracle_page": page, "count": count}
        for (stem, slug, page), count in sorted(page_counts.items())
    ]
    misplaced_locations = [
        {
            "stem": row["stem"],
            "slug": row["slug"],
            "value": row["value"],
            "zone": row.get("zone"),
            "oracle_page": row.get("oracle_page"),
            "native_page": row.get("native_page"),
            "dx": row.get("dx"),
            "dy": row.get("dy"),
            "distance": row.get("distance"),
        }
        for row in misplaced_rows
    ]

    worst_samples = sorted(
        reports,
        key=lambda report: (
            report["counts"]["missing"],
            report["counts"]["misplaced"],
            report["counts"]["oracle_unmatched"],
        ),
        reverse=True,
    )[:12]

    summary = {
        "extractor": {"pymupdf": EXPECTED_PYMUPDF},
        "samples": len(reports),
        "values": len(rows),
        "totals": totals,
        "cell_totals": cell_totals,
        "outside_cells": outside_totals,
        "zones": zone_stats,
        "pass_distance_pt": PASS_DISTANCE_PT,
        "excluded_text_values": excluded,
        "excluded_text_values_total": sum(len(item["values"]) for item in excluded),
        "misplaced_pages": misplaced_pages,
        "misplaced_locations": misplaced_locations,
        "worst_samples": [
            {"stem": report["stem"], **report["counts"]} for report in worst_samples
        ],
    }

    fieldnames = [
        "stem",
        "slug",
        "value",
        "status",
        "zone",
        "oracle_occurrences",
        "native_occurrences",
        "oracle_page",
        "native_page",
        "oracle_x",
        "oracle_y",
        "native_x",
        "native_y",
        "dx",
        "dy",
        "distance",
    ]
    with open(args.csv, "w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(rows)
    with open(args.json, "w", encoding="utf-8") as handle:
        json.dump({"summary": summary, "reports": reports}, handle, indent=2)

    print(json.dumps(summary, indent=2))
    # A value absent from the native text layer is not extractable for copy or
    # search; a value present at the wrong page or position is a visible print
    # fidelity failure. Both are fatal. The JSON report carries the exact form,
    # page and delta for every misplaced value.
    return (
        1
        if summary["totals"]["missing"]
        or summary["totals"]["misplaced"]
        or summary["totals"]["oracle_unmatched"]
        or summary["cell_totals"]["missing"]
        or summary["cell_totals"]["misplaced"]
        or summary["outside_cells"]["missing"]
        or summary["outside_cells"]["extra"]
        else 0
    )


if __name__ == "__main__":
    sys.exit(main())
