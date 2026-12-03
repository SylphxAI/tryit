import { devices, expect, type Locator, type Page, test } from '@playwright/test'
import sudokuGoldens from '../../../crates/puzzled-core/tests/fixtures/generate/sudoku.json'
import { SIGNUP_ATTRIBUTION_COOKIE } from '../src/features/analytics/lib/referral'
import { isPracticeSupported } from '../src/features/practice/lib/practice'
import { productDayKey } from '../src/lib/product-day'
import { SAVE_STREAK_DISMISSED_DAY_KEY, SOUND_ENABLED_KEY } from '../src/lib/storage-keys'
import { type FinishFixture, guestFinishFixtures } from './guest-finish-fixtures'

const fivePath = '/en-US/games/word-guess?start=1#play'
const firstPuzzleId = '11a198bc-8079-4830-8c07-0d397aaabc73'
const otherPuzzleId = 'a14c91a8-b26b-49ce-b916-61bb16c76e9e'

// Run against a locally served production build with serve-puzzle-fixture.ts.
// Every browser mutation is intercepted; this suite never submits a live finish.
function requireLocalFixture(baseURL?: string) {
	const host = new URL(baseURL || 'http://localhost:3000').hostname
	if (!['localhost', '127.0.0.1'].includes(host))
		throw new Error('Board craft requires a local fixture')
}

async function routeSudoku(page: Page) {
	await page.route('**/v1/guest/session', (route) => route.fulfill({ json: { issued: true } }))
	const puzzleDate = productDayKey()
	const puzzleData = sudokuGoldens.find((puzzle) => puzzle.difficulty === 'easy')?.puzzleData
	if (!puzzleData) throw new Error('Missing easy Sudoku golden')
	const daily = { gameSlug: 'sudoku', puzzleDate, canPlay: true }
	await page.route('**/puzzled.v1.PuzzleService/GetDaily', (route) =>
		route.fulfill({ json: { ...daily, requiresStart: true } }),
	)
	await page.route('**/puzzled.v1.PuzzleService/StartDaily', (route) =>
		route.fulfill({
			json: {
				daily: { ...daily, puzzleDataJson: JSON.stringify(puzzleData) },
				signalGuestStart: true,
			},
		}),
	)
	await page.route('**/puzzled.v1.PuzzleService/SubmitGuess', (route) =>
		route.fulfill({ json: { valid: false, error: 'Craft fixture: no finish accepted' } }),
	)
}

async function start(page: Page, baseURL?: string, locale = 'en-US') {
	requireLocalFixture(baseURL)
	await routeSudoku(page)
	await page.goto(`/${locale}/games/sudoku?difficulty=easy&start=1#play`)
	const decline = page.getByRole('button', { name: /^(Decline|拒絕)$/ })
	if (await decline.isVisible()) await decline.click()
	const board = page.locator('[role="group"]').filter({ has: page.locator('button[data-given]') })
	await expect(board).toBeVisible()
	await expect(board.locator('button')).toHaveCount(81)
	return board
}

