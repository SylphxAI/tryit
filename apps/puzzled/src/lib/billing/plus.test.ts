import { describe, expect, test } from 'bun:test'
import { create } from '@bufbuild/protobuf'
import {
	GetSubscriptionResponseSchema,
	ListPlansResponseSchema,
} from '@/gen/connect/puzzled/v1/billing_pb'
import {
	checkoutConfirmed,
	currencyForLocale,
	currencyFractionDigits,
	formatMonthlyEquivalentPrice,
	formatPrice,
	formatTrialEnd,
	isOneTimePassPlan,
	isPlayLocked,
	isPlusRequiredError,
	minorUnitsToMajor,
	planCards,
	showsCurrentPlan,
	subscriptionView,
	trialBannerEndMs,
	trialEndDate,
	yearlySavingPercent,
} from './plus'

describe('Tryit Plus presentation', () => {
	test('nothing is locked while sales are closed or for a subscriber', () => {
		const game = { archive: true }
		expect(isPlayLocked({ salesOpen: false, entitled: false }, game)).toBe(false)
		expect(isPlayLocked({ salesOpen: true, entitled: true }, game)).toBe(false)
	})

	test('without Plus only a past day is locked up front; the api counts the free picks', () => {
		const access = { salesOpen: true, entitled: false }
		// Any game today opens on arrival; a fourth one is refused by GetDaily.
		expect(isPlayLocked(access, { archive: false })).toBe(false)
		expect(isPlayLocked(access, { archive: true })).toBe(true)
	})

	test('Connect refusal codes are recognised', () => {
		expect(isPlusRequiredError('[permission_denied] plus_required')).toBe(true)
		expect(isPlusRequiredError('plus_required_archive')).toBe(true)
		expect(isPlusRequiredError('future_puzzle_date')).toBe(false)
	})

	test('cards use the locale currency and fall back to dollars', () => {
		const plans = create(ListPlansResponseSchema, {
			plans: [
				{
					id: 'individual_monthly',
					interval: 'month',
					prices: [
						{ currency: 'usd', unitAmountMinor: BigInt(499) },
						{ currency: 'gbp', unitAmountMinor: BigInt(399) },
					],
				},
				{
					id: 'family_yearly',
					family: true,
					interval: 'year',
					prices: [{ currency: 'usd', unitAmountMinor: BigInt(6499) }],
				},
			],
		}).plans
		expect(currencyForLocale('en-GB')).toBe('gbp')
		expect(currencyForLocale('zh-HK')).toBe('hkd')
		expect(currencyForLocale('zh-TW')).toBe('twd')
		expect(currencyForLocale('ja')).toBe('jpy')
		expect(currencyForLocale('en-US')).toBe('usd')
		const cards = planCards(plans, 'gbp')
		expect(cards[0]).toEqual({
			id: 'individual_monthly',
			family: false,
			interval: 'month',
			currency: 'gbp',
			amountMinor: 399,
			trialDays: 0,
			accessDays: 0,
		})
		expect(cards[1].currency).toBe('usd')
		expect(formatPrice(399, 'gbp', 'en-GB')).toBe('£3.99')
		expect(currencyFractionDigits('jpy')).toBe(0)
		expect(currencyFractionDigits('krw')).toBe(0)
		expect(currencyFractionDigits('vnd')).toBe(0)
		expect(currencyFractionDigits('idr')).toBe(2)
		expect(minorUnitsToMajor(799, 'jpy')).toBe(799)
		expect(minorUnitsToMajor(6900, 'krw')).toBe(6900)
		expect(minorUnitsToMajor(79000, 'vnd')).toBe(79000)
		expect(minorUnitsToMajor(5900000, 'idr')).toBe(59000)
		expect(minorUnitsToMajor(499, 'usd')).toBe(4.99)
		expect(formatPrice(799, 'jpy', 'en-US')).toBe('¥799')
		expect(formatPrice(6900, 'krw', 'en-US')).toBe('₩6,900')
		expect(formatPrice(79000, 'vnd', 'en-US')).toBe('₫79,000')
		expect(formatPrice(5900000, 'idr', 'en-US')).toBe('IDR\u00a059,000')
		expect(formatPrice(0, 'usd', 'en-US')).toBe('$0')
		expect(formatPrice(0, 'idr', 'en-US')).toBe('IDR\u00a00')
		expect(formatPrice(2900, 'hkd', 'en-US')).toBe('HK$29')
		expect(formatPrice(2658, 'hkd', 'en-US')).toBe('HK$26.58')
		expect(formatPrice(9900, 'twd', 'en-US')).toBe('NT$99')
		expect(formatPrice(299, 'usd', 'en-US')).toBe('$2.99')
		expect(formatMonthlyEquivalentPrice(72900000, 'idr', 'en-US')).toBe('IDR\u00a060,750')
		expect(formatMonthlyEquivalentPrice(118900000, 'idr', 'en-US')).toBe('IDR\u00a099,083')
		expect(formatMonthlyEquivalentPrice(131900, 'twd', 'en-US')).toBe('NT$110')
		expect(formatMonthlyEquivalentPrice(31900, 'hkd', 'en-US')).toBe('HK$26.58')
		expect(formatMonthlyEquivalentPrice(2999, 'gbp', 'en-GB')).toBe('£2.50')
		expect(yearlySavingPercent(499, 3999)).toBe(33)
		expect(yearlySavingPercent(499, 6000)).toBe(null)
	})

	test('Taiwan prices distinguish NT$ from US$ and keep localized number formatting', () => {
		expect(formatPrice(9900, 'twd', 'zh-TW')).toBe('NT$99')
		expect(formatPrice(-131900, 'twd', 'zh-TW')).toBe('-NT$1,319')
		expect(formatMonthlyEquivalentPrice(131900, 'twd', 'zh-TW')).toBe('NT$110')
		expect(formatPrice(299, 'usd', 'zh-TW')).toBe('US$2.99')
	})

	test('a one-time pass keeps its interval and access term', () => {
		const plans = create(ListPlansResponseSchema, {
			plans: [
				{
					id: 'individual_once',
					interval: '',
					accessDays: 3,
					prices: [{ currency: 'usd', unitAmountMinor: BigInt(299) }],
				},
			],
		}).plans
		expect(planCards(plans, 'usd')[0]).toMatchObject({
			id: 'individual_once',
			interval: 'once',
			accessDays: 3,
			amountMinor: 299,
		})
		expect(isOneTimePassPlan('individual_once')).toBe(true)
		expect(isOneTimePassPlan('individual_monthly')).toBe(false)
		expect(isOneTimePassPlan('individual_yearly')).toBe(false)
		expect(isOneTimePassPlan('family_monthly')).toBe(false)
		expect(isOneTimePassPlan('family_yearly')).toBe(false)
		expect(isOneTimePassPlan(null)).toBe(false)
	})

	test('a reverse-trial viewer still sees the buy button; a subscriber sees the current plan', () => {
		expect(
			showsCurrentPlan({ salesOpen: true, entitled: true, trialEndsMs: 1_790_000_000_000 }),
		).toBe(false)
		expect(showsCurrentPlan({ salesOpen: true, entitled: true, trialEndsMs: null })).toBe(true)
		expect(showsCurrentPlan({ salesOpen: true, entitled: false })).toBe(false)
		expect(showsCurrentPlan(null)).toBe(false)
	})

	test('a trial plan carries its days and a real end date', () => {
		const plans = create(ListPlansResponseSchema, {
			plans: [
				{
					id: 'individual_yearly',
					interval: 'year',
					trialDays: 7,
					prices: [{ currency: 'usd', unitAmountMinor: BigInt(3999) }],
				},
			],
		}).plans
		expect(planCards(plans, 'usd')[0].trialDays).toBe(7)
		const now = new Date('2026-10-01T23:30:00Z')
		expect(trialEndDate(now, 7, 'en-US', 'UTC')).toBe('October 8, 2026')
		// A US evening viewer sees their own day, not the server's.
		expect(trialEndDate(new Date('2026-10-01T02:00:00Z'), 7, 'en-US', 'America/Los_Angeles')).toBe(
			'October 7, 2026',
		)
		expect(trialEndDate(now, 0, 'en-US')).toBe(null)
	})

	test('the reverse trial reads as its own source with a real end', () => {
		const view = subscriptionView(
			create(GetSubscriptionResponseSchema, {
				salesOpen: true,
				entitled: true,
				source: 'trial',
				trialEndsMs: BigInt(1_790_000_000_000),
			}),
		)
		expect(view).toMatchObject({ entitled: true, source: 'trial', trialEndsMs: 1_790_000_000_000 })
		const none = subscriptionView(create(GetSubscriptionResponseSchema, { source: 'none' }))
		expect(none.trialEndsMs).toBe(null)
	})

	test("subscription view carries Money's paid trial end", () => {
		const view = subscriptionView(
			create(GetSubscriptionResponseSchema, {
				source: 'plus',
				status: 'trialing',
				subscriptionTrialEndMs: BigInt(1_790_000_000_000),
			}),
		)
		expect(view.subscriptionTrialEndMs).toBe(1_790_000_000_000)
		const none = subscriptionView(create(GetSubscriptionResponseSchema, { source: 'plus' }))
		expect(none.subscriptionTrialEndMs).toBe(null)
	})

	test('payment recovery does not switch the active plan', () => {
		const recoveryUrl = 'https://invoice.stripe.com/i/synthetic'
		const view = subscriptionView(
			create(GetSubscriptionResponseSchema, {
				source: 'plus',
				planId: 'individual_monthly',
				entitled: true,
				pendingPlanChange: { paymentState: 'action_required', recoveryUrl },
			}),
		)
		expect(view.planId).toBe('individual_monthly')
		expect(view.pendingPlanChange).toMatchObject({ paymentState: 'action_required', recoveryUrl })
		expect(view.changeablePlanIds).toEqual([])
	})

	test('subscription view reads optional fields as null', () => {
		const view = subscriptionView(
			create(GetSubscriptionResponseSchema, { salesOpen: true, source: 'none' }),
		)
		expect(view).toMatchObject({ entitled: false, source: 'none', planId: null, family: null })
		const owner = subscriptionView(
			create(GetSubscriptionResponseSchema, {
				salesOpen: true,
				entitled: true,
				source: 'plus',
				planId: 'family_monthly',
				currentPeriodEndMs: BigInt(1000),
				family: { role: 'owner', inviteCode: 'ABCDEFGHJK', maxMembers: 4, members: [] },
			}),
		)
		expect(owner.periodEndMs).toBe(1000)
		expect(owner.family?.inviteCode).toBe('ABCDEFGHJK')
	})
})

