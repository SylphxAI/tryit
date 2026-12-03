import { devices, expect, test } from '@playwright/test'

// Exercise the mobile viewport without changing the configured browser engine.
const { defaultBrowserType: _engine, ...phone } = devices['iPhone 13']
test.use(phone)
test.describe.configure({ retries: 0 })

for (const viewport of [
	{ width: 390, height: 844 },
	{ width: 360, height: 640 },
]) {
	test(`first visit keeps the whole puzzle and Play above the consent bar at ${viewport.width}x${viewport.height}`, async ({
		page,
	}) => {
		// The served build is plain HTTP on loopback, where this spec's WebKit
		// would upgrade the build's own assets under `upgrade-insecure-requests`.
		// Drop only that directive from the document; every other directive stays.
		await page.route('**/*', async (route) => {
			if (route.request().resourceType() !== 'document') return route.continue()
			const response = await route.fetch({ maxRedirects: 0 })
			const headers = response.headers()
			const csp = headers['content-security-policy']
			if (csp) {
				headers['content-security-policy'] = csp
					.split(';')
					.filter((directive) => directive.trim() !== 'upgrade-insecure-requests')
					.join(';')
			}
			return route.fulfill({ response, headers })
		})
		await page.setViewportSize(viewport)
		await page.goto('/')
		const card = page.locator('[data-day-puzzle-card]')
		const play = page.locator('[data-day-primary-action]')
		const consent = page.locator('[data-consent-banner]')
		await expect(card).toHaveCount(1)
		await expect(play).toHaveCount(1)
		await expect(consent).toHaveCount(1)
		await expect(play).toBeVisible()
		await expect(consent.getByRole('button', { name: 'Decline', exact: true })).toBeVisible()
		const geometry = await page.evaluate(() => {
			const bounds = (selector: string) => {
				const node = document.querySelector(selector)!
				const r = node.getBoundingClientRect()
				return { top: r.top, bottom: r.bottom, height: r.height }
			}
			const action = document.querySelector('[data-day-primary-action]')!
			const r = action.getBoundingClientRect()
			return {
				cardDocTop:
					document.querySelector('[data-day-puzzle-card]')!.getBoundingClientRect().top +
					window.scrollY,
				card: bounds('[data-day-puzzle-card]'),
				play: bounds('[data-day-primary-action]'),
				consent: bounds('[data-consent-banner]'),
				consentPosition: getComputedStyle(document.querySelector('[data-consent-banner]')!)
					.position,
				hit: action.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)),
			}
		})
		// The fixed bar keeps the main Play CTA clear. Other cards can scroll past it.
		expect(geometry.consentPosition).toBe('fixed')
		expect(geometry.play.bottom).toBeLessThanOrEqual(geometry.consent.top)
		expect(geometry.play.height).toBeGreaterThanOrEqual(48)
		expect(geometry.hit).toBe(true)
		await expect(play).toHaveAttribute('href', /start=1#play$/)
		// The privacy surface occupies the one dock; navigation remains available.
		const nav = page.locator('.site-tab-bar')
		await expect(nav).toBeHidden()
		expect(geometry.consent.bottom).toBe(viewport.height)
		await page.locator('.site-consent-menu summary').click()
		await expect(page.locator('nav.site-consent-menu').getByRole('link')).toHaveCount(5)
		await expect(
			page.locator('nav.site-consent-menu').getByRole('link', { name: 'Archive' }),
		).toBeVisible()
		await page.locator('.site-consent-menu summary').click()
		await consent.getByRole('button', { name: 'Decline', exact: true }).click()
		await expect(consent).toBeHidden()
		await expect(nav).toBeVisible()
		await expect(play).toBeVisible()
		// Deciding moves nothing in the layout: the bar never pushed the hero down.
		const after = await card.evaluate((el) => el.getBoundingClientRect().top + window.scrollY)
		expect(after).toBeCloseTo(geometry.cardDocTop, 0)
	})
}
