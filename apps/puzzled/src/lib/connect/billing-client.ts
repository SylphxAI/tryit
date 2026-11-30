/**
 * BillingService browser client (Tryit Plus). The api owns every decision;
 * these calls only start a checkout, open the Sylphx Money billing portal, or change the
 * account's own subscription and family.
 */
import { create } from '@bufbuild/protobuf'
import { createClient } from '@connectrpc/connect'
import { bindCheckoutSignal, checkoutSignalHeaders } from '@/features/analytics/lib/checkout-signal'
import {
	BillingService,
	CancelSubscriptionRequestSchema,
	ChangePlanRequestSchema,
	ClaimCheckoutRequestSchema,
	CreateCheckoutRequestSchema,
	CreatePortalRequestSchema,
	JoinFamilyRequestSchema,
	LeaveFamilyRequestSchema,
	type PlanChangeTiming,
	PreviewPlanChangeRequestSchema,
	RemoveFamilyMemberRequestSchema,
	ResetFamilyInviteRequestSchema,
	ResumeSubscriptionRequestSchema,
	UndoPlanChangeRequestSchema,
} from '@/gen/connect/puzzled/v1/billing_pb'
import { getConnectTransport } from './transport'

function client() {
	return createClient(BillingService, getConnectTransport())
}

export async function startCheckout(
	planId: string,
	locale: string,
	currency: string,
	immediateSupplyConsent: boolean,
	returnTo?: string,
	checkoutTrigger?: string,
) {
	const headers = checkoutSignalHeaders(checkoutTrigger)
	if (returnTo) headers['x-puzzled-return-to'] = returnTo
	const res = await client().createCheckout(
		create(CreateCheckoutRequestSchema, { planId, locale, currency, immediateSupplyConsent }),
		Object.keys(headers).length > 0 ? { headers } : undefined,
	)
	await bindCheckoutSignal(res.checkoutSessionId, res.signalMemberId || undefined)
	return res.url
}

export { CHECKOUT_CLAIM_COOKIE } from '@/lib/billing/checkout-claim-cookie'

export async function claimCheckout(checkoutSessionId = '', locale = '') {
	const res = await client().claimCheckout(
		create(ClaimCheckoutRequestSchema, { checkoutSessionId, locale }),
	)
	return res.claimed
}

export async function openPortal(locale: string) {
	return (await client().createPortal(create(CreatePortalRequestSchema, { locale }))).url
}

export async function cancelSubscription() {
	const res = await client().cancelSubscription(create(CancelSubscriptionRequestSchema, {}))
	return { accessEndsAtMs: Number(res.accessEndsAtMs) }
}

export async function resumeSubscription() {
	await client().resumeSubscription(create(ResumeSubscriptionRequestSchema, {}))
}

export async function joinFamily(inviteCode: string) {
	await client().joinFamily(create(JoinFamilyRequestSchema, { inviteCode }))
}

export async function leaveFamily() {
	await client().leaveFamily(create(LeaveFamilyRequestSchema, {}))
}

export async function removeFamilyMember(memberHandle: string) {
	await client().removeFamilyMember(
		create(RemoveFamilyMemberRequestSchema, { userId: memberHandle }),
	)
}

export async function resetFamilyInvite() {
	return (await client().resetFamilyInvite(create(ResetFamilyInviteRequestSchema, {}))).inviteCode
}

export async function previewPlan(planId: string, timing: PlanChangeTiming) {
	return client().previewPlanChange(create(PreviewPlanChangeRequestSchema, { planId, timing }))
}

export async function changePlan(
	planId: string,
	requestId: string,
	timing: PlanChangeTiming,
	quoteToken: string,
) {
	return client().changePlan(
		create(ChangePlanRequestSchema, { planId, requestId, timing, quoteToken }),
	)
}

export async function undoPlan(requestId: string) {
	await client().undoPlanChange(create(UndoPlanChangeRequestSchema, { requestId }))
}