test.describe('browser Signal regional consent', () => {
	// The fixture's fake collector is intentionally absent from production CSP.
	test.use({ bypassCSP: true })

	test('opt-out page and game events do not grant signup attribution', async ({
		page,
		baseURL,
	}) => {
		requireLocalFixture(baseURL)
		const origin = new URL(baseURL ?? 'http://localhost:3000').origin
		const collector = 'https://signal.example.test'
		const eventNames: string[] = []
		await page.route('**/*', (route) => {
			const url = new URL(route.request().url())
			return url.origin === origin ? route.fallback() : route.abort()
		})
		await page.route(`${collector}/v1/analytics/events:batch`, async (route) => {
			if (route.request().method() === 'POST') {
				const { events } = route.request().postDataJSON() as { events: { event_name: string }[] }
				eventNames.push(...events.map((event) => event.event_name))
			}
			await route.fulfill({
				status: 204,
				headers: {
					'access-control-allow-origin': origin,
					'access-control-allow-methods': 'POST',
					'access-control-allow-headers': 'content-type,x-sylphx-key',
				},
			})
		})
		const consentReady = Promise.withResolvers<void>()
		await page.route('**/api/consent-context', async (route) => {
			await consentReady.promise
			const response = await route.fetch()
			await route.fulfill({
				response,
				json: {
					...(await response.json()),
					ids: {},
					stream: { apiKey: 'sylphx_pk_fixture', baseUrl: collector },
				},
			})
		})
		await page.setExtraHTTPHeaders({ 'CF-IPCountry': 'US' })
		await routeSudoku(page)
		try {
			await page.goto('/en-US/games/sudoku?difficulty=easy&start=1&ref=fixture#play')
			await expect(page.locator('[data-game-stage="board"]')).toBeVisible()
			expect(eventNames).toEqual([])
		} finally {
			consentReady.resolve()
		}
		await expect.poll(() => eventNames).toContain('landing_view')
		await expect
			.poll(() => eventNames.filter((name) => name === 'core_action'))
			.toEqual(['core_action'])
		const signupCookie = async () =>
			(await page.context().cookies()).find(({ name }) => name === SIGNUP_ATTRIBUTION_COOKIE)?.value
		expect(await signupCookie()).toBeUndefined()
		// The immersive play view omits the footer. Keep the same qualification
		// and referral on the homepage, then exercise the real settings control.
		const views = () => eventNames.filter((event) => event === 'landing_view').length
		const previousViews = views()
		await page.goto('/?ref=fixture')
		await expect.poll(views).toBeGreaterThan(previousViews)
		expect(await signupCookie()).toBeUndefined()
		await page
			.locator('footer')
			.getByRole('button', { name: 'Cookie settings', exact: true })
			.click()
		await page
			.getByRole('dialog')
			.getByRole('button', { name: 'Analytics only', exact: true })
			.click()
		await expect.poll(signupCookie).toBe(encodeURIComponent('r=fixture'))
	})
})

async function dimensions(controls: Locator) {
	for (const control of await controls.all()) {
		const box = await control.boundingBox()
		expect(box).not.toBeNull()
		expect(box!.width).toBeGreaterThanOrEqual(48)
		expect(box!.height).toBeGreaterThanOrEqual(48)
	}
}

for (const [width, height] of [
	[1440, 900],
	[768, 1024],
	[390, 844],
	[375, 667],
]) {
	test(`board and controls at ${width}x${height}`, async ({ page, baseURL }, testInfo) => {
		await page.setViewportSize({ width, height })
		const board = await start(page, baseURL)
		const blank = board.locator('button:not([data-given])').first()
		await blank.click()
		await expect(blank).toHaveAttribute('data-selected', 'true')
		await expect(board.locator('[data-related]')).not.toHaveCount(0)
		await page.keyboard.press('n')
		await page.getByRole('button', { name: '3', exact: true }).click()
		await expect(blank.locator('[data-visible]')).toHaveText('3')
		await page.keyboard.press('Control+z')
		await expect(blank.locator('[data-visible]')).toHaveCount(0)
		await page.keyboard.press('n')
		await page.keyboard.press('4')
		await expect(blank).toHaveAttribute('data-filled', 'true')
		await expect(blank.locator('span').first()).toHaveCSS('text-decoration-line', 'underline')
		await page.getByRole('button', { name: 'Undo', exact: true }).click()
		await expect(blank).not.toHaveAttribute('data-filled')
		await blank.click()
		await page.keyboard.press('ArrowRight')
		await expect(board.locator('[data-selected]')).toHaveCount(1)
		await blank.click()
		const row = (await blank.getAttribute('aria-label'))!.match(/Row (\d+)/)![1]
		const given = board.locator('button[data-given]').filter({ hasText: /[1-9]/ })
		const rowGiven = given
			.and(board.getByRole('button', { name: new RegExp(`^Row ${row},`) }))
			.first()
		const value = (await rowGiven.getAttribute('aria-label'))!.match(/, ([1-9])$/)![1]
		await page.keyboard.press(value)
		await expect(blank).toHaveAttribute('data-conflict', 'true')
		await expect(blank.locator('[aria-hidden="true"]')).toHaveText('!')
		await expect(board.locator('[data-matching]')).not.toHaveCount(0)
		await page.keyboard.press('Delete')
		await expect(blank).not.toHaveAttribute('data-filled')
		await page.keyboard.press('n')
		await page.keyboard.press('2')
		await page.keyboard.press('7')
		const pad = page.getByRole('button', { name: 'Clear', exact: true }).locator('..').locator('..')
		await dimensions(pad.getByRole('button'))
		await expect
			.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
			.toBe(true)
		await page.getByRole('button', { name: 'Notes Mode', exact: true }).scrollIntoViewIfNeeded()
		await page.screenshot({
			path: testInfo.outputPath(`board-${width}x${height}.png`),
			fullPage: false,
		})
	})
}

