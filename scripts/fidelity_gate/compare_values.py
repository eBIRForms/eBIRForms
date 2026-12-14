#!/usr/bin/env python3
"""Compare dynamic print values in oracle/native PDFs.

Values are located in extracted PDF text runs, using visual baseline clustering
and horizontal comb segmentation. The report row is per unique manifest value,
but every oracle occurrence of that value must consume a distinct native
occurrence position-wise. A multiline value scores every line, not only the
first. The row passes when every occurrence is on the same page within one
point, is misplaced when present elsewhere or farther away, and is missing when
any expected occurrence is absent. Missing and misplaced values are fatal; the
report names the oracle omissions and the misplaced form/page locations
explicitly.
"""

import argparse
import csv
import json
import math
import os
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


def comb_has_money_decimal_slot(cell):
    """Return whether comb geometry reserves a preprinted decimal point.

    Money combs in the sheet data have one unwritable slot immediately before
    the two cent slots; that slot is where the form's preprinted ● is drawn.
    This is structural sheet metadata, not a guess from the printed value.
    """
    slots = cell.get("comb_slots") or []
    for index, slot in enumerate(slots):
        if slot.get("input") is not None or len(slots) - index != 3:
            continue
        if all(next_slot.get("input") is not None for next_slot in slots[index + 1 :]):
            return True
    return False


