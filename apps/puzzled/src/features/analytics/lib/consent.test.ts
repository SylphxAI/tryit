import { afterEach, expect, test } from 'bun:test'
import { resolveEffectiveConsent } from '@sylphx/sdk/signal'
import { startCheckout } from '@/lib/connect/billing-client'
import { resetConnectTransportCache } from '@/lib/connect/transport'
import { buildCsp } from '@/lib/csp'
import { signalStreamConfig } from '@/lib/signal-config'
import { CONSENT_KEY, CONSENT_VERSION_KEY, SIGNAL_STORAGE_KEY } from '@/lib/storage-keys'
import { GET } from '@/routes/api/consent-context'
import { checkoutSignalHeaders, setCheckoutMeasurementId } from './checkout-signal'
import {
	bindSignalCheckout,
	CONSENT_VERSION,
	canUseMeta,
	captureSignalTouch,
	cookieConsent,
	saveCookieChoice,
	setConsentContext,
	trackSignalEvent,
	trackSignalPage,
} from './consent'

const realFetch = globalThis.fetch
const flush = () => Bun.sleep(15)
const globals = globalThis as unknown as Record<string, unknown>
const navigatorGpc = Object.getOwnPropertyDescriptor(navigator, 'globalPrivacyControl')
const denied = 'denied,denied,denied,denied'
const analytics = 'granted,denied,denied,denied'
const full = 'granted,granted,granted,granted'
const analyticsFields = {
	utm_source: 'fixture',
}

function browser(legacy?: string) {
	const store = new Map<string, string>()
	const tab = new Map<string, string>()
	if (legacy) store.set('puzzled:consent:cookie', legacy)
	globals.window = {
		location: {
			href: 'https://tryit.fun/pricing?gclid=fixture_g&fbclid=fixture_fb&utm_source=fixture&email=private',
		},
		sessionStorage: {
			getItem: (k: string) => tab.get(k) ?? null,
			setItem: tab.set.bind(tab),
			removeItem: tab.delete.bind(tab),
		},
		localStorage: {
			getItem: (k: string) => store.get(k) ?? null,
			setItem: store.set.bind(store),
			removeItem: store.delete.bind(store),
		},
		addEventListener: () => {},
		removeEventListener: () => {},
		dispatchEvent: () => {},
	}
	globals.document = {
		cookie:
			'_ga=GA1.1.12345.67890; _ga_TEST1234=GS2.1.s1234567890$o1; _fbp=fb.1.1234567890.444; session=private',
	}
	setCheckoutMeasurementId('G-TEST1234')
	return store
}

async function context(country?: string, gpc?: string, signalStream?: typeof stream) {
	const headers = new Headers()
	if (country) headers.set('CF-IPCountry', country)
	if (gpc) headers.set('Sec-GPC', gpc)
	const response = GET({
		request: new Request('https://tryit.fun/api/consent-context', { headers }),
	})
	expect(response.headers.get('Cache-Control')).toBe('private, no-store')
	setConsentContext({ ...(await response.json()), stream: signalStream })
}

function snapshot() {
	const headers: Partial<Record<string, string>> = checkoutSignalHeaders('pricing_card')
	const encoded = headers['x-puzzled-signal-attribution']
	return {
		consent: headers['x-puzzled-signal-consent'],
		fields: encoded ? JSON.parse(Buffer.from(encoded, 'base64url').toString('utf8')) : null,
		surface: headers['x-puzzled-entry-surface'],
	}
}

afterEach(() => {
	setConsentContext(null)
	resetConnectTransportCache()
	globalThis.fetch = realFetch
	globals.window = undefined
	globals.document = undefined
	if (navigatorGpc) Object.defineProperty(navigator, 'globalPrivacyControl', navigatorGpc)
	else Reflect.deleteProperty(navigator, 'globalPrivacyControl')
})

