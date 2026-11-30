#!/usr/bin/env bun

/**
 * SEO contract harness: asserts the indexed surface of a *served* build.
 *
 * Run from `apps/puzzled` against `bun run start` (never against dev):
 *
 *   bun run build
 *   SYLPHX_PUBLIC_URL=https://tryit.fun PORT=3014 bun run start &
 *   bun run verify:seo --base http://localhost:3014
 *
 * What it asserts, from real HTTP responses only:
 *   1. Non-production hosts deny all crawling and emit a noindex header.
 *      On production, `/robots.txt` disallows exactly the crawl-blocked prefixes of
 *      `lib/seo/routes.ts` (route handlers and the operator console) for every
 *      locale, leaves every user-facing route crawlable, and points at the
 *      sitemap.
 *   2. `/sitemap.xml` indexes one sitemap per locale. Together they list the expected public
 *      path set, keeps the default locale un-prefixed, has no trailing-slash
 *      roots, publishes no `lastmod`, and carries a reciprocal `xhtml:link`
 *      cluster per entry.
 *   3. Every sitemap URL answers 200 and canonicalises to itself.
 *   4. Every page's hreflang cluster equals the sitemap cluster of its own path
 *      (so alternates are reciprocal by construction) and `x-default` points at
 *      the default-locale URL.
 *   5. Private surfaces (settings/profile/stats/auth/transactional/
 *      admin/challenge) either redirect, 404, or carry `robots: noindex`.
 *   6. Unknown paths and unknown game slugs answer 404 with a branded body.
 *   7. JSON-LD parses, states real facts, and the SearchAction target resolves.
 *   8. `?date=` deep links keep the query-less self-canonical.
 *
 * Exit code 0 = every check passed; failures name the URL that broke.
 */

import { getGameSlugs } from '@/games/registry'
import { defaultLocale, locales } from '@/lib/i18n/config'
import {
	isEnglishOnlyRoute,
	NOINDEX_ROUTE_PREFIXES,
	PUBLIC_ROUTES,
	robotsDisallowPaths,
} from '@/lib/seo/routes'
import { isLoopbackHostname } from '@/lib/site-origin'
import { gamePath } from '../src/lib/game-slug'
import { readSitemap } from './sitemap-documents'

const args = process.argv.slice(2)
const baseFlag = args.indexOf('--base')
const BASE = (
	(baseFlag === -1 ? undefined : args[baseFlag + 1]) ??
	process.env.SEO_BASE_URL ??
	'http://localhost:3014'
).replace(/\/$/, '')

const localFixture = isLoopbackHostname(new URL(BASE).hostname)
const USER_AGENT = 'puzzled-seo-verify/1.0'
const REQUEST_TIMEOUT_MS = 30_000
const POOL = 8

type ResultStatus = 'pass' | 'fail' | 'note'
type Result = { status: ResultStatus; name: string; detail: string }

const results: Result[] = []

class AssertionError extends Error {}

function assert(condition: unknown, message: string): asserts condition {
	if (!condition) throw new AssertionError(message)
}

async function check(name: string, fn: () => Promise<string | undefined>): Promise<void> {
	try {
		results.push({ status: 'pass', name, detail: (await fn()) ?? '' })
	} catch (error) {
		results.push({
			status: 'fail',
			name,
			detail: error instanceof Error ? error.message : String(error),
		})
	}
}

function note(name: string, detail: string): void {
	results.push({ status: 'note', name, detail })
}

async function request(path: string, hostname = 'tryit.fun'): Promise<Response> {
	return fetch(`${BASE}${path}`, {
		redirect: 'manual',
		headers: {
			'user-agent': USER_AGENT,
			accept: 'text/html,application/xml,text/plain,*/*',
			...(localFixture ? { host: hostname } : {}),
		},
		signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
	})
}

async function fetchHtml(path: string): Promise<{ status: number; html: string }> {
	const response = await request(path)
	return { status: response.status, html: await response.text() }
}

/** Path + query of an absolute URL, so it can be fetched from the local server. */
function localPath(url: string): string {
	const parsed = new URL(url)
	return `${parsed.pathname}${parsed.search}`
}

