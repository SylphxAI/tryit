import { expect, test } from 'bun:test'
import { expireSessions, issueSession } from './session-response'

test('sign-in issues and sign-out expires only the current session cookie', () => {
	const response = issueSession(new Response(), 'fixture-new', true)
	expect(response.headers.getSetCookie()).toEqual([
		'puzzled_session=fixture-new; Path=/; HttpOnly; Secure; SameSite=Lax',
	])
	const clear = expireSessions(new Response(), true).headers.getSetCookie()
	expect(clear).toEqual([expect.stringContaining('puzzled_session=; Max-Age=0;')])
})
