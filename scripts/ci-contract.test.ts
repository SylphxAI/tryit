import { describe, expect, test } from 'bun:test'
import { readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dir, '..')
const read = (path: string) => readFileSync(join(root, path), 'utf8')
type Job = {
	'runs-on'?: unknown
	uses?: string
	if?: string
	needs?: string | string[]
	env?: Record<string, string>
	outputs?: Record<string, string>
	with?: Record<string, string>
	steps?: {
		id?: string
		name?: string
		uses?: string
		run?: string
		if?: string
		with?: Record<string, string>
	}[]
}
type Workflow = {
	on?: Record<string, unknown> | string[] | string
	concurrency?: { group?: string; 'cancel-in-progress'?: unknown }
	jobs: Record<string, Job>
}
const workflow = (name: string) => Bun.YAML.parse(read(`.github/workflows/${name}.yml`)) as Workflow
const reusable = new Set([
	'SylphxAI/.github/.github/workflows/app-fast-ci.yml@main',
	'SylphxAI/.github/.github/workflows/red-main.yml@main',
	'SylphxAI/.github/.github/workflows/rust-check.yml@main',
])
const publicMain =
	"github.ref == 'refs/heads/main' && github.event.repository.visibility == 'public'"
const browserJobs = new Set(['a11y', 'lighthouse', 'vitals', 'craft', 'capture'])
const visibilityGuardedControl =
	/^\$\{\{\s*github\.event\.repository\.visibility\s*==\s*'public'\s*&&\s*'ubuntu-latest'\s*\|\|\s*'sylphx-linux-control'\s*\}\}$/
const visibilityGuardedPlain =
	/^\$\{\{\s*github\.event\.repository\.visibility\s*==\s*'public'\s*&&\s*'ubuntu-latest'\s*\|\|\s*'sylphx-linux-(?:standard|large|xlarge|2xlarge)'\s*\}\}$/
const visibilityGuardedBrowser =
	/^\$\{\{\s*github\.event\.repository\.visibility\s*==\s*'public'\s*&&\s*'ubuntu-24\.04'\s*\|\|\s*'sylphx-linux-standard'\s*\}\}$/
const visibilityGuardedMergeLane =
	/^\$\{\{\s*github\.event\.repository\.visibility\s*==\s*'public'\s*&&\s*'ubuntu-latest'\s*\|\|\s*\(\s*github\.event_name\s*==\s*'merge_group'\s*&&\s*'sylphx-linux-(?:standard|large|xlarge|2xlarge)-merge'\s*\|\|\s*'sylphx-linux-(?:standard|large|xlarge|2xlarge)'\s*\)\s*\}\}$/
const hasMergeGroup = (parsed: Workflow) => {
	const on = parsed.on
	if (!on) return false
	if (typeof on === 'string') return on === 'merge_group'
	if (Array.isArray(on)) return on.includes('merge_group')
	return 'merge_group' in on
}
const allowedRunner = (
	job: Job,
	options: {
		readonly mergeGroup?: boolean
		readonly browser?: boolean
		readonly manualIos?: boolean
	} = {},
) => {
	if (job.uses) return reusable.has(job.uses)
	const runsOn = job['runs-on']
	if (options.manualIos) {
		return !options.mergeGroup && runsOn === 'macos-15' && job.if === publicMain
	}
	if (typeof runsOn !== 'string') return false
	if (options.browser) return visibilityGuardedBrowser.test(runsOn)
	if (options.mergeGroup) {
		return visibilityGuardedControl.test(runsOn) || visibilityGuardedMergeLane.test(runsOn)
	}
	return (
		visibilityGuardedControl.test(runsOn) ||
		visibilityGuardedPlain.test(runsOn) ||
		visibilityGuardedMergeLane.test(runsOn)
	)
}

