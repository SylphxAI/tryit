#!/usr/bin/env bash
# Applies config/commercial/catalogue.json to one Sylphx Money environment.
# Run only by .github/workflows/money-catalogue.yml, which is the only writer of
# the catalogue: no manual catalogue writes.
#
# Needs: ACCESS_NAME (the federation entry) and the runner's OIDC request
# variables (id-token: write). ACCESS_ORG optionally selects a tenant federation.
# The key's resource name alone determines the destination for Money calls.
set -euo pipefail

missing=""
for name in ACCESS_NAME ACTIONS_ID_TOKEN_REQUEST_URL ACTIONS_ID_TOKEN_REQUEST_TOKEN; do
  if [ -z "${!name:-}" ]; then missing="$missing $name"; fi
done
if [ -n "$missing" ]; then
  echo "::error::missing:$missing. The OIDC variables need permissions: id-token: write."
  exit 1
fi

work="${RUNNER_TEMP:-/tmp}"

# 1. A GitHub OIDC token for the Sylphx Access audience.
jwt=$(curl -sS --fail-with-body \
  -H "Authorization: Bearer ${ACTIONS_ID_TOKEN_REQUEST_TOKEN}" \
  "${ACTIONS_ID_TOKEN_REQUEST_URL}&audience=sylphx-access" | jq -r '.value')
if [ -z "$jwt" ] || [ "$jwt" = "null" ]; then
  echo "::error::GitHub did not return an OIDC token"; exit 1
fi
echo "::add-mask::${jwt}"

# 2. Trade it for a short-lived key. The answer is
#    {"api_key": "sylphx_sk_...", "key": {ApiKey resource}, "expires_at": ..., "active_after_ms": ...}.
body=$(jq -cn --arg org "${ACCESS_ORG:-}" --arg name "$ACCESS_NAME" --arg token "$jwt" \
  'if $org == "" then {name: $name, token: $token} else {org: $org, name: $name, token: $token} end')
code=$(curl -sS -o "$work/access.out" -w '%{http_code}' -X POST \
  "https://api.sylphx.com/v1/access/github/token" \
  -H 'Content-Type: application/json' --data "$body")
if [ "$code" -ge 300 ]; then
  echo "::error::Access refused the token exchange for ${ACCESS_NAME} (${code})"; exit 1
fi
key=$(jq -r '.api_key // empty' "$work/access.out")
if [ -z "$key" ]; then
  echo "::error::Access answered without an api_key"; exit 1
fi
echo "::add-mask::${key}"
# The environment is the key's own: its name is orgs/{o}/projects/{p}/envs/{e}/api_keys/{k}.
resource=$(jq -r '.key.name // empty' "$work/access.out" | sed 's#/api_keys/.*$##')
active_after_ms=$(jq -r '.active_after_ms // 0' "$work/access.out")
rm -f "$work/access.out"
case "$resource" in
  orgs/*/projects/*/envs/*) ;;
  *) echo "::error::the key is not scoped to an environment"; exit 1 ;;
esac
# A new key is usable only after this delay.
if [ "$active_after_ms" -gt 0 ]; then
  sleep "$(awk -v ms="$active_after_ms" 'BEGIN { printf "%.3f", ms / 1000 }')"
fi

# Retry only the bounded case where a freshly minted key is not visible to one
# verifier replica yet. Every other response returns immediately.
call_with_retry() {
  local method="$1" url="$2" out="$3"; shift 3
  local attempt=1 code
  while :; do
    code=$(curl -sS -o "$out" -w '%{http_code}' -X "$method" "$url" \
      -H "Authorization: Bearer ${key}" -H 'Content-Type: application/json' "$@") || return $?
    if [ "$code" = "401" ] && grep -q 'not_yet_propagated' "$out" \
      && [ "$attempt" -lt 8 ]; then
      attempt=$((attempt + 1))
      echo "::warning::$method ${url##*/} answered 401 not_yet_propagated; retry ${attempt}/8 after 15 s" >&2
      sleep 15
      continue
    fi
    printf '%s' "$code"
    return 0
  done
}

# 3. Convert the declaration into Money's spec.
bun scripts/money-catalogue-spec.ts config/commercial/catalogue.json > "$work/catalog.json"

