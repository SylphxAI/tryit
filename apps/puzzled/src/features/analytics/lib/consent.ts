import {
	createSignalBrowser,
	resolveEffectiveConsent,
	type SignalConsentChoice,
} from '@sylphx/sdk/signal'
import { CONSENT_KEY, CONSENT_VERSION_KEY, SIGNAL_STORAGE_KEY } from '@/lib/storage-keys'

export type SignalStream = { apiKey: string; baseUrl: string }
export type ConsentContext = {
	region: 'EEA' | 'ROW'
	gpc: boolean
	optOutMarket?: boolean
	stream?: SignalStream
}
const EVENT = 'consent-change'
const TOUCH_KEY = `${SIGNAL_STORAGE_KEY}.touch`
export const CHECKOUT_QUOTE_KEY = 'puzzled:ads:checkout-quote'
/**
 * The cookie-consent version every new save records. In opt-in regions (including
 * unknown regions), Meta (Pixel and fbc/fbp in the Events binding) needs a saved grant
 * at or after META_CONSENT_VERSION; an older grant keeps Google as it was and
 * leaves Meta off until re-confirmed in Cookie settings. No banner is re-shown.
 */
export const CONSENT_VERSION = '2026-11-27'
const META_CONSENT_VERSION = '2026-11-27'
let context: ConsentContext | null = null
let localDenial = false
let browser: ReturnType<typeof createSignalBrowser> | undefined
let streaming = false
let signalMember: string | undefined
let lastRoute: string | null | undefined

function storedChoice(): SignalConsentChoice | null | undefined {
	try {
		const value = window.localStorage.getItem(CONSENT_KEY)
		return value === null || value === 'granted' || value === 'analytics_only' ? value : 'denied'
	} catch {
		return undefined
	}
}

export function cookieConsent() {
	const gpc =
		context?.gpc === true ||
		(typeof navigator !== 'undefined' && Reflect.get(navigator, 'globalPrivacyControl') === true)
	const choice = storedChoice()
	const signals = resolveEffectiveConsent({
		region: context?.region,
		gpc,
		storedChoice:
			!context || localDenial || choice === undefined ? 'denied' : (choice ?? undefined),
	})
	return {
		signals,
		gpc,
		ready: context !== null,
		storageAvailable: context !== null && choice !== undefined,
		prompt: context?.region === 'EEA' && !gpc && !localDenial && choice === null,
		analytics: signals.analytics_storage === 'granted',
		marketing: signals.ad_storage === 'granted',
		unanswered: choice === null && !localDenial,
		explicit: choice === 'granted' || choice === 'analytics_only',
		optOutMarket: context?.region === 'ROW' && context.optOutMarket === true,
	}
}

export function hasAnalyticsConsent(): boolean {
	return cookieConsent().analytics
}

/** Linking a shared-result visit to a player still requires affirmative consent. */
export function hasExplicitAnalyticsConsent(): boolean {
	const consent = cookieConsent()
	return consent.analytics && consent.explicit
}

export function canStoreMarketing(): boolean {
	const consent = cookieConsent()
	return consent.marketing && consent.explicit
}

function savedConsentVersion(): string | null {
	try {
		return window.localStorage.getItem(CONSENT_VERSION_KEY)
	} catch {
		return null
	}
}

/**
 * Minor hook, fail closed: true for an account flagged under 18 (via support
 * or legal). No account carries an age signal today, so nothing sets it yet;
 * when Auth or the account exposes one, set it here and Meta stays off.
 */
let accountUnder18 = false

export function setAccountUnder18(flagged: boolean): void {
	accountUnder18 = flagged
}

/** Meta requires an explicit current grant in every region. */
export function canUseMeta(): boolean {
	const { signals, gpc } = cookieConsent()
	if (gpc || accountUnder18 || !context) return false
	if (signals.ad_storage !== 'granted' || signals.ad_user_data !== 'granted') return false
	const version = savedConsentVersion()
	return (
		canStoreMarketing() &&
		version !== null &&
		/^\d{4}-\d{2}-\d{2}$/.test(version) &&
		version >= META_CONSENT_VERSION
	)
}

export function notifyConsentChange(): void {
	window.dispatchEvent(new Event(EVENT))
}

function resetBrowser() {
	browser?.dispose()
	browser = undefined
	streaming = false
	signalMember = undefined
	lastRoute = undefined
}

let landingHref: string | null = null

