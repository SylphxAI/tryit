import { expect, test } from '@playwright/test'
import { settle } from './a11y-support'

for (const viewport of [
	{ width: 1280, height: 800 },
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
		await updateLink.click()
		await expect(page).toHaveURL(/\/changelog$/)
		await expect(
			page.getByRole('heading', { name: "What's New & Craft Notes", level: 1 }),
		).toBeVisible()
		const releases = page.getByRole('article')
		await expect(releases.first()).toBeVisible()
		for (const release of await releases.all()) {
			await expect(release.locator('time')).toHaveAttribute('datetime', /^\d{4}-\d{2}-\d{2}$/)
			await expect(release.getByRole('heading', { name: 'Under the hood' })).toBeVisible()
		}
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