def sheet_cell_regions(sheet):
    money_cell_ids = set()
    for join in sheet.get("writer_cells", {}).get("money_joins", []):
        for cells in join.get("cells", []):
            for key in ("peso_html_id", "cent_html_id", "decimal_html_id"):
                if cells.get(key):
                    money_cell_ids.add(cells[key])
    regions = []
    output_page = 0
    for paper in sheet.get("papers", []):
        for page in paper.get("pages", []):
            matrix = page.get("transform", [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
            for cell in page.get("cells", []):
                if not cell.get("field_kind"):
                    continue
                pieces = cell.get("comb_slots") or [cell]
                rects = [transformed_rect(piece, matrix) for piece in pieces]
                regions.append(
                    {
                        "page": output_page,
                        "id": cell.get("id", ""),
                        "field_kind": cell.get("field_kind"),
                        "money": cell.get("id") in money_cell_ids
                        or comb_has_money_decimal_slot(cell),
                        "x0": min(rect["x0"] for rect in rects),
                        "y0": min(rect["y0"] for rect in rects),
                        "x1": max(rect["x1"] for rect in rects),
                        "y1": max(rect["y1"] for rect in rects),
                    }
                )
            output_page += 1
    return regions


def artifact_sheet_scope(slug):
    """Return sheet-data cell geometry used for field-scoped equivalences.

    Money equivalence is positional: the matched glyph must lie in a committed
    money/split-cents cell (from money_joins or a comb's structural decimal
    slot). No equivalence is inferred from the shape or text of a value.
    """
    sheet = read_json_if_exists(os.path.join(repo_root(), "sheets", f"{slug}.json"))
    if not sheet:
        return {"regions": []}
    return {"regions": sheet_cell_regions(sheet)}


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


def median_number(values):
    ordered = sorted(values)
    if not ordered:
        return 0.0
    middle = len(ordered) // 2
    if len(ordered) % 2:
        return ordered[middle]
    return (ordered[middle - 1] + ordered[middle]) / 2.0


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
        # Some money combs lose the decimal glyph in extraction but retain a
        # gap in the source character indexes where that glyph belongs. Their
        # integer zero is still a printed form of the atomic zero input.
        if needle == "0" and run_length >= 3:
            run_chars = chars[run_start:run_end]
            indexes = [char.get("source_index") for char in run_chars]
            if all(
                isinstance(index, int)
                for index in indexes
            ) and any(
                right - left > 1 for left, right in zip(indexes, indexes[1:])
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


def choose_pair(oracle, native):
    best = None
    for left in oracle:
        for right in native:
            pair = pair_metrics(left, right)
            key = (
                pair["cost"],
                pair["distance"],
                abs(pair["dx"]),
                abs(pair["dy"]),
                left["ordinal"],
                right["ordinal"],
            )
            item = (key, pair, right, left)
            if best is None or key < best[0]:
                best = item
    _, pair, right, left = best
    pair = dict(pair)
    pair.pop("cost", None)
    return pair, right, left


def occurrence_contains(container, containee):
    for container_line in occurrence_lines(container):
        for containee_line in occurrence_lines(containee):
            if (
                container_line["page"] == containee_line["page"]
                and abs(container_line["y"] - containee_line["y"]) <= 0.75
                and container_line["x"] - 0.75 <= containee_line["x"]
                and containee_line.get("end_x", containee_line["x"])
                <= container_line.get("end_x", container_line["x"]) + 0.75
            ):
                return True
    return False


def money_token_equivalent(oracle_token, native_token):
    if oracle_token.replace("●", "") == native_token.replace("●", ""):
        return True
    return (
        oracle_token + ".00" == native_token
        or native_token + ".00" == oracle_token
    )


def printed_tokens_match(oracle_token, native_token, money_cell):
    if oracle_token == native_token:
        return True
    return money_cell and money_token_equivalent(oracle_token, native_token)


def printed_occurrence_tokens_match(left, right):
    left_lines = occurrence_lines(left)
    right_lines = occurrence_lines(right)
    if len(left_lines) != len(right_lines):
        return False
    for left_line, right_line in zip(left_lines, right_lines):
        left_token = left_line.get("whole_token")
        right_token = right_line.get("whole_token")
        if left_token is None or right_token is None:
            return False
        scoped_money = bool(left_line.get("money_cell")) or bool(
            right_line.get("money_cell")
        )
        if not printed_tokens_match(left_token, right_token, scoped_money):
            return False
    return True


def greedy_position_matches(oracle, native):
    candidates = []
    for oracle_index, left in enumerate(oracle):
        for native_index, right in enumerate(native):
            if not printed_occurrence_tokens_match(left, right):
                continue
            pair = pair_metrics(left, right)
            candidates.append(
                (
                    (
                        pair["cost"],
                        pair["distance"],
                        abs(pair["dx"]),
                        abs(pair["dy"]),
                        left["ordinal"],
                        right["ordinal"],
                    ),
                    oracle_index,
                    native_index,
                    pair,
                )
            )
    candidates.sort(key=lambda item: item[0])
    matched_oracle = set()
    matched_native = set()
    matches = {}
    for _, oracle_index, native_index, pair in candidates:
        if oracle_index in matched_oracle or native_index in matched_native:
            continue
        matched_oracle.add(oracle_index)
        matched_native.add(native_index)
        pair = dict(pair)
        pair.pop("cost", None)
        matches[oracle_index] = (pair, native[native_index], native_index)
    unmatched = [index for index in range(len(oracle)) if index not in matches]
    return matches, unmatched


def occurrence_key(item):
    return (item["page"], round(item["x"], 2), round(item["y"], 2))


def region_contains(region, page, x, y, tolerance=0.75):
    return (
        region["page"] == page
        and region["x0"] - tolerance <= x <= region["x1"] + tolerance
        and region["y0"] - tolerance <= y <= region["y1"] + tolerance
    )


def sheet_region_at(regions, page, x, y):
    hits = [region for region in regions if region_contains(region, page, x, y)]
    if not hits:
        return None
    return min(
        hits,
        key=lambda region: (region["x1"] - region["x0"]) * (region["y1"] - region["y0"]),
    )


def annotate_sheet_token(item, segments, regions):
    if not regions:
        return item
    region = sheet_region_at(regions, item["page"], item["x"], item["y"])
    if region is None:
        return item
    if region["field_kind"] == "comb":
        chars = []
        for segment in segments:
            if segment["page"] != item["page"]:
                continue
            for char in segment["chars"]:
                if (
                    abs(char["y"] - item["y"]) <= BASELINE_CLUSTER_PT
                    and region["x0"] - 0.75 <= char["x"] <= region["x1"] + 0.75
                    and region["y0"] - 0.75 <= char["y"] <= region["y1"] + 0.75
                ):
                    chars.append(char)
        chars.sort(key=lambda char: (char["x"], char["bbox"][0]))
        if chars:
            item["whole_token"] = "".join(char["c"] for char in chars)
    item["sheet_cell"] = region["id"]
    item["money_cell"] = region["money"]
    return item


def annotate_sheet_tokens(items, segments, sheet_scope):
    regions = sheet_scope.get("regions", [])
    if not regions:
        return items
    annotated = []
    for item in items:
        copied = annotate_sheet_token(dict(item), segments, regions)
        if item.get("line_occurrences"):
            copied["line_occurrences"] = [
                annotate_sheet_token(dict(line), segments, regions)
                for line in item["line_occurrences"]
            ]
        annotated.append(copied)
    return annotated


def compare_sample(job):
    if len(job) == 7:
        stem, slug, values, oracle_pdf, native_pdf, base_pages, sheet_scope = job
    else:
        stem, slug, values, oracle_pdf, native_pdf, base_pages = job
        sheet_scope = {}
    oracle_segments = extract_segments(oracle_pdf)
    native_segments = extract_segments(native_pdf) if os.path.exists(native_pdf) else []
    entries = []
    for index, value in enumerate(values):
        entries.append(
            {
                "index": index,
                "value": value,
                "oracle": annotate_sheet_tokens(
                    find_occurrences(oracle_segments, value), oracle_segments, sheet_scope
                ),
                "native": annotate_sheet_tokens(
                    find_occurrences(native_segments, value), native_segments, sheet_scope
                ),
            }
        )

    rows_by_index = {}
    counts = {"pass": 0, "misplaced": 0, "missing": 0, "oracle_unmatched": 0}
    consumed_native = {}
    entries.sort(
        key=lambda entry: (-len(norm(entry["value"])), len(entry["native"]), entry["index"])
    )
    for entry in entries:
        value = entry["value"]
        oracle_occurrences = entry["oracle"]
        native_occurrences = entry["native"]
        available_native = [
            item for item in native_occurrences if occurrence_key(item) not in consumed_native
        ]
        row = {
            "stem": stem,
            "slug": slug,
            "value": value,
            "oracle_occurrences": len(oracle_occurrences),
            "native_occurrences": len(native_occurrences),
            "zone": "base",
        }
        if not oracle_occurrences:
            row["status"] = "oracle_unmatched"
            counts["oracle_unmatched"] += 1
        else:
            value_norm = norm(value)
            consumed_before = dict(consumed_native)
            matches, unmatched = greedy_position_matches(
                oracle_occurrences, available_native
            )
            matched_records = []
            for oracle_index in sorted(matches):
                pair, native_match, _ = matches[oracle_index]
                oracle_match = oracle_occurrences[oracle_index]
                consumed_native[occurrence_key(native_match)] = (
                    value_norm,
                    value,
                    oracle_match,
                )
                matched_records.append((oracle_index, pair, native_match))

            # Nested values can legitimately share one physical printed occurrence:
            # for example SPECIAL inside SPECIAL DEDUCTION. Sharing is allowed only
            # when the nested value consumed that occurrence for the same oracle
            # position; exact duplicate values never share it.
            for oracle_index in list(unmatched):
                oracle_match = oracle_occurrences[oracle_index]
                shared = None
                for native_match in native_occurrences:
                    consumer = consumed_before.get(occurrence_key(native_match))
                    if not consumer:
                        continue
                    consumer_norm, consumer_value, consumer_oracle = consumer
                    value_printed = alnum_text(value_norm) or value_norm
                    consumer_printed = alnum_text(consumer_norm) or consumer_norm
                    nested = (
                        value_printed in consumer_printed
                        or consumer_printed in value_printed
                    )
                    same_printed_form = consumer_printed == value_printed and consumer_value != value
                    if not (
                        nested
                        and (consumer_printed != value_printed or same_printed_form)
                        and occurrence_contains(consumer_oracle, oracle_match)
                    ):
                        continue
                    pair_with_cost = pair_metrics(oracle_match, native_match)
                    key = (
                        pair_with_cost["cost"],
                        pair_with_cost["distance"],
                        abs(pair_with_cost["dx"]),
                        abs(pair_with_cost["dy"]),
                    )
                    pair = dict(pair_with_cost)
                    pair.pop("cost", None)
                    if shared is None or key < shared[0]:
                        shared = (key, pair, native_match)
                if shared is not None:
                    _, pair, native_match = shared
                    matched_records.append((oracle_index, pair, native_match))
                    unmatched.remove(oracle_index)

            matched_records.sort(key=lambda item: item[0])
            row["matched_occurrences"] = len(matched_records)
            row["missing_occurrences"] = len(unmatched)
            row["occurrence_details"] = [
                {
                    "oracle_occurrence": oracle_index + 1,
                    **pair,
                }
                for oracle_index, pair, _ in matched_records
            ]
            bad_pairs = [
                pair
                for _, pair, _ in matched_records
                if pair["oracle_page"] != pair["native_page"] or pair["distance"] > PASS_DISTANCE_PT
            ]
            if unmatched:
                row["status"] = "missing"
                counts["missing"] += 1
                row["oracle_page"] = oracle_occurrences[unmatched[0]]["page"] + 1
            elif bad_pairs:
                worst = max(
                    bad_pairs,
                    key=lambda pair: (pair["distance"], abs(pair["dx"]), abs(pair["dy"])),
                )
                row.update(worst)
                row["status"] = "misplaced"
                counts["misplaced"] += 1
            else:
                representative = max(
                    (pair for _, pair, _ in matched_records),
                    key=lambda pair: (pair["distance"], abs(pair["dx"]), abs(pair["dy"])),
                    default=None,
                )
                if representative is not None:
                    row.update(representative)
                row["status"] = "pass"
                counts["pass"] += 1
            if "oracle_page" in row:
                row["zone"] = "strip" if row["oracle_page"] - 1 >= base_pages else "base"
        rows_by_index[entry["index"]] = row
    rows = [rows_by_index[index] for index in range(len(values))]
    return {"stem": stem, "slug": slug, "rows": rows, "counts": counts}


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
                artifact_sheet_scope(artifact["slug"]),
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
    for report in reports:
        for key in totals:
            totals[key] += report["counts"][key]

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
    return 1 if summary["totals"]["missing"] or summary["totals"]["misplaced"] else 0


if __name__ == "__main__":
    sys.exit(main())
