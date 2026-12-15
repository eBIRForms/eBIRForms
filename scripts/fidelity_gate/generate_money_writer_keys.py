"""Generate committed money-comb writer-key metadata.

The output is deterministic derived data, not a hand-maintained list. A writer
key is included only when committed metadata identifies it as a decimal-amount
or split-cent amount field and the committed sheet comb has exactly one unused
decimal slot followed by exactly two usable centavo slots. TIN and other
identification combs are never inferred from slot shape.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "scripts" / "fidelity_gate" / "money_writer_keys.json"


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def form_key_map():
    result = {}
    for path in sorted((ROOT / "html-frozen" / "keys").glob("*.json")):
        data = read_json(path)
        result[data["html_slug"]] = data["form_id"]
    return result


def decimal_amount_keys(form_id):
    path = ROOT / "rules" / "forms" / form_id / "fields.json"
    if not path.exists():
        return set()
    result = set()
    for field in read_json(path).get("fields", []):
        default_value = field.get("default_value")
        decimal_default = isinstance(default_value, str) and re.fullmatch(
            r"[+-]?\d+\.\d{2}", default_value
        )
        if field.get("logical_type") != "decimal-amount" and not decimal_default:
            continue
        for key in (field.get("serialized_key"), field.get("field_key")):
            if key:
                result.add(key)
    return result


def decimal_slot_index(cell):
    slots = cell.get("comb_slots") or []
    matches = []
    for slot in slots:
        index = slot.get("index")
        if not isinstance(index, int) or index <= 0 or slot.get("input") is not None:
            continue
        following = [item for item in slots if item.get("index", -1) > index]
        if len(following) == 2 and all(
            item.get("input") is not None for item in following
        ):
            matches.append(index)
    return matches[0] if len(matches) == 1 else None


def sheet_cells(sheet):
    for paper in sheet.get("papers", []):
        for page in paper.get("pages", []):
            yield from page.get("cells", [])


def writer_amount_keys(slug):
    path = ROOT / "html-frozen" / slug / "writer-cells.json"
    if not path.exists():
        return set(), {}
    data = read_json(path)
    keys = set()
    decimal_html_ids = {}
    for join in data.get("money_joins", []):
        decimal_html_id = join.get("decimal_html_id")
        if decimal_html_id:
            keys.add(join["writer_key"])
            decimal_html_ids[join["writer_key"]] = decimal_html_id
    for join in data.get("joins", []):
        reason = join.get("reason", "").lower()
        if "do not enter centavos" in reason:
            continue
        if "centavo" in reason or "grey dot slot" in reason or "amount text cell" in reason:
            keys.add(join["writer_key"])
    return keys, decimal_html_ids


def generate():
    key_map = form_key_map()
    result = {}
    for sheet_path in sorted((ROOT / "sheets").glob("*.json")):
        sheet = read_json(sheet_path)
        slug = sheet["slug"]
        cells = list(sheet_cells(sheet))
        cells_by_id = {cell.get("id"): cell for cell in cells}
        logical_keys = decimal_amount_keys(key_map.get(slug, ""))
        writer_keys, decimal_html_ids = writer_amount_keys(slug)
        candidates = logical_keys | writer_keys
        values = {}
        for cell in cells:
            writer_key = cell.get("writer_key")
            if not writer_key or writer_key not in candidates:
                continue
            if cell.get("field_kind") != "comb":
                if writer_key in writer_keys:
                    values.setdefault(writer_key, None)
                continue
            # A committed decimal join identifies the integrated comb itself;
            # other candidates must carry their decimal slot in that same comb.
            index = decimal_slot_index(cell)
            if index is not None:
                values[writer_key] = index
        # The decimal-html join is explicit even when the same writer key also
        # appears on a separate peso/cent pair elsewhere in the form.
        for writer_key, html_id in decimal_html_ids.items():
            cell = cells_by_id.get(html_id)
            index = decimal_slot_index(cell or {})
            if cell is not None and index is not None:
                values[writer_key] = index
        if values:
            result[slug] = dict(sorted(values.items()))
    return result


def main():
    generated = generate()
    if "--check" in sys.argv:
        current = read_json(OUTPUT)
        if current != generated:
            print("money_writer_keys.json is stale; run generate_money_writer_keys.py")
            return 1
        return 0
    OUTPUT.write_text(
        json.dumps(generated, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    print(f"wrote {OUTPUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