test('dark CJK controls retain geometry and reduced-motion focus', async ({
	page,
	baseURL,
}, testInfo) => {
	await page.setViewportSize({ width: 390, height: 844 })
	await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' })
	const board = await start(page, baseURL, 'zh-HK')
	const blank = board.locator('button:not([data-given])').first()
	await blank.click()
	await page.keyboard.press('n')
	await page.keyboard.press('2')
	await page.keyboard.press('Tab')
	await expect(page.locator(':focus-visible')).toHaveCSS('outline-width', '3px')
	// Global reduced-motion policy uses 0.01ms rather than an exact zero.
	await expect
		.poll(() =>
			blank.evaluate((cell) => {
				const durations = getComputedStyle(cell).transitionDuration.split(',')
				return Math.max(
					...durations.map((duration) => {
						const unit = duration.trim().endsWith('ms') ? 1 : 1000
						return Number.parseFloat(duration) * unit
					}),
				)
			}),
		)
		.toBeLessThanOrEqual(0.01)
	const notes = page.getByRole('button', { name: '筆記模式', exact: true })
	await dimensions(notes)
	await notes.scrollIntoViewIfNeeded()
	await page.screenshot({ path: testInfo.outputPath('board-dark-zh-HK.png'), fullPage: false })
})

async function observeFiveFeedback(page: Page, unsupported = false) {
	await page.addInitScript(
		({ unsupported, key }) => {
			if (unsupported) {
				Object.defineProperty(window, 'AudioContext', { value: undefined })
				Object.defineProperty(navigator, 'vibrate', { value: undefined })
				localStorage.setItem(key, 'true')
				return
			}
			const record = (name: string) => {
				const metrics = document.documentElement.dataset
				metrics[name] = String(Number(metrics[name] ?? 0) + 1)
			}
			const Context = window.AudioContext
			window.AudioContext = class extends Context {
				constructor() {
					super()
					record('contexts')
				}
			}
			const start = OscillatorNode.prototype.start
			OscillatorNode.prototype.start = function (when?: number) {
				start.call(this, when)
				record('cues')
			}
			Object.defineProperty(navigator, 'vibrate', {
				value: (pattern: number[]) => {
					if (pattern.join(',') === '5') record('pulses')
					return true
				},
			})
		},
		{ unsupported, key: SOUND_ENABLED_KEY },
	)
}

