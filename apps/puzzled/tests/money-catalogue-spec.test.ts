/**
 * Guard for the catalogue Money applies: `config/commercial/catalogue.json` must
 * convert into a spec Money accepts (keys, kinds, decimal-string amounts), and
 * the app must not carry an amount of its own.
 */

import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { toSpec } from '../../../scripts/money-catalogue-spec'

const root = join(import.meta.dir, '../../..')
const catalogue = JSON.parse(readFileSync(join(root, 'config/commercial/catalogue.json'), 'utf8'))

describe('money catalogue spec', () => {
	const spec = toSpec(catalogue)

	test('sets the hosted checkout branding on the catalog spec', () => {
		expect(spec.checkout_branding).toEqual({
			display_name: 'Tryit',
			icon: { url: 'https://tryit.fun/apple-touch-icon.png' },
			background_color: '#F7F4EE',
			button_color: '#121110',
			border_style: 'rounded',
		})
	})

	test('declares the plus, family and seats features with the right kinds', () => {
		const kinds = Object.fromEntries(spec.features.map((f) => [f.key, f.kind]))
		expect(kinds).toEqual({ plus: 'boolean', family: 'boolean', seats: 'limit' })
	})

	test('every plan becomes a price of its product with Money-shaped amounts', () => {
		const prices = spec.products.flatMap((p) => p.prices)
		expect(prices.length).toBe(catalogue.plans.length)
		for (const price of prices) {
			expect(['month', 'year', '']).toContain(price.recurring_interval)
			for (const [code, minor] of Object.entries(price.unit_amounts)) {
				expect(code).toMatch(/^[A-Z]{3}$/)
				expect(price.tax_behavior).toBe(['USD', 'CAD'].includes(code) ? 'exclusive' : 'inclusive')
				expect(minor).toMatch(/^[0-9]+$/)
			}
		}
	})

	test('products carry the seats limit that ranks them: 1 individual, above 1 family', () => {
		const seats = Object.fromEntries(spec.products.map((p) => [p.key, p.features.seats]))
		expect(seats).toEqual({ puzzled_plus: '1', puzzled_plus_family: '4', puzzled_starter: '1' })
		for (const product of spec.products) expect(product.features.plus).toBe('true')
	})

	test('no price carries a trial until the Money trial notice is live', () => {
		const trials = Object.fromEntries(
			spec.products.flatMap((p) => p.prices).map((price) => [price.key, price.trial_days ?? 0]),
		)
		expect(Object.values(trials)).toEqual(Array(10).fill(0))
	})

	test('the starter is a one-time 3-day full Plus licence at the declared amounts', () => {
		const starter = spec.products.find((product) => product.key === 'puzzled_starter')
		expect(starter).toMatchObject({
			features: { plus: 'true', seats: '1' },
			licence: {
				scheme: 'sylphx-offline-ed25519-v1',
				plan: 'plus',
				token_product: 'puzzled',
				key: 'puzzled_plus',
				term: { unit: 'days', count: 3 },
			},
		})
		expect(starter?.prices.map(({ recurring_interval }) => recurring_interval)).toEqual(['', ''])
	})

	test('all 16 currencies have one key per plan and bill exactly ten months annually', () => {
		const offers = spec.products.flatMap(({ prices }) => prices)
		for (const lower of catalogue.currency_display.supported as string[]) {
			const currency = lower.toUpperCase()
			for (const product of spec.products) {
				const priced = product.prices.filter((price) => Object.hasOwn(price.unit_amounts, currency))
				expect(priced.length).toBe(product.licence ? 1 : 2)
				if (product.licence) continue
				const yearly = priced.find((price) => price.recurring_interval === 'year')
				const monthly = priced.find((price) => price.recurring_interval === 'month')
				expect(Number(yearly?.unit_amounts[currency])).toBe(
					Number(monthly?.unit_amounts[currency]) * 10,
				)
			}
			const expected: Record<string, number[]> = {
				USD: [500, 5000, 900, 9000, 300],
				EUR: [500, 5000, 900, 9000, 300],
				GBP: [500, 5000, 900, 9000, 300],
				HKD: [3800, 38000, 6800, 68000, 2800],
				TWD: [15800, 158000, 28800, 288000, 9800],
			}
			if (expected[currency])
				expect(
					offers.flatMap((price) =>
						price.unit_amounts[currency] ? [Number(price.unit_amounts[currency])] : [],
					),
				).toEqual(expected[currency])
		}
	})

	test('a licence cannot be attached to a recurring price', () => {
		const bad = structuredClone(catalogue)
		bad.products[0].licence = structuredClone(
			bad.products.find((p: (typeof bad.products)[number]) => p.id === 'puzzled_starter').licence,
		)
		expect(() => toSpec(bad)).toThrow(/licence on a recurring price/)
	})

	test('a price key Money would refuse is rejected', () => {
		const bad = structuredClone(catalogue)
		bad.plans[0].price_key = 'Plus-Monthly'
		expect(() => toSpec(bad)).toThrow(/not accepted/)
	})

	test('prices of one product must grant the same features', () => {
		const bad = structuredClone(catalogue)
		bad.plans[0].grants = { plus: 'true', seats: '2' }
		expect(() => toSpec(bad)).toThrow(/different features/)
	})
})
