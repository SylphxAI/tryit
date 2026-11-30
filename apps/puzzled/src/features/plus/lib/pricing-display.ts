import type { PlanCard } from '@/lib/billing/plus'

/** Only promise two months free when Money currently publishes that exact offer. */
export function hasTwoMonthsFree(monthly?: PlanCard, yearly?: PlanCard): boolean {
	return Boolean(
		monthly &&
			yearly &&
			monthly.amountMinor > 0 &&
			monthly.currency === yearly.currency &&
			yearly.amountMinor === monthly.amountMinor * 10,
	)
}

/** Show only the basis of the selected Money price. HK has no VAT/GST label. */
export function priceTaxNote(card: PlanCard) {
	if (card.currency === 'hkd') return undefined
	if (card.taxBehavior === 'exclusive') return 'taxExclusive'
	if (card.taxBehavior === 'inclusive') return 'taxInclusive'
}
