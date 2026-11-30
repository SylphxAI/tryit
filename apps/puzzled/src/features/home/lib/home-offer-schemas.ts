import { parseCookie } from 'cookie-es'
import { getAllGameMetadata } from '@/games/registry'
import { COUNTRY_HEADER, CURRENCY_COOKIE, chooseCurrency } from '@/lib/billing/currency'
import { currencyFractionDigits, minorUnitsToMajor } from '@/lib/billing/plus'
import type { Locale } from '@/lib/i18n/config'
import { createTranslator } from '@/lib/i18n/translate'
import { canonicalUrl } from '@/lib/seo/urls'
import catalogue from '../../../../../../config/commercial/catalogue.json'

/** Discovery prices come from the declaration applied to Money, never a second price list. */
const available = Object.keys(catalogue.plans[0].unit_amounts).filter((code) =>
	catalogue.plans.every((plan) => Object.hasOwn(plan.unit_amounts, code)),
)

export function homeOfferSchemas(locale: Locale, baseUrl: string, headers = new Headers()) {
	const pricingUrl = canonicalUrl(baseUrl, locale, '/pricing')
	const gameCount = getAllGameMetadata().length
	const currency = chooseCurrency({
		locale,
		available,
		cookie: parseCookie(headers.get('cookie') ?? '')[CURRENCY_COOKIE],
		country: headers.get(COUNTRY_HEADER),
		acceptLanguage: headers.get('accept-language'),
	})
	const fractionDigits = currencyFractionDigits(currency)
	const nameFor = (names: Record<string, string>) => names[locale] ?? names['en-US']
	const schema = {
		'@context': 'https://schema.org',
		'@type': 'WebApplication',
		name: 'Tryit',
		url: baseUrl,
		description: `Daily word, logic, number and spatial puzzles. Any 3 of ${gameCount} puzzles free every day, no account needed.`,
		applicationCategory: 'GameApplication',
		operatingSystem: 'Any',
		publisher: {
			'@type': 'Organization',
			name: catalogue.seller.legal_name,
			url: 'https://sylphx.com',
		},
		offers: [
			{
				'@type': 'Offer',
				name: `${nameFor(catalogue.free.name)} daily puzzles`,
				price: minorUnitsToMajor(catalogue.free.price_minor, currency).toFixed(fractionDigits),
				priceCurrency: currency.toUpperCase(),
				url: baseUrl,
			},
			...catalogue.plans.flatMap((plan) => {
				const amount = (plan.unit_amounts as Record<string, number>)[currency]
				if (amount === undefined) return []
				const price = minorUnitsToMajor(amount, currency).toFixed(fractionDigits)
				const once = plan.interval === ''
				const term = once
					? catalogue.products.find(({ id }) => id === plan.product)?.licence?.term
					: undefined
				if (once && term?.unit !== 'days') return []
				return [
					{
						'@type': 'Offer',
						name: term
							? createTranslator(locale)('plus.pricing.weekendPass', { days: term.count })
							: nameFor(plan.name),
						price,
						priceCurrency: currency.toUpperCase(),
						url: once ? pricingUrl + '?plan=' + plan.plan_id + '#plus' : pricingUrl,
						priceSpecification: {
							'@type': 'UnitPriceSpecification',
							price,
							priceCurrency: currency.toUpperCase(),
							...(once ? {} : { billingDuration: plan.interval === 'month' ? 'P1M' : 'P1Y' }),
							valueAddedTaxIncluded: plan.tax_behavior === 'inclusive',
						},
					},
				]
			}),
		],
	}
	return [
		schema,
		{
			...schema,
			'@type': 'SoftwareApplication',
		},
		{
			'@context': 'https://schema.org',
			'@type': 'Product',
			name: 'Tryit Plus',
			// The static card is indexable; the dynamic /og renderer sends noindex.
			image: new URL('/brand/tryit-plus.png', baseUrl).href,
			url: pricingUrl,
			brand: { '@type': 'Brand', name: 'Tryit' },
			offers: schema.offers.slice(1),
		},
	]
}
