import { expect, type Page, test } from '@playwright/test'
import { CONSENT_KEY } from '../src/lib/storage-keys'

const currencies = [
	'usd',
	'gbp',
	'eur',
	'aud',
	'cad',
	'hkd',
	'idr',
	'jpy',
	'krw',
	'myr',
	'nzd',
	'php',
	'sgd',
	'thb',
	'twd',
	'vnd',
]

async function comparisonSchema(page: Page) {
	return JSON.parse(
		(await page.locator('main script[type="application/ld+json"]').textContent()) ?? '',
	)['@graph']
}

test('the initial comparison HTML uses the edge currency and leaves competitor US prices alone', async ({
	browser,
	baseURL,
}) => {
	const context = await browser.newContext({
		baseURL,
		javaScriptEnabled: false,
		extraHTTPHeaders: { 'cf-ipcountry': 'HK' },
	})
	try {
		const page = await context.newPage()
		const response = await page.goto('/vs/elevate')
		expect(response?.status()).toBe(200)
		expect(response?.headers()['cache-control']).toBe('private, no-store')
		const select = page.getByLabel('Currency', { exact: true })
		await expect(select).toHaveValue('hkd')
		expect(
			await select
				.locator('option')
				.evaluateAll((options) => options.map((o) => o.getAttribute('value'))),
		).toEqual(currencies)
		await expect(page.locator('#side-by-side')).toContainText(
			'Tryit Plus: HK$38 per month or HK$380 per year.',
		)
		await expect(page.locator('#side-by-side')).toContainText(
			'Premium $39.99/year with a 7-day free trial, or $9.99/month, on the US App Store',
		)
		const [software, faq] = await comparisonSchema(page)
		expect(software.offers).toHaveLength(6)
		expect(software.offers.map((offer: { priceCurrency: string }) => offer.priceCurrency)).toEqual(
			Array(6).fill('HKD'),
		)
		expect(software.offers).toContainEqual({
			'@type': 'Offer',
			name: '3-Day Pass',
			price: '28',
			priceCurrency: 'HKD',
		})
		const question = page.locator('#faq details').filter({ hasText: 'How much does Tryit cost' })
		await question.locator('summary').click()
		await expect(question.locator('p')).toContainText('3-Day Pass: HK$28 once, no renewal.')
		expect(faq.mainEntity).toContainEqual(
			expect.objectContaining({
				acceptedAnswer: { '@type': 'Answer', text: await question.locator('p').textContent() },
			}),
		)
	} finally {
		await context.close()
	}
})

test('switching currency persists across rivals, locale prefixes and pricing', async ({
	page,
	context,
}) => {
	await context.setExtraHTTPHeaders({ 'cf-ipcountry': 'GB' })
	await page.goto('/vs/nyt-games')
	const select = page.getByLabel('Currency', { exact: true })
	await expect(select).toHaveValue('gbp')
	await expect(page.locator('#side-by-side')).toContainText('3-Day Pass: £3 once')
	await expect(page.locator('#side-by-side')).toContainText('puzzles from the past 30 days')
	const archiveFaq = page.locator('#faq details').filter({ hasText: 'Is Tryit a free alternative' })
	await archiveFaq.locator('summary').click()
	await expect(archiveFaq.locator('p')).toContainText(
		'Tryit Plus and the 3-Day Pass both open every game and puzzles from the past 30 days.',
	)
	await expect(page.locator('main')).not.toContainText(/every past day/i)
	await Promise.all([
		page.waitForNavigation({ waitUntil: 'domcontentloaded' }),
		select.selectOption('jpy'),
	])
	await expect(select).toHaveValue('jpy')
	await expect(page.locator('#side-by-side')).toContainText('¥480 once')
	await expect(page.locator('#side-by-side')).toContainText('¥800 per month or ¥8,000 per year')
	const [software] = await comparisonSchema(page)
	// JPY amounts are already in whole yen at the billing boundary.
	expect(software.offers).toContainEqual({
		'@type': 'Offer',
		name: '3-Day Pass',
		price: '480',
		priceCurrency: 'JPY',
	})
	for (const path of ['/vs/puzzmo', '/en-GB/vs/wordle']) {
		await page.goto(path)
		await expect(select).toHaveValue('jpy')
		await expect(page.locator('#side-by-side')).toContainText('480 once')
	}
	await page.goto('/pricing')
	await expect(select).toHaveValue('jpy')
	for (const price of ['¥480', '¥800', '¥8,000', '¥1,280', '¥12,800']) {
		await expect(page.getByText(price, { exact: true }).first()).toBeVisible()
	}
})

test.describe('comparison pricing links', () => {
	test.use({ serviceWorkers: 'block' })

	const pages = [
		{ slug: 'hub', pass: true },
		{ slug: 'nyt-games', pass: true },
		{ slug: 'linkedin-games', pass: true },
		{ slug: 'puzzmo', pass: true },
		{ slug: 'brilliant', pass: true },
		{ slug: 'wordle', pass: true },
		{ slug: 'wordle', pass: true, prefix: '/en-GB' },
		{ slug: 'lumosity', pass: false },
		{ slug: 'elevate', pass: false },
	]

	for (const { slug, pass, prefix = '' } of pages) {
		const path = slug === 'hub' ? '/vs' : `/vs/${slug}`
		test(`${prefix}${path} opens pricing with the advertised plan selected`, async ({
			page,
			context,
			baseURL,
		}) => {
			if (!baseURL || !['localhost', '127.0.0.1'].includes(new URL(baseURL).hostname)) {
				throw new Error('The loopback open-plan fixture URL is required')
			}
			const origin = new URL(baseURL).origin
			await page.addInitScript((key) => localStorage.setItem(key, 'denied'), CONSENT_KEY)
			await context.route('**/*', (route) =>
				route.request().method() === 'GET' && new URL(route.request().url()).origin === origin
					? route.continue()
					: route.abort(),
			)

			await page.goto(`${prefix}${path}`)
			const main = page.getByRole('main')
			const entry = `entry_surface=seo_vs-${slug}`
			const free = main.getByRole('link', { name: 'Pick your 3 free games', exact: true })
			await expect(free).toHaveCount(2)
			for (const link of await free.all()) {
				await expect(link).toHaveAttribute('href', `${prefix || '/'}?${entry}`)
			}
			const pricing = main.getByRole('link', {
				name: pass ? 'See the 3-Day Pass' : 'See Tryit Plus plans',
				exact: true,
			})
			const href = `${prefix}/pricing?${pass ? `plan=individual_once&${entry}#pass` : entry}`
			await expect(pricing).toHaveCount(2)
			for (const link of await pricing.all()) {
				await expect.soft(link).toHaveAttribute('href', href)
			}
			await pricing.first().click()
			if (pass) await expect(page.locator('#pass').getByRole('checkbox')).not.toBeChecked()
			else await expect(page.locator('#plus input[type="radio"]:checked')).toHaveValue('year')
			await expect(page).toHaveURL(`${origin}${href}`)
		})
	}
})
