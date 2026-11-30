import { getRequestEvent } from 'solid-js/web'
import type { Locale } from '@/lib/i18n/config'

export async function readUnlockPrices(locale: Locale) {
	'use server'
	const event = getRequestEvent()
	if (!event) return { cards: [], currency: undefined, familyMax: 0, showFreeWeek: false }
	event.response.headers.set('Cache-Control', 'private, no-store')
	const { env } = await import('@/lib/env')
	const { headers } = event.request
	const { readBillingPlans } = await import('@/lib/api/request-billing')
	const { individualUnlockPlans, loadPricingPlans, selectPricingPlans } = await import(
		'@/features/plus/lib/pricing-plans'
	)
	const plans = await loadPricingPlans((timeoutMs) => readBillingPlans(headers, timeoutMs))
	const { cards } = selectPricingPlans(plans, headers, locale)
	return {
		cards: individualUnlockPlans(cards),
		familyMax: cards.some((card) => card.family) ? plans?.familyMaxMembers || 4 : 0,
		showFreeWeek:
			plans?.salesOpen === true && env.PUZZLED_REVERSE_TRIAL?.trim().toLowerCase() === 'on',
		currency: cards.find((card) => !card.family)?.currency,
	}
}