# 4. Onboarding belongs to Money's ordinary Connect flow, never to catalogue CI.
# Both environments must already be connected in their declared mode.
case "${MONEY_MODE:-}" in
  test|live) ;;
  *) echo "::error::MONEY_MODE must be test or live"; exit 1 ;;
esac
code=$(call_with_retry GET "https://api.sylphx.com/v1/${resource}/merchant_accounts/default" "$work/merchant-get.out")
if [ "$code" != 200 ]; then
  echo "::error::GET merchant account answered ${code}; connect it through Money before applying the catalogue"; exit 1
fi
bun scripts/money-merchant.ts "$work/merchant-get.out" "$MONEY_MODE"

# 5. Ensure every declared licence key exists before the catalogue references it.
# Existing keys are reused. A job without licence key approval requires prior
# provisioning. For other jobs, only a 404 generates; a 409 is settled by a readback.
ensure_licence_keys() {
  local catalogue="$1" key_id url code
  while IFS= read -r key_id; do
    if [[ ! "$key_id" =~ ^[a-z][a-z0-9_-]{0,62}$ ]] || [[ "$key_id" == *- ]] || [[ "$key_id" == *_ ]]; then
      echo "::error::invalid licence key id in catalogue"; exit 1
    fi
    url="https://api.sylphx.com/v1/${resource}/licence_keys/${key_id}"
    code=$(call_with_retry GET "$url" "$work/licence-get.out")
    if [ "$code" = 200 ]; then
      continue
    fi
    if [ "$code" != 404 ]; then
      echo "::error::GET licence key ${key_id} answered ${code}"; cat "$work/licence-get.out"; exit 1
    fi
    if [ "${LICENCE_KEYS_PREPROVISIONED:-}" = true ]; then
      echo "::error::required licence key ${key_id} is missing; provision it in Money before applying the catalogue"; exit 1
    fi
    code=$(call_with_retry POST "https://api.sylphx.com/v1/${resource}/licence_keys:generate" \
      "$work/licence-generate.out" --data "$(jq -cn --arg id "$key_id" '{licence_key_id: $id}')")
    if [ "$code" -ge 300 ] && [ "$code" != 409 ]; then
      echo "::error::POST licence_keys:generate for ${key_id} answered ${code}"; cat "$work/licence-generate.out"; exit 1
    fi
    code=$(call_with_retry GET "$url" "$work/licence-readback.out")
    if [ "$code" != 200 ]; then
      echo "::error::licence key ${key_id} readback answered ${code}"; cat "$work/licence-readback.out"; exit 1
    fi
  done < <(jq -r '.spec.products[]?.licence?.key // empty' "$catalogue" | sort -u)
}
ensure_licence_keys "$work/catalog.json"

# 6. Patch and sync the catalogue.
base="https://api.sylphx.com/v1/${resource}/price_catalogs/default"

code=$(curl -sS -o "$work/patch.out" -w '%{http_code}' -X PATCH "${base}?allow_missing=true" \
  -H "Authorization: Bearer ${key}" -H 'Content-Type: application/json' \
  --data @"$work/catalog.json")
if [ "$code" -ge 300 ]; then
  echo "::error::PATCH price_catalogs/default answered ${code}"; cat "$work/patch.out"; exit 1
fi

# Confirm Money saved the requested branding before syncing to the processor.
if ! jq -e --slurpfile desired "$work/catalog.json" '
  .spec.checkout_branding as $actual
  | $desired[0].spec.checkout_branding as $expected
  | $expected == null or ($actual | {display_name, icon: {url: .icon.url}, background_color, button_color, border_style}) == $expected
' "$work/patch.out" >/dev/null; then
  echo "::error::Money did not return the requested checkout branding after PATCH"; exit 1
fi
echo "checkout branding verified in Money PATCH response"

code=$(call_with_retry POST "${base}:sync" "$work/sync.out" --data '{}')
if [[ ! "$code" =~ ^2[0-9][0-9]$ ]]; then
  echo "::error::POST price_catalogs/default:sync answered ${code}"
  if [ -f "$work/sync.out" ]; then cat "$work/sync.out"; fi
  exit 1
fi
echo "catalogue applied to ${resource##*/} (:sync HTTP ${code})"
