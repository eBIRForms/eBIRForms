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

# A string or a comment, whichever starts first: a string keeps its text ("image/*" opens no comment).
STRING_OR_COMMENT = re.compile(
    r"""("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)|/\*.*?\*/|(?<!:)//[^\n]*""", re.S)
KIT = r"""["'`]nsh(?:/[^"'`]*)?["'`]"""
KIT_FROM = re.compile(
    r"\b(import|export)\s*(type\b(?!\s*,|\s+from))?\s*((?:[\w$]+\s*,?\s*)?(?:\{[^}]*\}|\*(?:\s*as\s+[\w$]+)?)?)\s*from\s*" + KIT)
# `import("nsh").JSX` names a type; any other import() or require() takes the kit's parts while the app runs.
KIT_CALL = re.compile(r"\b(?:import|require)\s*\(\s*" + KIT + r"\s*\)(?!\s*\.\s*[A-Z])")


def app_sources():
    for path in sorted([*NSH.rglob("*.tsx"), *NSH.rglob("*.ts")]):
        parts = path.relative_to(NSH).parts
        if (not path.name.endswith(".d.ts") and ".test." not in path.name
                and not {"node_modules", "target", "examples", ".nsh"} & set(parts)):
            yield path


def without_comments(source):
    return STRING_OR_COMMENT.sub(lambda found: found[1] or "", source)


def kit_names(source):
    """(import or export, the kit's name, the local name) of every value the source takes from the kit; "*" for all of it."""
    for how, only_types, names in KIT_FROM.findall(source):
        if only_types:
            continue
        outside, _, inside = names.partition("{")
        if outside.strip(" ,\n"):
            yield how, "*", outside.strip()
        for name in inside.rstrip("} \n").split(","):
            words = name.replace('"', "").replace("'", "").split()
            if words and words[0] != "type":
                yield how, words[0], words[-1]
    for call in KIT_CALL.findall(source):
        yield "import()", "*", call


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
    for how, name, local in kit_names(source):
        if name == "*":
            found.append(f"{how} of the whole kit ({local}): import the parts by name")
            continue
        text = KIT_TEXT.search(name) and name not in KIT_OFF_ITSELF
        if text and not (name == "Input" and how == "import" and may_hold_input):
            found.append(f"{how} of the kit's {name}: use a field of nsh/ui/fields.tsx")
            continue
        if name not in ("Input", "Select"):
            continue
        if how == "export":
            found.append(f"export of the kit's {name}: wrap it in nsh/ui")
            continue
        parts = list(tags(source, local))
        code = STRING_OR_COMMENT.sub('""', source)
        if len(parts) != len(re.findall(rf"(?<!/)\b{re.escape(local)}\b", code)) - 1:
            found.append(f"uses the kit's {name} other than as an element")
        for part in parts:
            if re.search(r"\{\s*\.\.\.", part):
                found.append(f"the kit's {name} with spread props, which can turn correction on")
            if name == "Input" and re.findall(r"\bautoCorrect\b(?:=\{[^}]*\})?", part) != ["autoCorrect={false}"]:
                found.append("an Input without autoCorrect={false}")
            # The search box of the kit's Select corrects what is typed, and it has no switch.
            if name == "Select" and re.search(r"\bsearchable\b", part):
                found.append("a Select with the kit's search box: use ComboField")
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
            'const accept = "image/*";\n' + kit + "<Input /> /* end */",
        ):
            self.assertNotEqual(problems(source, True), [], source)
        for source in (
            kit + "<Input autoCorrect={false} />",
            'import { Button, Command } from "nsh/base";',
            'import * as kit from "nsh/base";',
            'import kit from "nsh/base";',
            "import { Input } from 'nsh/base';",
            'const accept = "image/*";\nimport { Input } from "nsh/base"; /* end */',
            'export { Input } from "nsh/base";',
            'export { Select as Pick } from "nsh/base";',
            'export * from "nsh/base";',
            "export * as kit from 'nsh/base';",
            'const { Input } = await import("nsh/base");',
            "const kit = require('nsh/base');",
            'import { Select } from "nsh/base";\n<Select items={items()} searchable />',
            'import { Select } from "nsh/base";\n<Select {...props} />',
        ):
            self.assertNotEqual(problems(source), [], source)
        for source in (
            'import type { Input } from "nsh/base";',
            'import { type InputRef, Button, Combobox } from "nsh/base";',
            'const box: import("nsh").JSX.Element = <View />;',
            'import { Select, Button } from "nsh/base";\n<Select items={items()} onChange={(e) => set(e.value)} />',
            '// import { Input } from "nsh/base";',
        ):
            self.assertEqual(problems(source), [], source)


if __name__ == "__main__":
    unittest.main()
