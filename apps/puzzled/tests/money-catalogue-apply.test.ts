/**
 * Offline guard for the one catalogue writer. A fake `curl` answers every call,
 * so nothing here reaches GitHub, Access or Money: it proves which routes the
 * script uses, that a refused exchange stops before any write, and that the
 * workflow gates production on preview and runs when the script changes.
 */

import { afterEach, describe, expect, test } from 'bun:test'
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'

const root = join(import.meta.dir, '../../..')
const dirs: string[] = []

afterEach(() => {
	for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true })
})

const FAKE_CURL = `#!/usr/bin/env bash
out=""; fmt=""; method="GET"; url=""; data=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -w) fmt="$2"; shift 2 ;;
    -X) method="$2"; shift 2 ;;
    -H|-d) shift 2 ;;
    --data) data="$2"; shift 2 ;;
    -sS|--fail-with-body) shift ;;
    *) url="$1"; shift ;;
  esac
done
echo "$method $url" >> "$FAKE_LOG"
answer() { # body code
  if [ -n "$out" ]; then printf '%s' "$1" > "$out"; else printf '%s' "$1"; fi
  if [ -n "$fmt" ]; then printf '%s' "$2"; fi
}
case "$url" in
  *audience=sylphx-access*) answer '{"value":"jwt-fixture"}' 200 ;;
  */v1/access/github/token)
    printf '%s' "$data" > "$RUNNER_TEMP/exchange-request.json"
    answer "$FAKE_EXCHANGE_BODY" "$FAKE_EXCHANGE_CODE" ;;
  */merchant_accounts/default)
    body='{"processor":"stripe","account_id":"acct_fixture","state":"connected","credential":"connect"}'
    if [ -n "$FAKE_MERCHANT_BODY" ]; then body="$FAKE_MERCHANT_BODY"; fi
    answer "$body" "\${FAKE_MERCHANT_GET_CODE:-200}" ;;
  */licence_keys:generate) touch "$RUNNER_TEMP/generated-licence-key"; answer '{}' 200 ;;
  */licence_keys/*)
    if [ -n "$FAKE_LICENCE_GET_CODE" ]; then
      answer '{}' "$FAKE_LICENCE_GET_CODE"
    elif [ -n "$FAKE_KEY_EXISTS" ] || [ -f "$RUNNER_TEMP/generated-licence-key" ]; then
      answer '{}' 200
    else
      answer '{"error":"not found"}' 404
    fi ;;
  */price_catalogs/default:sync)
    if [ -n "$FAKE_SYNC_TRANSPORT_FAILURE" ]; then
      printf '000'
      exit 7
    fi
    answer "\${FAKE_SYNC_BODY:-{}}" "\${FAKE_SYNC_CODE:-200}" ;;
  */price_catalogs/default*)
    cp "\${data#@}" "$RUNNER_TEMP/patch-request.json"
    answer "\${FAKE_MONEY_BODY:-$(cat "$RUNNER_TEMP/patch-request.json")}" "\${FAKE_MONEY_CODE:-200}" ;;
  *) answer '{"unexpected":true}' 404 ;;
esac
`

const GRANTED = JSON.stringify({
	api_key: 'sylphx_sk_fixture',
	key: { name: 'orgs/o/projects/p/envs/e/api_keys/k' },
	active_after_ms: 0,
})

