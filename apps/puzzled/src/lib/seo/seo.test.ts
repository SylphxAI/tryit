/**
 * Unit tests for the SEO truth layer: the route table, the sitemap and robots
 * documents built from it, and the canonical/hreflang helper.
 *
 * These are pure: no network, no server. The served-HTML contract is asserted
 * separately by `scripts/seo-verify.ts` against a `Nitro` build.
 */

import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { getGameSlugs } from '@/games/registry'
import { gamePath } from '@/lib/game-slug'
import { defaultLocale, locales } from '@/lib/i18n/config'
import { ogImagePath, pageMetadata } from '@/lib/seo/page-metadata'
import {
	CRAWL_BLOCKED_ROUTE_PREFIXES,
	isEnglishOnlyRoute,
	isPrivateRoutePath,
	NOINDEX_ROUTE_PREFIXES,
	PRIVATE_ROUTE_PREFIXES,
	PUBLIC_ROUTES,
	robotsDisallowPaths,
	stripLocalePrefix,
} from '@/lib/seo/routes'
import { buildLocaleSitemap } from '@/lib/seo/sitemap'
import { hreflangLanguages, localizedPath } from '@/lib/seo/urls'
import { GET as robotsResponse } from '@/server/robots-response'
import { localeSitemap, GET as sitemapResponse } from '@/server/sitemap-response'

// Deterministic origin for the documents and metadata under test. Held only
// for this file: the relay and canonical resolvers read these values live, so
// leaving `https://tryit.fun` set would make another file's loopback requests
// fail closed (relay.ts -> site-origin.ts).
const PREVIOUS_ORIGIN = {
	SYLPHX_PUBLIC_URL: process.env.SYLPHX_PUBLIC_URL,
	NODE_ENV: process.env.NODE_ENV,
}
beforeAll(() => {
	process.env.SYLPHX_PUBLIC_URL = 'https://tryit.fun'
})
afterAll(() => {
	for (const [key, value] of Object.entries(PREVIOUS_ORIGIN)) {
		if (value === undefined) delete process.env[key]
		else process.env[key] = value
	}
})

const BASE = 'https://tryit.fun'
const LOCALE_PREFIX = /^\/(en-GB|zh-HK|zh-TW|zh-CN|ja|es|pt-BR)(?=\/|$)/

/** Path of a URL with any locale prefix removed (`/zh-HK/games` -> `/games`). */
function localeAgnosticPath(url: string): string {
	const path = new URL(url).pathname.replace(LOCALE_PREFIX, '')
	return path === '' ? '/' : path
}

