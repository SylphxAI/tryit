import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { resolve } from 'node:path'
import { expect, type Page, test } from '@playwright/test'
import { offlineResponse } from '../src/server/offline-response'

const offlineCopy = {
	'en-US': ["You're offline", 'Try again'],
	'en-GB': ["You're offline", 'Try again'],
	es: ['Sin conexión', 'Volver a intentar'],
	ja: ['オフラインです', 'もう一度試す'],
	'pt-BR': ['Você está sem conexão', 'Tentar novamente'],
	'zh-CN': ['你已离线', '重试'],
	'zh-HK': ['你而家離線', '再試一次'],
	'zh-TW': ['你目前離線', '再試一次'],
} as const

async function controlPage(page: Page) {
	await page.evaluate(async () => {
		await navigator.serviceWorker.register('/sw.js', { scope: '/', updateViaCache: 'none' })
		await navigator.serviceWorker.ready
		if (!navigator.serviceWorker.controller) {
			await new Promise<void>((resolve) =>
				navigator.serviceWorker.addEventListener('controllerchange', () => resolve(), {
					once: true,
				}),
			)
		}
	})
}

test('offline navigation uses the URL language and retry recovers the original URL', async ({
	page,
	context,
}) => {
	let disconnected = false
	// Chromium's page-level offline mode alone does not block a service
	// worker's network fetch. Cut that connection too, without stubbing its response.
	await context.route('**/*', (route) =>
		disconnected && route.request().serviceWorker()
			? route.abort('internetdisconnected')
			: route.continue(),
	)
	await page.goto('/')
	await controlPage(page)
	disconnected = true
	await context.setOffline(true)
	for (const [locale, [heading, retry]] of Object.entries(offlineCopy)) {
		const prefix = locale === 'en-US' ? '' : `/${locale}`
		const response = await page.goto(`${prefix}/games/sudoku?offline-check=1`)
		expect(response?.fromServiceWorker()).toBe(true)
		await expect(page.locator('html')).toHaveAttribute('lang', locale)
		await expect(page.getByRole('heading', { name: heading })).toBeVisible()
		await expect(page.getByRole('img', { name: 'Tryit' })).toBeVisible()
		await expect(page.getByRole('link', { name: retry })).toBeVisible()
	}
	const path = '/zh-TW/games/sudoku?offline-check=1'
	const heading = page.getByRole('heading', { name: '你目前離線' })
	const retry = page.getByRole('link', { name: '再試一次' })
	await retry.click()
	await expect(heading).toBeVisible()
	await expect(page).toHaveURL(new RegExp(`${path.replace('?', '\\?')}$`))
	const cached = await page.evaluate(async () =>
		(await (await caches.open('puzzled-offline-v3')).keys()).map((request) => {
			const url = new URL(request.url)
			return url.pathname + url.search
		}),
	)
	expect(cached).toEqual(['/offline.html?format=bundle'])
	disconnected = false
	await context.setOffline(false)
	await retry.click()
	await expect(heading).toHaveCount(0)
	await expect(page).toHaveURL(new RegExp(`${path.replace('?', '\\?')}$`))
})

// Serve the real worker and fallback bundle on an isolated loopback origin.
// No account, product API or external resource is involved in fault injection.
const loopback = test.extend<{ origin: string }>({
	// biome-ignore lint/correctness/noEmptyPattern: Playwright requires fixture destructuring.
	origin: async ({}, use) => {
		const worker = readFileSync(resolve(__dirname, '../public/sw.js'))
		const bundle = await offlineResponse(
			new Request('http://localhost/offline.html?format=bundle'),
		).text()
		const server = createServer((request, response) => {
			response.setHeader('Cache-Control', 'no-store')
			response.setHeader('Content-Type', 'text/html; charset=utf-8')
			if (request.url === '/sw.js') {
				response.setHeader('Content-Type', 'application/javascript')
				response.end(worker)
			} else if (request.url === '/offline.html?format=bundle') {
				response.setHeader('Content-Type', 'application/json')
				response.end(bundle)
			} else if (request.url === '/zh-HK/recover?probe=1') {
				if (request.headers.cookie !== 'session=fixture') {
					response.writeHead(401).end('<h1>Missing session</h1>')
					return
				}
				response.writeHead(302, { Location: '/zh-HK/recovered?probe=1' }).end()
			} else {
				response.end('<h1>Page loaded</h1>')
			}
		})
		await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
		try {
			const address = server.address()
			if (!address || typeof address === 'string') throw new Error('Loopback server unavailable')
			await use(`http://127.0.0.1:${address.port}`)
		} finally {
			server.closeAllConnections()
			await new Promise<void>((resolve, reject) =>
				server.close((error) => (error ? reject(error) : resolve())),
			)
		}
	},
})

loopback(
	'one rejected navigation fetch recovers with session and redirect intact',
	async ({ page, context, origin }) => {
		const url = `${origin}/zh-HK/recover?probe=1`
		let attempts = 0
		await context.addCookies([{ url: origin, name: 'session', value: 'fixture' }])
		await context.route(url, (route) => {
			if (route.request().serviceWorker() && ++attempts === 1) return route.abort('connectionreset')
			return route.continue()
		})
		await page.goto(origin)
		await controlPage(page)
		const response = await page.goto(url)
		expect(attempts).toBe(2)
		expect(response?.status()).toBe(200)
		await expect(page).toHaveURL(`${origin}/zh-HK/recovered?probe=1`)
		await expect(page.getByRole('heading', { name: 'Page loaded' })).toBeVisible()
	},
)

loopback(
	'persistent failures while online show localized retry, not offline',
	async ({ page, context, origin }) => {
		const url = `${origin}/zh-HK/puzzle?probe=1`
		let attempts = 0
		await context.route(url, (route) => {
			if (route.request().serviceWorker() && ++attempts <= 2) return route.abort('connectionreset')
			return route.continue()
		})
		await page.goto(origin)
		await controlPage(page)
		const response = await page.goto(url)
		expect(response?.fromServiceWorker()).toBe(true)
		expect(attempts).toBe(2)
		expect(await page.evaluate(() => navigator.onLine)).toBe(true)
		await expect(page.locator('html')).toHaveAttribute('lang', 'zh-HK')
		await expect(page.getByRole('heading', { name: '未能載入呢個頁面' })).toBeVisible()
		await page.getByRole('link', { name: '再試一次' }).click()
		await expect(page.getByRole('heading', { name: 'Page loaded' })).toBeVisible()
		await expect(page).toHaveURL(url)
		expect(attempts).toBe(3)
	},
)