function decodeEntities(value: string): string {
	return value
		.replace(/&amp;/g, '&')
		.replace(/&#x27;/g, "'")
		.replace(/&quot;/g, '"')
}

function htmlText(html: string): string {
	return decodeEntities(html.replace(/<!--[\s\S]*?-->|<[^>]*>/g, '')).trim()
}

function canonicalOf(html: string): string | null {
	const match = html.match(/<link\b(?=[^>]*\srel="canonical")[^>]*\shref="([^"]+)"/i)
	return match ? decodeEntities(match[1]) : null
}

function htmlLangOf(html: string): string | null {
	return html.match(/<html[^>]*\blang="([^"]+)"/)?.[1] ?? null
}

function robotsMetaOf(html: string): string | null {
	return html.match(/<meta\b(?=[^>]*\sname="robots")[^>]*\scontent="([^"]+)"/i)?.[1] ?? null
}

function hreflangOf(html: string): Record<string, string> {
	const cluster: Record<string, string> = {}
	// Some SSR serializers emit the hreflang attribute as `hrefLang`, and the attribute
	// order is not fixed, so read the tag rather than assuming a layout.
	const pattern = /<link\b[^>]*rel="alternate"[^>]*>/gi
	for (const match of html.matchAll(pattern)) {
		const language = match[0].match(/hrefLang="([^"]+)"/i)?.[1]
		const href = match[0].match(/href="([^"]+)"/)?.[1]
		if (language && href) cluster[language] = decodeEntities(href)
	}
	return cluster
}

function jsonLdOf(html: string): unknown[] {
	const blocks: unknown[] = []
	const pattern = /<script\b[^>]*\stype="application\/ld\+json"[^>]*>([\s\S]*?)<\/script>/gi
	for (const match of html.matchAll(pattern)) {
		blocks.push(JSON.parse(match[1]))
	}
	return blocks
}

/**
 * Flatten a JSON-LD block into its typed nodes.
 *
 * A page may publish a single node, an array of nodes, or one `@graph` wrapper
 * (the catalog and game pages use `@graph` for their breadcrumb + entity pair).
 * Callers assert on typed nodes, so unwrap the graph instead of silently
 * treating the wrapper as a node without `@type`.
 */
function jsonLdNodes(html: string): Record<string, unknown>[] {
	const nodes: Record<string, unknown>[] = []
	for (const block of jsonLdOf(html)) {
		if (block !== null && typeof block === 'object' && !('@graph' in block)) {
			// A top-level block must declare its vocabulary itself.
			const context = (block as { '@context'?: unknown })['@context']
			if (context !== 'https://schema.org') {
				throw new Error('JSON-LD block without the schema.org context')
			}
		}
		const candidates = Array.isArray(block)
			? block
			: block !== null && typeof block === 'object' && '@graph' in block
				? ((block as { '@graph': unknown })['@graph'] as unknown[])
				: [block]
		for (const candidate of candidates) {
			if (candidate !== null && typeof candidate === 'object') {
				nodes.push(candidate as Record<string, unknown>)
			}
		}
	}
	return nodes
}

/** `loc` -> language -> target URL, decoded from one sitemap document. */
function sitemapClusters(xml: string): Map<string, Record<string, string>> {
	const entries = new Map<string, Record<string, string>>()
	for (const block of xml.matchAll(/<url>([\s\S]*?)<\/url>/g)) {
		const body = block[1]
		const loc = body.match(/<loc>([^<]+)<\/loc>/)?.[1]
		if (!loc) continue
		const cluster: Record<string, string> = {}
		for (const match of body.matchAll(
			/<xhtml:link rel="alternate" hreflang="([^"]+)" href="([^"]+)"/g,
		)) {
			cluster[match[1]] = decodeEntities(match[2])
		}
		entries.set(decodeEntities(loc), cluster)
	}
	return entries
}

async function mapPool<T, R>(items: T[], limit: number, fn: (item: T) => Promise<R>): Promise<R[]> {
	const output: R[] = new Array(items.length)
	let cursor = 0
	const workers = Array.from({ length: Math.max(1, Math.min(limit, items.length)) }, async () => {
		while (cursor < items.length) {
			const index = cursor++
			output[index] = await fn(items[index])
		}
	})
	await Promise.all(workers)
	return output
}

/** Path of a URL (absolute or root-relative) with any locale prefix removed. */
function localeAgnosticPath(url: string): string {
	const path = new URL(url.startsWith('http') ? url : `${BASE}${url}`).pathname
	for (const locale of locales) {
		if (locale === defaultLocale) continue
		if (path === `/${locale}`) return '/'
		if (path.startsWith(`/${locale}/`)) return path.slice(locale.length + 1)
	}
	return path
}

