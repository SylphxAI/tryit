import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

function worker(fetchNavigation?: (request: Request) => Promise<Response>) {
	const handlers = new Map<string, (event: unknown) => void>()
	const notifications: unknown[][] = []
	const opened: string[] = []
	const self = {
		addEventListener: (name: string, callback: (event: unknown) => void) =>
			handlers.set(name, callback),
		location: { origin: 'https://tryit.fun' },
		registration: {
			showNotification: async (...args: unknown[]) => {
				notifications.push(args)
			},
		},
		clients: {
			matchAll: async () => [],
			openWindow: async (url: string) => {
				opened.push(url)
			},
		},
	}
	runInNewContext(readFileSync(new URL('../../../../public/sw.js', import.meta.url), 'utf8'), {
		self,
		URL,
		fetch: fetchNavigation,
	})
	return { handlers, notifications, opened }
}

describe('Tryit service worker', () => {
	test('leaves API, non-navigation, cross-origin and write requests to the browser', () => {
		const { handlers } = worker()
		for (const overrides of [
			{ url: 'https://tryit.fun/api' },
			{ url: 'https://tryit.fun/api/identity/oauth/callback?flow=fixture' },
			{ url: 'https://other.test/' },
			{ mode: 'cors' },
			{ method: 'POST' },
		]) {
			let intercepted = false
			handlers.get('fetch')?.({
				request: { mode: 'navigate', method: 'GET', url: 'https://tryit.fun/', ...overrides },
				respondWith: () => {
					intercepted = true
				},
			})
			expect(intercepted).toBe(false)
		}
	})

	test('aborted navigation never retries or serves fallback', async () => {
		const controller = new AbortController()
		const error = new DOMException('Navigation cancelled', 'AbortError')
		let attempts = 0
		const { handlers } = worker(async () => {
			attempts++
			controller.abort(error)
			throw error
		})
		let response: Promise<Response> | undefined
		const request = new Request('https://tryit.fun/', { signal: controller.signal })
		Object.defineProperty(request, 'mode', { value: 'navigate' })
		handlers.get('fetch')?.({
			request,
			respondWith: (result: Promise<Response>) => {
				response = result
			},
		})
		await expect(response).rejects.toBe(error)
		expect(attempts).toBe(1)
	})

	test('renders the localized push payload without caching any data', async () => {
		const { handlers, notifications } = worker()
		let pending: Promise<unknown> = Promise.resolve()
		handlers.get('push')?.({
			data: { json: () => ({ title: '每日謎題', body: '每日提醒', url: '/zh-HK' }) },
			waitUntil: (promise: Promise<unknown>) => {
				pending = promise
			},
		})
		await pending
		expect(notifications[0]?.[0]).toBe('每日謎題')
		expect(notifications[0]?.[1]).toMatchObject({
			body: '每日提醒',
			tag: 'daily-puzzle',
			data: { url: '/zh-HK' },
		})
	})
	test('notification clicks stay on the app origin', async () => {
		const { handlers, opened } = worker()
		let pending: Promise<unknown> = Promise.resolve()
		const click = (url: string) =>
			handlers.get('notificationclick')?.({
				notification: { close: () => undefined, data: { url } },
				waitUntil: (promise: Promise<unknown>) => {
					pending = promise
				},
			})
		click('https://evil.test/')
		await pending
		expect(opened).toHaveLength(0)
		click('/zh-TW')
		await pending
		expect(opened).toEqual(['https://tryit.fun/zh-TW'])
	})
})
