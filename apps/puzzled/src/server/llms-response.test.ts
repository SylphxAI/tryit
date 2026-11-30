import { expect, test } from 'bun:test'
import { COMPARISON_HUB, COMPARISONS } from '@/features/marketing/components/comparison-specs'
import { getAllGameMetadata } from '@/games/registry'
import { gamePath } from '@/lib/game-slug'
import { locales } from '@/lib/i18n/config'
import { localizedPath } from '@/lib/seo/urls'
import { GET } from './llms-response'

test('/llms.txt gives the new totals and regional tax terms', async () => {
	const text = await GET().text()
	expect(text).toContain('$5/mo or $50/yr USD; £5/mo or £50/yr GBP')
	expect(text).toContain('$9/mo or $90/yr USD; £9/mo or £90/yr GBP')
	expect(text).toContain('($3 USD / £3 GBP)')
	expect(text).toContain('US and Canadian prices are plus applicable tax.')
	expect(text).toContain(
		'UK, EU, Australian, New Zealand and Japanese consumer prices include tax.',
	)
	expect(text).toContain('Hong Kong has no VAT or GST.')
})

test('/llms.txt is stable public copy covering the lineup, plans, locales and comparisons', async () => {
	const response = GET()
	expect(response.status).toBe(200)
	expect(response.headers.get('content-type')).toBe('text/plain; charset=utf-8')
	const text = await response.text()
	expect(text).toBe(await GET().text())
	expect(text).toContain("Pick any 3 of today's 19 games")
	expect(text).toContain('puzzles from the past 30 days')
	expect(text).toContain('Tryit Family extends those benefits to up to 4 accounts')
	expect(text).toContain('one-time 3-Day Pass')
	expect(text).not.toMatch(/full archive|every past day/i)
	const links = [...text.matchAll(/\]\((https:\/\/tryit\.fun[^)]+)\)/g)].map(
		(match) => new URL(match[1]).pathname,
	)
	expect(links.filter((path) => path.startsWith('/games/'))).toEqual(
		getAllGameMetadata().map(({ slug }) => gamePath(slug)),
	)
	for (const locale of locales) {
		for (const path of ['/', '/games', '/pricing', COMPARISON_HUB.path]) {
			expect(links).toContain(localizedPath(locale, path))
		}
	}
	for (const { path } of COMPARISONS) expect(links).toContain(path)
	expect(text).not.toMatch(
		/\b(?:Keel|Spiron|AnyAgents|Puzzled|SolidStart|Nitro|ConnectRPC|Kubernetes|Postgres(?:QL)?|Redis|Sylphx (?:Money|Auth|Platform|Events))\b|sylphx\.(?:app|com)/i,
	)
})
