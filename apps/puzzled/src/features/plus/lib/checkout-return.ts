import { hasAnalyticsConsent } from '@/features/analytics/lib/consent'
import { clearCheckoutQuote, trackCheckoutTrialStart } from '@/features/analytics/lib/google-tag'

/**
 * Clean up the transient browser checkout quote after a settled purchase.
 * Revenue attribution is strictly server-attested via Money/Signal/CAPI (§8.1);
 * browser code never self-reports Purchase or Ads conversion events.
 */
export function reportCheckoutReturn() {
	clearCheckoutQuote()
}

/** Separate from settled revenue attribution; a trial never represents a charge. */
export function reportCheckoutTrial(sessionId: string) {
	if (hasAnalyticsConsent()) trackCheckoutTrialStart({ sessionId })
}