for (const country of ['US', 'CA', 'AU', 'NZ', 'JP', 'HK', 'TW', 'SG', 'AE', 'IL']) {
	test(`${country} defaults to complete Google attribution but no Meta without a choice`, async () => {
		browser()
		await context(country)
		const all = {
			gclid: 'fixture_g',
			utm_source: 'fixture',
		}
		// ROW Google defaults never grant Meta.
		expect(snapshot()).toEqual({ consent: full, surface: 'pricing_card', fields: all })
		expect(canUseMeta()).toBe(false)
	})

	test(`${country} with Sec-GPC or a saved opt-out sends no Meta ids`, async () => {
		browser()
		await context(country, '1')
		expect(canUseMeta()).toBe(false)
		expect(snapshot().fields).toBeNull()
		const store = browser()
		await context(country)
		saveCookieChoice('denied')
		expect(store.get(CONSENT_KEY)).toBe('denied')
		expect(canUseMeta()).toBe(false)
		expect(snapshot().fields).toBeNull()
	})
}

for (const country of ['DE', 'GB', 'CH', 'KR', 'XX', undefined]) {
	test(`${String(country)} grant saved before the Meta consent version keeps Google, not Meta`, async () => {
		const store = browser()
		store.set(CONSENT_KEY, 'granted')
		await context(country)
		const google = {
			gclid: 'fixture_g',
			utm_source: 'fixture',
		}
		// No banner wall: the old grant still counts for everything but Meta.
		expect(cookieConsent().prompt).toBe(false)
		expect(snapshot()).toEqual({ consent: full, surface: 'pricing_card', fields: google })
		expect(canUseMeta()).toBe(false)
		store.set(CONSENT_VERSION_KEY, '2026-11-26')
		expect(canUseMeta()).toBe(false)
		saveCookieChoice('granted')
		expect(store.get(CONSENT_VERSION_KEY)).toBe(CONSENT_VERSION)
		expect(canUseMeta()).toBe(true)
		expect(snapshot().fields).not.toHaveProperty('fbp')
	})

	test(`${String(country)} unset stays strictly opt-in for Meta`, async () => {
		browser()
		await context(country)
		expect(canUseMeta()).toBe(false)
	})
}

for (const country of ['DE', 'GB', 'CH', 'KR', 'XX', 'SU', 'US, US', undefined]) {
	test(`${String(country)} fails closed until explicit opt-in`, async () => {
		browser()
		await context(country)
		expect(snapshot()).toEqual({ consent: denied, fields: null, surface: undefined })
		expect(cookieConsent().prompt).toBe(true)
		expect(canUseMeta()).toBe(false)
		saveCookieChoice('granted')
		expect(snapshot().consent).toBe(full)
		expect(canUseMeta()).toBe(true)
	})
}

for (const country of ['AX', 'GF', 'GP', 'MQ', 'MF', 'RE', 'YT']) {
	test(`${country} requires opt-in and persists analytics-only without ad identifiers`, async () => {
		// Check the SDK directly, so the route's territory fallback cannot mask a regression.
		expect(Object.values(resolveEffectiveConsent({ region: country })).join(',')).toBe(denied)
		const store = browser()
		await context(country)
		expect(cookieConsent().prompt).toBe(true)
		expect(snapshot()).toEqual({ consent: denied, fields: null, surface: undefined })

		saveCookieChoice('analytics_only')
		await context(country)
		expect(store.get(CONSENT_KEY)).toBe('analytics_only')
		expect(cookieConsent().prompt).toBe(false)
		expect(snapshot()).toEqual({
			consent: analytics,
			fields: analyticsFields,
			surface: 'pricing_card',
		})
	})
}

test('retains legacy analytics-only consent without retaining ad identifiers', async () => {
	const store = browser('accepted')
	await context('US')
	expect(store.get(CONSENT_KEY)).toBe('analytics_only')
	expect(snapshot()).toEqual({
		consent: analytics,
		surface: 'pricing_card',
		fields: analyticsFields,
	})
	expect(store.get('puzzled:signal.touch')).not.toMatch(/fixture_g|fixture_fb/)
})