describe('route truth table', () => {
	test('lists the public surfaces and nothing else', () => {
		const paths = PUBLIC_ROUTES.map((route) => route.path)
		expect(paths).toEqual([
			'/',
			'/games',
			'/archive',
			'/pricing',
			'/use-cases/daily-word-and-logic-puzzles-online',
			'/use-cases/family-brain-games-no-ads',
			'/use-cases/quick-brain-break-no-sign-up',
			'/vs',
			'/vs/nyt-games',
			'/vs/lumosity',
			'/vs/linkedin-games',
			'/vs/elevate',
			'/vs/puzzmo',
			'/vs/brilliant',
			'/vs/wordle',
			'/support',
			'/privacy',
			'/terms',
			'/delete-account',
		])
		for (const path of paths) {
			expect(isPrivateRoutePath(path)).toBe(false)
		}
	})

	test('private prefixes cover the audit surfaces', () => {
		for (const prefix of [
			'/api',
			'/admin',
			'/settings',
			'/profile',
			'/stats',
			'/sign-in',
			'/login',
			'/signup',
			'/sign-up',
			'/register',
			'/forgot-password',
			'/reset-password',
			'/verify-email',
			'/unsubscribe',
			'/challenge',
		]) {
			expect(PRIVATE_ROUTE_PREFIXES).toContain(prefix as (typeof PRIVATE_ROUTE_PREFIXES)[number])
		}
	})

	test('composes the private list from the blocked and noindex lists', () => {
		// One composition instead of a re-typed copy: the union is de-duplicated
		// because `/admin` is crawl-blocked and noindexed at once, and the order
		// is insertion order — the same array the literal held.
		const expected = [...new Set([...CRAWL_BLOCKED_ROUTE_PREFIXES, ...NOINDEX_ROUTE_PREFIXES])]
		expect([...PRIVATE_ROUTE_PREFIXES]).toEqual(expected)

		// Pinned to the literal this composition replaced: an entry dropped from
		// either source list has to be a deliberate edit here as well.
		expect([...PRIVATE_ROUTE_PREFIXES]).toEqual([
			'/api',
			'/admin',
			'/settings',
			'/profile',
			'/stats',
			'/sign-in',
			'/login',
			'/signup',
			'/sign-up',
			'/register',
			'/forgot-password',
			'/reset-password',
			'/verify-email',
			'/unsubscribe',
			'/challenge',
			'/family',
			'/daily',
			'/r',
		])
	})

	test('keeps the composed private list duplicate-free', () => {
		// `/admin` sits in both source lists; the Set is what keeps a surface
		// registered as both blocked and noindexed from appearing twice.
		expect(new Set(PRIVATE_ROUTE_PREFIXES).size).toBe(PRIVATE_ROUTE_PREFIXES.length)
	})

	test('crawl blocks are limited to surfaces that must not be crawled', () => {
		expect([...CRAWL_BLOCKED_ROUTE_PREFIXES]).toEqual(['/api', '/admin'])
		// User-facing destinations stay crawlable; `noindex` controls the index.
		for (const prefix of ['/settings', '/profile', '/stats', '/login', '/signup']) {
			expect(robotsDisallowPaths()).not.toContain(prefix)
		}
	})

	test('recognises private paths in every locale prefix', () => {
		expect(isPrivateRoutePath('/settings')).toBe(true)
		expect(isPrivateRoutePath('/settings/account')).toBe(true)
		expect(isPrivateRoutePath('/zh-HK/settings/account')).toBe(true)
		expect(isPrivateRoutePath('/en-GB/profile')).toBe(true)
		expect(isPrivateRoutePath('/challenge')).toBe(true)
		expect(isPrivateRoutePath('/r/0b6f5d6e-2c8a-4a53-9f0e-6a4d3f1c9e11')).toBe(true)
		expect(isPrivateRoutePath('/zh-HK/r/0b6f5d6e-2c8a-4a53-9f0e-6a4d3f1c9e11')).toBe(true)
		expect(isPrivateRoutePath('/zh-CN/admin/audit-logs')).toBe(true)
	})

	test('keeps public paths and lookalikes public', () => {
		expect(isPrivateRoutePath('/')).toBe(false)
		expect(isPrivateRoutePath('/games')).toBe(false)
		expect(isPrivateRoutePath('/games/sudoku')).toBe(false)
		expect(isPrivateRoutePath('/zh-TW/games/sudoku')).toBe(false)
		expect(isPrivateRoutePath('/privacy')).toBe(false)
		expect(isPrivateRoutePath('/login-guide')).toBe(false)
		expect(isPrivateRoutePath('/stats-and-more')).toBe(false)
	})

	test('makes the shared archive calendar indexable in every locale', () => {
		const urls = new Set(
			locales.flatMap((locale) => buildLocaleSitemap(BASE, locale)).map((entry) => entry.url),
		)
		for (const locale of locales) {
			const path = locale === defaultLocale ? '/archive' : `/${locale}/archive`
			expect(isPrivateRoutePath(path)).toBe(false)
			expect(robotsDisallowPaths()).not.toContain(path)
			expect(urls.has(`${BASE}${path}`)).toBe(true)
		}
	})

	test('strips locale prefixes for path matching', () => {
		expect(stripLocalePrefix('/zh-HK')).toBe('/')
		expect(stripLocalePrefix('/zh-HK/games')).toBe('/games')
		expect(stripLocalePrefix('/games')).toBe('/games')
		expect(stripLocalePrefix('/en-US/games')).toBe('/en-US/games')
	})
})