function run(env: Record<string, string>) {
	const dir = mkdtempSync(join(tmpdir(), 'catalogue-apply-'))
	dirs.push(dir)
	const curl = join(dir, 'curl')
	writeFileSync(curl, FAKE_CURL)
	chmodSync(curl, 0o755)
	const log = join(dir, 'calls.log')
	writeFileSync(log, '')
	const merchantConnect = join(dir, 'merchant-connect.json')
	const bunDir = process.execPath.replace(/\/[^/]+$/, '')
	const result = Bun.spawnSync(['bash', 'scripts/money-catalogue-apply.sh'], {
		cwd: root,
		env: {
			PATH: [
				dir,
				bunDir,
				'/usr/bin',
				'/bin',
				'/usr/local/bin',
				process.env.HOME ? `${process.env.HOME}/.local/bin` : '',
			]
				.filter(Boolean)
				.join(delimiter),
			ACCESS_NAME: 'puzzled-money-catalogue-preview',
			MONEY_MODE: 'test',
			ACTIONS_ID_TOKEN_REQUEST_URL: 'https://token.invalid/request?x=1',
			ACTIONS_ID_TOKEN_REQUEST_TOKEN: 'request-fixture',
			RUNNER_TEMP: dir,
			FAKE_LOG: log,
			...env,
		},
	})
	const exchange = join(dir, 'exchange-request.json')
	return {
		status: result.exitCode,
		exchange: existsSync(exchange) ? readFileSync(exchange, 'utf8') : undefined,
		stderr: result.stderr.toString(),
		stdout: result.stdout.toString(),
		calls: readFileSync(log, 'utf8').split('\n').filter(Boolean),
		patch: existsSync(join(dir, 'patch-request.json'))
			? JSON.parse(readFileSync(join(dir, 'patch-request.json'), 'utf8'))
			: undefined,
		merchantConnect: existsSync(merchantConnect)
			? JSON.parse(readFileSync(merchantConnect, 'utf8'))
			: undefined,
	}
}

