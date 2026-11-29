// Never cache puzzle RPCs, account pages or credentials. The network remains
// authoritative for the product day and accepted finishes.
// Only this public, self-contained fallback bundle is cached — never visited pages.
const OFFLINE_CACHE = 'puzzled-offline-v3'
const OFFLINE_URL = '/offline.html?format=bundle'
self.addEventListener('install', (event) => {
	event.waitUntil(
		caches.open(OFFLINE_CACHE).then(async (cache) => {
			const request = new Request(OFFLINE_URL, { cache: 'reload', credentials: 'omit' })
			const response = await fetch(request)
			if (!response.ok || !response.headers.get('Content-Type')?.startsWith('application/json')) {
				throw new Error('Offline fallback bundle unavailable')
			}
			// Don't activate against an older bundle during a rolling deploy.
			const pages = await response.clone().json()
			if (typeof pages.transient?.['en-us'] !== 'string') {
				throw new Error('Transient fallback bundle unavailable')
			}
			await cache.put(request, response)
			await self.skipWaiting()
		}),
	)
})
self.addEventListener('activate', (event) => {
	event.waitUntil(
		caches.keys().then(async (keys) => {
			await Promise.all(
				keys
					.filter((key) => key.startsWith('puzzled-offline-') && key !== OFFLINE_CACHE)
					.map((key) => caches.delete(key)),
			)
			await self.clients.claim()
		}),
	)
})
async function navigate(request, url) {
	// A clone preserves navigation metadata, credentials and manual redirects.
	// Rebuilding from a URL or passing fetch overrides can change those semantics.
	const retry = request.clone()
	try {
		return await fetch(request)
	} catch (error) {
		if (request.signal.aborted) throw error
		try {
			return await fetch(retry)
		} catch (error) {
			if (retry.signal.aborted) throw error
		}
	}

	const cache = await caches.open(OFFLINE_CACHE)
	const asset = await cache.match(OFFLINE_URL)
	if (!asset) return Response.error()
	const bundle = await asset.json()
	const pages = self.navigator.onLine === false ? bundle : bundle.transient
	const segment = url.pathname.split('/')[1].toLowerCase()
	const html =
		Object.hasOwn(pages, segment) && typeof pages[segment] === 'string'
			? pages[segment]
			: pages['en-us']
	return new Response(html, {
		headers: { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' },
	})
}

self.addEventListener('fetch', (event) => {
	if (event.request.mode !== 'navigate' || event.request.method !== 'GET') return
	const url = new URL(event.request.url)
	// Only documents use the offline fallback. Leave API hops (including
	// OAuth redirects) on the browser's native navigation path.
	if (
		url.origin !== self.location.origin ||
		url.pathname === '/api' ||
		url.pathname.startsWith('/api/')
	)
		return

	event.respondWith(navigate(event.request, url))
})
self.addEventListener('push', (event) => {
	if (!event.data) return
	let payload
	try {
		payload = event.data.json()
	} catch {
		return
	}
	event.waitUntil(
		self.registration.showNotification(payload.title || 'Tryit', {
			body: payload.body || '',
			icon: '/icons/icon-192.png',
			badge: '/icons/icon-96.png',
			tag: 'daily-puzzle',
			data: { url: payload.url || '/' },
		}),
	)
})
self.addEventListener('notificationclick', (event) => {
	event.notification.close()
	const target = new URL(event.notification.data?.url || '/', self.location.origin)
	if (target.origin !== self.location.origin) return
	event.waitUntil(
		self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then(async (windows) => {
			for (const client of windows) {
				if (new URL(client.url).origin === target.origin) {
					await client.navigate(target.href)
					return client.focus()
				}
			}
			return self.clients.openWindow(target.href)
		}),
	)
})