function localizedPrefix(locale: string): string {
	return locale === defaultLocale ? '' : `/${locale}`
}

function sortedEntries(record: Record<string, string>): string {
	return JSON.stringify(Object.entries(record).sort(([a], [b]) => a.localeCompare(b)))
}

async function main(): Promise<void> {
	console.log(`tryit SEO contract harness — base ${BASE}\n`)

	await check('production home stays indexable', async () => {
		const home = await request('/')
		assert(home.status === 200, `GET / answered ${home.status}`)
		assert(!home.headers.get('x-robots-tag')?.includes('noindex'), 'production home is noindex')
		return 'GET / serves 200 without noindex'
	})

	if (localFixture) {
		await check('www preserves the production robots rules', async () => {
			const apex = await request('/robots.txt')
			const www = await request('/robots.txt', 'www.tryit.fun')
			assert(www.status === 200, `www.tryit.fun/robots.txt answered ${www.status}`)
			assert(!www.headers.has('x-robots-tag'), 'www.tryit.fun/robots.txt is noindex')
			assert((await www.text()) === (await apex.text()), 'www serves different rules than apex')
			return 'www and apex serve the same robots.txt'
		})
		await check('staging and preview deny crawlers and emit noindex', async () => {
			for (const host of ['staging.tryit.fun', 'preview.sylphx.app', 'puzzled.gg', 'localhost']) {
				const robots = await request('/robots.txt', host)
				assert(robots.status === 200, `${host}/robots.txt answered ${robots.status}`)
				assert((await robots.text()) === 'User-agent: *\nDisallow: /\n', `${host} allows crawling`)
				for (const [path, status] of [
					['/', 200],
					['/favicon.svg', 200],
					['/sitemap.xml', 200],
					['/not-a-puzzle-page', 404],
				] as const) {
					const response = await request(path, host)
					assert(response.status === status, `${host}${path} answered ${response.status}`)
					assert(
						response.headers.get('x-robots-tag') === 'noindex, nofollow',
						`${host}${path} lacks noindex`,
					)
				}
			}
			return 'each non-production host has deny-all robots.txt and noindex responses'
		})
	}

	// ── robots.txt ──────────────────────────────────────────────────────────
	const robots = await fetchHtml('/robots.txt')
	assert(robots.status === 200, `GET /robots.txt answered ${robots.status}`)
	const disallowRules = robots.html
		.split('\n')
		.filter((line) => line.startsWith('Disallow: '))
		.map((line) => line.slice('Disallow: '.length).trim())

	await check('robots.txt disallows the private route table of every locale', async () => {
		const expected = new Set(robotsDisallowPaths())
		const actual = new Set(disallowRules)
		const missing = [...expected].filter((path) => !actual.has(path))
		const extra = [...actual].filter((path) => !expected.has(path))
		assert(missing.length === 0, `missing Disallow rules: ${missing.join(', ')}`)
		assert(extra.length === 0, `unexpected Disallow rules: ${extra.join(', ')}`)
		return `${actual.size} rules match lib/seo/routes.ts`
	})

	await check('robots.txt leaves every user-facing route crawlable', async () => {
		const blocked = new Set(disallowRules)
		const wronglyBlocked = NOINDEX_ROUTE_PREFIXES.filter((prefix) => {
			if (prefix === '/admin') return false // blocked on purpose, noindexed too
			return blocked.has(prefix) || locales.some((locale) => blocked.has(`/${locale}${prefix}`))
		})
		assert(
			wronglyBlocked.length === 0,
			`crawlable surfaces are disallowed (their noindex can never be read): ${wronglyBlocked.join(', ')}`,
		)
		return `${NOINDEX_ROUTE_PREFIXES.length - 1} noindex surfaces stay crawlable, /admin is blocked and noindexed`
	})

	await check('robots.txt allows crawling and advertises the sitemap', async () => {
		assert(robots.html.includes('User-Agent: *'), 'no User-Agent: * group')
		assert(robots.html.includes('Allow: /'), 'no Allow: /')
		const line = robots.html.split('\n').find((entry) => entry.startsWith('Sitemap:'))
		assert(line !== undefined, 'no Sitemap: directive')
		const url = new URL(line.slice('Sitemap:'.length).trim())
		assert(url.pathname === '/sitemap.xml', `sitemap points at ${url.pathname}`)
		return line.trim()
	})

	// ── sitemap.xml ─────────────────────────────────────────────────────────
	const { index, children, locs, origin } = await readSitemap(request)
	const documents = [index, ...children]
	await check('sitemap documents are cacheable XML for one hour', async () => {
		for (const { path, headers } of documents) {
			const cacheControl = headers.get('cache-control')
			assert(
				cacheControl === 'public, max-age=3600',
				`${path}: unexpected Cache-Control ${cacheControl}`,
			)
			assert(headers.get('content-type') === 'application/xml; charset=utf-8', `${path}: not XML`)
		}
		return `${documents.length} cacheable XML documents`
	})
	const clusters = new Map(children.flatMap(({ xml }) => [...sitemapClusters(xml)]))
	const locSet = new Set(locs)

	await check('sitemap lists exactly the expected public path set', async () => {
		const expectedPaths = [...PUBLIC_ROUTES.map((route) => route.path)]
		for (const slug of getGameSlugs()) {
			expectedPaths.push(gamePath(slug))
		}
		const servedPaths = new Set(locs.map(localeAgnosticPath))
		const missing = expectedPaths.filter((path) => !servedPaths.has(path))
		const unexpected = [...servedPaths].filter((path) => !expectedPaths.includes(path))
		assert(missing.length === 0, `routes missing from the sitemap: ${missing.join(', ')}`)
		assert(unexpected.length === 0, `unexpected paths in the sitemap: ${unexpected.join(', ')}`)
		const englishOnlyCount = expectedPaths.filter((path) => isEnglishOnlyRoute(path)).length
		const localizedCount = expectedPaths.length - englishOnlyCount
		const expectedTotal = localizedCount * locales.length + englishOnlyCount
		assert(
			locs.length === expectedTotal,
			`${locs.length} locs for ${localizedCount} localized paths x ${locales.length} locales + ${englishOnlyCount} English-only paths (want ${expectedTotal})`,
		)
		const leakedLocaleDuplicates = locs.filter((loc) => {
			const parsed = new URL(loc)
			const basePath = localeAgnosticPath(loc)
			return isEnglishOnlyRoute(basePath) && parsed.pathname !== basePath
		})
		assert(
			leakedLocaleDuplicates.length === 0,
			`untranslated English-only locale URLs leaked into sitemap: ${leakedLocaleDuplicates.slice(0, 5).join(', ')}`,
		)
		return `${locs.length} URLs = ${localizedCount} localized × ${locales.length} locales + ${englishOnlyCount} English-only`
	})

	await check('sitemap lists no private or malformed surface', async () => {
		const privatePaths = locs.filter((loc) => {
			const path = localeAgnosticPath(loc)
			return NOINDEX_ROUTE_PREFIXES.some(
				(prefix) => path === prefix || path.startsWith(`${prefix}/`),
			)
		})
		assert(
			privatePaths.length === 0,
			`private routes listed: ${privatePaths.slice(0, 5).join(', ')}`,
		)
		for (const loc of locs) {
			const parsed = new URL(loc)
			assert(parsed.origin === origin, `${loc} is off-origin`)
			assert(
				parsed.pathname === '/' || !parsed.pathname.endsWith('/'),
				`${loc} has a trailing slash`,
			)
			assert(parsed.search === '', `${loc} carries a query string`)
		}
		return `${locs.length} locs: none private, no trailing slashes, no queries`
	})

	await check('sitemap uses the served locale prefixes', async () => {
		for (const locale of locales) {
			const expected = `${origin}${localizedPrefix(locale)}/games`
			assert(locSet.has(expected), `missing ${expected}`)
		}
		assert(!locSet.has(`${origin}/${defaultLocale}/games`), 'default locale is prefixed')
		return 'en-US un-prefixed; en-GB, zh-HK, zh-TW, zh-CN, ja, es, pt-BR as served'
	})

	await check('sitemap omits lastmod instead of faking freshness', async () => {
		assert(
			documents.every(({ xml }) => !xml.includes('<lastmod>')),
			'sitemap publishes lastmod',
		)
		return 'no <lastmod> element'
	})

	await check(
		'sitemap carries a reciprocal hreflang cluster on localised entries only',
		async () => {
			const expectedLanguages = [
				'en-US',
				'en-GB',
				'zh-HK',
				'zh-TW',
				'zh-CN',
				'ja',
				'es',
				'pt-BR',
				'x-default',
			]
			let localizedEntries = 0
			let englishOnlyEntries = 0
			for (const [loc, cluster] of clusters) {
				if (isEnglishOnlyRoute(localeAgnosticPath(loc))) {
					assert(
						Object.keys(cluster).length === 0,
						`${loc} is English-only and must not declare hreflang alternates`,
					)
					englishOnlyEntries += 1
					continue
				}
				localizedEntries += 1
				assert(
					Object.keys(cluster).length === expectedLanguages.length,
					`${loc} declares ${Object.keys(cluster).length} alternates`,
				)
				for (const target of Object.values(cluster)) {
					assert(locSet.has(target), `${loc} advertises ${target}, which is not in the sitemap`)
					assert(
						localeAgnosticPath(target) === localeAgnosticPath(loc),
						`${loc} advertises ${target} for a different path`,
					)
				}
				assert(cluster['x-default'] === cluster['en-US'], `${loc} x-default is not the en-US URL`)
			}
			return `${localizedEntries} localised × ${expectedLanguages.length} languages; ${englishOnlyEntries} English-only with no alternates`
		},
	)

	// ── served pages ────────────────────────────────────────────────────────
	const pages = await mapPool(locs, POOL, async (loc) => {
		const { status, html } = await fetchHtml(localPath(loc))
		return { loc, status, html }
	})

	await check('every sitemap URL returns 200', async () => {
		const broken = pages.filter((page) => page.status !== 200)
		assert(
			broken.length === 0,
			`${broken.length} non-200: ${broken
				.slice(0, 5)
				.map((page) => `${localPath(page.loc)} -> ${page.status}`)
				.join(', ')}`,
		)
		return `${pages.length} URLs answered 200`
	})

	await check('every sitemap URL has a unique document title', async () => {
		const locByTitle = new Map<string, string>()
		const failures: string[] = []
		for (const { html, loc } of pages) {
			const titles = [...html.matchAll(/<title\b[^>]*>([^<]*)<\/title>/gi)]
			const title = decodeEntities(titles[0]?.[1] ?? '')
				.replace(/\s+/g, ' ')
				.trim()
			if (titles.length !== 1 || !title) {
				failures.push(`${localPath(loc)} does not have exactly one nonempty title`)
				continue
			}
			const previous = locByTitle.get(title)
			if (previous) {
				failures.push(`${localPath(previous)} and ${localPath(loc)} share ${JSON.stringify(title)}`)
			} else {
				locByTitle.set(title, loc)
			}
		}
		assert(failures.length === 0, failures.slice(0, 5).join('; '))
		return `${pages.length} unique titles`
	})

	await check('every indexable page canonicalises to itself', async () => {
		const broken = pages.filter((page) => canonicalOf(page.html) !== page.loc)
		assert(
			broken.length === 0,
			`${broken.length} wrong canonicals: ${broken
				.slice(0, 5)
				.map((page) => `${localPath(page.loc)} -> ${canonicalOf(page.html) ?? 'none'}`)
				.join(', ')}`,
		)
		return `${pages.length} canonicals equal the served URL`
	})

	await check('hreflang is reciprocal including x-default on localised pages', async () => {
		const failures: string[] = []
		for (const page of pages) {
			const served = hreflangOf(page.html)
			const expected = clusters.get(page.loc) ?? {}
			if (isEnglishOnlyRoute(localeAgnosticPath(page.loc))) {
				if (Object.keys(served).length > 0) {
					failures.push(`${localPath(page.loc)} is English-only but declares hreflang alternates`)
				}
				continue
			}
			if (Object.keys(served).length === 0) {
				failures.push(`${localPath(page.loc)} declares no alternates`)
				continue
			}
			if (sortedEntries(served) !== sortedEntries(expected)) {
				failures.push(`${localPath(page.loc)} declares a different cluster`)
				continue
			}
			if (!locSet.has(served['x-default'] ?? '')) {
				failures.push(
					`${localPath(page.loc)} x-default ${served['x-default'] ?? 'none'} is not listed`,
				)
			}
		}
		assert(failures.length === 0, failures.slice(0, 5).join('; '))
		return `${pages.length} pages match their expected hreflang policy`
	})

	await check(
		'non-US locale hits on English-only routes canonicalise to canonical EN',
		async () => {
			const samples = [
				{ path: '/ja/vs', canonical: `${origin}/vs` },
				{ path: '/zh-HK/vs/wordle', canonical: `${origin}/vs/wordle` },
				{
					path: '/es/use-cases/daily-word-and-logic-puzzles-online',
					canonical: `${origin}/use-cases/daily-word-and-logic-puzzles-online`,
				},
			]
			for (const sample of samples) {
				const { status, html } = await fetchHtml(sample.path)
				assert(status === 200, `${sample.path} answered ${status}`)
				assert(
					canonicalOf(html) === sample.canonical,
					`${sample.path} canonical -> ${canonicalOf(html) ?? 'none'} (want ${sample.canonical})`,
				)
				assert(
					Object.keys(hreflangOf(html)).length === 0,
					`${sample.path} declared hreflang alternates on an English-only route`,
				)
			}
			return `${samples.length} locale variants canonicalise cleanly to EN`
		},
	)

	// ── private surfaces ────────────────────────────────────────────────────
	const privatePaths = locales.flatMap((locale) =>
		NOINDEX_ROUTE_PREFIXES.map((prefix) => `${localizedPrefix(locale)}${prefix}`),
	)
	const privateResults = await mapPool(privatePaths, POOL, async (path) => {
		const { status, html } = await fetchHtml(path)
		return { path, status, robots: status === 200 ? robotsMetaOf(html) : null }
	})

	await check('private surfaces are noindex or unreachable', async () => {
		const leaked = privateResults.filter((entry) => {
			if (entry.status >= 300 && entry.status < 400) return false
			if (entry.status === 404) return false
			return !(entry.robots ?? '').includes('noindex')
		})
		assert(
			leaked.length === 0,
			`${leaked.length} indexable private surfaces: ${leaked
				.slice(0, 6)
				.map((entry) => `${entry.path} (${entry.status}, robots: ${entry.robots ?? 'none'})`)
				.join(', ')}`,
		)
		const unreachable = privateResults.filter(
			(entry) => (entry.status >= 300 && entry.status < 400) || entry.status === 404,
		).length
		return `${privateResults.length} surfaces: ${unreachable} redirect/404, ${
			privateResults.length - unreachable
		} noindex`
	})

	// ── 404s ────────────────────────────────────────────────────────────────
	const unknownPaths = [
		'/no-such-page-xyz',
		'/en-GB/no-such-page-xyz',
		'/zh-HK/no-such-page-xyz',
		'/zh-CN/no-such-page-xyz',
		'/en-CA/games',
		'/index.html',
		'/not-a-real-document.txt',
	]

	await check('unknown paths answer 404 with the branded, noindex body', async () => {
		const failures: string[] = []
		for (const path of unknownPaths) {
			const { status, html } = await fetchHtml(path)
			if (status !== 404) failures.push(`${path} -> ${status}`)
			if (!/<h1[^>]*>[^<]+<\/h1>/.test(html)) failures.push(`${path} has no h1`)
			if (!(robotsMetaOf(html) ?? '').includes('noindex')) failures.push(`${path} is not noindex`)
			if (!/<a[^>]+href="(\/[a-zA-Z-]+)?\/games"/.test(html)) {
				failures.push(`${path} does not link the catalogue`)
			}
		}
		assert(failures.length === 0, failures.join('; '))
		return `${unknownPaths.length} unknown paths: 404 + branded body + noindex + catalogue link`
	})

	await check('unknown game slug answers 404 without leaking an i18n key', async () => {
		const { status, html } = await fetchHtml('/games/this-slug-does-not-exist-xyz')
		assert(status === 404, `/games/this-slug-does-not-exist-xyz -> ${status}`)
		const title = html.match(/<title[^>]*>([^<]*)/)?.[1] ?? ''
		assert(!title.includes('games.'), `title leaks a message key: ${title}`)
		return `404, title "${title}"`
	})

	// ── structured data ─────────────────────────────────────────────────────
	const gameLoc = locs.find((loc) => /\/games\/[a-z-]+$/.test(loc))
	const structuredSample = ['/', '/games', gameLoc ? localPath(gameLoc) : '/games', '/zh-TW']

	await check('JSON-LD parses and states real facts', async () => {
		const types = new Set<string>()
		for (const path of structuredSample) {
			const { status, html } = await fetchHtml(path)
			assert(status === 200, `${path} answered ${status}`)
			const blocks = jsonLdNodes(html)
			assert(blocks.length > 0, `${path} has no JSON-LD`)
			for (const block of blocks) {
				// Nodes inside an `@graph` inherit the wrapper's context, so only a
				// top-level block carries `@context` (asserted by jsonLdOf callers).
				assert(typeof block['@type'] === 'string', `${path} has a block without @type`)
				types.add(String(block['@type']))
			}
			const website = blocks.find((block) => block['@type'] === 'WebSite')
			assert(website !== undefined, `${path} is missing the WebSite block`)
			assert(website.name === 'Tryit', `${path} WebSite.name is not the product name`)
			assert(website.url === origin, `${path} WebSite.url is ${String(website.url)}`)
			const action = website.potentialAction as { target?: { urlTemplate?: string } } | undefined
			assert(
				(action?.target?.urlTemplate ?? '').includes('{search_term_string}'),
				`${path} SearchAction template is not a query template`,
			)
			const organization = blocks.find((block) => block['@type'] === 'Organization')
			assert(organization !== undefined, `${path} is missing the Organization block`)
			assert(organization.name === 'Tryit', `${path} Organization.name is not the product name`)
			assert(
				typeof organization.description === 'string' &&
					organization.description.includes('Any 3 of 19') &&
					!organization.description.includes('One free puzzle'),
				`${path} Organization.description is stale: ${String(organization.description)}`,
			)
			assert(
				typeof website.description === 'string' &&
					website.description.includes('Any 3 of 19') &&
					!website.description.includes('One free puzzle'),
				`${path} WebSite.description is stale: ${String(website.description)}`,
			)
			assert(
				typeof organization.logo === 'string' && organization.logo.startsWith(origin),
				`${path} Organization.logo is not on this origin`,
			)
			if (typeof website.inLanguage === 'string') {
				assert(
					website.inLanguage === htmlLangOf(html),
					`${path} WebSite.inLanguage ${website.inLanguage} != html lang ${htmlLangOf(html)}`,
				)
			}
		}
		return `${structuredSample.length} pages, types: ${[...types].sort().join(', ')}`
	})

	await check(
		'localized games publish complete VideoGame and matching visible FAQ schema',
		async () => {
			const gamePaths = new Set(getGameSlugs().map(gamePath))
			const gamePages = pages.filter(({ loc }) => gamePaths.has(localeAgnosticPath(loc)))
			assert(gamePages.length === gamePaths.size * locales.length, 'Incomplete game/locale matrix')
			const images = new Set<string>()
			for (const { loc, html } of gamePages) {
				const nodes = jsonLdNodes(html)
				const videoGame = nodes.find((node) => node['@type'] === 'VideoGame')
				assert(videoGame, `${loc} has no VideoGame`)
				const offers = videoGame.offers as Record<string, unknown> | undefined
				assert(
					typeof videoGame.name === 'string' &&
						videoGame.name.length > 0 &&
						videoGame.url === loc &&
						videoGame.inLanguage === htmlLangOf(html) &&
						videoGame.isAccessibleForFree === true &&
						videoGame.gamePlatform === 'Web browser' &&
						videoGame.operatingSystem === 'Any' &&
						videoGame.applicationCategory === 'Game' &&
						offers?.['@type'] === 'Offer' &&
						offers.price === '0' &&
						offers.priceCurrency === 'USD' &&
						offers.availability === 'https://schema.org/InStock',
					`${loc} has incomplete VideoGame facts`,
				)
				const breadcrumbs = nodes.find((node) => node['@type'] === 'BreadcrumbList')
				assert(
					Array.isArray(breadcrumbs?.itemListElement) && breadcrumbs.itemListElement.length === 3,
					`${loc} has incomplete breadcrumbs`,
				)
				const og = html.match(/<meta\b(?=[^>]*\sproperty="og:image")[^>]*\scontent="([^"]+)"/i)?.[1]
				const image = videoGame.image
				assert(
					typeof image === 'string' && og && image === decodeEntities(og),
					`${loc} VideoGame.image differs from og:image`,
				)
				const imageUrl = new URL(image)
				assert(
					imageUrl.protocol === 'https:' && !isLoopbackHostname(imageUrl.hostname),
					`${loc} has a nonpublic image URL`,
				)
				images.add(image)

				const faqPage = nodes.find((node) => node['@type'] === 'FAQPage')
				const entities = faqPage?.mainEntity
				assert(
					Array.isArray(entities) && entities.length === 3,
					`${loc} must publish three FAQ entities`,
				)
				const faqSection =
					html.match(/<section\b[^>]*\bid="game-faq"[^>]*>([\s\S]*?)<\/section>/i)?.[1] ?? ''
				const details = [...faqSection.matchAll(/<details\b[^>]*>([\s\S]*?)<\/details>/gi)]
				assert(details.length === 3, `${loc} must render three expandable FAQs`)
				for (const [i, [, body]] of details.entries()) {
					const question = htmlText(body.match(/<summary\b[^>]*>([\s\S]*?)<\/summary>/i)?.[1] ?? '')
					const answer = htmlText(body.match(/<p\b[^>]*>([\s\S]*?)<\/p>/i)?.[1] ?? '')
					const entity = entities[i]
					assert(
						question &&
							answer &&
							entity?.['@type'] === 'Question' &&
							entity.name === question &&
							entity.acceptedAnswer?.['@type'] === 'Answer' &&
							entity.acceptedAnswer.text === answer,
						`${loc} visible FAQ ${i + 1} differs from its schema`,
					)
				}
				assert(
					!/\{(?:game|count|total)\}|freeAccessFaq/i.test(JSON.stringify(entities)),
					`${loc} has raw FAQ placeholders`,
				)
			}
			await mapPool([...images], POOL, async (image) => {
				// Fetch from the server under test, retaining the advertised path and query.
				const response = await request(localPath(image))
				await response.body?.cancel()
				assert(
					response.status === 200 &&
						response.headers.get('content-type')?.split(';')[0] === 'image/png',
					`${image} did not serve a PNG`,
				)
			})
			return `${gamePages.length} game pages, three matching FAQs each, ${images.size} unique PNGs`
		},
	)

	await check('the SearchAction target resolves', async () => {
		const response = await request('/games?q=crowns')
		assert(response.status === 200, `/games?q=crowns -> ${response.status}`)
		return 'GET /games?q=crowns -> 200'
	})

	// ── ?date= deep links ───────────────────────────────────────────────────
	/** The canonical each path must declare, taken from the sitemap itself. */
	const locByLocalPath = new Map(locs.map((loc) => [localPath(loc), loc]))
	const datedPaths = [
		'/?date=2026-09-14',
		...locs
			.filter((loc) => /\/games\/[a-z-]+$/.test(loc))
			.slice(0, 3)
			.map((loc) => `${localPath(loc)}?date=2026-09-14`),
	]

	await check('?date= deep links canonicalise to the query-less page', async () => {
		const failures: string[] = []
		for (const path of datedPaths) {
			const { status, html } = await fetchHtml(path)
			const canonical = canonicalOf(html)
			const expected = locByLocalPath.get(path.split('?')[0])
			if (expected === undefined) {
				failures.push(`${path} has no sitemap entry to compare against`)
				continue
			}
			if (status !== 200) failures.push(`${path} -> ${status}`)
			if (canonical !== expected) {
				failures.push(`${path} canonical -> ${canonical ?? 'none'} (want ${expected})`)
			}
		}
		assert(failures.length === 0, failures.join('; '))
		return `${datedPaths.length} dated URLs point at their base URL`
	})

	const notes = [
		'/[locale]/og is an image endpoint (og:image), not a search surface; left crawlable.',
	]
	for (const entry of notes) note('scope', entry)

	report()
}

function report(): void {
	for (const result of results) {
		const marker = result.status === 'pass' ? 'PASS' : result.status === 'fail' ? 'FAIL' : 'NOTE'
		console.log(`${marker}  ${result.name}${result.detail ? `\n      ${result.detail}` : ''}`)
	}
	const passed = results.filter((result) => result.status === 'pass').length
	const failed = results.filter((result) => result.status === 'fail').length
	console.log(`\n${results.length} results: ${passed} pass, ${failed} fail`)
	process.exit(failed === 0 ? 0 : 1)
}

await main()