describe('money catalogue apply script', () => {
	test('writes only through price_catalogs/default: PATCH allow_missing, then :sync', () => {
		const result = run({ FAKE_EXCHANGE_BODY: GRANTED, FAKE_EXCHANGE_CODE: '200' })
		expect(result.status).toBe(0)
		expect(result.exchange).toBe('{"name":"puzzled-money-catalogue-preview","token":"jwt-fixture"}')
		expect(result.patch.spec.checkout_branding.display_name).toBe('Tryit')
		const writes = result.calls.filter((c) => c.startsWith('PATCH') || c.includes(':sync'))
		expect(writes).toEqual([
			'PATCH https://api.sylphx.com/v1/orgs/o/projects/p/envs/e/price_catalogs/default?allow_missing=true',
			'POST https://api.sylphx.com/v1/orgs/o/projects/p/envs/e/price_catalogs/default:sync',
		])
		expect(result.calls.filter((c) => c.includes('licence_keys:generate'))).toHaveLength(1)
		expect(result.calls.some((c) => c.includes('/catalogs/default'))).toBe(false)
		expect(result.calls.filter((c) => c.includes('merchant_accounts'))).toEqual([
			'GET https://api.sylphx.com/v1/orgs/o/projects/p/envs/e/merchant_accounts/default',
		])
	})

	test('stops before sync when Money drops branding from its PATCH response', () => {
		const result = run({
			FAKE_EXCHANGE_BODY: GRANTED,
			FAKE_EXCHANGE_CODE: '200',
			FAKE_MONEY_BODY: '{}',
		})
		expect(result.status).toBe(1)
		expect(result.stdout).toContain(
			'Money did not return the requested checkout branding after PATCH',
		)
		expect(result.calls.some((call) => call.includes(':sync'))).toBe(false)
	})

	test('an existing licence key is reused without a generate call', () => {
		const result = run({
			FAKE_EXCHANGE_BODY: GRANTED,
			FAKE_EXCHANGE_CODE: '200',
			FAKE_KEY_EXISTS: '1',
		})
		expect(result.status).toBe(0)
		expect(result.calls.filter((c) => c.includes('licence_keys:generate'))).toEqual([])
		expect(result.calls.filter((c) => c.includes('/licence_keys/puzzled_plus'))).toHaveLength(1)
	})

	const staging = {
		ACCESS_ORG: 'org_fs01afbdccgn8xdk1ghj5y47w0vtph',
		ACCESS_NAME: 'tryit-money-catalogue-staging',
		LICENCE_KEYS_PREPROVISIONED: 'true',
		FAKE_EXCHANGE_BODY: GRANTED,
		FAKE_EXCHANGE_CODE: '200',
	}

	test('staging exchanges with the tenant org and only reads its existing licence key before sync', () => {
		const result = run({ ...staging, FAKE_KEY_EXISTS: '1' })
		expect(result.status).toBe(0)
		expect(JSON.parse(result.exchange ?? '')).toEqual({
			org: staging.ACCESS_ORG,
			name: staging.ACCESS_NAME,
			token: 'jwt-fixture',
		})
		expect(result.calls.filter((call) => call.includes('/licence_keys'))).toEqual([
			'GET https://api.sylphx.com/v1/orgs/o/projects/p/envs/e/licence_keys/puzzled_plus',
		])
		expect(result.calls.at(-1)).toBe(
			'POST https://api.sylphx.com/v1/orgs/o/projects/p/envs/e/price_catalogs/default:sync',
		)
	})

	test('staging distinguishes missing from unreadable licences and stops before any write', () => {
		for (const [code, message] of [
			['404', 'required licence key puzzled_plus is missing; provision it in Money'],
			['403', 'GET licence key puzzled_plus answered 403'],
		]) {
			const result = run({ ...staging, FAKE_LICENCE_GET_CODE: code })
			expect(result.status).not.toBe(0)
			expect(result.stdout).toContain(message)
			expect(result.calls.some((call) => /licence_keys:generate|price_catalogs/.test(call))).toBe(
				false,
			)
		}
	})

	test('Connect test accounts accept omitted false fields without onboarding credentials', () => {
		for (const flags of [{}, { livemode: false }, { charges_enabled: false }]) {
			const result = run({
				FAKE_EXCHANGE_BODY: GRANTED,
				FAKE_EXCHANGE_CODE: '200',
				FAKE_MERCHANT_BODY: JSON.stringify({
					processor: 'stripe',
					account_id: 'acct_fixture',
					state: 'connected',
					credential: 'connect',
					...flags,
				}),
			})
			expect(result.status).toBe(0)
			expect(result.merchantConnect).toBeUndefined()
			expect(result.calls.filter((c) => c.includes('merchant_accounts'))).toHaveLength(1)
		}
	})

	test('wrong mode, disconnected, unknown credential without charges, or malformed merchant stops before writes', () => {
		for (const flags of [
			{ livemode: true },
			{ state: 'disconnected' },
			{ credential: 'restricted_key' },
			{ processor: 'other' },
			{ account_id: '' },
			{ livemode: 'false' },
		]) {
			const result = run({
				FAKE_EXCHANGE_BODY: GRANTED,
				FAKE_EXCHANGE_CODE: '200',
				FAKE_MERCHANT_BODY: JSON.stringify({
					processor: 'stripe',
					account_id: 'acct_fixture',
					state: 'connected',
					credential: 'connect',
					...flags,
				}),
			})
			expect(result.status).not.toBe(0)
			expect(
				result.calls.some((c) => c.includes('price_catalogs') || c.includes('licence_keys')),
			).toBe(false)
		}
	})

	test('production requires explicit live mode and charges enabled, even for Connect', () => {
		for (const flags of [
			{},
			{ livemode: true },
			{ livemode: true, charges_enabled: false },
			{ livemode: true, charges_enabled: true },
		]) {
			const result = run({
				FAKE_EXCHANGE_BODY: GRANTED,
				FAKE_EXCHANGE_CODE: '200',
				MONEY_MODE: 'live',
				FAKE_MERCHANT_BODY: JSON.stringify({
					processor: 'stripe',
					account_id: 'acct_fixture',
					state: 'connected',
					credential: 'connect',
					...flags,
				}),
			})
			expect(result.status).toBe(
				'charges_enabled' in flags && flags.charges_enabled === true ? 0 : 1,
			)
		}
	})

	test('a missing or unreadable merchant never triggers onboarding or catalogue writes', () => {
		for (const code of ['404', '500']) {
			const result = run({
				FAKE_EXCHANGE_BODY: GRANTED,
				FAKE_EXCHANGE_CODE: '200',
				FAKE_MERCHANT_GET_CODE: code,
			})
			expect(result.status).not.toBe(0)
			expect(result.merchantConnect).toBeUndefined()
			expect(
				result.calls.some((c) => c.includes('price_catalogs') || c.includes('licence_keys')),
			).toBe(false)
		}
	})

	test('a refused exchange stops before any Money write', () => {
		const result = run({
			FAKE_EXCHANGE_BODY: '{"error":"no such CI declaration"}',
			FAKE_EXCHANGE_CODE: '403',
		})
		expect(result.status).not.toBe(0)
		expect(result.calls).toEqual([
			'GET https://token.invalid/request?x=1&audience=sylphx-access',
			'POST https://api.sylphx.com/v1/access/github/token',
		])
	})

	test('an answer without a key or an environment scope stops before any write', () => {
		for (const body of [
			'{}',
			JSON.stringify({ api_key: 'sylphx_sk_fixture', key: { name: 'orgs/o/api_keys/k' } }),
		]) {
			const result = run({ FAKE_EXCHANGE_BODY: body, FAKE_EXCHANGE_CODE: '200' })
			expect(result.status).not.toBe(0)
			expect(result.calls.some((c) => c.includes('price_catalogs'))).toBe(false)
		}
	})

	test('a failed PATCH does not sync', () => {
		const result = run({
			FAKE_EXCHANGE_BODY: GRANTED,
			FAKE_EXCHANGE_CODE: '200',
			FAKE_MONEY_CODE: '500',
		})
		expect(result.status).not.toBe(0)
		expect(result.calls.filter((c) => c.includes(':sync'))).toEqual([])
	})

	test('every staging sync failure is fatal, including a missing test merchant and a transport failure', () => {
		for (const [code, body] of [
			['302', '{}'],
			['400', '{"details":[{"reason":"merchant_not_connected"}]}'],
			['500', '{"code":"INTERNAL"}'],
		]) {
			const result = run({
				...staging,
				FAKE_KEY_EXISTS: '1',
				FAKE_SYNC_CODE: code,
				FAKE_SYNC_BODY: body,
			})
			expect(result.status).not.toBe(0)
			expect(result.stdout).toContain(`POST price_catalogs/default:sync answered ${code}`)
		}
		const transport = run({ ...staging, FAKE_KEY_EXISTS: '1', FAKE_SYNC_TRANSPORT_FAILURE: '1' })
		expect(transport.status).not.toBe(0)
		expect(transport.stdout).not.toContain('catalogue applied')
	})
})

