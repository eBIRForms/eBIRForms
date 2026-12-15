import json
import unittest

import generate_money_writer_keys


class GenerateMoneyWriterKeysTest(unittest.TestCase):
    def test_committed_file_matches_generated_writer_metadata(self):
        generated = generate_money_writer_keys.generate()
        with open(generate_money_writer_keys.OUTPUT, encoding="utf-8") as handle:
            committed = json.load(handle)
        self.assertEqual(committed, generated)

    def test_generated_keys_exclude_tin_and_include_the_dst_integrated_combs(self):
        generated = generate_money_writer_keys.generate()
        keys = [key for form in generated.values() for key in form]
        self.assertFalse([key for key in keys if "tin" in key.lower()])
        dst = generated.get("2000-dst-2018", {})
        self.assertEqual(len(dst), 12)
        self.assertTrue(all(index == 11 for index in dst.values()))
        self.assertEqual(
            generated.get("2200a-2020", {}).get("frm2200Av2020:txtPay_Penalties"),
            11,
        )

    def test_every_generated_key_matches_committed_amount_geometry(self):
        generated = generate_money_writer_keys.generate()
        for slug, entries in generated.items():
            with open(
                generate_money_writer_keys.ROOT / "sheets" / f"{slug}.json",
                encoding="utf-8",
            ) as handle:
                sheet = json.load(handle)
            cells = [
                cell
                for paper in sheet["papers"]
                for page in paper["pages"]
                for cell in page.get("cells", [])
            ]
            for writer_key, index in entries.items():
                keyed = [cell for cell in cells if cell.get("writer_key") == writer_key]
                self.assertTrue(keyed, f"{slug} {writer_key}")
                if index is None:
                    self.assertTrue(
                        any(cell.get("field_kind") == "text" for cell in keyed),
                        f"{slug} {writer_key} null-decimal entry is not a text amount cell",
                    )
                    continue
                matching = [
                    cell
                    for cell in keyed
                    if cell.get("field_kind") == "comb"
                    and generate_money_writer_keys.decimal_slot_index(cell) == index
                ]
                self.assertTrue(matching, f"{slug} {writer_key}")
                for cell in matching:
                    slots = cell.get("comb_slots") or []
                    decimal = next(item for item in slots if item.get("index") == index)
                    following = [item for item in slots if item.get("index", -1) > index]
                    self.assertIsNone(decimal.get("input"))
                    self.assertEqual(len(following), 2)
                    self.assertTrue(all(item.get("input") is not None for item in following))


if __name__ == "__main__":
    unittest.main()
