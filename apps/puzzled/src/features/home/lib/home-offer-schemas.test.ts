import { expect, test } from 'bun:test'
import { homeOfferSchemas } from './home-offer-schemas'

test.each([
	['en-US', 'https://tryit.fun', 'https://tryit.fun/pricing', 'USD'],
	['en-GB', 'https://tryit.fun', 'https://tryit.fun/en-GB/pricing', 'GBP'],
	['zh-TW', 'https://preview.example', 'https://preview.example/zh-TW/pricing', 'TWD'],
] as const)(
	'publishes the Tryit Plus product and localized offers on %s',
	(locale, origin, pricing, currency) => {
		const product = homeOfferSchemas(locale, origin).find((schema) => schema['@type'] === 'Product')
		expect(product).toMatchObject({
			'@type': 'Product',
			name: 'Tryit Plus',
			image: `${origin}/brand/tryit-plus.png`,
			url: pricing,
		})
		expect(product?.offers.length).toBeGreaterThan(0)
		for (const offer of product?.offers ?? []) {
			expect(offer).toMatchObject({ '@type': 'Offer', priceCurrency: currency })
			expect(Number(offer.price)).toBeGreaterThan(0)
			expect(offer.url.split('?')[0]).toBe(pricing)
		}
	},
)

test('home discovery and pricing share country, language and explicit currency precedence', () => {
	for (const [headers, currency] of [
		[new Headers({ 'CF-IPCountry': 'DE' }), 'EUR'],
		[new Headers({ 'Accept-Language': 'en-GB' }), 'GBP'],
		[new Headers({ 'CF-IPCountry': 'DE', Cookie: 'puzzled_currency=cad' }), 'CAD'],
	] as const) {
		const [app] = homeOfferSchemas('en-US', 'https://tryit.fun', headers)
		expect(new Set(app.offers.map((offer) => offer.priceCurrency))).toEqual(new Set([currency]))
	}
})