test.describe('Five board feedback', () => {
	test.use({ hasTouch: true, viewport: { width: 390, height: 844 } })
	test.beforeEach(async ({ page, baseURL }) => {
		requireLocalFixture(baseURL)
		const origin = new URL(baseURL ?? 'http://localhost:3000').origin
		await page.route('**/*', (route) =>
			new URL(route.request().url()).origin === origin ? route.fallback() : route.abort(),
		)
		await page.route('**/puzzled.v1.PuzzleService/GetDaily', (route) =>
			route.fulfill({
				json: {
					gameSlug: 'word-guess',
					puzzleDate: productDayKey(),
					puzzleId: firstPuzzleId,
					canPlay: true,
					puzzleDataJson: '{"wordLength":5,"maxAttempts":6}',
				},
			}),
		)
	})

	async function openFive(page: Page) {
		await page.goto(fivePath)
		const decline = page.getByRole('button', { name: 'Decline', exact: true })
		if (await decline.isVisible()) await decline.click()
		return {
			root: page.locator('html'),
			sound: page.getByRole('button', { name: 'Sound', exact: true }),
			grid: page.getByRole('table', { name: 'Five' }).locator('tr').first(),
			key: (name: string) =>
				page.locator('fieldset[data-play-control]').getByRole('button', { name, exact: true }),
		}
	}

	test('one cue per trusted edit and persistent Sound', async ({ page }, testInfo) => {
		await observeFiveFeedback(page)
		const { root, sound, grid, key } = await openFive(page)
		await expect(sound).toBeEnabled()
		await dimensions(sound)
		await expect(sound).toHaveAttribute('aria-pressed', 'false')
		await key('A').tap()
		await expect(grid).toHaveText('A')
		await expect(root).toHaveAttribute('data-pulses', '1')
		await expect(root).not.toHaveAttribute('data-contexts')
		await sound.focus()
		await page.keyboard.press('Space')
		await expect(sound).toHaveAttribute('aria-pressed', 'true')
		await expect(root).not.toHaveAttribute('data-contexts')
		await page.keyboard.down('b')
		await expect(root).toHaveAttribute('data-cues', '1')
		await page.keyboard.down('b')
		await page.keyboard.up('b')
		await key('C').dispatchEvent('click')
		// Headless Chromium keeps tabs visible. Change only visibility; input is still trusted.
		await page.evaluate(() =>
			Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' }),
		)
		await page.keyboard.press('d')
		await page.evaluate(() => Reflect.deleteProperty(document, 'visibilityState'))
		await page.keyboard.press('e') // Full row.
		await expect(grid).toHaveText('ABBCD')
		await expect(root).toHaveAttribute('data-cues', '1')
		await expect(root).toHaveAttribute('data-pulses', '2')
		await page.reload()
		await expect(sound).toHaveAttribute('aria-pressed', 'true')
		await expect(grid).toBeEmpty()
		await page.keyboard.press('Backspace')
		await expect(root).not.toHaveAttribute('data-contexts')
		await expect(root).not.toHaveAttribute('data-pulses')
		await key('F').tap()
		await expect(grid).toHaveText('F')
		await expect(root).toHaveAttribute('data-cues', '1')
		await expect(root).toHaveAttribute('data-pulses', '1')
		await page.screenshot({ path: testInfo.outputPath('five-sound-390.png') })
		await sound.tap()
		await page.reload()
		await expect(sound).toBeEnabled()
		await expect(sound).toHaveAttribute('aria-pressed', 'false')
		await page.keyboard.press('g')
		await expect(grid).toHaveText('G')
		await expect(root).not.toHaveAttribute('data-contexts')
	})

	test('silent and playable without feedback APIs', async ({ page }) => {
		await observeFiveFeedback(page, true)
		const { sound, grid, key } = await openFive(page)
		await expect(sound).toBeDisabled()
		await expect(sound).toHaveAttribute('aria-pressed', 'false')
		await key('A').tap()
		await expect(grid).toHaveText('A')
	})
})

