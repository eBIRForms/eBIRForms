"""Store-text and privacy-policy guards for the 1.0.2 account claims."""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STORES = ROOT / "docs" / "stores"
FORBIDDEN = ("independent software", "not affiliated with the BIR", "official forms at bir.gov.ph")


def text(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf-8")


def google_whats_new() -> str:
    return text("docs/stores/google/whats-new.md").split("```text", 1)[1].split("```", 1)[0].strip()


def tin_check_digit(first_eight: str) -> int:
    """The rule of `official_tin_check_digit` in crates/bir-core/src/validation.rs."""
    total = 0
    for index, digit in enumerate(first_eight):
        number = ((int(digit) + 8 - index) % 10) * (256 >> index)
        while number >= 10:
            number = sum(int(d) for d in str(number))
        total += number
    return (10 - total % 10) % 10


class StoreTextTests(unittest.TestCase):
    def test_the_removed_affiliation_sentence_has_no_replacement(self):
        for path in [ROOT / "PRIVACY_POLICY.md", *STORES.rglob("*")]:
            if not path.is_file():
                continue
            body = path.read_text(encoding="utf-8").lower()
            for phrase in FORBIDDEN:
                self.assertNotIn(phrase.lower(), body, f"{path}: {phrase}")

    def test_app_name_and_exact_microsoft_keywords(self):
        for store in ("apple", "google", "microsoft"):
            listing = text(f"docs/stores/{store}/listing.md")
            self.assertIn("## App name\n\nBuwiz Forms", listing)
            self.assertNotIn("## App name\n\neBIRForms", listing)
        microsoft = text("docs/stores/microsoft/listing.md")
        keywords = microsoft.split("## Search keywords (exact)", 1)[1].strip()
        self.assertEqual(keywords.split(", "), ["BIR", "eBIRForms", "Philippines", "tax", "returns", "filing", "2551Q"])
        self.assertIn("44 BIR forms", microsoft)
        self.assertNotIn("1701Q", keywords)
        self.assertNotIn("1601C", keywords)
        self.assertNotIn("accounting", keywords)

    def test_store_field_lengths(self):
        apple = text("docs/stores/apple/listing.md")
        promo = apple.split("## Promotional text (170 characters max)", 1)[1].split("## Description", 1)[0].strip()
        apple_description = apple.split("## Description", 1)[1].split("## Keywords", 1)[0].strip()
        apple_keywords = apple.split("## Keywords (100 characters max, comma-separated, no spaces needed)", 1)[1].strip()
        self.assertLessEqual(len(promo), 170)
        self.assertLessEqual(len(apple_description), 4000)
        self.assertLessEqual(len(apple_keywords), 100)
        google = text("docs/stores/google/listing.md")
        short = google.split("## Short description (80 characters max)", 1)[1].split("## Full description", 1)[0].strip()
        google_full = google.split("## Full description", 1)[1].strip()
        self.assertLessEqual(len(short), 80)
        self.assertLessEqual(len(google_full), 4000)
        google_notes = text("docs/stores/google/review-notes.md").split("```text", 1)[1].split("```", 1)[0].strip()
        self.assertLessEqual(len(google_notes), 500)
        microsoft = text("docs/stores/microsoft/listing.md")
        microsoft_description = microsoft.split("## Description", 1)[1].split("## Search keywords", 1)[0].strip()
        self.assertLessEqual(len(microsoft_description), 4000)
        self.assertLessEqual(len(text("docs/stores/apple/review-notes-plain.txt")), 4000)

    def test_whats_new_texts_fit_the_store_limits_and_shipped_features(self):
        apple = text("docs/stores/apple/whats-new.md")
        ios = apple.split("## iPhone and iPad", 1)[1].split("## Mac", 1)[0].strip()
        mac = apple.split("## Mac", 1)[1].strip()
        self.assertLessEqual(len(ios), 4000)
        self.assertLessEqual(len(mac), 4000)
        google = google_whats_new()
        microsoft = text("docs/stores/microsoft/whats-new.md").split("```text", 1)[1].split("```", 1)[0].strip()
        self.assertLessEqual(len(google), 500)
        self.assertLessEqual(len(microsoft), 1500)
        for body in (ios, mac, google, microsoft):
            lower = body.lower()
            for phrase in ("save as pdf", "bir form 2307"):
                self.assertIn(phrase, lower)
            self.assertNotIn("confirmation", lower)
            self.assertNotIn("copy", lower)
        for body in (ios, mac, microsoft):
            for phrase in ("natively", "no embedded web view"):
                self.assertIn(phrase, body.lower())
        self.assertIn("follows your edits live", mac)
        self.assertIn("follows your edits live", microsoft)
        self.assertNotIn("follows your edits live", ios)

    def test_google_full_description_has_the_disclaimer_and_official_sources(self):
        google_full = text("docs/stores/google/listing.md").split("## Full description", 1)[1].strip()
        disclaimer = ("Disclaimer: Buwiz Forms is an independent app. It is not a government app and does not represent "
                      "the Bureau of Internal Revenue (BIR) or any government entity.")
        self.assertEqual(google_full.split("\n", 1)[0], disclaimer)
        sources = google_full.split("Source of government information\n", 1)[1]
        links = [line.rsplit(" ", 1)[1] for line in sources.splitlines() if line.startswith("• ")]
        self.assertEqual(links, ["https://www.bir.gov.ph", "https://www.bir.gov.ph/bir-forms",
                                 "https://www.bir.gov.ph/tax-code", "https://www.bir.gov.ph/tax-reminder"])
        self.assertIn("No return is sent merely by editing, checking or printing", google_full)
        self.assertIn("You need a Buwiz account to use the app", google_full)
        self.assertIn("Once a TIN is on your Buwiz account, that profile's registration details are also kept in the account", google_full)
        self.assertIn("This is not a receipt from the BIR", google_full)
        self.assertIn("This is Buwiz's own check; the BIR has no part in it.", google_full)

    def test_google_whats_new_compares_with_no_earlier_version(self):
        self.assertNotRegex(google_whats_new().lower(), r"\bnow\b|\bno longer\b|\bnew\b|\bfirst version\b")

    def test_store_texts_say_which_forms_the_app_files(self):
        """docs/FORMS.md is the list; 2307 is not in it, and is only printed."""
        rows = re.findall(r"^\| (\d{4}[A-Z]*) \|(?:[^|\n]*\|){3} (yes|no) \|", text("docs/FORMS.md"), re.M)
        filed = [code for code, queue in rows if queue == "yes"]
        kept = sorted(code for code, queue in rows if queue == "no")
        self.assertEqual((len(rows), kept), (43, ["2200A", "2200AN", "2200M", "2200P"]))
        bodies = {f"{store} listing": text(f"docs/stores/{store}/listing.md") for store in ("apple", "google", "microsoft")}
        for name, body in {**bodies, "google what's new": google_whats_new()}.items():
            self.assertIn(f"{len(rows) + 1} BIR forms", body, name)
            self.assertRegex(body, rf"\b{len(filed)} of (them|the forms)\b", name)
            self.assertIn("BIR Forms 2200A, 2200AN, 2200M and 2200P can be prepared and printed, but not filed from the app", body, name)
            self.assertIn("BIR Form 2307 is a certificate to print", body, name)
        self.assertIn(f"{len(filed)} of them can be filed from the app", text("README.md"))

    def test_reviewers_get_a_tin_the_app_takes(self):
        for store in ("apple", "google", "microsoft"):
            notes = text(f"docs/stores/{store}/review-notes.md")
            tins = set(re.findall(r"\b\d{3}-\d{3}-\d{3}\b", notes))
            self.assertEqual(tins, {"000-123-453", "111-111-114"}, store)
            for tin in tins:
                digits = tin.replace("-", "")
                self.assertEqual(tin_check_digit(digits[:8]), int(digits[8]), tin)
        self.assertNotEqual(tin_check_digit("12345678"), 9, "a TIN like 123-456-789 is refused")
        self.assertIn("TIN 000-123-453", text("docs/stores/google/review-notes.md").split("```text", 1)[1])

    def test_reviewer_notes_quote_the_app_word_for_word(self):
        """A button or sentence in double quotes stands in the app's own code; a phone says "device" where a computer says "computer"."""
        comment = re.compile(r"/\*.*?\*/|(?<!:)//[^\n]*", re.S)
        files = [path for folder in ("lib", "screens", "shell") for path in sorted((ROOT / "nsh" / folder).rglob("*.ts*")) if ".test." not in path.name]
        files += [ROOT / "crates" / path for path in ("bir-app-api/src/tax_profile_module.rs", "bir-core/src/relay.rs", "bir-submit/src/client.rs")]
        app = comment.sub("", "\n".join(path.read_text(encoding="utf-8") for path in files))
        app = (app + app.replace("this computer", "this device")).lower()
        for store in ("apple", "google", "microsoft"):
            quoted = re.findall(r'"([^"\n]+)"', text(f"docs/stores/{store}/review-notes.md"))
            self.assertGreater(len(quoted), 20, store)
            for words in quoted:
                self.assertIn(words.rstrip(".").lower(), app, f"{store}: {words}")

    def test_google_app_content_answers_every_declaration(self):
        sheet = text("docs/stores/google/app-content.md")
        rows = dict(re.findall(r"^\| ([^|]+?) \| ([^|]+?) \|", sheet, re.M))
        for name, answer in (("Privacy policy", "`https://forms.buwiz.com/privacy`"), ("Ads", "No, "), ("Advertising ID", "No, "),
                             ("Sign-in details (app access)", "All of the app is restricted"), ("Government apps", "No, "),
                             ("Financial features", '"My app doesn\'t provide any financial features"'),
                             ("Health apps", '"My app doesn\'t provide any health features"'), ("News apps", "No"),
                             ("Category", "Finance"), ("Contact email", "support@buwiz.com"), ("Package name", "`com.buwiz.forms`"), ("Website", "`https://forms.buwiz.com`"), ("Tags", "Up to five")):
            self.assertTrue(rows.get(name, "").startswith(answer), f"{name}: {rows.get(name)}")
        self.assertIn("app-content.md", text("docs/stores/google/README.md"))

    def test_google_data_safety_answers_every_type_the_app_touches(self):
        rows = dict(re.findall(r"^\| ([^|]+?) \| (Yes|No)", text("docs/stores/google/data-safety.md"), re.M))
        for name in ("Name", "Email address", "Address", "Phone number", "User IDs", "Device or other IDs", "Diagnostics",
                     "Financial info: other financial info", "Financial info: user payment info",
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
                     "Other personal info / TIN / date of birth", "Photos (Photos and videos)", "Files and docs"):
            self.assertEqual(rows.get(name), "Yes", name)
        for name in ("Financial info: purchase history, credit score", "Messages: emails", "Contacts, microphone, location"):
=======
                     "Other personal info / TIN / date of birth", "Photos (Photos and videos)", "Files and docs",
                     "Messages: emails", "App activity: app interactions"):
            self.assertEqual(rows.get(name), "Yes", name)
        for name in ("Financial info: purchase history, credit score", "Contacts, microphone, location"):
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
            self.assertEqual(rows.get(name), "No", name)

    def test_google_encryption_answer_follows_the_policy(self):
        row = next(line for line in text("docs/stores/google/data-safety.md").splitlines() if line.startswith("| Encrypted in transit? |"))
        plain_http = "falling back to plain HTTP" in text("PRIVACY_POLICY.md")
        self.assertEqual("**No** while" in row, plain_http, "the answer is No while the policy names plain HTTP, and Yes once it does not")

    def test_google_texts_name_no_government_program(self):
        google = "".join(text(f"docs/stores/google/{name}.md") for name in ("listing", "whats-new", "review-notes", "app-content"))
        for phrase in ("ebirforms", "electronic bir"):
            self.assertNotIn(phrase, google.lower())

    def test_the_app_names_the_old_program_only_where_android_has_other_words(self):
        """nsh/lib/oldProgram.ts holds both sets of words, and its own test reads Android's. shell/desktop never runs on a phone."""
        comment = re.compile(r"/\*.*?\*/|(?<!:)//[^\n]*", re.S)
        named = []
        for folder in ("lib", "screens", "shell", "ui"):
            for path in sorted((ROOT / "nsh" / folder).rglob("*.ts*")):
                if ".test." in path.name or path.name == "oldProgram.ts" or "desktop" in path.parts:
                    continue
                code = comment.sub("", path.read_text(encoding="utf-8"))
                if re.search(r"\beBIRForms\b|Electronic BIR", code):
                    named.append(str(path.relative_to(ROOT)))
        self.assertEqual(named, [])

    def test_store_texts_describe_the_102_account_features(self):
        google = text("docs/stores/google/listing.md")
        google_full = google.split("## Full description", 1)[1]
        self.assertIn("Prepare, check, print and file Philippine BIR tax returns.", google)
        self.assertIn("Buwiz Forms prepares, validates, prints and files Philippine BIR returns on Android phones and tablets.", google_full)
        for phrase in ("sync", "verification", "Sharing", "Buwiz confirmation address", "copy"):
            self.assertNotIn(phrase, google_full, f"google listing keeps the original description: {phrase}")
        for store in ("apple", "microsoft"):
            listing = text(f"docs/stores/{store}/listing.md")
            for phrase in ("sync", "verification", "Sharing"):
                self.assertIn(phrase, listing, f"{store}: {phrase}")
            for phrase in ("Buwiz confirmation address", "account feed", "24-hour safety wait"):
                self.assertNotIn(phrase, listing, f"{store} keeps the server-dark feature out of the listing: {phrase}")
        for store in ("apple", "google", "microsoft"):
            notes = text(f"docs/stores/{store}/review-notes.md")
            self.assertIn("This is a practice account: Buwiz never reviews its papers.", notes)
            self.assertIn("Unlock Buwiz Forms", notes)
            self.assertIn("Print preview", notes)
            self.assertIn("Cancel queue", notes)
            self.assertIn("reserved test TIN", notes)
            self.assertIn("makes the return a draft again", notes)
            self.assertNotIn("stay Queued", notes)
            self.assertNotIn("Unlock eBIRForms", notes)
            self.assertNotIn("Skip for now", notes)
            self.assertNotIn("Sign-in code:", notes)
            self.assertNotIn("Email:", notes)
        microsoft_notes = text("docs/stores/microsoft/review-notes.md")
        self.assertLessEqual(len(microsoft_notes.strip()), 2000)
        for phrase in ("uses no camera", "Choose files", "phone link", "refuses papers and sharing"):
            self.assertIn(phrase, microsoft_notes)
        microsoft_data = text("docs/stores/microsoft/data-safety.md").lower()
        for phrase in ("photos", "files and documents", "tax-profile registration details synced", "owner-approved share"):
            self.assertIn(phrase, microsoft_data)
        plain = text("docs/stores/apple/review-notes-plain.txt")
        apple_md = text("docs/stores/apple/review-notes.md").split("## Paste-ready source", 1)[1].strip()
        self.assertEqual(apple_md, plain.strip())
        self.assertIn("This is a practice account: Buwiz never reviews its papers.", plain)
        self.assertIn("On iPhone and iPad, tapping a paper tile opens the camera", plain)
        self.assertIn("system file/photo picker", plain)
        self.assertNotIn("Sign-in code:", plain)
        self.assertNotIn("Email:", plain)

    def test_privacy_policy_covers_the_102_account_facts(self):
        policy = " ".join(text("PRIVACY_POLICY.md").split())
        for phrase in (
            "drafts: they do not reach the review queue",
            "30 days after they were uploaded",
            "sealed with AES-256-GCM",
            "invite",
            "Ask to file",
            "Practice accounts",
            "at most 400 days",
            "24 hours after confirmation",
            "the mail service deletes its copy",
            "keeps no copy",
            "refuses a practice account before any ticket is issued",
            "one send already under way may still arrive once",
            "including after confirmation, until that record is deleted about 30 days after it was made",
            "synced profile details",
            "the sharing invitations you made, the requests to file you made or got, and the access you gave or were given",
<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
            "We turn the Buwiz confirmation address, the list of confirmations in the app (the account feed) and the copy on for an account.",
=======
            "We turn the Buwiz confirmation address, Mail (the page that shows the letters, in the app and on the website) and the copy on for an account.",
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
            "Queue does not send for a practice account",
            "ever sent to the BIR",
            "last three root digits",
        ):
            self.assertIn(phrase, policy)
        self.assertNotIn("TINs do appear in them", policy)
        self.assertNotIn("No sale or sharing of personal data.", policy)
        self.assertNotIn("owner's profile details", policy.lower())
        self.assertNotIn("copied by account sync to the devices", policy.lower())
        self.assertIn("or for a TIN another account has shared with yours for filing", policy)

