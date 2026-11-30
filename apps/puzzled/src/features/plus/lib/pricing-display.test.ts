import { expect, test } from 'bun:test'
import type { PlanCard } from '@/lib/billing/plus'
import { locales } from '@/lib/i18n/config'
import { createTranslator } from '@/lib/i18n/translate'
import { priceTaxNote } from './pricing-display'

const card: PlanCard = {
	id: 'individual_monthly',
	family: false,
	interval: 'month',
	currency: 'usd',
	amountMinor: 500,
	taxBehavior: 'exclusive',
	trialDays: 0,
	accessDays: 0,
}

const cases = [
	['usd', 'exclusive', 'taxExclusive'],
	['cad', 'exclusive', 'taxExclusive'],
	['gbp', 'inclusive', 'taxInclusive'],
	['eur', 'inclusive', 'taxInclusive'],
	['aud', 'inclusive', 'taxInclusive'],
	['nzd', 'inclusive', 'taxInclusive'],
	['jpy', 'inclusive', 'taxInclusive'],
	['hkd', 'inclusive', 'taxNone'],
] as const

test('all locales disclose the selected Money tax treatment without guessing missing data', () => {
	for (const locale of locales) {
		const t = createTranslator(locale)
		for (const [currency, taxBehavior, label] of cases) {
			expect(priceTaxNote({ ...card, currency, taxBehavior })).toBe(label)
			expect(t.has(`plus.pricing.${label}`)).toBe(true)
		}
	}
	expect(priceTaxNote({ ...card, currency: 'hkd', taxBehavior: '' })).toBeUndefined()
})