/**
 * Hold the landing address in memory only, until consent context is known, so
 * an ad visitor who navigates before /api/consent-context resolves keeps the
 * landing click ids and UTMs. The SDK still decides what it may persist.
 */
export function rememberLanding(href: string): void {
	landingHref ??= href
}

/** One SDK capture against the landing address, restored synchronously. */
function captureLanding() {
	const href = landingHref
	landingHref = null
	if (!href || !browser) return
	const { location, history } = window
	const here = location.href
	const landing = new URL(href, here)
	if (landing.origin !== new URL(here).origin || landing.href === here) return
	for (const key of ['s', 'session_id', 'checkout_session_id']) landing.searchParams.delete(key)
	const state = history.state
	try {
		history.replaceState(state, '', landing.href)
		browser.capture()
	} finally {
		history.replaceState(state, '', here)
	}
}

export function canIngestSignal(consent = cookieConsent()): boolean {
	return consent.analytics && (consent.explicit || consent.optOutMarket)
}

function syncBrowser() {
	const consent = cookieConsent()
	// A refusal or GPC discards the remembered landing; nothing was persisted.
	if (context && (consent.gpc || storedChoice() === 'denied')) landingHref = null
	if (!context || !consent.analytics) {
		resetBrowser()
		if (context) {
			try {
				window.localStorage.removeItem(TOUCH_KEY)
			} catch {
				// Refusal still suppresses collection when storage is unavailable.
			}
		}
		return
	}
	// Checkout can still capture a touch without enabling browser ingestion.
	const stream = canIngestSignal(consent) ? context.stream : undefined
	if (browser && streaming !== Boolean(stream)) resetBrowser()
	if (browser) return
	browser = createSignalBrowser({
		region: context.region,
		gpc: context.gpc,
		storageKey: SIGNAL_STORAGE_KEY,
		getMetaConsent: () => (canUseMeta() ? 'granted' : undefined),
		session: { resetAtMidnightTimeZone: 'Asia/Hong_Kong' },
		ingest: stream && {
			...stream,
			linkAnonymousForErasure: true,
			fetch: ((input, init) => {
				if (!canIngestSignal()) return Promise.reject(new Error('Signal consent unavailable'))
				return fetch(input, { ...init, signal: AbortSignal.timeout(10_000) })
			}) as typeof fetch,
		},
	})
	streaming = Boolean(stream)
	captureLanding()
}

export function setConsentContext(value: ConsentContext | null): void {
	resetBrowser()
	context = value
	if (!value) landingHref = null
	if (value) {
		// Migrate affirmative choices without upgrading analytics-only grants.
		try {
			const storage = window.localStorage
			if (storage.getItem(CONSENT_KEY) === null) {
				const analytics = storage.getItem('puzzled:consent:cookie')
				const marketing = storage.getItem('puzzled:consent:marketing')
				if (analytics !== null || marketing !== null) {
					storage.setItem(
						CONSENT_KEY,
						analytics === 'accepted'
							? marketing === 'accepted'
								? 'granted'
								: 'analytics_only'
							: 'denied',
					)
				}
			}
		} catch {
			// If an old choice cannot be carried forward, do not assume ROW consent.
			localDenial = true
		}
	}
	if (typeof window !== 'undefined') notifyConsentChange()
}

export function captureSignalTouch() {
	try {
		syncBrowser()
		return browser?.capture() ?? {}
	} catch {
		return {}
	}
}

/** One view per committed public-route visit; query-only updates are not visits. */
export function trackSignalPage(path: string | null): void {
	try {
		syncBrowser()
		if (!browser || !streaming || lastRoute === path) return
		lastRoute = path
		if (!path) return
		void browser.track({ eventName: 'landing_view', properties: { path } }).catch(() => {})
	} catch {
		// Measurement must never interrupt navigation.
	}
}

/**
 * A funnel stage uses the same Signal consent gate as page views.
 * Callers pass already-allowlisted properties (see signal-stages.ts).
 */
export function trackSignalEvent(
	eventName: string,
	properties: Record<string, string | number | boolean>,
	options: { eventId?: string; numericValue?: number } = {},
): boolean {
	try {
		syncBrowser()
		if (!browser || !streaming) return false
		void browser
			.track({
				eventName,
				eventId: options.eventId,
				properties,
				numericValue: options.numericValue,
			})
			.catch(() => {})
		return true
	} catch {
		return false
	}
}