test('declining is persistent and clears the campaign touch', async () => {
	const store = browser()
	await context('US')
	saveCookieChoice('denied')
	await context('CA')
	expect(store.get(CONSENT_KEY)).toBe('denied')
	expect(store.has('puzzled:signal.touch')).toBe(false)
	expect(snapshot()).toEqual({ consent: denied, fields: null, surface: undefined })
})

for (const country of ['AU', 'KR']) {
	for (const gpc of ['header', 'browser']) {
		test(`${country}: ${gpc} GPC overrides even a current stored grant`, async () => {
			const store = browser()
			await context(country)
			saveCookieChoice('granted')
			expect(canUseMeta()).toBe(true)
			if (gpc === 'browser')
				Object.defineProperty(navigator, 'globalPrivacyControl', {
					value: true,
					configurable: true,
				})
			await context(country, gpc === 'header' ? '0, 1' : undefined)
			expect(cookieConsent().prompt).toBe(false)
			expect(snapshot()).toEqual({ consent: denied, fields: null, surface: undefined })
			expect(canUseMeta()).toBe(false)
			expect(captureSignalTouch()).toEqual({})
			expect(store.has('puzzled:signal.touch')).toBe(false)
		})
	}
}

const campaign = {
	gclid: 'fixture_g',
	gbraid: 'fixture_gb',
	wbraid: 'fixture_wb',
	fbclid: 'fixture_fb',
	utm_source: 'fixture_source',
	utm_medium: 'fixture_medium',
	utm_campaign: '促銷',
	utm_term: 'fixture_term',
	utm_content: 'fixture_content',
}
const stream = { apiKey: 'sylphx_pk_local_fixture', baseUrl: 'https://signal.example.test' }

function signalBrowser() {
	const store = browser()
	const win = globals.window as { location: { href: string } }
	const navigate = (path: string) => {
		win.location.href = `https://tryit.fun${path}`
	}
	navigate(
		`/pricing?${new URLSearchParams({ ...campaign, next: 'private', utm_id: 'fixture_extra' })}`,
	)
	const requests: Array<{
		url: string
		init?: RequestInit
		body: {
			consent: string
			events: Array<{
				event_id: string
				event_name: string
				session_id: string
				properties: Record<string, unknown>
			}>
		}
	}> = []
	globalThis.fetch = (async (url, init) => {
		requests.push({ url: String(url), init, body: JSON.parse(String(init?.body)) })
		return new Response(null, { status: 403 }) // The scoped platform key may still be pending.
	}) as typeof fetch
	return { store, requests, navigate }
}

test('Wave 1 stays off without a saved grant; EEA never captures the pre-grant landing', async () => {
	const { store, requests, navigate } = signalBrowser()
	setConsentContext({ region: 'EEA', gpc: false, stream })
	trackSignalPage('/pricing')
	expect(captureSignalTouch()).toEqual({})
	expect(store.size).toBe(0)
	navigate('/')
	saveCookieChoice('granted')
	trackSignalPage('/')
	await flush()
	expect(requests.map((req) => req.body.events[0].properties)).toEqual([{ path: '/' }])
	expect(store.has('puzzled:signal.touch')).toBe(false)
})

test.each(['US', 'CA', 'AU', 'NZ', 'JP', 'HK', 'TW', 'SG', 'AE', 'IL'])(
	'%s sends one landing view and one core action without a saved choice',
	async (country) => {
		const { store, requests } = signalBrowser()
		await context(country, undefined, stream)
		trackSignalPage('/pricing')
		trackSignalPage('/pricing')
		expect(trackSignalEvent('core_action', { game_slug: 'sudoku', mode: 'daily' })).toBe(true)
		await flush()
		expect(requests.map((req) => req.body.events[0].event_name)).toEqual([
			'landing_view',
			'core_action',
		])
		expect(store.has(CONSENT_KEY)).toBe(false)
	},
)

