/**
 * Tryit Plus presentation rules. The Rust api decides access (Connect
 * `PuzzleService` refuses with `plus_required` once a player's three free
 * picks for the day are used, and `plus_required_archive` for a past day);
 * these helpers only choose what the page shows, from the same facts.
 */

import type {
	GetSubscriptionResponse,
	ListPlansResponse,
} from '@/gen/connect/puzzled/v1/billing_pb'

/** What a page needs to know about the viewer and the store. */
export type PlusAccess = {
	/** Tryit Plus is on sale. False: nothing is sold and nothing is locked. */
	salesOpen: boolean
	/** The viewer may play every game and the archive. */
	entitled: boolean
	/** The free reverse trial runs until this time (epoch ms); null when none runs. */
	trialEndsMs?: number | null
}

export const OPEN_ACCESS: PlusAccess = { salesOpen: false, entitled: false }

/**
 * Is this day locked for the viewer before any puzzle read? Only a past day is:
 * today every game opens until the player's free picks are used, and only the
 * api knows that count, so a fourth game is shown locked when GetDaily refuses
 * it (`plus_required`). Mirrors `billing_access::policy::play_access`.
 */
export function isPlayLocked(access: PlusAccess, input: { archive: boolean }): boolean {
	if (!access.salesOpen || access.entitled) return false
	return input.archive
}

/** Connect error messages that mean "Tryit Plus needed". */
export function isPlusRequiredError(message: string | undefined | null): boolean {
	return Boolean(message && /plus_required/.test(message))
}

export type PlanId =
	| 'individual_monthly'
	| 'individual_yearly'
	| 'individual_once'
	| 'family_monthly'
	| 'family_yearly'

/** Does this plan grant a one-time non-renewing pass rather than a recurring subscription? */
export function isOneTimePassPlan(planId: PlanId | null | undefined): boolean {
	return planId === 'individual_once'
}

const LOCALE_DEFAULT_CURRENCY: Record<string, string> = {
	'en-gb': 'gbp',
	'zh-hk': 'hkd',
	'zh-tw': 'twd',
	ja: 'jpy',
	'ja-jp': 'jpy',
}

/** Currency inferred from a locale tag when no country header is present. */
export function currencyForLocale(locale: string): string {
	const normalized = locale.trim().toLowerCase()
	if (LOCALE_DEFAULT_CURRENCY[normalized]) return LOCALE_DEFAULT_CURRENCY[normalized]
	const [, region] = normalized.split('-')
	if (region === 'gb') return 'gbp'
	if (region === 'hk') return 'hkd'
	if (region === 'tw') return 'twd'
	if (region === 'jp') return 'jpy'
	return 'usd'
}

export type PlanCard = {
	id: PlanId
	family: boolean
	interval: 'month' | 'year' | 'once'
	currency: string
	/** Minor units, tax included. */
	amountMinor: number
	/** Free trial days before the first charge; 0 when none. */
	trialDays: number
	/** Days a one-time licence pass grants access; 0 for other plans. */
	accessDays: number
}

/** Plan cards in one currency; a plan without a price in it is left out. */
export function planCards(plans: ListPlansResponse['plans'], currency: string): PlanCard[] {
	const cards: PlanCard[] = []
	for (const plan of plans) {
		const price =
			plan.prices.find((p) => p.currency === currency) ??
			plan.prices.find((p) => p.currency === 'usd')
		if (!price) continue
		cards.push({
			id: plan.id as PlanId,
			family: plan.family,
			interval: plan.interval === 'year' ? 'year' : plan.interval === 'month' ? 'month' : 'once',
			currency: price.currency,
			amountMinor: Number(price.unitAmountMinor),
			trialDays: plan.trialDays,
			accessDays: plan.accessDays,
		})
	}
	return cards
}

/** Zero-decimal currencies per Stripe and Sylphx Money (IDR & TWD remain 2 decimals). */
const ZERO_DECIMAL_CURRENCIES = new Set(['JPY', 'KRW', 'VND'])

