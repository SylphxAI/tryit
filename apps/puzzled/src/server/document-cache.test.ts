import { expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { getGameSlugs } from '@/games/registry'
import { gamePath } from '@/lib/game-slug'
import { locales } from '@/lib/i18n/config'
import { DOCUMENT_VARY, isSharedDocumentRequest, PRIVATE_CACHE } from '@/lib/public-document'
import { localizedPath } from '@/lib/seo/urls'
import { BUILD_ASSET_PATH } from './browser-assets'
import { documentResponse } from './document-cache'

const origin = 'https://tryit.fun'
const nonce = 'anExampleNonce=='
const inline = 'window.ready = true;'
const digest = `sha256-${createHash('sha256').update('export {};').digest('base64')}`
const assetPath = '/_build/assets/entry-TestFile.js'
const assetDigest = (path: string) => (path === assetPath ? digest : undefined)
const doc = `<!doctype html><html><head><script nonce="${nonce}">${inline}</script></head><body><main>TryIt</main><script type="module" nonce="${nonce}" src="${assetPath}"></script></body></html>`
const request = (path = '/games', init?: RequestInit) => new Request(origin + path, init)
const response = (body = doc, init: ResponseInit = {}) =>
	new Response(body, {
		...init,
		headers: {
			'content-type': 'text/html',
			'content-security-policy': `default-src 'self'; script-src 'self' 'nonce-${nonce}' 'strict-dynamic'; object-src 'none'`,
			...init.headers,
		},
	})
const date = new Date('2026-12-03T15:59:54Z')

test('canonical homes, catalogue and all 19 passive landings are eligible in all eight locales', () => {
	for (const locale of locales) {
		for (const path of ['/', '/games', ...getGameSlugs().map(gamePath)]) {
			expect(isSharedDocumentRequest(request(localizedPath(locale, path)))).toBe(true)
		}
	}
})

const listener = 'http://web:3000'
const publicEdge = {
	'sylphx-edge': 'public',
	'x-forwarded-host': 'tryit.fun',
	'x-forwarded-proto': 'https',
}

test.each(['/', '/games'])('shares anonymous %s at the internal Hosting listener', async (path) => {
	const res = await documentResponse(
		new Request(listener + path, { headers: publicEdge }),
		response(),
		assetDigest,
		date,
		() => date.valueOf(),
	)
	expect(res.headers.get('cache-control')).toStartWith('public, max-age=0, s-maxage=6')
	expect(res.headers.get('content-security-policy')).toContain(digest)
	expect(res.headers.get('content-security-policy')).not.toContain('nonce-')
	expect(res.headers.has('set-cookie')).toBe(false)
	const body = await res.text()
	expect(body).toContain(`integrity="${digest}"`)
	expect(body).not.toContain('nonce=')
})

test.each(['/', '/games'])(
	'keeps credentialed or off-contract %s requests private',
	async (path) => {
		const cases = [
			new Request(listener + path),
			new Request(`${listener}${path}?verify=1`, { headers: publicEdge }),
			new Request(listener + path, { headers: { 'x-forwarded-host': 'tryit.fun' } }),
			new Request(listener + path, { headers: { ...publicEdge, 'sylphx-edge': 'private' } }),
			new Request(origin + path, { headers: { ...publicEdge, 'x-forwarded-proto': 'http' } }),
			new Request(listener + path, {
				headers: { ...publicEdge, 'x-forwarded-host': 'staging.tryit.fun' },
			}),
			new Request(listener + path, {
				headers: { ...publicEdge, 'x-forwarded-host': 'tryit.fun, tryit.fun' },
			}),
			...DOCUMENT_VARY.split(', ').map(
				(header) =>
					new Request(listener + path, { headers: { ...publicEdge, [header]: 'synthetic' } }),
			),
		]
		for (const req of cases) {
			const res = await documentResponse(req, response(), assetDigest)
			expect(res.headers.get('cache-control')).toBe(PRIVATE_CACHE)
			expect(res.headers.get('content-security-policy')).toContain(nonce)
			await res.body?.cancel()
		}
	},
)

test('credentialed and dynamic requests never receive shared headers', async () => {
	const cases = [
		request('/?utm_source=fixture'),
		request('/archive'),
		request('/zh-TW/archive'),
		request('/vs/nyt-games'),
		request('/account'),
		request('/profile'),
		request('/pricing'),
		request('/games?start=1'),
		request('/games', { method: 'HEAD' }),
		request('/games', { method: 'POST' }),
		new Request('https://preview.tryit.fun/games'),
		...DOCUMENT_VARY.split(', ').map((header) =>
			request('/', { headers: { [header]: 'synthetic' } }),
		),
	]
	for (const req of cases) {
		const res = await documentResponse(req, response(), assetDigest)
		expect(res.headers.get('cache-control')).toBe(PRIVATE_CACHE)
		expect(res.headers.get('content-security-policy')).toContain(nonce)
		await res.body?.cancel()
	}
})

test('shares the complete document with exact CSP and retention hashes before day reset', async () => {
	const result = await documentResponse(
		request(),
		response(),
		assetDigest,
		date,
		() => date.valueOf() + 2000,
	)
	expect(result.headers.get('cache-control')).toContain('s-maxage=4')
	expect(result.headers.has('set-cookie')).toBe(false)
	expect(result.headers.get('vary')).toBe(DOCUMENT_VARY)
	const csp = result.headers.get('content-security-policy')
	expect(csp).toContain(`'sha256-${createHash('sha256').update(inline).digest('base64')}'`)
	expect(csp).toContain(digest)
	expect(csp).toContain("object-src 'none'")
	expect(csp).not.toContain('nonce-')
	const body = await result.text()
	expect(body).not.toContain('nonce=')
	expect(body).toContain(`integrity="${digest}"`)
	expect(body).toContain(inline)
})

test('retention gaps, partial renders, explicit private verdicts, cookies and rollover fail closed', async () => {
	for (const [res, lookup, now] of [
		[response(), undefined, date.valueOf()],
		[response(), () => undefined, date.valueOf()],
		[response(doc.replace('</html>', '')), assetDigest, date.valueOf()],
		[response(doc, { status: 500 }), assetDigest, date.valueOf()],
		[
			response(doc, { headers: { 'set-cookie': 'example=1; HttpOnly' } }),
			assetDigest,
			date.valueOf(),
		],
		[response(doc, { headers: { 'cache-control': PRIVATE_CACHE } }), assetDigest, date.valueOf()],
		[response(), assetDigest, date.valueOf() + 6000],
	] as const) {
		const result = await documentResponse(request(), res, lookup, date, () => now)
		expect(result.headers.get('cache-control')).toBe(PRIVATE_CACHE)
		expect(result.headers.get('set-cookie')).toBe(res.headers.get('set-cookie'))
		await result.body?.cancel()
	}
})

test('cold and repeated GET / responses match /games with s-maxage=300, SRI hashes, zero nonce, and zero Server-Timing', async () => {
	const midday = new Date('2026-12-04T08:00:00Z')
	const expectedPolicy =
		'public, max-age=0, s-maxage=300, must-revalidate, stale-if-error=0, no-transform'
	const games = await documentResponse(
		new Request(`${listener}/games`, { headers: publicEdge }),
		response(),
		assetDigest,
		midday,
		() => midday.valueOf(),
	)
	expect(games.headers.get('cache-control')).toBe(expectedPolicy)
	await games.body?.cancel()

	for (let attempt = 0; attempt < 5; attempt++) {
		const nowMs = midday.valueOf() + attempt * 35_000
		const res = await documentResponse(
			new Request(`${listener}/`, { headers: publicEdge }),
			response(),
			assetDigest,
			new Date(nowMs),
			() => nowMs,
		)
		expect(res.headers.get('cache-control')).toBe(expectedPolicy)
		expect(res.headers.has('expires')).toBe(false)
		expect(res.headers.has('set-cookie')).toBe(false)
		expect(res.headers.has('server-timing')).toBe(false)
		const csp = res.headers.get('content-security-policy')
		expect(csp).toContain(`script-src 'strict-dynamic'`)
		expect(csp).toContain(digest)
		expect(csp).not.toContain('nonce-')
		expect(csp).not.toContain("script-src 'unsafe-inline'")
		const body = await res.text()
		expect(body).toContain(`integrity="${digest}" crossorigin="anonymous"`)
		expect(body).not.toContain('nonce=')
	}
})

test('home edge freshness never outlives a scheduled notice and strips internal Expires on both cache verdicts', async () => {
	const hsts = 'max-age=63072000; includeSubDomains; preload'
	const started = new Date('2026-12-03T08:00:00Z')
	for (const [expires, policy] of [
		['Thu, 03 Dec 2026 08:00:03 GMT', 'public, max-age=0, s-maxage=2'],
		['Thu, 03 Dec 2026 08:00:01 GMT', PRIVATE_CACHE],
		['invalid', PRIVATE_CACHE],
	] as const) {
		const result = await documentResponse(
			request('/'),
			response(doc, { headers: { expires, 'strict-transport-security': hsts } }),
			assetDigest,
			started,
			() => started.valueOf() + 1000,
		)
		expect(result.headers.get('cache-control')).toStartWith(policy)
		expect(result.headers.has('expires')).toBe(false)
		expect(result.headers.get('strict-transport-security')).toBe(hsts)
		await result.body?.cancel()
	}
})

test('BUILD_ASSET_PATH rejects dot-dot segments and accepts sanitized hashed assets', () => {
	expect(BUILD_ASSET_PATH.test('/_build/assets/_...unported_-DE2mFy5j.js')).toBe(false)
	expect(BUILD_ASSET_PATH.test('/_build/assets/foo..bar-DE2mFy5j.js')).toBe(false)
	expect(BUILD_ASSET_PATH.test('/_build/assets/__unported_-DE2mFy5j.js')).toBe(true)
	expect(BUILD_ASSET_PATH.test('/_build/assets/pricing.module-CTMhHbAp.js')).toBe(true)
})