test.each(['DE', 'GB', 'CH', 'KR', 'XX', 'T1', 'US, US', undefined, 'BR'])(
	'%s does not ingest without a saved grant',
	async (country) => {
		const { requests, store } = signalBrowser()
		await context(country, undefined, stream)
		trackSignalPage('/pricing')
		expect(trackSignalEvent('core_action', {})).toBe(false)
		expect(requests).toHaveLength(0)
		if (country === 'BR') {
			// The broader ROW default for checkout isn't the browser stream policy.
			expect(snapshot().fields).toMatchObject(
				Object.fromEntries(Object.entries(campaign).filter(([key]) => key !== 'fbclid')),
			)
			saveCookieChoice('analytics_only')
			trackSignalPage('/pricing')
			await flush()
			expect(requests).toHaveLength(1)
		} else {
			expect(store.size).toBe(0)
		}
	},
)

test('without context or readable storage, a default grant cannot enable ingestion', async () => {
	const { requests, store } = signalBrowser()
	store.set(CONSENT_KEY, 'granted')
	trackSignalPage('/pricing')
	expect(trackSignalEvent('core_action', {})).toBe(false)
	await context('US', undefined, stream)
	const { localStorage } = window
	const read = localStorage.getItem
	localStorage.getItem = () => {
		throw new Error('Storage blocked')
	}
	try {
		trackSignalPage('/pricing')
		expect(trackSignalEvent('core_action', {})).toBe(false)
		expect(requests).toHaveLength(0)
	} finally {
		localStorage.getItem = read
	}
})

test('late refusal and context reset stop an eligible stream', async () => {
	const { store, requests } = signalBrowser()
	await context('US', undefined, stream)
	trackSignalPage('/pricing')
	await flush()
	expect(requests).toHaveLength(1)
	setConsentContext(null)
	trackSignalPage('/games')
	expect(trackSignalEvent('core_action', {})).toBe(false)
	await flush()
	expect(requests).toHaveLength(1)
	await context('US', undefined, stream)
	saveCookieChoice('denied')
	trackSignalPage('/games')
	expect(trackSignalEvent('core_action', {})).toBe(false)
	expect(store.has(`${SIGNAL_STORAGE_KEY}.touch`)).toBe(false)
	await flush()
	expect(requests).toHaveLength(1)
})

test('rechecks eligibility at dispatch if the saved grant disappears during encoding', async () => {
	const { store, requests } = signalBrowser()
	await context('BR', undefined, stream)
	saveCookieChoice('granted')
	expect(
		trackSignalEvent('core_action', {
			get game_slug() {
				store.delete(CONSENT_KEY)
				return 'sudoku'
			},
		}),
	).toBe(true)
	await flush()
	expect(store.has(CONSENT_KEY)).toBe(false)
	expect(requests).toHaveLength(0)
})