describe('money catalogue workflow and reader', () => {
	const workflow = Bun.YAML.parse(
		readFileSync(join(root, '.github/workflows/money-catalogue.yml'), 'utf8'),
	) as {
		on: { push: { paths: string[]; branches: string[] } }
		jobs: Record<
			string,
			{
				needs?: string
				if: string
				'runs-on': string
				'continue-on-error'?: boolean
				env?: Record<string, string>
				steps: { run?: string; 'continue-on-error'?: boolean }[]
			}
		>
	}

	test('a change to the apply script triggers the workflow', () => {
		expect(workflow.on.push.paths).toContain('scripts/money-catalogue-apply.sh')
		expect(workflow.on.push.paths).toContain('scripts/money-merchant.ts')
		expect(workflow.on.push.branches).toEqual(['main'])
	})

	test('staging is independent and production stays gated on preview', () => {
		expect(workflow.jobs.production.needs).toBe('preview')
		expect(workflow.jobs.staging.needs).toBeUndefined()
		expect(workflow.jobs.staging.env).toEqual({
			ACCESS_ORG: 'org_fs01afbdccgn8xdk1ghj5y47w0vtph',
			ACCESS_NAME: 'tryit-money-catalogue-staging',
			MONEY_MODE: 'test',
			LICENCE_KEYS_PREPROVISIONED: 'true',
		})
		expect(workflow.jobs.preview.env?.MONEY_MODE).toBe('test')
		expect(workflow.jobs.production.env?.MONEY_MODE).toBe('live')
		for (const job of [workflow.jobs.preview, workflow.jobs.production]) {
			expect(job.env?.STRIPE_TEST_RESTRICTED_KEY).toBeUndefined()
			expect(job.env?.SYNC_FAILURE_NONFATAL).toBeUndefined()
		}

		for (const job of [workflow.jobs.staging, workflow.jobs.preview, workflow.jobs.production]) {
			expect(job['runs-on']).toBe(
				"${{ github.event.repository.visibility == 'public' && 'ubuntu-latest' || 'sylphx-linux-standard' }}",
			)
			// GitHub adds success() to this condition: a failed prerequisite skips production.
			expect(job.if).toBe(
				"github.ref == 'refs/heads/main' && github.event.repository.private == false",
			)
			expect(job['continue-on-error']).not.toBe(true)
			const apply = job.steps.filter((step) => step.run)
			expect(apply.map((step) => step.run)).toEqual(['bash scripts/money-catalogue-apply.sh'])
			expect(job.steps.some((step) => step['continue-on-error'])).toBe(false)
		}
	})
})