describe('public CI runner contract', () => {
	test('every local Linux job selects hosted Ubuntu only for public repositories', () => {
		for (const file of readdirSync(join(root, '.github/workflows'))) {
			if (!file.endsWith('.yml')) continue
			const parsed = Bun.YAML.parse(read(`.github/workflows/${file}`)) as Workflow
			const mergeGroup = hasMergeGroup(parsed)
			for (const [name, job] of Object.entries(parsed.jobs)) {
				expect(
					allowedRunner(job, {
						mergeGroup,
						browser: browserJobs.has(name),
						manualIos:
							file === 'mobile-ios.yml' &&
							name === 'ios' &&
							parsed.on != null &&
							typeof parsed.on === 'object' &&
							Object.keys(parsed.on).join() === 'workflow_dispatch',
					}),
					`${file}:${name}`,
				).toBe(true)
			}
		}
	})

	test('macos-15 is accepted only for the manual public-main iOS release', () => {
		const release = { 'runs-on': 'macos-15', if: publicMain }
		expect(allowedRunner(release, { manualIos: true })).toBe(true)
		expect(allowedRunner(release)).toBe(false)
		expect(allowedRunner(release, { manualIos: true, mergeGroup: true })).toBe(false)
		expect(
			allowedRunner({ ...release, if: "github.ref == 'refs/heads/main'" }, { manualIos: true }),
		).toBe(false)
		expect(allowedRunner({ ...release, 'runs-on': 'macos-latest' }, { manualIos: true })).toBe(
			false,
		)
	})

	test('hosted selectors, fallbacks, unrouted merge_group, and unaudited reusables fail closed', () => {
		for (const [job, options] of [
			[{ 'runs-on': 'ubuntu-latest' }, {}],
			[{ 'runs-on': 'ubuntu-24.04' }, {}],
			[{ 'runs-on': `\${{ inputs.runner || 'ubuntu-latest' }}` }, {}],
			[
				{
					'runs-on': `\${{ !github.event.repository.private && 'ubuntu-latest' || 'sylphx-linux-standard' }}`,
				},
				{},
			],
			[{ 'runs-on': 'sylphx-linux-standard' }, { mergeGroup: true }],
			[
				{
					'runs-on': `\${{ github.event.repository.visibility == 'public' && 'ubuntu-latest' || 'sylphx-linux-standard' }}`,
				},
				{ mergeGroup: true },
			],
			[{ 'runs-on': 'sylphx-linux-standard' }, { browser: true }],
			[{ uses: 'example/workflows/test.yml@main' }, {}],
			[{ uses: './.github/workflows/verify.yml' }, {}],
			[{}, {}],
		] as const)
			expect(allowedRunner(job, options)).toBe(false)
	})

	test('the fast gate runs these contracts with file isolation and zero Actions artifacts', () => {
		const ciText = read('.github/workflows/ci.yml')
		expect(ciText).toContain('bun test --isolate scripts/ci-contract.test.ts')
		expect(ciText).toContain('bun test --isolate apps/puzzled/tests/verify-workflow.test.ts')
		expect(ciText).toContain('bun run scripts/check-observability-guards.ts')
		expect(ciText).toContain('bun test --isolate scripts/observability-guards.test.ts')
		for (const file of readdirSync(join(root, '.github/workflows'))) {
			if (!file.endsWith('.yml')) continue
			expect(read(`.github/workflows/${file}`), file).not.toContain('actions/upload-artifact')
		}
	})

	test('the fixture craft specs gate the verified marker and cannot skip', () => {
		const verify = read('.github/workflows/verify.yml')
		expect(workflow('verify').jobs.verified.needs).toContain('craft')
		for (const spec of ['board-craft', 'home-craft', 'phone-first', 'pricing'])
			expect(verify, spec).toContain(`e2e-tests/${spec}.e2e.ts`)
		expect(verify).toContain("grep -Eq '[0-9]+ skipped'")
		expect(verify).toContain('"salesOpen":true')
		// phone-first runs the iPhone 13 profile, which Playwright drives on WebKit.
		const install = workflow('verify').jobs.craft.steps?.find(
			(step) => step.name === 'Install Playwright Chromium and WebKit',
		)
		expect(install).toMatchObject({ env: { PLAYWRIGHT_INSTALL_BROWSERS: 'chromium webkit' } })
		expect(install?.run).toContain(`bunx playwright install "\${browsers[@]}"`)
		expect(install?.run).toContain(`bunx playwright install-deps "\${browsers[@]}"`)
	})

	test('browser installs are job-isolated and Lighthouse resolves the package revision', () => {
		const verify = read('.github/workflows/verify.yml')
		expect(verify).toContain('ms-playwright-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT-a11y')
		expect(read('.github/workflows/first-session-captures.yml')).toContain(
			'ms-playwright-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT-captures',
		)
		expect(verify).toContain('ms-playwright-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT-lighthouse')
		expect(verify).toContain('ms-playwright-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT-vitals')
		expect(verify).toContain('ms-playwright-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT-craft')
		expect(verify).toContain("require('playwright').chromium.executablePath()")
		expect(verify).not.toContain('$(find ')
	})
})

