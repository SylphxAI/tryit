import { expect, test } from '@playwright/test'
import { settle } from './a11y-support'

for (const viewport of [
	{ width: 1280, height: 900 },
	{ width: 390, height: 844 },
]) {
	test(`pricing → changelog fits ${viewport.width}×${viewport.height} and clears the docks`, async ({
		page,
	}) => {
		await page.setViewportSize(viewport)
		await page.setExtraHTTPHeaders({ 'CF-IPCountry': 'DE' })
		const response = await page.goto('/pricing')
		expect(response?.status()).toBe(200)
		// Run in the open-store lane so the strip is measured against the real offer.
		await expect(page.locator('#plus')).toBeVisible()
		const strip = page.locator('#tryit-craft')
		await expect(strip.getByRole('listitem')).toHaveCount(3)
		const updateLink = strip.getByRole('link', { name: "See what's new" })
		const primaryAction = page
			.locator('#plus')
			.getByRole('button', { name: 'Start Tryit Plus', exact: true })
		await expect(primaryAction).toBeVisible()
		await expect(updateLink).toHaveAttribute('href', '/changelog')
		await settle(page)
		await expect(page.locator('[data-consent-banner]')).toBeVisible()
		const targets = [primaryAction, updateLink]
		for (const target of targets) {
			await target.evaluate((element) => element.scrollIntoView({ block: 'center' }))
			await expect(target).toBeInViewport({ ratio: 1 })
			expect(
				await target.evaluate((element) => {
					const box = element.getBoundingClientRect()
					return element.contains(
						document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2),
					)
				}),
			).toBe(true)
		}
		expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(viewport.width)
		const consoleErrors: string[] = []
		page.on('pageerror', (error) => consoleErrors.push(error.message))
		page.on('console', (message) => {
			if (message.type() === 'error') consoleErrors.push(message.text())
		})
		await updateLink.click()
		await expect(page).toHaveURL(/\/changelog$/)
		await expect(page.getByRole('heading', { name: "What's new", level: 1 })).toBeVisible()
		await expect(page).toHaveTitle("What's new | Tryit")
		const main = page.getByRole('main')
		await expect(main).not.toContainText(/under the hood|engineering craft|craft notes/i)
		const releases = main.getByRole('article')
		await expect(releases).toHaveCount(3)
		const dates: string[] = []
		for (const release of await releases.all()) {
			const date = await release.getByRole('time').getAttribute('datetime')
			expect(date).toMatch(/^\d{4}-\d{2}-\d{2}$/)
			dates.push(date!)
			await expect(release).toHaveAttribute('id', date!)
			const image = release.getByRole('img')
			await image.scrollIntoViewIfNeeded()
			await expect(image).toHaveAttribute('alt', /^.{1,125}$/)
			await expect
				.poll(() =>
					image.evaluate((img: HTMLImageElement) => [img.naturalWidth, img.naturalHeight]),
				)
				.toEqual([1600, 900])
			const asset = await page.request.get((await image.getAttribute('src'))!)
			expect(asset.status()).toBe(200)
			expect(asset.headers()['content-type']).toContain('image/webp')
			expect((await asset.body()).byteLength).toBeLessThan(250_000)
		}
		expect(dates).toEqual([...dates].sort().reverse())
		await expect(releases.first().getByRole('img')).toHaveAttribute('fetchpriority', 'high')
		await expect(releases.nth(1).getByRole('img')).toHaveAttribute('loading', 'lazy')
		const timeline = main.getByRole('navigation', { name: 'Timeline' })
		if (viewport.width === 1280) {
			await expect(timeline).toHaveCSS('position', 'sticky')
			await expect(timeline.getByRole('link')).toHaveCount(3)
			const second = timeline.getByRole('link').nth(1)
			await expect(second).toHaveAttribute('href', `#${dates[1]}`)
			await second.focus()
			await page.keyboard.press('Enter')
			await expect(page).toHaveURL(new RegExp(`#${dates[1]}$`))
			await expect(second).toHaveAttribute('aria-current', 'location')
			await expect(releases.nth(1).getByRole('heading', { level: 2 })).toBeInViewport()
			expect((await timeline.boundingBox())!.y).toBeCloseTo(96)
			await releases.last().evaluate((story) => story.scrollIntoView())
			await expect(timeline.getByRole('link').last()).toHaveAttribute('aria-current', 'location')
		} else {
			await expect(timeline).toBeHidden()
		}
		expect(consoleErrors).toEqual([])
		const footerLink = page.getByRole('contentinfo').getByRole('link', { name: "What's new" })
		await expect(footerLink).toHaveAttribute('href', '/changelog')
		if (viewport.width === 390) await expect(page.locator('.site-tab-bar')).toBeVisible()
		await footerLink.evaluate((element) => element.scrollIntoView({ block: 'center' }))
		await expect(footerLink).toBeInViewport({ ratio: 1 })
		expect(
			await footerLink.evaluate((element) => {
				const box = element.getBoundingClientRect()
				const dockTop = Math.min(
					innerHeight,
					...Array.from(document.querySelectorAll('.site-tab-bar, [data-consent-banner]'))
						.filter((node) => node.getClientRects().length)
						.map((node) => node.getBoundingClientRect().top),
				)
				return box.bottom <= dockTop && box.left >= 0 && box.right <= innerWidth
			}),
		).toBe(true)
		expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(viewport.width)
	})
}