for (const choice of ['analytics_only', 'granted'] as const) {
	test(`SPA capture of all nine requested fields respects ${choice} and dedups views, touches and session`, async () => {
		const { store, requests, navigate } = signalBrowser()
		setConsentContext({ region: 'EEA', gpc: false, stream })
		saveCookieChoice(choice)
		const initialTouch = store.get('puzzled:signal.touch') ?? ''
		for (let i = 0; i < 3; i++) {
			captureSignalTouch()
			trackSignalPage('/pricing')
		}
		await flush()
		expect(requests).toHaveLength(1)
		expect(store.get('puzzled:signal.touch')).toBe(initialTouch)
		await flush()
		const req = requests[0]
		expect(req.url).toBe('https://signal.example.test/v1/analytics/events:batch')
		expect(req.init?.keepalive).toBe(true)
		expect(req.init?.credentials).toBe('omit')
		expect(req.init?.referrerPolicy).toBe('no-referrer')
		expect(req.init?.signal).toBeInstanceOf(AbortSignal)
		expect(Object.fromEntries(new Headers(req.init?.headers))).toEqual({
			'content-type': 'application/json',
			'x-sylphx-key': stream.apiKey,
		})
		expect(req.body.consent).toBe('granted')
		const event = req.body.events[0]
		expect(event.event_id).toBeTruthy()
		expect(event.event_name).toBe('landing_view')
		const fields = Object.fromEntries(
			Object.entries(campaign).filter(([key]) => choice === 'granted' || key.startsWith('utm_')),
		)
		expect(event.properties).toEqual({ ...fields, utm_id: 'fixture_extra', path: '/pricing' })
		expect(snapshot().fields).toMatchObject(
			Object.fromEntries(Object.entries(fields).filter(([key]) => key !== 'fbclid')),
		)
		if (choice === 'analytics_only') {
			expect(initialTouch).not.toMatch(/gclid|gbraid|wbraid|fbclid/)
			expect(snapshot().fields).not.toHaveProperty('fbc')
		}
		navigate('/private?token=never-forward')
		trackSignalPage(null)
		navigate('/pricing?next=private')
		trackSignalPage('/pricing')
		await flush()
		expect(requests).toHaveLength(2)
		const second = requests[1].body.events[0]
		expect(second.session_id).toBe(event.session_id)
		expect(second.event_id).not.toBe(event.event_id)
		expect(store.has(`${SIGNAL_STORAGE_KEY}.anonymous`)).toBe(true)
	})
}

for (const gpc of [true, false]) {
	test(`Wave 1 suppresses all requests on ${gpc ? 'GPC' : 'stored refusal'}`, () => {
		const { store, requests } = signalBrowser()
		store.set(CONSENT_KEY, gpc ? 'granted' : 'denied')
		store.set('puzzled:signal.touch', 'previous touch')
		setConsentContext({ region: 'ROW', gpc, optOutMarket: true, stream })
		trackSignalPage('/pricing')
		expect(requests).toHaveLength(0)
		expect(store.has('puzzled:signal.touch')).toBe(false)
		expect(snapshot()).toEqual({ consent: denied, fields: null, surface: undefined })
	})
}

test('Signal CSP and context admit only a publishable key at a configured HTTPS origin', () => {
	for (const url of ['http://origin.test', 'https://origin.test/path', 'https://origin.test?q=x']) {
		expect(
			signalStreamConfig({ SYLPHX_PUBLISHABLE_KEY: stream.apiKey, SYLPHX_API_URL: url }),
		).toBeUndefined()
	}
	expect(
		signalStreamConfig({ SYLPHX_PUBLISHABLE_KEY: 'secret_fixture', SYLPHX_API_URL: undefined }),
	).toBeUndefined()
	const config = signalStreamConfig({
		SYLPHX_PUBLISHABLE_KEY: stream.apiKey,
		SYLPHX_API_URL: stream.baseUrl,
	})
	expect(config).toEqual(stream)
	expect(buildCsp(undefined, { signalOrigin: config?.baseUrl })).toContain(
		"connect-src 'self' https://sylphx.com https://signal.example.test;",
	)
	expect(buildCsp(undefined)).not.toContain('signal.example.test')
})

for (const revoke of [null, 'denied', 'gpc'] as const) {
	test(`SDK retries a 503 with identical bytes only while eligible (${revoke ?? 'granted'})`, async () => {
		const { store } = signalBrowser()
		store.set(CONSENT_KEY, 'analytics_only')
		await context('DE', undefined, stream)
		const bodies: string[] = []
		let release!: (response: Response) => void
		let retried!: () => void
		const retry = new Promise<void>((resolve) => {
			retried = resolve
		})
		globalThis.fetch = ((_url, init) => {
			bodies.push(String(init?.body))
			if (bodies.length === 1)
				return new Promise<Response>((resolve) => {
					release = resolve
				})
			retried()
			return Promise.resolve(new Response(null, { status: 202 }))
		}) as typeof fetch
		trackSignalEvent('sign_up', { method: 'email' }, { eventId: 'sign_up:fixture' })
		await flush()
		if (revoke === 'denied') store.set(CONSENT_KEY, 'denied')
		if (revoke === 'gpc')
			Object.defineProperty(navigator, 'globalPrivacyControl', { value: true, configurable: true })
		release(new Response(null, { status: 503, headers: { 'retry-after': '0' } }))
		if (revoke) {
			await Bun.sleep(30)
			expect(bodies).toHaveLength(1)
		} else {
			await retry
			expect(bodies).toHaveLength(2)
			expect(bodies[1]).toBe(bodies[0])
		}
	})
}