<<<<<<< 900d79b1c8e8ff5991c4dcc4fe9191ed5de8010f
    def test_claim_audits_and_readmes_name_their_version_and_base(self):
        for store in ("apple", "google", "microsoft"):
=======
    def test_mail_is_in_the_notes_the_answers_and_the_policy_and_not_yet_in_the_listings(self):
        """Reviewers see Mail with test letters. The listings name it in a change of their own, once it is on for everybody."""
        for store in ("apple", "google", "microsoft"):
            notes = text(f"docs/stores/{store}/review-notes.md")
            self.assertIn('"Mail"', notes, store)
            self.assertRegex(notes, "(three|3) test letters", store)
            for name in ("listing", "whats-new"):
                self.assertNotRegex(text(f"docs/stores/{store}/{name}.md"), r"\bMail\b", f"{store}: {name}")
        for path in ("apple/privacy-answers", "google/data-safety", "microsoft/data-safety"):
            answers = text(f"docs/stores/{path}.md")
            for phrase in ("the BIR's confirmation letters that came to", "at most 400 days", '"Can read mail"', "the person opened"):
                self.assertIn(phrase, answers, f"{path}: {phrase}")
        policy = " ".join(text("PRIVACY_POLICY.md").split())
        for phrase in ("**Can read mail** is a switch of its own.", "It does not carry the return itself.",
                       "The pages of our staff do not show the letters", "A TIN's letters are kept for at most 400 days.",
                       "A mark is deleted with its letter.", "We can turn Mail off."):
            self.assertIn(phrase, policy)

    def test_claim_audits_and_readmes_name_their_version_and_base(self):
        for store in ("apple", "google", "microsoft"):