describe('trial ending banner', () => {
	const DAY = 86_400_000
	const now = Date.UTC(2026, 9, 3, 12, 0, 0)
	const trial = (over: Partial<Parameters<typeof trialBannerEndMs>[0]> = {}) => ({
		status: 'trialing',
		cancelAtPeriodEnd: false,
		periodEndMs: now + 2 * DAY,
		...over,
	})

	test('shows in the last three days, boundary included', () => {
		expect(trialBannerEndMs(trial({ periodEndMs: now + 3 * DAY }), now)).toBe(now + 3 * DAY)
		expect(trialBannerEndMs(trial({ periodEndMs: now + 1 }), now)).toBe(now + 1)
	})

	test('stays hidden just over three days out and after the end', () => {
		expect(trialBannerEndMs(trial({ periodEndMs: now + 3 * DAY + 1 }), now)).toBeNull()
		expect(trialBannerEndMs(trial({ periodEndMs: now }), now)).toBeNull()
		expect(trialBannerEndMs(trial({ periodEndMs: now - DAY }), now)).toBeNull()
		expect(trialBannerEndMs(trial({ periodEndMs: null }), now)).toBeNull()
	})

	test("uses Money's trial end over the period end", () => {
		const sub = trial({ periodEndMs: now + 30 * DAY, subscriptionTrialEndMs: now + 2 * DAY })
		expect(trialBannerEndMs(sub, now)).toBe(now + 2 * DAY)
		const far = trial({ periodEndMs: now + 2 * DAY, subscriptionTrialEndMs: now + 10 * DAY })
		expect(trialBannerEndMs(far, now)).toBeNull()
	})

	test('stays hidden when not trialing or already cancelled', () => {
		expect(trialBannerEndMs(trial({ status: 'active' }), now)).toBeNull()
		expect(trialBannerEndMs(trial({ status: null }), now)).toBeNull()
		expect(trialBannerEndMs(trial({ cancelAtPeriodEnd: true }), now)).toBeNull()
	})

	test('the date is written in the viewer locale and time zone', () => {
		const end = Date.UTC(2026, 9, 5, 23, 30, 0)
		expect(formatTrialEnd(end, 'en-US', 'UTC')).toBe('October 5, 2026')
		expect(formatTrialEnd(end, 'en-GB', 'UTC')).toBe('5 October 2026')
		// 23:30 UTC is already the next day in Hong Kong.
		expect(formatTrialEnd(end, 'en-US', 'Asia/Hong_Kong')).toBe('October 6, 2026')
		expect(formatTrialEnd(end, 'zh-HK', 'Asia/Hong_Kong')).toBe('2026年10月6日')
	})
})

test('checkout success requires an own confirmed subscription, not a return URL or free trial', () => {
	const view = subscriptionView(
		create(GetSubscriptionResponseSchema, { entitled: true, source: 'plus', status: 'active' }),
	)
	expect(checkoutConfirmed(view)).toBe(true)
	expect(checkoutConfirmed({ ...view, status: 'trialing' })).toBe(true)
	expect(checkoutConfirmed(null)).toBe(false)
	expect(checkoutConfirmed({ ...view, entitled: false })).toBe(false)
	expect(checkoutConfirmed({ ...view, source: 'trial' })).toBe(false)
	expect(checkoutConfirmed({ ...view, source: 'family' })).toBe(false)
	expect(checkoutConfirmed({ ...view, status: null })).toBe(false)
})
