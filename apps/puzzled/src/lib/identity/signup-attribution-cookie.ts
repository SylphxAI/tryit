import { serializeCookie } from 'cookie-es'
import { SIGNUP_ATTRIBUTION_COOKIE } from '@/features/analytics/lib/referral'

// Rust consumes this internal transport name; do not expose it in browser JS.
export const API_SIGNUP_ATTRIBUTION_COOKIE = 'puzzled_signup_attr'
const RETIRED = 'puzzled_attr'

function value(cookies: string, name: string) {
	return cookies
		.split(';')
		.map((part) => part.trim())
		.find((part) => part.startsWith(`${name}=`))
		?.slice(name.length + 1)
}

/** Preserve first touch for visitors who reach sign-up before their first upgraded page. */
export function signupAttributionValue(cookies: string) {
	return value(cookies, SIGNUP_ATTRIBUTION_COOKIE) ?? value(cookies, API_SIGNUP_ATTRIBUTION_COOKIE)
}

export function migrateSignupAttribution(request: Request, headers: Headers, gpc: boolean) {
	if (request.headers.get('sec-fetch-site') !== 'same-origin') return
	const cookies = request.headers.get('cookie') ?? ''
	const previous = value(cookies, API_SIGNUP_ATTRIBUTION_COOKIE)
	const current = value(cookies, SIGNUP_ATTRIBUTION_COOKIE)
	const opts = { path: '/', sameSite: 'lax' as const, secure: true }
	if (previous !== undefined)
		headers.append(
			'set-cookie',
			serializeCookie(API_SIGNUP_ATTRIBUTION_COOKIE, '', { ...opts, maxAge: 0 }),
		)
	if (value(cookies, RETIRED) !== undefined)
		headers.append('set-cookie', serializeCookie(RETIRED, '', { ...opts, maxAge: 0 }))
	if (gpc && current !== undefined)
		headers.append(
			'set-cookie',
			serializeCookie(SIGNUP_ATTRIBUTION_COOKIE, '', { ...opts, maxAge: 0 }),
		)
	if (!gpc && current === undefined && previous && /^[\w.%+~-]{1,2048}$/.test(previous)) {
		// The prior expiry is not sent by browsers. Do not renew its 30-day lifetime.
		headers.append(
			'set-cookie',
			`${SIGNUP_ATTRIBUTION_COOKIE}=${previous}; Path=/; SameSite=Lax; Secure`,
		)
	}
}