>>>>>>> 719da3087ea824333e3d3f048c3d2d669c427b03
            self.assertIn("1.0.3", text(f"docs/stores/{store}/README.md"))
            for path in sorted((STORES / store).iterdir()):
                self.assertNotIn("1.0.2", path.read_text(encoding="utf-8"), path.name)
            audit = text(f"docs/stores/{store}/claim-audit.md")
            self.assertRegex(audit, r"Audit base: `origin/main` `[0-9a-f]{8,9}` \(`[0-9a-f]{40}`\)")
            lower = audit.lower()
            for phrase in ("account sync", "verification", "sharing", "buwiz confirmation", "copy"):
                self.assertIn(phrase, lower, f"{store}: {phrase}")
            self.assertIn("44 bir forms in this release", lower)
            self.assertIn("2307", lower)
        microsoft_readme = text("docs/stores/microsoft/README.md")
        self.assertIn("Partner Center signs the Store package", microsoft_readme)
        self.assertNotIn("signed `.msix`", microsoft_readme)

    def test_diagnostics_answers_match_the_ios_privacy_manifest(self):
        expected = "Other diagnostic data is collected for app functionality, linked pseudonymously, and not used for tracking"
        for path in (
            "docs/stores/apple/privacy-answers.md",
            "docs/stores/google/data-safety.md",
            "docs/stores/microsoft/data-safety.md",
        ):
            self.assertIn(expected, text(path))


if __name__ == "__main__":
    unittest.main()