/** Keep the SDK-managed tab session when a guest becomes a verified member. */
function setSignalMember(sdk: ReturnType<typeof createSignalBrowser>, memberId?: string): boolean {
	if (memberId === signalMember) return true
	if (signalMember !== undefined) resetSignalIdentity()
	if (memberId && !sdk.identify(memberId)) return false
	signalMember = memberId
	return true
}

export function identifySignalMember(memberId: string): boolean {
	if (!canIngestSignal()) return false
	try {
		syncBrowser()
		return Boolean(browser && streaming && setSignalMember(browser, memberId))
	} catch {
		return false
	}
}

export function resetSignalIdentity(): void {
	browser?.reset()
	signalMember = undefined
	lastRoute = undefined
}

/** Await the only attribution writer before navigating. An unavailable measurement
 * endpoint cannot strand or retry a Money checkout. */
export async function bindSignalCheckout(id: string, memberId?: string, gaMeasurementId?: string) {
	const stream = context?.stream
	if (!stream || !/^chk[-_][A-Za-z0-9_-]+$/.test(id) || !canIngestSignal()) return
	try {
		syncBrowser()
		const sdk = browser
		if (!sdk || !streaming) return
		if (!setSignalMember(sdk, memberId)) return
		const signal = AbortSignal.timeout(750)
		const expired = new Promise<false>((resolve) => {
			signal.addEventListener('abort', () => resolve(false), { once: true })
		})
		const eligible = () =>
			!signal.aborted && sdk === browser && signalMember === memberId && canIngestSignal()
		// A successful SDK receipt, not a caller-supplied identity, authorizes the binding.
		if (
			!(await Promise.race([sdk.track({ eventName: 'checkout_handoff' }), expired])) ||
			!eligible()
		)
			return
		await Promise.race([
			sdk.bindCheckoutAttribution(
				{ checkoutSessionId: id },
				{
					...stream,
					bindingMode: 'managed-only',
					gaMeasurementId,
					pageLocation: new URL('/pricing', window.location.href),
					signal,
					fetch: ((input, init) => {
						if (!eligible()) throw new Error('Signal consent unavailable')
						return fetch(input, init)
					}) as typeof fetch,
				},
			),
			expired,
		])
	} catch {
		// Money already created the checkout. Always let the buyer continue.
	}
}

export function onConsentChange(callback: () => void): () => void {
	if (typeof window === 'undefined') return () => {}
	window.addEventListener(EVENT, callback)
	return () => window.removeEventListener(EVENT, callback)
}

/** Resolve consent for a just-observed action without backfilling after a later opt-in. */
export function withVisitAnalyticsConsent(send: () => void): (() => void) | undefined {
	if (typeof window === 'undefined') return
	const initial = cookieConsent()
	if (initial.gpc || (!initial.explicit && !initial.unanswered)) return
	const allowsStart = (consent: ReturnType<typeof cookieConsent>) =>
		consent.ready &&
		consent.analytics &&
		!consent.gpc &&
		(initial.explicit ? consent.explicit : consent.unanswered && consent.optOutMarket)
	if (initial.ready) {
		if (allowsStart(initial)) send()
		return
	}
	// Cold play can finish loading before the regional consent context.
	let cancelled = false
	const stop = onConsentChange(() => {
		stop()
		// Failure or a choice change before initialization cancels the attempt.
		if (!allowsStart(cookieConsent())) return
		// Let ConsentRuntime finish synchronizing the tag in this notification.
		queueMicrotask(() => {
			if (!cancelled && allowsStart(cookieConsent())) send()
		})
	})
	return () => {
		cancelled = true
		stop()
	}
}

export function saveCookieChoice(choice: SignalConsentChoice): void {
	const consent = cookieConsent()
	if (!context || (choice !== 'denied' && (consent.gpc || !consent.storageAvailable))) return
	try {
		window.localStorage.setItem(CONSENT_KEY, choice)
		window.localStorage.setItem(CONSENT_VERSION_KEY, CONSENT_VERSION)
		localDenial = false
	} catch {
		if (choice === 'denied') localDenial = true
	}
	if (choice === 'denied') {
		try {
			window.localStorage.removeItem(CHECKOUT_QUOTE_KEY)
		} catch {
			// Non-essential storage may be blocked.
		}
	}
	// Clear stored IDs on refusal/downgrade even if no route is tracking.
	captureSignalTouch()
	notifyConsentChange()
}