const member = '12887b86-ccc1-4ddd-a18d-4419bc151f83'
const payUrl = 'https://checkout.example.test/opaque'
function deferred<T>() {
	let resolve!: (value: T) => void
	const promise = new Promise<T>((done) => {
		resolve = done
	})
	return { promise, resolve }
}

const moneyCheckoutId = 'chk-s2nsxcgwn46b'
test('the first verified checkout owner inherits the guest landing and signup session', async () => {
	const { store } = signalBrowser()
	store.set(CONSENT_KEY, 'analytics_only')
	await context('US', undefined, stream)
	const events: { event_name: string; session_id: string; distinct_id: string }[] = []
	const bindings: unknown[] = []
	globalThis.fetch = (async (url, init) => {
		const body = JSON.parse(String(init?.body))
		if (body.events) events.push(...body.events)
		if (String(url).endsWith('/attribution_bindings')) bindings.push(body)
		return Response.json({ accepted_events: 1 }, { status: 202 })
	}) as typeof fetch
	trackSignalPage('/')
	await flush()
	await context('US', undefined, stream) // Email OTP returns through a fresh document.
	trackSignalEvent('sign_up', { method: 'email' }, { eventId: 'sign_up:fixture' })
	await flush()
	await bindSignalCheckout(moneyCheckoutId, member)
	expect(events.map(({ event_name }) => event_name)).toEqual([
		'landing_view',
		'sign_up',
		'checkout_handoff',
	])
	const session = events[0]?.session_id
	expect(session).toBeTruthy()
	expect(events.map(({ session_id }) => session_id)).toEqual([session, session, session])
	expect(events[2]?.distinct_id).toBe(member)
	expect(bindings).toEqual([
		expect.objectContaining({ checkout_session_id: moneyCheckoutId, signal_session_id: session }),
	])
})

for (const { label, owner, id } of [
	{ label: 'guest', owner: undefined, id: moneyCheckoutId },
	{ label: 'member', owner: member, id: moneyCheckoutId },
	{ label: 'underscored fixture', owner: undefined, id: 'chk_fixture' },
]) {
	test(`native checkout waits for the binding response (${label})`, async () => {
		const store = browser()
		store.set(CONSENT_KEY, 'granted')
		store.set(CONSENT_VERSION_KEY, CONSENT_VERSION)
		await context('US', undefined, stream)
		const ready = deferred<Record<string, unknown>>()
		const release = deferred<Response>()
		let calls = 0
		let sessionId = ''
		globalThis.fetch = (async (url, init) => {
			const path = String(url)
			if (path.endsWith('/v1/guest/session')) return Response.json({ issued: true })
			if (path.endsWith('/CreateCheckout')) {
				calls++
				expect(new Headers(init?.headers).get('x-puzzled-entry-surface')).toBe('pricing_subscribe')
				return Response.json({
					url: payUrl,
					checkoutSessionId: id,
					signalMemberId: owner,
				})
			}
			const body = JSON.parse(String(init?.body))
			if (path.endsWith('/events:batch')) {
				const event = body.events[0]
				expect(event.event_name).toBe('checkout_handoff')
				if (owner) expect(event.distinct_id).toBe(owner)
				sessionId = event.session_id
				return Response.json({ accepted_events: 1 }, { status: 202 })
			}
			expect(path).toBe(`${stream.baseUrl}/v1/events/attribution_bindings`)
			ready.resolve(body)
			return release.promise
		}) as typeof fetch
		let done = false
		const checkout = startCheckout(
			'individual_monthly',
			'en-US',
			'USD',
			false,
			undefined,
			'pricing_subscribe',
		).then((url) => {
			done = true
			return url
		})
		const binding = await Promise.race([
			ready.promise,
			checkout.then(() => {
				throw new Error('checkout continued without binding')
			}),
		])
		expect(done).toBe(false)
		expect(binding).toMatchObject({
			checkout_session_id: id,
			signal_session_id: sessionId,
			consent: { meta_capi: 'granted' },
			fbc: expect.stringMatching(/\.fixture_fb$/),
		})
		if (owner) {
			expect(binding).not.toHaveProperty('signal_distinct_id')
			expect(binding).not.toHaveProperty('signal_anonymous_commitment')
		} else {
			expect(binding.signal_anonymous_commitment).toMatch(/^[a-f0-9]{64}$/)
		}
		release.resolve(new Response(null, { status: 503 }))
		expect(await checkout).toBe(payUrl)
		expect(calls).toBe(1)
	})
}

