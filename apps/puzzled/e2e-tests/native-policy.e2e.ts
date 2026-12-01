import { expect, test } from '@playwright/test'

for (const path of ['/privacy', '/terms', '/zh-HK/privacy'] as const) {
	test(`${path} supplies a standalone app document without a purchase exit`, async ({ page }) => {
		const response = await page.goto(`${path}?embed=app`)
		expect(response?.status()).toBe(200)
		await expect(page.getByRole('main').getByRole('heading', { level: 1 })).toBeVisible()
		await expect(page.locator('.site-footer, .site-tab-bar, a[href*="/pricing"]')).toHaveCount(0)
		const links = await page
			.locator('a[href]')
			.evaluateAll((nodes) => nodes.map((node) => node.getAttribute('href') ?? ''))
		expect(links.some((href) => /\/(?:privacy|terms)\?embed=app$/.test(href))).toBe(true)
		expect(
			links.every((href) => /^(?:#|mailto:|tel:)|\/(?:privacy|terms)\?embed=app$/.test(href)),
		).toBe(true)
		await page.locator('a[href$="?embed=app"]').click()
		await expect(page.locator('a[href*="/pricing"]')).toHaveCount(0)
	})
}

test('the regular policy document still has the full website navigation', async ({ page }) => {
	await page.goto('/privacy')
	await expect(page.locator('.site-footer a[href="/pricing"]')).toBeVisible()
})
