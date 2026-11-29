import { createServer } from 'node:http'
import { expect, test } from '@playwright/test'

// A previously installed navigation-owning worker, independent of app boot.
const legacyWorker = `
self.addEventListener('install', (event) => {
  event.waitUntil(caches.open('puzzled-offline-v2').then(() => self.skipWaiting()))
})
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()))
self.addEventListener('fetch', (event) => {
  if (event.request.mode === 'navigate') event.respondWith(new Response('Old worker controlled this page'))
})
`

test('an installed worker upgrades in place and returns navigation to the browser', async ({
	baseURL,
	context,
	page,
	request,
}) => {
	const asset = await request.get(new URL('/sw.js', baseURL).href)
	expect(asset.status()).toBe(200)
	expect(asset.headers()['cache-control']).toBe('no-cache, no-store, must-revalidate')
	const pushOnlyWorker = await asset.body()
	let upgraded = false
	const server = createServer((request, response) => {
		response.setHeader('Cache-Control', 'no-store')
		if (request.url === '/sw.js') {
			response.setHeader('Content-Type', 'application/javascript')
			response.end(upgraded ? pushOnlyWorker : legacyWorker)
		} else if (request.url === '/games?probe=1') {
			if (request.headers.cookie !== 'session=fixture') {
				response.writeHead(401).end('Missing session')
				return
			}
			response.writeHead(302, { Location: '/zh-HK/games?probe=1' }).end()
		} else {
			response.setHeader('Content-Type', 'text/html; charset=utf-8')
			response.end('<h1>Page loaded</h1>')
		}
	})
	await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
	try {
		const address = server.address()
		if (!address || typeof address === 'string') throw new Error('Loopback server unavailable')
		const origin = `http://127.0.0.1:${address.port}`
		await context.addCookies([{ name: 'session', value: 'fixture', url: origin }])
		await page.goto(origin)
		await page.evaluate(async () => {
			await navigator.serviceWorker.register('/sw.js', { scope: '/', updateViaCache: 'none' })
			await navigator.serviceWorker.ready
			await caches.open('unrelated-cache')
		})
		await expect.poll(() => page.evaluate(() => !!navigator.serviceWorker.controller)).toBe(true)
		const path = '/games?probe=1'
		const oldResponse = await page.goto(origin + path)
		expect(oldResponse?.fromServiceWorker()).toBe(true)
		expect(await oldResponse?.text()).toBe('Old worker controlled this page')
		expect(await page.evaluate(() => caches.keys())).toContain('puzzled-offline-v2')

		upgraded = true
		await page.evaluate(async () => {
			const registration = await navigator.serviceWorker.ready
			const claimed = new Promise<void>((resolve) => {
				navigator.serviceWorker.addEventListener('controllerchange', () => resolve(), {
					once: true,
				})
			})
			await registration.update()
			await claimed
		})
		// Chromium can change controllers before activate's waitUntil settles.
		await expect.poll(() => page.evaluate(() => caches.keys())).toEqual(['unrelated-cache'])
		const response = await page.goto(origin + path)
		expect(response?.fromServiceWorker()).toBe(false)
		expect(response?.status()).toBe(200)
		await expect(page).toHaveURL(`${origin}/zh-HK/games?probe=1`)
		await expect(page.getByRole('heading', { name: 'Page loaded' })).toBeVisible()
	} finally {
		server.closeAllConnections()
		await new Promise<void>((resolve, reject) =>
			server.close((error) => (error ? reject(error) : resolve())),
		)
	}
})
