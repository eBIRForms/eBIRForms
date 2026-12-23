"""Text boxes keep what the person types: no text input of the app leaves the system's autocorrection on.

The kit's `autoCorrect` (on unless set) covers spelling, smart quotes and dashes, and text replacement on every
system. The headless screen tests cannot read it, so this reads the app's sources.
"""
from pathlib import Path
import re
import unittest


REPO = Path(__file__).resolve().parents[2]
NSH = REPO / "nsh"

# The kit's text-taking parts whose own input has autocorrection off (nsh-base: combobox.rs, otp_input.rs,
# number_input.rs, time_field.rs), and the names that are not a box.
KIT_OFF_ITSELF = {"Combobox", "OtpInput", "NumberInput", "TimeField", "InputRef", "OtpInputRef"}
KIT_TEXT = re.compile(r"Input|Text(?:Area|area|Field)|Combobox|Command|Emoji|Editor|AlertDialog|TimeField|Search")

COMMENTS = re.compile(r"/\*.*?\*/|(?<![:\"'`])//[^\n]*", re.S)
KIT_IMPORT = re.compile(r'import\s+(type\s+)?([^;]*?)\s+from\s+"(nsh(?:/[^"]*)?)"', re.S)


def app_sources():
    for path in sorted(NSH.rglob("*.tsx")):
        parts = path.relative_to(NSH).parts
        if ".test." not in path.name and not {"node_modules", "target", "examples"} & set(parts):
            yield path


def without_comments(source):
    return COMMENTS.sub("", source)


def kit_imports(source):
    """(imported name, local name) of every value the source takes from the kit."""
    for only_types, names, _ in KIT_IMPORT.findall(source):
        if only_types:
            continue
        if "*" in names:
            yield "*", names
            continue
        for name in names.strip("{} \n").split(","):
            words = name.split()
            if words and words[0] != "type":
                yield words[0], words[-1]


def tags(source, name):
    """The opening tag of each `<name` element, its braces balanced."""
    for start in re.finditer(rf"<{re.escape(name)}(?=[\s/>])", source):
        depth = 0
        for at in range(start.end(), len(source)):
            char = source[at]
            depth += (char == "{") - (char == "}")
            if char == ">" and depth == 0:
                yield source[start.start():at + 1]
                break


def problems(source, may_hold_input=False):
    source = without_comments(source)
    found = []
    for name, local in kit_imports(source):
        if name == "*":
            found.append(f"imports the whole kit ({local}): import the parts by name")
        elif name == "Input" and may_hold_input:
            boxes = list(tags(source, local))
            if len(boxes) != len(re.findall(rf"\b{re.escape(local)}\b", source)) - 1:
                found.append("uses the kit's Input other than as an element")
            for box in boxes:
                if re.findall(r"\bautoCorrect\b(?:=\{[^}]*\})?", box) != ["autoCorrect={false}"]:
                    found.append("an Input without autoCorrect={false}")
                if re.search(r"\{\s*\.\.\.", box):
                    found.append("an Input with spread props, which can set autoCorrect")
        elif KIT_TEXT.search(name) and name not in KIT_OFF_ITSELF:
            found.append(f"takes {name} from the kit: use a field of nsh/ui/fields.tsx")
    return found


class TypedTextStaysTest(unittest.TestCase):
    def test_no_text_input_of_the_app_leaves_autocorrection_on(self):
        found = {}
        for path in app_sources():
            name = path.relative_to(NSH).as_posix()
            wrong = problems(path.read_text(encoding="utf-8"), may_hold_input=name == "ui/fields.tsx")
            if wrong:
                found[name] = wrong
        self.assertEqual(found, {})

    def test_the_fields_hold_the_two_inputs_the_check_reads(self):
        source = without_comments((NSH / "ui/fields.tsx").read_text(encoding="utf-8"))
        self.assertEqual(len(list(tags(source, "Input"))), 2, "TextField and PinCells")

    def test_names_and_addresses_are_typed_in_a_text_field(self):
        for name in ("screens/taxpayer/NewTaxpayer.tsx", "screens/form/controls/FieldControl.tsx"):
            source = without_comments((NSH / name).read_text(encoding="utf-8"))
            self.assertRegex(source, r"import\s*\{[^}]*\bTextField\b[^}]*\}\s*from\s*\"[./]+/ui(?:/fields)?\"", name)
            self.assertTrue(list(tags(source, "TextField")), name)
        # The new tax profile's text boxes are one helper's: its TextField, by the draft's key.
        new = without_comments((NSH / "screens/taxpayer/NewTaxpayer.tsx").read_text(encoding="utf-8"))
        self.assertIn("testID={`new-tp-${key}`}", "".join(tags(new, "TextField")))
        for key in ("name", "registered_address"):
            self.assertIn(f'{{text("{key}",', new)

    def test_the_check_finds_an_input_that_leaves_it_on(self):
        kit = 'import { Input } from "nsh/base";\n'
        self.assertEqual(problems(kit + "<Input value={v()} autoCorrect={false} />", True), [])
        for source in (
            kit + "<Input value={v()} />",
            kit + "<Input onChange={(e) => set(e.value)} autoCorrect={props.on ? false : undefined} />",
            kit + "<Input autoCorrect />",
            kit + "<Input /* autoCorrect={false} */ />",
            kit + "<Input autoCorrect={false} {...props} />",
            kit + "const Box = Input;",
            'import { Input as Box } from "nsh/base";\n<Box value="" />',
        ):
            self.assertNotEqual(problems(source, True), [], source)
        for source in (
            kit + "<Input autoCorrect={false} />",
            'import { Button, Command } from "nsh/base";',
            'import * as kit from "nsh/base";',
        ):
            self.assertNotEqual(problems(source), [], source)


if __name__ == "__main__":
    unittest.main()
