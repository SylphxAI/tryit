import { describe, expect, test } from 'bun:test'
import catalogue from '../../../../../../config/commercial/catalogue.json'
import { FAMILY_SEATS, type ListedPriceKey, listPrice, offerPrice } from './catalogue-prices'

const KEYS: ListedPriceKey[] = [
	'puzzled_starter_unlock',
	'plus_individual_monthly',
	'plus_individual_yearly',
	'plus_family_monthly',
	'plus_family_yearly',
]

describe('catalogue list prices', () => {
	test('format every quoted plan from the catalogue minor units', () => {
		for (const key of KEYS) {
			const plan = catalogue.plans.find((entry) => entry.price_key === key)
			expect(plan).toBeDefined()
			for (const [currency, symbol] of [
				['usd', '$'],
				['gbp', '£'],
			] as const) {
				const quote = catalogue.plans.find(
					(entry) => entry.plan_id === plan?.plan_id && Object.hasOwn(entry.unit_amounts, currency),
				)
				const minor = quote?.unit_amounts[currency]
				expect(minor).toBeDefined()
				expect(quote?.tax_behavior).toBe(currency === 'usd' ? 'exclusive' : 'inclusive')
				const major = Number(minor) / 100
				expect(offerPrice(key, currency)).toBe(major.toFixed(2))
				expect(listPrice(key, currency)).toBe(`${symbol}${major}`)
			}
		}
	})

	test('family seats come from the family plans grants', () => {
		const family = catalogue.plans.filter((plan) => plan.product === 'puzzled_plus_family')
		expect(family.length).toBeGreaterThan(0)
		for (const plan of family) expect(Number(plan.grants.seats)).toBe(FAMILY_SEATS)
		expect(Number.isInteger(FAMILY_SEATS) && FAMILY_SEATS > 1).toBe(true)
	})
})