describe('sitemap', () => {
	const entries = locales.flatMap((locale) => buildLocaleSitemap(BASE, locale))
	const gameCount = getGameSlugs().length
	const localizedPublicCount = PUBLIC_ROUTES.filter((route) => !route.englishOnly).length
	const englishOnlyCount = PUBLIC_ROUTES.filter((route) => route.englishOnly).length
	const expectedRoutes = PUBLIC_ROUTES.length + gameCount
	const expectedUrls = (localizedPublicCount + gameCount) * locales.length + englishOnlyCount

	test('lists every locale for localised routes and only canonical EN for English-only routes', () => {
		expect(entries.length).toBe(expectedUrls)
		const urls = entries.map((entry) => entry.url)
		expect(new Set(urls).size).toBe(urls.length)
		const paths = new Set(entries.map((entry) => localeAgnosticPath(entry.url)))
		expect(paths.size).toBe(expectedRoutes)

		// English-only editorial routes (/vs, /vs/*, /use-cases/*) must never emit
		// untranslated non-default locale URLs in the sitemap.
		for (const route of PUBLIC_ROUTES.filter((candidate) => candidate.englishOnly)) {
			expect(urls).toContain(`${BASE}${route.path}`)
			for (const locale of locales) {
				if (locale === defaultLocale) continue
				expect(urls).not.toContain(`${BASE}/${locale}${route.path}`)
			}
		}
	})

	test('never lists a private surface', () => {
		for (const entry of entries) {
			expect(isPrivateRoutePath(new URL(entry.url).pathname)).toBe(false)
		}
	})

	test('uses the served locale casing and no prefix for the default locale', () => {
		const urls = new Set(entries.map((entry) => entry.url))
		for (const locale of locales) {
			const expected = locale === defaultLocale ? `${BASE}/games` : `${BASE}/${locale}/games`
			expect(urls.has(expected)).toBe(true)
		}
		expect(urls.has(`${BASE}/en-US/games`)).toBe(false)
	})

	test('emits locale roots without a trailing slash', () => {
		for (const entry of entries) {
			const path = new URL(entry.url).pathname
			if (path !== '/') expect(path.endsWith('/')).toBe(false)
		}
		expect(entries.some((entry) => entry.url === `${BASE}/zh-HK`)).toBe(true)
	})

	test('carries the full reciprocal cluster on localised entries and omits alternates on English-only entries', () => {
		const languages = Object.keys(hreflangLanguages(BASE, '/games'))
		for (const entry of entries) {
			const path = localeAgnosticPath(entry.url)
			if (isEnglishOnlyRoute(path)) {
				expect(entry.alternates).toBeUndefined()
				continue
			}
			const cluster = entry.alternates?.languages ?? {}
			expect(entry.alternates?.languages).toBeDefined()
			expect(Object.keys(cluster)).toEqual(languages)
			expect(cluster['x-default']).toBe(cluster['en-US'])
			for (const target of Object.values(cluster)) {
				if (typeof target !== 'string') throw new Error(`${entry.url} has a non-string alternate`)
				expect(localeAgnosticPath(target)).toBe(path)
				expect(entries.find((other) => other.url === target)?.alternates?.languages).toEqual(
					cluster,
				)
			}
		}
	})

	test('indexes one root-level sitemap per locale, not individual pages', async () => {
		const response = sitemapResponse()
		expect(response.status).toBe(200)
		expect(response.headers.get('Content-Type')).toBe('application/xml; charset=utf-8')
		expect(response.headers.get('Cache-Control')).toBe('public, max-age=3600')
		const xml = await response.text()
		expect(xml).toContain('<sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">')
		expect(xml).not.toContain('<lastmod>')
		expect([...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1])).toEqual(
			locales.map((locale) => `https://tryit.fun/sitemap.${locale}.xml`),
		)
	})

	test('serves one locale per urlset with canonicals and no fabricated lastmod', async () => {
		const pagePaths = [
			...PUBLIC_ROUTES.map(({ path }) => path),
			...getGameSlugs().map((slug) => gamePath(slug)),
		]
		for (const locale of locales) {
			const response = localeSitemap(locale)()
			expect(response.status).toBe(200)
			expect(response.headers.get('Content-Type')).toBe('application/xml; charset=utf-8')
			expect(response.headers.get('Cache-Control')).toBe('public, max-age=3600')
			const xml = await response.text()
			expect(xml).toContain('<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"')
			expect(xml).not.toContain('<lastmod>')
			const expected = pagePaths
				.filter((path) => locale === 'en-US' || !isEnglishOnlyRoute(path))
				.map((path) => BASE + (locale === 'en-US' ? '' : `/${locale}`) + (path === '/' ? '' : path))
			expect([...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1])).toEqual(expected)
			expect(xml).toContain('hreflang="x-default" href="https://tryit.fun/archive"')
			expect(xml).toContain('hreflang="zh-HK" href="https://tryit.fun/zh-HK/archive"')
			for (const [, entry] of xml.matchAll(/<url>([\s\S]*?)<\/url>/g)) {
				const tags = [...entry.matchAll(/<([\w:]+)[ >]/g)].map(([, tag]) => tag)
				expect(tags.slice(0, 3)).toEqual(['loc', 'changefreq', 'priority'])
				expect(tags.slice(3).every((tag) => tag === 'xhtml:link')).toBe(true)
			}
		}
	})
})

