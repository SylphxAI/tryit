import { checkoutEntrySurface } from './checkout-entry-surface'
import { bindSignalCheckout, captureSignalTouch, cookieConsent } from './consent'

let measurementId: string | undefined

export function setCheckoutMeasurementId(value: string | null) {
	measurementId = value ?? undefined
}

export function bindCheckoutSignal(checkoutSessionId: string, memberId?: string) {
	return bindSignalCheckout(checkoutSessionId, memberId, measurementId)
}

/** Only Money's own campaign metadata crosses the billing RPC. */
export function checkoutSignalHeaders(trigger?: string): Record<string, string> {
	const { signals } = cookieConsent()
	const headers: Record<string, string> = {
		'x-puzzled-signal-consent': [
			signals.analytics_storage,
			signals.ad_storage,
			signals.ad_user_data,
			signals.ad_personalization,
		].join(','),
	}
	if (signals.analytics_storage === 'denied') return headers
	try {
		const surface = checkoutEntrySurface(trigger)
		if (surface) headers['x-puzzled-entry-surface'] = surface
		const { utm_source, utm_medium, utm_campaign, utm_term, utm_content, gclid, gbraid, wbraid } =
			captureSignalTouch()
		const snapshot = {
			utm_source,
			utm_medium,
			utm_campaign,
			utm_term,
			utm_content,
			gclid,
			gbraid,
			wbraid,
		}
		const json = JSON.stringify(snapshot)
		// ASCII-safe wire encoding, including international campaign tags.
		const binary = Array.from(new TextEncoder().encode(json), (byte) =>
			String.fromCharCode(byte),
		).join('')
		const encoded = btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '')
		if (encoded.length <= 6144) headers['x-puzzled-signal-attribution'] = encoded
	} catch {
		// Measurement can never block payment.
	}
	return headers
}