/** Currencies where fractional cents/sen are never displayed on pricing UI surfaces. */
const WHOLE_UNIT_DISPLAY_CURRENCIES = new Set(['JPY', 'KRW', 'VND', 'IDR', 'TWD'])

/** Minor-unit decimal digits per Stripe / Sylphx Money (0 for JPY/KRW/VND, 2 otherwise). */
export function currencyFractionDigits(currency: string): number {
	return ZERO_DECIMAL_CURRENCIES.has(currency.trim().toUpperCase()) ? 0 : 2
}

/** Convert integer minor units into major currency units for Intl formatting and analytics values. */
export function minorUnitsToMajor(amountMinor: number, currency: string): number {
	const digits = currencyFractionDigits(currency)
	return digits === 0 ? amountMinor : amountMinor / 10 ** digits
}

function formatMajorPrice(
	major: number,
	currency: string,
	locale: string,
	fractionDigits: 0 | 2,
): string {
	const formatter = new Intl.NumberFormat(locale, {
		style: 'currency',
		currency,
		minimumFractionDigits: fractionDigits,
		maximumFractionDigits: fractionDigits,
	})
	if (currency !== 'TWD') return formatter.format(major)
	// The default TWD symbol may be a bare dollar sign. Disambiguate it
	// without changing the locale-specific number or symbol placement.
	return formatter
		.formatToParts(major)
		.map(({ type, value }) => (type === 'currency' && value === '$' ? 'NT$' : value))
		.join('')
}

/** Format minor units as a price in the viewer's locale without redundant whole-unit decimals. */
export function formatPrice(amountMinor: number, currency: string, locale: string): string {
	const upper = currency.trim().toUpperCase()
	const wholeCurrency = WHOLE_UNIT_DISPLAY_CURRENCIES.has(upper)
	const major = minorUnitsToMajor(amountMinor, upper)
	const fractionDigits: 0 | 2 =
		wholeCurrency || currencyFractionDigits(upper) === 0 || amountMinor % 100 === 0 ? 0 : 2
	return formatMajorPrice(wholeCurrency ? Math.round(major) : major, upper, locale, fractionDigits)
}

/** Format the annualized monthly equivalent of a yearly price in the viewer's locale. */
export function formatMonthlyEquivalentPrice(
	yearlyMinor: number,
	currency: string,
	locale: string,
): string {
	const upper = currency.trim().toUpperCase()
	if (WHOLE_UNIT_DISPLAY_CURRENCIES.has(upper)) {
		return formatMajorPrice(
			Math.round(minorUnitsToMajor(yearlyMinor, upper) / 12),
			upper,
			locale,
			0,
		)
	}
	return formatPrice(Math.round(yearlyMinor / 12), upper, locale)
}

/** Whole-number saving of a yearly price against twelve monthly payments. */
export function yearlySavingPercent(monthlyMinor: number, yearlyMinor: number): number | null {
	if (monthlyMinor <= 0 || yearlyMinor <= 0) return null
	const saving = Math.round((1 - yearlyMinor / (monthlyMinor * 12)) * 100)
	return saving > 0 ? saving : null
}

/** A stable view of GetSubscription for the settings page. */
export type SubscriptionView = {
	salesOpen: boolean
	entitled: boolean
	source: 'none' | 'plus' | 'family' | 'trial'
	trialEndsMs: number | null
	planId: PlanId | null
	status: string | null
	periodEndMs: number | null
	/** Own subscription's paid trial end (Money's trial_end_time), when it has one. */
	subscriptionTrialEndMs: number | null
	cancelAtPeriodEnd: boolean
	changeablePlanIds: string[]
	immediateUpgradePlanIds: string[]
	pendingPlanChange: { paymentState: string; recoveryUrl: string } | null
	scheduledPlanChange: { planId: string; effectiveAtMs: number } | null
	family: {
		role: 'owner' | 'member'
		inviteCode: string | null
		maxMembers: number
		members: { userId: string; displayName: string; owner: boolean }[]
	} | null
}

