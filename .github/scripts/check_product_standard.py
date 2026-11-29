"""Validate Tryit's Layer 3 profile, not evidence of gate adoption."""

from datetime import date, datetime, timezone
from math import isfinite
from pathlib import Path
import sys
import tomllib


IDENTITY = {
    "schema_version": 1,
    "product": "tryit",
    "owner_rd": "maya",
    "owner_ops": "nora",
    "layers": ["layer0-app", "layer2-consumer-saas"],
}
BUDGETS = {
    "first_value_seconds": 60,
    "desktop_viewport": "1440x900",
    "mobile_viewport": "390x844",
}
OPTIONAL_CAPS = {"client_bundle_gzip_kb", "frame_p99_ms"}
REQUIRED_GATES = {
    "subscription_7path", "fail_closed_safety", "promise_equals_reality",
    "platform_first_contracts", "cold_user_60s", "visual_craft_dual_viewport",
    "runtime_budgets", "human_authentic_ux", "ledger_and_data_rights",
}
RUNTIME_REQUIRED = {"web.cold_start", "ui.typography_a11y"}
RUNTIME_EXEMPTIBLE = {"web.mobile_matrix", "native.lifecycle", "render.budgets"}


def check_keys(value, path, required, optional=()):
    if not isinstance(value, dict):
        raise ValueError(f"{path}: expected a TOML table")
    missing = set(required) - value.keys()
    unknown = value.keys() - set(required) - set(optional)
    if missing or unknown:
        raise ValueError(f"{path}: missing {sorted(missing)}, unexpected {sorted(unknown)}")


def expect_values(table, expected):
    for key, want in expected.items():
        got = table[key]
        if type(got) is not type(want) or got != want:
            raise ValueError(f"{key}: expected {want!r}")


def iso_date(value, path):
    if isinstance(value, str):
        try:
            parsed = date.fromisoformat(value)
            if value == parsed.isoformat():
                return parsed
        except ValueError:
            pass
    raise ValueError(f"{path}: expected a quoted YYYY-MM-DD date")


def validate(profile, today):
    check_keys(profile, "profile", IDENTITY.keys() | {"budgets", "gates"}, {"opt_outs"})
    expect_values(profile, IDENTITY)

    budgets = profile["budgets"]
    check_keys(budgets, "budgets", BUDGETS, OPTIONAL_CAPS)
    expect_values(budgets, BUDGETS)
    for key in OPTIONAL_CAPS & budgets.keys():
        cap = budgets[key]
        if type(cap) not in (int, float) or cap <= 0 or (type(cap) is float and not isfinite(cap)):
            raise ValueError(f"budgets.{key}: expected a finite positive numeric cap")

    gates = profile["gates"]
    check_keys(gates, "gates", REQUIRED_GATES | {"runtime"})
    expect_values(gates, dict.fromkeys(REQUIRED_GATES, "required"))
    runtime = gates["runtime"]
    check_keys(runtime, "gates.runtime", RUNTIME_REQUIRED | RUNTIME_EXEMPTIBLE)
    expect_values(runtime, dict.fromkeys(RUNTIME_REQUIRED, "required"))
    opted_out = set()
    for key in RUNTIME_EXEMPTIBLE:
        if runtime[key] not in ("required", "opt_out"):
            raise ValueError(f"gates.runtime.{key}: expected required or opt_out")
        if runtime[key] == "opt_out":
            opted_out.add(key)

    exemptions = profile.get("opt_outs", {})
    check_keys(exemptions, "opt_outs", opted_out)
    for key, exemption in exemptions.items():
        path = f"opt_outs.{key}"
        check_keys(exemption, path, {"reason", "reviewed_at", "expires_at"})
        reason = exemption["reason"]
        if not isinstance(reason, str) or not reason.strip():
            raise ValueError(f"{path}.reason: expected a nonempty reason")
        reviewed = iso_date(exemption["reviewed_at"], f"{path}.reviewed_at")
        expires = iso_date(exemption["expires_at"], f"{path}.expires_at")
        if reviewed > today:
            raise ValueError(f"{path}: review date cannot be in the future")
        if not 0 < (expires - reviewed).days <= 90:
            raise ValueError(f"{path}: exemption must last 1–90 days from review")
        if expires <= today:
            raise ValueError(f"{path}: exemption expired on {expires} (UTC)")


def main():
    path = Path(sys.argv[1]) if len(sys.argv) == 2 else Path("product-standard.toml")
    try:
        with path.open("rb") as source:
            validate(tomllib.load(source), datetime.now(timezone.utc).date())
    except (OSError, ValueError) as exc:
        sys.exit(f"{path}: {exc}")
    print(f"{path}: valid Tryit Layer 3 profile")


if __name__ == "__main__":
    main()