for (const scenario of [
	'same run',
	'guest run',
	'other account',
	'other day',
	'other puzzle',
] as const) {
	test(`Five pending guess follows only the exact run (${scenario})`, async ({
		page,
		baseURL,
		context,
	}) => {
		requireLocalFixture(baseURL)
		const now = new Date()
		const today = productDayKey(now)
		const restore = scenario === 'same run' || scenario === 'guest run'
		if (scenario === 'same run') await observeFiveFeedback(page)
		let puzzleDate = today
		let puzzleId = firstPuzzleId
		const guesses: unknown[] = []
		const finishes: unknown[] = []
		const received = Promise.withResolvers<void>()
		const release = Promise.withResolvers<void>()
		const acknowledged = Promise.withResolvers<void>()
		const cookie = (value: string) => ({
			name: 'puzzled_session',
			value,
			url: baseURL ?? 'http://localhost:3000',
			httpOnly: true,
		})
		if (scenario !== 'guest run') await context.addCookies([cookie('fixture-player-a')])
		await page.route('**/v1/guest/session', (route) =>
			route.fulfill({
				json: { issued: scenario === 'guest run' },
				headers:
					scenario === 'guest run'
						? { 'Set-Cookie': '__Host-puzzled_guest=fixture-guest; Secure; HttpOnly; Path=/' }
						: undefined,
			}),
		)
		await page.route('**/puzzled.v1.PuzzleService/GetDaily', (route) =>
			route.fulfill({
				json: {
					gameSlug: 'word-guess',
					puzzleDate,
					puzzleId,
					canPlay: true,
					puzzleDataJson: JSON.stringify({ wordLength: 5, maxAttempts: 6 }),
				},
			}),
		)
		await page.route('**/puzzled.v1.PuzzleService/CheckGuess', async (route) => {
			guesses.push(route.request().postDataJSON())
			if (guesses.length === 1) {
				received.resolve()
				await release.promise
			}
			await route.fulfill({
				json: {
					resultJson: JSON.stringify({
						tiles: ['absent', 'present', 'correct', 'absent', 'absent'],
					}),
				},
			})
			acknowledged.resolve()
		})
		await page.route('**/puzzled.v1.PuzzleService/SubmitGuess', (route) => {
			finishes.push(route.request().postDataJSON())
			return route.fulfill({ json: { valid: false } })
		})

		const board = page.getByRole('table', { name: 'Five' })
		const row = (index: number) => board.locator('tr').nth(index)
		const letter = (index: number) => row(0).locator('td').nth(index)
		const expectInitialRequestOnly = () =>
			expect(guesses).toEqual([
				{
					gameSlug: 'word-guess',
					puzzleDate: today,
					puzzleId: firstPuzzleId,
					guessJson: '{"word":"crane"}',
				},
			])
		const sync = page.getByText('Syncing...', { exact: true })
		const visitGames = async () => {
			await page.locator('#play').getByRole('link', { name: 'Games', exact: true }).click()
			await expect(page).toHaveURL(/\/games$/)
			await expect(board).toHaveCount(0)
		}
		const goBack = async () => {
			await page.goBack()
			await expect(page).toHaveURL(/\/games\/word-guess\?start=1#play$/)
			await expect(board).toBeVisible()
		}
		await page.goto(fivePath)
		const decline = page.getByRole('button', { name: 'Decline', exact: true })
		if (await decline.isVisible()) await decline.click()
		await expect(board).toBeVisible()
		await page.keyboard.press('c')
		await page.keyboard.press('r')
		await page.keyboard.press('a')
		await page.keyboard.press('n')
		await page.keyboard.press('e')
		await page.keyboard.press('Enter')
		await received.promise
		await expect(sync).toBeVisible()
		await expect(board.locator('[data-active-slot]')).toHaveCount(0)
		expectInitialRequestOnly()
		try {
			await visitGames()
			if (scenario === 'other account') await context.addCookies([cookie('fixture-player-b')])
			if (scenario === 'other day') puzzleDate = productDayKey(new Date(now.getTime() - 86_400_000))
			if (scenario === 'other puzzle') puzzleId = otherPuzzleId
			await goBack()

			if (restore) {
				await expect(sync).toBeVisible()
				await expect(letter(0)).toHaveText('C')
				await expect(letter(4)).toHaveText('E')
				await expect(row(0).locator('[data-grade]')).toHaveCount(0)
				await page.keyboard.press('Enter')
				expectInitialRequestOnly()
				// Resolve while unmounted as well, then read back the settled result.
				await visitGames()
			}
			release.resolve()
			await acknowledged.promise
			if (restore) {
				if (scenario === 'same run')
					await page.evaluate((key) => localStorage.setItem(key, 'true'), SOUND_ENABLED_KEY)
				await goBack()
				await expect(row(0).locator('[data-grade]')).toHaveCount(5)
				if (scenario === 'same run')
					await expect(page.locator('html')).not.toHaveAttribute('data-contexts')
				await expect(letter(1)).toHaveAttribute('data-grade', 'present')
				await expect(letter(2)).toHaveAttribute('data-grade', 'correct')
				await expect(row(1)).toHaveAttribute('data-current', '')
				await expect(row(1).locator('td').first()).toHaveAttribute('data-active-slot', 'true')
			} else {
				await expect(page.locator('[data-game-stage="board"] fieldset')).toHaveAttribute(
					'aria-busy',
					'false',
				)
				await expect(letter(0)).toBeEmpty()
				await expect(board.locator('[data-grade]')).toHaveCount(0)
			}
			await expect(sync).toBeHidden()
			expectInitialRequestOnly()
			expect(finishes).toEqual([])
		} finally {
			release.resolve()
		}
	})
}

for (const { route, localTheme, englishTheme } of [
	{ route: '/games/word-search', localTheme: '音樂', englishTheme: 'Music' },
]) {
	test(`Taiwan board localizes the fixture theme on ${route} without changing English`, async ({
		page,
		baseURL,
	}) => {
		requireLocalFixture(baseURL)
		const board = page.locator('[data-game-stage="board"]')
		await page.goto(`/zh-TW${route}`)
		await expect(board.getByText(localTheme, { exact: true })).toBeVisible()
		await expect(board.getByText(englishTheme, { exact: true })).toHaveCount(0)
		await page.goto(route)
		await expect(board.getByText(englishTheme, { exact: true })).toBeVisible()
	})
}

function overlaps(a: DOMRect, b: DOMRect) {
	return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

async function expectFinishTypography(card: Locator, actions: Locator[], phone: boolean) {
	const next = card.getByRole('link', { name: /^Play next:/ })
	const elements = [
		card.locator('.completion-heading h2'),
		...(await card.locator('[data-result-percentile], [data-result-streak]').all()),
		...actions,
	]
	const boxes = await Promise.all(
		elements.map((locator) =>
			locator.evaluate((el) => el.getBoundingClientRect().toJSON() as DOMRect),
		),
	)
	for (const [index, box] of boxes.entries()) {
		for (const other of boxes.slice(index + 1)) expect(overlaps(box, other)).toBe(false)
	}

	for (const action of elements) {
		const words = await action.evaluate((el) => {
			const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
			const range = document.createRange()
			const layout: { word: string; lines: number[] }[] = []
			for (let node = walker.nextNode(); node; node = walker.nextNode()) {
				for (const match of (node.textContent ?? '').matchAll(/\S+/g)) {
					range.setStart(node, match.index)
					range.setEnd(node, match.index + match[0].length)
					const lines = Array.from(range.getClientRects(), (rect) => Math.round(rect.top))
					if (lines.length) layout.push({ word: match[0], lines: [...new Set(lines)] })
				}
			}
			return layout
		})
		// An icon-only Dismiss has no visible text. Each other label must occupy
		// no more lines than it has words, and no individual word can split.
		if ((await action.getAttribute('aria-label')) === 'Dismiss') continue
		expect(words.length).toBeGreaterThan(0)
		expect(new Set(words.flatMap(({ lines }) => lines)).size).toBeLessThanOrEqual(words.length)
		for (const { word, lines } of words) expect(lines, word).toHaveLength(1)
	}

	if (phone) {
		const contentWidth = await card.evaluate((el) => {
			const { paddingLeft, paddingRight } = getComputedStyle(el)
			return el.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight)
		})
		expect((await next.boundingBox())!.width).toBeGreaterThanOrEqual(contentWidth * 0.9)
	}
}

for (const viewport of [
	{ width: 1440, height: 900 },
	{ width: 390, height: 844 },
]) {
	test.describe(`${viewport.width}×${viewport.height}`, () => {
		if (viewport.width === 390) {
			const { userAgent } = devices['iPhone 13']
			test.use({ viewport, userAgent, isMobile: true, hasTouch: true, deviceScaleFactor: 2 })
		} else {
			test.use({ viewport })
		}

		for (const [slug, outcome, installAvailable, dismissedEarlier] of [
			...(
				Object.entries(guestFinishFixtures) as [keyof typeof guestFinishFixtures, FinishFixture][]
			).flatMap(([slug, fixture]) => [
				[slug, 'won', true] as const,
				...(fixture.lose ? [[slug, 'lost', false] as const] : []),
			]),
			['word-guess', 'won', false],
			['word-guess', 'won', true, true],
		] as const) {
			const install = installAvailable && dismissedEarlier === true
			test(`${slug} guest finish ${outcome} (${install ? 'install only' : installAvailable ? 'save-streak preferred' : 'save-streak only'}) fits without moving the board`, async ({
				page,
				baseURL,
			}, info) => {
				requireLocalFixture(baseURL)
				const dayKey = productDayKey()
				const next = slug === 'crowns' ? 'duo' : 'crowns'
				const fixture: FinishFixture = guestFinishFixtures[slug]
				await page.emulateMedia({ reducedMotion: 'reduce' })
				await page.route('**/v1/guest/session', (route) =>
					route.fulfill({ json: { issued: true } }),
				)
				const daily = { gameSlug: slug, puzzleId: firstPuzzleId, puzzleDate: dayKey, canPlay: true }
				await page.route('**/puzzled.v1.PuzzleService/GetDaily', (route) =>
					route.fulfill({ json: { ...daily, requiresStart: true } }),
				)
				await page.route('**/puzzled.v1.PuzzleService/StartDaily', (route) =>
					route.fulfill({
						json: { daily: { ...daily, puzzleDataJson: JSON.stringify(fixture.data) } },
					}),
				)
				await page.route('**/puzzled.v1.PuzzleService/GetTodayProgress', (route) =>
					route.fulfill({
						json: {
							dayKey,
							freePicks: { gameSlugs: [slug] },
							games: [
								{ gameSlug: slug, hasCompleted: true },
								{ gameSlug: next, hasCompleted: false },
							],
						},
					}),
				)
				await page.route(/puzzled\.v1\.PuzzleService\/(CheckGuess|GradeGuess)$/, (route) => {
					const guess = JSON.parse(route.request().postDataJSON().guessJson)
					const grade =
						outcome === 'lost' && slug === 'word-guess'
							? { tiles: Array(5).fill('absent') }
							: fixture.grade?.(guess)
					expect(grade, 'Unexpected grading request').toBeDefined()
					return route.fulfill({ json: { resultJson: JSON.stringify(grade) } })
				})
				await page.route('**/puzzled.v1.PuzzleService/SubmitGuess', (route) => {
					expect(route.request().postDataJSON()).toMatchObject({ gameSlug: slug, status: outcome })
					return route.fulfill({
						json: {
							gameSlug: slug,
							valid: true,
							status: outcome,
							score: 487,
							revealJson: outcome === 'lost' ? JSON.stringify(fixture.reveal) : undefined,
						},
					})
				})
				await page.route('**/puzzled.v1.StatsService/GetTodayPercentile', (route) =>
					route.fulfill({ json: { gameSlug: slug, dayKey, percentile: 73, totalPlayers: 15 } }),
				)
				await page.route('**/puzzled.v1.GamificationService/GetStreakInfo', (route) =>
					route.fulfill({ json: { info: { currentStreak: 7 } } }),
				)
				if (dismissedEarlier) {
					await page.addInitScript(({ key, day }) => localStorage.setItem(key, day), {
						key: SAVE_STREAK_DISMISSED_DAY_KEY,
						day: dayKey,
					})
				}
				if (!installAvailable) {
					await page.addInitScript(() =>
						Object.defineProperty(navigator, 'standalone', { value: true }),
					)
				}
				await page.setExtraHTTPHeaders({ 'CF-IPCountry': 'DE' })
				const difficulty = fixture.difficulty ? `difficulty=${fixture.difficulty}&` : ''
				await page.goto(`/en-US/games/${slug}?${difficulty}start=1#play`)
				const decline = page.getByRole('button', { name: 'Decline', exact: true })
				await decline.click()
				const stage = page.locator('[data-game-stage="board"]')
				const board = stage.locator(fixture.board)
				await expect(board).toBeVisible()
				await page.evaluate(() => document.fonts.ready)
				if (installAvailable && viewport.width !== 390) {
					// A loopback build is not installable; exercise the captured Chromium event.
					await page.evaluate(() =>
						window.dispatchEvent(new Event('beforeinstallprompt', { cancelable: true })),
					)
				}
				const cue = page.locator('[data-first-action]')
				await expect(cue).toBeVisible()
				// Each game must identify its live controls; the end assertion cannot pass vacuously.
				const playControls = stage.locator('[data-play-control]:visible')
				await expect(playControls.first()).toBeVisible()
				const bounds = (locator: Locator) =>
					locator.evaluate((el) => el.getBoundingClientRect().toJSON() as DOMRect)
				// Compare board geometry in the canvas, not its position in the viewport after reveal.
				const boardPosition = () =>
					board.evaluate((el) => {
						const canvas = el.closest<HTMLElement>('.play-body')!
						const rect = el.getBoundingClientRect()
						const frame = canvas.getBoundingClientRect()
						return {
							x: rect.x - frame.x + canvas.scrollLeft,
							y: rect.y - frame.y + canvas.scrollTop,
							width: rect.width,
							height: rect.height,
						}
					})
				const before = await boardPosition()
				if (outcome === 'lost') {
					if (!fixture.lose) throw new Error(`Missing loss driver for ${slug}`)
					await fixture.lose(page, stage)
				} else await fixture.win(page, stage)

				const card = page.locator('.completion-card[data-board-finished]')
				await expect(card.locator('.completion-heading')).toHaveAttribute('data-outcome', outcome)
				const guest = card.locator('[data-result-guest-capture]')
				const nudge = card.locator('[data-install-nudge]')
				await expect(guest).toHaveCount(install ? 0 : 1)
				await expect(nudge).toHaveCount(install ? 1 : 0)
				const actions = card.locator(
					'.result-next, .result-action-row :is(a, button), [data-result-guest-capture] :is(a, button), [data-install-nudge] button',
				)
				await expect(actions).toHaveCount(
					1 +
						(isPracticeSupported(slug) ? 3 : 2) +
						(install ? (viewport.width === 390 ? 1 : 2) : 2),
				)
				const visibleActions = await actions.all()
				const prompts = install ? [nudge] : [guest.locator('p').first()]
				await expect(card.locator('[data-result-percentile]')).toHaveCount(
					outcome === 'won' ? 1 : 0,
				)
				await expect(card.locator('[data-result-milestone="7"]')).toHaveCount(
					outcome === 'won' ? 1 : 0,
				)
				await expect.soft(card).toBeInViewport({ ratio: 0.99 })
				const after = await boardPosition()
				const panel = await bounds(card)
				const size = await card.evaluate(({ scrollHeight, clientHeight }) => ({
					scrollHeight,
					clientHeight,
				}))
				await page.screenshot({
					path: info.outputPath(
						`${slug}-${outcome}-${install ? 'install' : installAvailable ? 'account-preferred' : 'account'}-${viewport.width}x${viewport.height}.png`,
					),
				})
				await info.attach('finish geometry', {
					body: JSON.stringify({ slug, outcome, install, viewport, before, after, panel, size }),
					contentType: 'application/json',
				})
				expect.soft(size.scrollHeight).toBeLessThanOrEqual(size.clientHeight + 1)
				await expect(cue).toBeHidden()
				await expect(playControls).toHaveCount(0)
				if (slug === 'word-search') await expect(stage.locator('output')).toHaveText('2/2')
				if (slug === 'word-box') await expect(stage.getByText('12/12 letters used')).toBeVisible()
				if (slug === 'word-hive')
					await expect(stage.locator('[data-hive-feedback]')).toContainText('CASTLED')
				for (const key of ['x', 'y', 'width', 'height'] as const) {
					// Rungs grows as the player adds legal steps.
					if (key === 'height' && slug === 'word-ladder') continue
					expect.soft(Math.abs(after[key] - before[key]), `board ${key}`).toBeLessThanOrEqual(1)
				}
				const protectedCells =
					slug === 'word-guess'
						? board.locator('[data-grade]')
						: slug === 'word-groups'
							? board.locator('[data-group-category]')
							: board
				if (slug === 'word-guess')
					await expect(protectedCells).toHaveCount(outcome === 'lost' ? 30 : 10)
				for (const cell of await protectedCells.all())
					expect.soft(overlaps(panel, await bounds(cell))).toBe(false)
				await expectFinishTypography(card, visibleActions, viewport.width === 390)
				for (const locator of [card, ...visibleActions, ...prompts]) {
					const rect = await bounds(locator)
					expect.soft(rect.top, String(locator)).toBeGreaterThanOrEqual(-1)
					expect.soft(rect.bottom, String(locator)).toBeLessThanOrEqual(viewport.height + 1)
					expect(rect.left).toBeGreaterThanOrEqual(0)
					expect(rect.right).toBeLessThanOrEqual(viewport.width)
					await expect.soft(locator).toBeInViewport({ ratio: 0.99, timeout: 1200 })
				}
				for (const action of [...visibleActions, ...prompts]) {
					expect(
						await action.evaluate((el) => {
							const { left, top, width, height } = el.getBoundingClientRect()
							return el.contains(document.elementFromPoint(left + width / 2, top + height / 2))
						}),
					).toBe(true)
				}
				if (slug === 'word-guess' && outcome === 'won' && installAvailable && !install) {
					await guest.getByRole('button', { name: 'Dismiss' }).click()
					await expect(guest).toHaveCount(0)
					await expect(nudge).toHaveCount(0)
				}
			})
		}
	})
}