export function subscriptionView(res: GetSubscriptionResponse): SubscriptionView {
	const source =
		res.source === 'plus' || res.source === 'family' || res.source === 'trial' ? res.source : 'none'
	return {
		salesOpen: res.salesOpen,
		entitled: res.entitled,
		source,
		trialEndsMs: Number(res.trialEndsMs) || null,
		// Unset optional fields read as their zero value.
		planId: (res.planId || null) as PlanId | null,
		status: res.status || null,
		periodEndMs: Number(res.currentPeriodEndMs) || null,
		subscriptionTrialEndMs: Number(res.subscriptionTrialEndMs) || null,
		cancelAtPeriodEnd: res.cancelAtPeriodEnd,
		changeablePlanIds: res.changeablePlanIds,
		immediateUpgradePlanIds: res.immediateUpgradePlanIds,
		pendingPlanChange: res.pendingPlanChange ?? null,
		scheduledPlanChange: res.scheduledPlanChange
			? {
					planId: res.scheduledPlanChange.planId,
					effectiveAtMs: Number(res.scheduledPlanChange.effectiveAtMs),
				}
			: null,
		family: res.family
			? {
					role: res.family.role === 'owner' ? 'owner' : 'member',
					inviteCode: res.family.inviteCode || null,
					maxMembers: res.family.maxMembers,
					members: res.family.members.map((m) => ({
						userId: m.userId,
						displayName: m.displayName,
						owner: m.owner,
					})),
				}
			: null,
	}
}

/**
 * The day a trial ends and the first charge happens: `trialDays` whole days
 * after `now`, formatted for the viewer in `timeZone` (the viewer's own; the
 * client passes none). Null when the plan has no trial.
 */
export function trialEndDate(
	now: Date,
	trialDays: number,
	locale: string,
	timeZone?: string,
): string | null {
	if (trialDays <= 0) return null
	const end = new Date(now.getTime() + trialDays * 86_400_000)
	return new Intl.DateTimeFormat(locale, { dateStyle: 'long', timeZone }).format(end)
}

/**
 * Does the buy button give way to "Current plan"? Only for a paid
 * subscription; a reverse-trial viewer is entitled but can still buy.
 */
export function showsCurrentPlan(access: PlusAccess | null | undefined): boolean {
	return Boolean(access?.entitled) && !access?.trialEndsMs
}

/** The banner shows in the last three days of a paid trial. */
export const TRIAL_BANNER_WINDOW_MS = 3 * 86_400_000

/**
 * When the "trial ends" banner applies, the trial's end (epoch ms), else null.
 * Only a trialing subscription that will still convert: nothing once the
 * viewer has cancelled, more than three days out, or after the end. The end is
 * Money's trial end; a row without one falls back to the period end, which
 * equals it while `trialing`.
 */
export function trialBannerEndMs(
	sub: {
		status: string | null
		cancelAtPeriodEnd: boolean
		periodEndMs: number | null
		subscriptionTrialEndMs?: number | null
	},
	nowMs: number,
): number | null {
	const endMs = sub.subscriptionTrialEndMs || sub.periodEndMs
	if (sub.status !== 'trialing' || sub.cancelAtPeriodEnd || !endMs) return null
	const left = endMs - nowMs
	return left > 0 && left <= TRIAL_BANNER_WINDOW_MS ? endMs : null
}

/** The end date in the viewer's locale and time zone (the client passes no zone: the browser's own). */
export function formatTrialEnd(endMs: number, locale: string, timeZone?: string): string {
	return new Intl.DateTimeFormat(locale, { dateStyle: 'long', timeZone }).format(new Date(endMs))
}

/** A checkout return is confirmed only by the buyer's own live Money subscription. */
export function checkoutConfirmed(view: SubscriptionView | null): boolean {
	return Boolean(
		view?.entitled &&
			view.source === 'plus' &&
			(view.status === 'active' || view.status === 'trialing'),
	)
}
