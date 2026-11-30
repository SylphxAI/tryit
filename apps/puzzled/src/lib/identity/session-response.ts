import { serializeCookie } from 'cookie-es'
import { SESSION_COOKIE, sessionCookieOptions } from './session-cookie'

export function expiredSessionCookie(name: string, secure: boolean): string {
	return serializeCookie(name, '', {
		...sessionCookieOptions(secure),
		maxAge: 0,
		expires: new Date(0),
	})
}

export function issueSession(response: Response, token: string, secure: boolean): Response {
	const session = serializeCookie(SESSION_COOKIE, token, sessionCookieOptions(secure))
	response.headers.append('set-cookie', session)
	return response
}

export function expireSessions(response: Response, secure: boolean): Response {
	response.headers.append('set-cookie', expiredSessionCookie(SESSION_COOKIE, secure))
	return response
}
