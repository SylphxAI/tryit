import { readAuthSessionCookie } from '@sylphx/auth'

export const SESSION_COOKIE = 'puzzled_session'
/** App session cookie names forwarded by the web's server-side transports. */
export const SESSION_COOKIE_NAMES = [SESSION_COOKIE] as const

export type SessionCookieOptions = {
	httpOnly: true
	sameSite: 'lax'
	path: '/'
	secure: boolean
}

export function sessionCookieOptions(secure: boolean): SessionCookieOptions {
	return { httpOnly: true, sameSite: 'lax', path: '/', secure }
}

/** Auth validates this credential candidate before opening an account session. */
export function readSessionToken(request: Request): string | undefined {
	return readAuthSessionCookie(request, { sessionCookie: SESSION_COOKIE })?.value
}
