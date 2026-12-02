import 'server-only'

import { createHmac, timingSafeEqual } from 'node:crypto'
import { parseCookie, serializeCookie } from 'cookie-es'
import { type SignUpMethod, signUpMethodFrom } from './after-sign-up'
import { destIdentityCredential } from './credentials'
import { readSessionToken, sessionCookieOptions } from './session-cookie'
import { expiredSessionCookie } from './session-response'

const COOKIE = '__Host-tryit_analytics_signup'
const TTL = 600

function mac(key: string, ...fields: string[]): string {
	return createHmac('sha256', key)
		.update(JSON.stringify(['tryit/signal-sign-up/v1', ...fields]))
		.digest('base64url')
}

/** Call only when Auth confirms creation and the verified session is being issued. */
export function markSignalSignUp(
	response: Response,
	token: string,
	userId: string,
	method: SignUpMethod,
) {
	const key = destIdentityCredential()
	if (!key) return
	const id = mac(key, 'event', userId)
	const proof = `${method}.${Math.floor(Date.now() / 1000) + TTL}.${id}`
	response.headers.append(
		'set-cookie',
		serializeCookie(COOKIE, `${proof}.${mac(key, 'proof', token, proof)}`, {
			...sessionCookieOptions(true),
			maxAge: TTL,
		}),
	)
}

/** Consume once on the same-origin consent fetch. Replays keep the same event ID. */
export function takeSignalSignUp(request: Request, headers: Headers) {
	if (request.headers.get('sec-fetch-site') !== 'same-origin') return
	const cookie = parseCookie(request.headers.get('cookie') ?? '')[COOKIE]
	if (!cookie) return
	headers.append('set-cookie', expiredSessionCookie(COOKIE, true))
	const [raw, expires, id, sig, extra] = cookie.split('.')
	const method = signUpMethodFrom(raw)
	const key = destIdentityCredential()
	const token = readSessionToken(request)
	if (
		!key ||
		!token ||
		!method ||
		extra !== undefined ||
		!expires ||
		!/^\d{10}$/.test(expires) ||
		Number(expires) <= Date.now() / 1000 ||
		!id ||
		!sig ||
		!/^[\w-]{43}$/.test(id) ||
		!/^[\w-]{43}$/.test(sig)
	)
		return
	const expected = mac(key, 'proof', token, `${method}.${expires}.${id}`)
	if (timingSafeEqual(Buffer.from(expected), Buffer.from(sig))) return { method, id }
}