describe('robots', () => {
	let lines: string[]
	let disallow: string[]
	beforeAll(async () => {
		const response = robotsResponse({ request: new Request(`${BASE}/robots.txt`) })
		expect(response.status).toBe(200)
		expect(response.headers.get('content-type')).toBe('text/plain; charset=utf-8')
		lines = (await response.text()).split('\n')
		disallow = lines.filter((line) => line.startsWith('Disallow: ')).map((line) => line.slice(10))
	})

	test('points at the sitemap and allows crawling by default', () => {
		expect(lines).toContain(`Sitemap: ${BASE}/sitemap.xml`)
		expect(lines).toContain('User-Agent: *')
		expect(lines).toContain('Allow: /')
	})

	test('disallows the crawl-blocked prefixes under every locale', () => {
		expect(new Set(disallow)).toEqual(new Set(robotsDisallowPaths()))
		for (const prefix of CRAWL_BLOCKED_ROUTE_PREFIXES) {
			if (prefix === '/api') continue
			expect(disallow).toContain(prefix)
			for (const locale of locales) {
				if (locale === defaultLocale) continue
				expect(disallow).toContain(`/${locale}${prefix}`)
			}
		}
	})

	test('does not block a public route', () => {
		for (const route of PUBLIC_ROUTES) {
			if (route.path === '/') continue
			expect(disallow).not.toContain(route.path)
		}
	})

	test('does not block a crawled-and-noindexed surface', () => {
		for (const entry of NOINDEX_ROUTE_PREFIXES) {
			// `/admin` is blocked *and* noindexed on purpose.
			if ((CRAWL_BLOCKED_ROUTE_PREFIXES as readonly string[]).includes(entry)) continue
			expect(disallow).not.toContain(entry)
			for (const locale of locales) {
				if (locale === defaultLocale) continue
				expect(disallow).not.toContain(`/${locale}${entry}`)
			}
		}
	})
})