for (const ci of [false, true]) {
	test(
		ci
			? 'CI ignores machine browser overrides without retries'
			: 'local explicit browser override remains available',
		() => {
			const result = Bun.spawnSync(
				[
					process.execPath,
					'-e',
					"import config from './apps/puzzled/playwright.config.ts'; console.log(JSON.stringify({ executable: config.use?.launchOptions?.executablePath ?? null, retries: config.retries, trace: config.use?.trace, forbidOnly: config.forbidOnly, workers: config.workers }))",
				],
				{
					cwd: root,
					env: {
						...process.env,
						CI: ci ? 'true' : '',
						PLAYWRIGHT_CHROMIUM_EXECUTABLE: '/custom/chromium',
						PLAYWRIGHT_BROWSERS_PATH: '/isolated/cache',
					},
				},
			)
			expect(result.exitCode, result.stderr.toString()).toBe(0)
			const config = JSON.parse(result.stdout.toString())
			expect(config.executable).toBe(ci ? null : '/custom/chromium')
			expect(config.retries).toBe(0)
			expect(config.trace).toBe('retain-on-failure')
			if (ci) {
				expect(config.forbidOnly).toBe(true)
				expect(config.workers).toBe(1)
			}
		},
	)
}

// This deliberately covers only the expression subset used by these workflows.
// actionlint and workflow-lint remain the authoritative syntax/context validators.
type Context = {
	github: { event_name: string; event: { pull_request: { draft: boolean } } }
	needs: Record<string, { result: string; outputs: Record<string, string> }>
}
const context = (
	event = 'pull_request',
	draft = false,
	shortCircuit = false,
	lanes: Record<string, boolean> = {
		contracts: true,
		web: true,
		rust: true,
		mobile: true,
		migrations: true,
		build: true,
	},
): Context => ({
	github: { event_name: event, event: { pull_request: { draft } } },
	needs: Object.fromEntries(
		[
			'main-state',
			'plan',
			'contracts',
			'web',
			'rust-api',
			'mobile',
			'migrations',
			'build',
			'rust-release',
			'seo-contract',
			'a11y',
			'lighthouse',
			'vitals',
			'craft',
		].map((name) => [
			name,
			{
				result: 'success',
				outputs: {
					'short-circuit': shortCircuit ? 'true' : 'false',
					run: JSON.stringify(lanes),
				},
			},
		]),
	),
})
const evaluate = (source: string, ctx: Context, cancelled = false): unknown => {
	const expression = source
		.replace(/^\$\{\{\s*|\s*\}\}$/g, '')
		.replace(/needs\.([\w-]+)\.outputs\.([\w-]+)/g, 'needs["$1"].outputs["$2"]')
		.replace(/needs\.([\w-]+)/g, 'needs["$1"]')
	return new Function(
		'github',
		'needs',
		'fromJSON',
		'always',
		'cancelled',
		`return (${expression})`,
	)(
		ctx.github,
		ctx.needs,
		JSON.parse,
		() => true,
		() => cancelled,
	)
}
const enabled = (job: Job, ctx: Context, cancelled = false) => {
	const dependencies = typeof job.needs === 'string' ? [job.needs] : job.needs || []
	// GitHub supplies implicit success() unless the condition has a status function.
	if (!/\b(always|cancelled|failure|success)\(/.test(job.if || '')) {
		if (cancelled || dependencies.some((name) => ctx.needs[name]?.result !== 'success'))
			return false
	}
	return Boolean(job.if ? evaluate(job.if, ctx, cancelled) : true)
}
const required = (job: Job, ctx: Context) => {
	const source = job.steps?.find(
		(step) => step.uses?.includes('/ci-ok@') || step.uses?.includes('/needs-pass@'),
	)?.with?.required
	if (!source) throw new Error('Aggregate must use ci-ok or needs-pass with explicit required jobs')
	return source
		.replace(/\$\{\{([\s\S]*?)\}\}/g, (_, expression) => String(evaluate(expression, ctx)))
		.split(',')
		.map((name) => name.trim())
		.filter(Boolean)
		.sort()
}

describe('causal CI selection and verdicts', () => {
	const ciWorkflow = workflow('ci')
	const verifyWorkflow = workflow('verify')
	const ci = ciWorkflow.jobs
	const verify = verifyWorkflow.jobs
	const builtWeb = ['seo-contract', 'a11y', 'lighthouse', 'vitals', 'craft']
	const selectedVerifyJobs = ['build', 'rust-api', 'rust-release', ...builtWeb]
	const ciLaneJobs = ['contracts', 'web', 'rust-api', 'mobile', 'migrations']

	test('ci converges onto app-fast-ci.yml@main with zero synchronous verify.yml calls', () => {
		expect(ci.plan.uses).toBe('SylphxAI/.github/.github/workflows/app-fast-ci.yml@main')
		expect(ci.plan.with?.['check-name']).toBe('ci-ok')
		expect(ci.plan.with?.runner).toBe('ubuntu-latest')
		expect(ci.plan.with?.['global-patterns']).toBe('')
		expect(ci.plan.with?.['workflow-lint-mode']).toBe('enforce')
		expect(ci.suite).toBeUndefined()
		for (const job of Object.values(ci)) {
			expect(job.uses).not.toBe('./.github/workflows/verify.yml')
		}
		for (const controlJob of [
			ci['main-state'],
			ci.contracts,
			ci['ci-ok'],
			verify.plan,
			verify.verified,
		]) {
			expect(visibilityGuardedControl.test(String(controlJob['runs-on']))).toBe(true)
		}
	})

	test('PRs and non-reused merge groups run only affected lanes; exact-tree merge groups short-circuit', () => {
		for (const [event, draft, shortCircuit, mainState, expectedLanes] of [
			['pull_request', false, false, false, ciLaneJobs],
			['pull_request', true, false, false, ciLaneJobs],
			['merge_group', false, false, true, ciLaneJobs],
			['merge_group', false, true, true, []],
		] as const) {
			const ctx = context(event, draft, shortCircuit)
			expect(enabled(ci['main-state'], ctx)).toBe(mainState)
			for (const laneJob of ciLaneJobs) {
				expect(enabled(ci[laneJob], ctx), `${event}:${shortCircuit}:${laneJob}`).toBe(
					(expectedLanes as readonly string[]).includes(laneJob),
				)
			}
			expect(required(ci['ci-ok'], ctx)).toEqual(
				['plan', ...(mainState ? ['main-state'] : []), ...expectedLanes].sort(),
			)
		}
	})

	test('affected-only lane isolation runs zero build seats for docs and one seat per single-domain PR', () => {
		for (const [lanes, expectedJobs] of [
			[{ contracts: false, web: false, rust: false, mobile: false, migrations: false }, []],
			[{ contracts: false, web: true, rust: false, mobile: false, migrations: false }, ['web']],
			[
				{ contracts: false, web: false, rust: true, mobile: false, migrations: false },
				['rust-api'],
			],
			[{ contracts: false, web: false, rust: false, mobile: true, migrations: false }, ['mobile']],
			[
				{ contracts: false, web: false, rust: true, mobile: false, migrations: true },
				['migrations', 'rust-api'],
			],
		] as const) {
			const ctx = context('pull_request', false, false, lanes)
			for (const laneJob of ciLaneJobs) {
				expect(enabled(ci[laneJob], ctx), laneJob).toBe(
					(expectedJobs as readonly string[]).includes(laneJob),
				)
			}
			expect(required(ci['ci-ok'], ctx)).toEqual(['plan', ...expectedJobs].sort())
		}
	})

	test('ci.yml runs strictly pre-merge (pull_request + merge_group) while verify.yml owns push: main', () => {
		const ciTriggers = Object.keys(ciWorkflow.on as Record<string, unknown>).sort()
		expect(ciTriggers).toEqual(['merge_group', 'pull_request'])
		expect(ci['ci-ok'].needs).toContain('plan')
	})

	test('verify.yml runs asynchronously on push: main, daily schedule canary, and dispatch only', () => {
		const triggers = Object.keys(verifyWorkflow.on as Record<string, unknown>).sort()
		expect(triggers).toEqual(['push', 'schedule', 'workflow_dispatch'])
		expect(verifyWorkflow.concurrency?.['cancel-in-progress']).toBe(false)
		for (const event of ['push', 'schedule', 'workflow_dispatch']) {
			const ctx = context(event, false, false, { build: true, rust: true })
			expect(enabled(verify.plan, ctx)).toBe(true)
			for (const name of selectedVerifyJobs) {
				expect(enabled(verify[name], ctx), `${event}:${name}`).toBe(true)
			}
			expect(required(verify.verified, ctx)).toEqual(['plan', ...selectedVerifyJobs].sort())
		}
	})

	test('verify.yml complementary selections omit only unselected producers and transfers', () => {
		for (const [lanes, selected] of [
			[{ build: false, rust: true }, ['rust-api', 'rust-release']],
			[
				{ build: true, rust: false },
				['build', 'seo-contract', 'a11y', 'lighthouse', 'vitals', 'craft'],
			],
			[{ build: false, rust: false }, []],
		] as const) {
			const ctx = context('push', false, false, lanes)
			ctx.needs.build.result = lanes.build ? 'success' : 'skipped'
			for (const name of selectedVerifyJobs) {
				expect(enabled(verify[name], ctx), name).toBe(
					(selected as readonly string[]).includes(name),
				)
			}
			expect(required(verify.verified, ctx)).toEqual(['plan', ...selected].sort())
		}
	})

	test('failed, cancelled, skipped or missing selected evidence cannot become an intentional skip', () => {
		for (const result of ['failure', 'cancelled', 'skipped', '']) {
			const verifyCtx = context('push', false, false, { build: true, rust: true })
			verifyCtx.needs.plan = { result, outputs: { run: '' } }
			expect(enabled(verify.build, verifyCtx)).toBe(false)
			for (const name of ['rust-api', 'rust-release']) {
				expect(enabled(verify[name], verifyCtx)).toBe(false)
			}
			expect(required(verify.verified, verifyCtx)).toContain('plan')

			const brokenBuild = context('push', false, false, { build: true, rust: true })
			brokenBuild.needs.build.result = result
			for (const name of builtWeb) {
				expect(enabled(verify[name], brokenBuild), name).toBe(false)
				expect(required(verify.verified, brokenBuild), name).toContain(name)
			}
			expect(required(verify.verified, brokenBuild)).toContain('build')

			const brokenPlan = context('pull_request')
			brokenPlan.needs.plan = { result, outputs: { 'short-circuit': 'false', run: '' } }
			for (const laneJob of ciLaneJobs) {
				expect(enabled(ci[laneJob], brokenPlan), laneJob).toBe(false)
			}
			expect(required(ci['ci-ok'], brokenPlan)).toEqual(['plan'])
		}
	})

	test('both terminal verdicts always run, cancel their work and explicitly refuse cancellation', () => {
		for (const job of [ci['ci-ok'], verify.verified]) {
			expect(job.if).toBe('always()')
			expect(
				job.steps?.find(
					(step) => step.uses?.includes('/ci-ok@') || step.uses?.includes('/needs-pass@'),
				)?.if,
			).toBe(`\${{ !cancelled() }}`)
			expect(job.steps?.some((step) => step.if === 'cancelled()' && step.run === 'exit 1')).toBe(
				true,
			)
		}
		const ctx = context('push', false, false, { build: true, rust: true })
		for (const name of selectedVerifyJobs) {
			expect(enabled(verify[name], ctx, true), name).toBe(false)
		}
	})

	test('ci and verify lanes include workspace bunfig and use cache-toolchain@main', () => {
		const parseLanes = (value: string) =>
			Object.fromEntries(
				value
					.trim()
					.split('\n')
					.map((line) => {
						const [name, ...patterns] = line.trim().split(':')
						return [name, patterns.join(':').trim()]
					}),
			)
		const ciLanes = parseLanes(ci.plan.with?.lanes || '')
		const verifyRange = verify.plan.steps?.find((step) => step.id === 'range')
		expect(verifyRange?.uses).toBe('SylphxAI/.github/.github/actions/ci-range@main')
		expect(verifyRange?.with?.['global-patterns']).toBe('')
		const verifyLanes = parseLanes(verifyRange?.with?.lanes || '')
		expect(Object.keys(ciLanes).sort()).toEqual([
			'contracts',
			'migrations',
			'mobile',
			'rust',
			'web',
		])
		expect(Object.keys(verifyLanes).sort()).toEqual(['build', 'rust'])
		// Bun reads this workspace config to preload the unit-test setup.
		expect(ciLanes.web.split(' ')).toContain('apps/puzzled/bunfig.toml')
		expect(verifyLanes.build.split(' ')).toContain('apps/puzzled/bunfig.toml')

		const usesCacheToolchain = (job: Job, toolchain: string) =>
			Boolean(
				job.steps?.some(
					(step) =>
						step.uses === 'SylphxAI/.github/.github/actions/cache-toolchain@main' &&
						step.with?.toolchain === toolchain,
				),
			)
		expect(usesCacheToolchain(ci.web, 'bun')).toBe(true)
		expect(usesCacheToolchain(ci['rust-api'], 'cargo')).toBe(true)
		expect(usesCacheToolchain(ci.mobile, 'cargo')).toBe(true)
		expect(usesCacheToolchain(ci.migrations, 'cargo')).toBe(true)
		expect(usesCacheToolchain(verify.build, 'bun')).toBe(true)
		expect(usesCacheToolchain(verify['rust-api'], 'cargo')).toBe(true)
		expect(usesCacheToolchain(verify['rust-release'], 'cargo')).toBe(true)
	})

	test('release and database proof run independently and served builds verify their handoff', () => {
		expect(verify['rust-api'].env?.PUZZLED_REQUIRE_DB_TESTS).toBe('1')
		const commands = (job: Job) => job.steps?.map((step) => step.run || '').join('\n') || ''
		for (const name of ['rust-api', 'rust-release']) {
			expect(verify[name].needs).toBe('plan')
			expect(verify.verified.needs).toContain(name)
		}
		expect(commands(verify['rust-api'])).not.toContain('cargo build --locked --release')
		expect(commands(verify['rust-release'])).toContain(
			'cargo build --locked --release -p puzzled-server',
		)
		expect(commands(verify['rust-api'])).toContain(
			'cargo test --locked -p puzzled-core -p puzzled-server',
		)
		expect(commands(verify.build)).not.toContain('cargo build')
		for (const name of builtWeb) {
			expect(verify[name].needs).toContain('build')
			expect(verify[name].if).toContain("needs.build.result == 'success'")
			expect(
				verify[name].steps?.some(
					(step) => step.with?.mode === 'get' && step.with?.name === 'web-build',
				),
				name,
			).toBe(true)
			expect(commands(verify[name]), name).toContain('sha256sum -c web-build.tar.sha256')
		}
	})
})