test.each(['', 'chk', 'chk-', 'chk_', 'cs_fixture', 'chk-a/b', 'chk-a b', 'chk-a\n', 'chk-é'])(
	'invalid checkout session id does not send analytics: %j',
	async (id) => {
		const store = browser()
		store.set(CONSENT_KEY, 'granted')
		store.set(CONSENT_VERSION_KEY, CONSENT_VERSION)
		await context('US', undefined, stream)
		const requests: string[] = []
		globalThis.fetch = (async (url) => {
			requests.push(String(url))
			return Response.json({ accepted_events: 1 }, { status: 202 })
		}) as typeof fetch

		await bindSignalCheckout(id)

		expect(requests).toEqual([])
	},
)

test.each(['no-ack', 'timeout', 'refused', 'gpc', 'withdrawn', 'null', 'analytics_only', 'old'])(
	'checkout privacy and ACK: %s',
	async (mode) => {
		const store = browser()
		if (mode !== 'null')
			store.set(
				CONSENT_KEY,
				mode === 'refused' ? 'denied' : mode === 'analytics_only' ? mode : 'granted',
			)
		if (mode !== 'old') store.set(CONSENT_VERSION_KEY, CONSENT_VERSION)
		await context('US', mode === 'gpc' ? '1' : undefined, stream)
		let creates = 0
		let handoffs = 0
		let binds = 0
		globalThis.fetch = (async (url, init) => {
			const path = String(url)
			if (path.endsWith('/v1/guest/session')) return Response.json({ issued: true })
			if (path.endsWith('/CreateCheckout')) {
				creates++
				if (mode === 'withdrawn') saveCookieChoice('denied')
				return Response.json({
					url: payUrl,
					checkoutSessionId: moneyCheckoutId,
				})
			}
			const body = JSON.parse(String(init?.body))
			if (path.endsWith('/events:batch')) {
				if (
					body.events.some(
						(event: { event_name: string }) => event.event_name === 'checkout_handoff',
					)
				)
					handoffs++
				if (mode === 'timeout') return new Promise<Response>(() => {})
				return Response.json({ accepted_events: mode === 'no-ack' ? 0 : 1 }, { status: 202 })
			}
			binds++
			expect(body.consent).not.toMatchObject({ meta_capi: 'granted' })
			for (const field of ['fbclid', 'fbc', 'fbp']) expect(body).not.toHaveProperty(field)
			return new Response(null, { status: 503 })
		}) as typeof fetch
		expect(await startCheckout('individual_monthly', 'en-US', 'USD', false)).toBe(payUrl)
		expect(creates).toBe(1)
		expect(handoffs).toBe(['refused', 'gpc', 'withdrawn'].includes(mode) ? 0 : 1)
		expect(binds).toBe(['null', 'analytics_only', 'old'].includes(mode) ? 1 : 0)
	},
)
