"""Regression cases for fail-closed Layer 3 validation."""

from datetime import date
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest

from check_product_standard import validate


ROOT = Path(__file__).resolve().parents[2]
TODAY = date(2026, 11, 29)
PROFILE = (ROOT / "product-standard.toml").read_text(encoding="utf-8")


class StagingManifestTests(unittest.TestCase):
    def test_staging_domain_and_return_origin(self):
        staging = self.read_manifest()["environments"]["staging"]
        self.assertEqual(staging["domains"], [{"hostname": "staging.tryit.fun", "service": "web"}])
        self.assertEqual(staging["env"]["PUZZLED_PUBLIC_URL"], {"value": "https://staging.tryit.fun"})

    def test_staging_has_no_jobs_or_compute_schedule_opt_in(self):
        manifest = self.read_manifest()
        self.assertEqual(manifest["environments"]["staging"]["jobs"], [])
        enabled = [schedule["id"] for schedule in manifest["compute"]["schedules"] if schedule.get("previews")]
        self.assertEqual(enabled, [])

    @staticmethod
    def read_manifest():
        with (ROOT / "sylphx.toml").open("rb") as source:
            return tomllib.load(source)


class ProductStandardTests(unittest.TestCase):
    def test_profile(self):
        validate(tomllib.loads(PROFILE), TODAY)

    def test_malformed_profile_values(self):
        cases = (
            ("missing gate", 'runtime_budgets = "required"', "", "missing"),
            ("unknown gate", "runtime_budgets =", "performance =", "unexpected"),
            ("wrong version type", "schema_version = 1", "schema_version = true", "schema_version"),
            ("wrong viewport", '"390x844"', '"390x843"', "mobile_viewport"),
            ("wrong cap type", "[budgets]", "[budgets]\nclient_bundle_gzip_kb = true", "numeric cap"),
            ("subscription", 'subscription_7path = "required"', 'subscription_7path = "opt_out"', "subscription_7path"),
            ("accessibility", '"ui.typography_a11y" = "required"', '"ui.typography_a11y" = "opt_out"', "ui.typography_a11y"),
            ("startup", '"web.cold_start" = "required"', '"web.cold_start" = "opt_out"', "web.cold_start"),
            ("no exemption", '[opt_outs."web.mobile_matrix"]', '[opt_outs."uncatalogued"]', "missing.*web.mobile_matrix"),
            ("orphan exemption", '"web.mobile_matrix" = "opt_out"', '"web.mobile_matrix" = "required"', "unexpected.*web.mobile_matrix"),
            ("unquoted date", '"2027-02-27"', "2027-02-27", "quoted YYYY-MM-DD"),
            ("invalid date", '"2027-02-27"', '"2027-02-30"', "quoted YYYY-MM-DD"),
            ("future review", '"2026-11-29"', '"2026-11-30"', "future"),
            ("expired", 'reviewed_at = "2026-11-29"\nexpires_at = "2027-02-27"',
             'reviewed_at = "2026-11-28"\nexpires_at = "2026-11-29"', "expired"),
            ("91 days", '"2027-02-27"', '"2027-02-28"', "1–90 days"),
            ("missing reason", 'reason = "', 'comment = "', "missing.*reason"),
        )
        for name, before, after, error in cases:
            with self.subTest(name=name):
                self.assertIn(before, PROFILE)
                with self.assertRaisesRegex(ValueError, error):
                    validate(tomllib.loads(PROFILE.replace(before, after, 1)), TODAY)

    def test_cli_rejects_invalid_toml(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "product-standard.toml"
            path.write_text(PROFILE + "\n[unterminated", encoding="utf-8")
            result = subprocess.run(
                [sys.executable, str(Path(__file__).with_name("check_product_standard.py")), str(path)],
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 1)
            self.assertIn("Expected ']'", result.stderr)
