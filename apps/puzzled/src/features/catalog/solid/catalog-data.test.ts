import { expect, test } from 'bun:test'
import { USE_CASE_SPECS } from '@/features/marketing/components/use-case-specs'
import { defaultLocale, locales } from '@/lib/i18n/config'
import { buildLocaleSitemap } from '@/lib/seo/sitemap'
import { buildCatalogPage } from './catalog-data'

const origin = 'https://tryit.fun'
const day = new Date('2026-11-24T00:00:00Z')
const useCasePaths = Object.values(USE_CASE_SPECS).map(({ path }) => path)

for (const locale of locales) {
	test(`${locale} catalog only links guides where the editorial language matches`, () => {
		const { guides } = buildCatalogPage(locale, origin, day)
		if (locale !== 'en-US' && locale !== 'en-GB') {
			expect(guides).toBeUndefined()
			return
		}

		expect(guides?.language).toBe(defaultLocale)
		expect(guides?.links.map(({ href }) => href)).toEqual(useCasePaths)
		const sitemap = buildLocaleSitemap(origin, defaultLocale)
		for (const { href, label } of guides?.links ?? []) {
			expect(label.trim()).not.toBe('')
			const entry = sitemap.find(({ url }) => url === origin + href)
			expect(entry).toBeDefined()
			expect(entry?.alternates).toBeUndefined()
		}
	})
}
