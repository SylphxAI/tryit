import { expect, test } from 'bun:test'
import { CATALOGUE_URL, crossPromoHref, fallbackApps, filterCatalogue } from './catalogue'
import { catalogueResponse } from './catalogue-server'

const app = (slug: string, url: string, crossPromo?: boolean) => ({
	slug,
	name: slug,
	url,
	crossPromo,
})

const luzzy = app('luzzy', 'https://luzzy.chat')

test('honors publisher order, excludes non-consumer apps and accepts future publisher opt-ins', () => {
	const entries = [
		app('tryit', 'https://tryit.fun', true),
		app('spiron', 'https://spiron.ai', true),
		app('mark', 'https://mark.sylphx.com'),
		app('epiow', 'https://epiow.com', true),
		app('ozyrix', 'https://ozyrix.com', true),
		app('dev-tool', 'https://dev-tool.ai', true),
		app('unmarked', 'https://unmarked.ai'),
		app('new-app', 'https://new-app.ai', true),
		luzzy,
		{ ...luzzy, name: 'duplicate' },
		app('pixzy', 'https://pixzy.ai', false),
	]
	expect(filterCatalogue(entries)).toEqual([
		{ slug: 'new-app', name: 'new-app', href: crossPromoHref('https://new-app.ai') },
		{ slug: 'luzzy', name: 'luzzy', href: crossPromoHref('https://luzzy.chat') },
	])
})

test('rejects malformed, mislabeled, non-production and credential-bearing destinations', () => {
	expect(
		filterCatalogue([
			null,
			'not an app',
			app('luzzy', 'https://luzzy.stage.sylphx.com', true),
			app('luzzy', 'https://luzzy.chat/staging'),
			app('luzzy', 'https://luzzy.chat.evil.test'),
			app('luzzy', 'https://epiow.com'),
			app('luzzy', 'https://name@luzzy.chat'),
			app('luzzy', 'https://luzzy.chat:8443'),
			app('luzzy', 'http://luzzy.chat'),
			app('new-app', 'https://staging.new-app.ai', true),
			app('new-app', 'https://new-app.azy.ooo', true),
			app('new-app', 'javascript:void(0)', true),
		]),
	).toEqual([])
})

test('puts only the three mesh tags on a clean landing URL', () => {
	const [entry] = filterCatalogue([app('luzzy', 'https://luzzy.chat/?utm_source=old&other=1#hash')])
	expect(entry.href).toBe(
		'https://luzzy.chat/?utm_source=tryit&utm_medium=cross_promo&utm_campaign=sylphx_mesh',
	)
})

test('serves the live catalogue, preserving intentional removals', async () => {
	for (const entries of [[luzzy], []]) {
		const response = await catalogueResponse(async (url, init) => {
			expect(url).toBe(CATALOGUE_URL)
			expect(init).toMatchObject({ redirect: 'error', credentials: 'omit' })
			return Response.json(entries)
		})
		expect(response.headers.get('cache-control')).toContain('public')
		expect(await response.json()).toEqual(filterCatalogue(entries))
	}
})

test('falls back to the five curated apps on network, HTTP or payload failure', async () => {
	const failures = [
		async () => {
			throw new Error('offline')
		},
		async () => new Response(null, { status: 503 }),
		async () => new Response('broken JSON'),
		async () => Response.json({ apps: [] }),
	]
	for (const failure of failures) {
		const response = await catalogueResponse(failure)
		expect(response.headers.get('cache-control')).toBe('no-store')
		expect(await response.json()).toEqual(fallbackApps)
	}
	expect(fallbackApps.map(({ href }) => new URL(href).origin).sort()).toEqual([
		'https://karozy.ai',
		'https://luzzy.chat',
		'https://pixzy.ai',
		'https://tachyn.ai',
		'https://viszy.ai',
	])
})