describe('metadata helper', () => {
	test('localizedPath keeps the default locale un-prefixed', () => {
		expect(localizedPath('en-US', '/')).toBe('/')
		expect(localizedPath('en-US', '/games')).toBe('/games')
		expect(localizedPath('zh-HK', '/games')).toBe('/zh-HK/games')
		expect(localizedPath('zh-HK', '/')).toBe('/zh-HK')
	})

	test('builds one cluster with x-default on the default locale', () => {
		const cluster = hreflangLanguages(BASE, '/games/sudoku')
		expect(cluster).toEqual({
			'x-default': `${BASE}/games/sudoku`,
			'en-US': `${BASE}/games/sudoku`,
			'en-GB': `${BASE}/en-GB/games/sudoku`,
			'zh-HK': `${BASE}/zh-HK/games/sudoku`,
			'zh-TW': `${BASE}/zh-TW/games/sudoku`,
			'zh-CN': `${BASE}/zh-CN/games/sudoku`,
			ja: `${BASE}/ja/games/sudoku`,
			es: `${BASE}/es/games/sudoku`,
			'pt-BR': `${BASE}/pt-BR/games/sudoku`,
		})
	})

	test('uses the bare origin for the site root, which is what is served', () => {
		expect(hreflangLanguages(BASE, '/')).toEqual({
			'x-default': BASE,
			'en-US': BASE,
			'en-GB': `${BASE}/en-GB`,
			'zh-HK': `${BASE}/zh-HK`,
			'zh-TW': `${BASE}/zh-TW`,
			'zh-CN': `${BASE}/zh-CN`,
			ja: `${BASE}/ja`,
			es: `${BASE}/es`,
			'pt-BR': `${BASE}/pt-BR`,
		})
	})

	test('emits a self-referencing canonical with a complete social card', () => {
		const metadata = pageMetadata({
			locale: 'zh-HK',
			path: '/games/sudoku',
			title: 'Sudoku',
			description: 'Fill the 9×9 grid with numbers 1-9',
			baseUrl: BASE,
		})

		expect(metadata.alternates?.canonical).toBe(`${BASE}/zh-HK/games/sudoku`)
		expect(metadata.alternates?.languages?.['x-default']).toBe(`${BASE}/games/sudoku`)
		expect(metadata.openGraph?.url).toBe(`${BASE}/zh-HK/games/sudoku`)
		expect(metadata.openGraph?.locale).toBe('zh_HK')
		expect(metadata.openGraph?.images).toEqual([
			{ url: `${BASE}/og?title=Sudoku`, width: 1200, height: 630, alt: 'Sudoku' },
		])
		const twitter = Array.isArray(metadata.twitter) ? metadata.twitter[0] : metadata.twitter
		expect(twitter?.card).toBe('summary_large_image')
		expect(metadata.robots).toBeUndefined()
	})

	test.each([
		['en-US', 'Daily puzzles', 'Daily puzzles | Tryit', BASE],
		['en-GB', 'Daily puzzles', 'Daily puzzles (UK) | Tryit', `${BASE}/en-GB`],
		['zh-HK', '每日謎題', '每日謎題 | Tryit', `${BASE}/zh-HK`],
		['zh-TW', '每日謎題', '每日謎題（台灣） | Tryit', `${BASE}/zh-TW`],
	])(
		'distinguishes the document title for %s without changing the social title or canonical',
		(locale, title, expected, canonical) => {
			const metadata = pageMetadata({ locale, title, description: 'Description', baseUrl: BASE })
			expect(metadata.documentTitle).toBe(expected)
			expect(metadata.openGraph.title).toBe(title)
			expect(metadata.twitter.title).toBe(title)
			expect(metadata.alternates.canonical).toBe(canonical)
		},
	)

	test('marks private surfaces noindex', () => {
		const metadata = pageMetadata({
			locale: 'en-US',
			path: '/unsubscribe',
			title: 'Unsubscribe',
			description: 'Transactional surface',
			noindex: true,
			withAlternates: false,
			baseUrl: BASE,
		})

		expect(metadata.robots).toEqual({ index: false, follow: false })
		expect(metadata.alternates?.canonical).toBe(`${BASE}/unsubscribe`)
		expect(metadata.alternates?.languages).toBeUndefined()
	})

	test('canonicalises English-only routes to en-US and drops hreflang alternates across locales', () => {
		for (const locale of locales) {
			const metadata = pageMetadata({
				locale,
				path: '/vs/wordle',
				title: 'Tryit vs Wordle',
				description: 'Honest comparison',
				englishOnly: true,
				baseUrl: BASE,
			})
			expect(metadata.documentTitle).toBe(
				locale === 'en-GB' ? 'Tryit vs Wordle (UK) | Tryit' : 'Tryit vs Wordle | Tryit',
			)
			expect(metadata.alternates?.canonical).toBe(`${BASE}/vs/wordle`)
			expect(metadata.alternates?.languages).toBeUndefined()
			expect(metadata.openGraph?.url).toBe(`${BASE}/vs/wordle`)
			expect(metadata.openGraph?.locale).toBe('en_US')
			expect(metadata.openGraph?.alternateLocale).toBeUndefined()
		}
	})

	test('honours an absolute image override', () => {
		const metadata = pageMetadata({
			locale: 'en-US',
			title: 'Tryit',
			description: 'Daily puzzles',
			imagePath: 'https://cdn.example.com/card.png',
			baseUrl: BASE,
		})
		expect(metadata.openGraph?.images).toEqual([
			{ url: 'https://cdn.example.com/card.png', width: 1200, height: 630, alt: 'Tryit' },
		])
		expect(ogImagePath({ title: 'Sudoku' })).toBe('/og?title=Sudoku')
	})
})
