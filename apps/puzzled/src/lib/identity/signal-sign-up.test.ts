import { expect, test } from 'bun:test'
import { fixtureToken } from '../../../scripts/auth-fixture-facts'
import { markSignalSignUp, takeSignalSignUp } from './signal-sign-up'

test('only fresh Auth-issued proof bound to the current session yields one stable signup ID', () => {
	const env = process.env
	const previous = env.SYLPHX_AUTH_SECRET_KEY
	env.SYLPHX_AUTH_SECRET_KEY = 'local-test-only'
	try {
		const first = new Response()
		markSignalSignUp(first, fixtureToken, 'fixture-user', 'email')
		const mark = first.headers.getSetCookie()[0]!
		expect(mark).toContain('HttpOnly')
		const pair = mark.split(';')[0]!
		const consume = (cookie: string, site = 'same-origin') => {
			const headers = new Headers()
			const signup = takeSignalSignUp(
				new Request('https://tryit.test/api/consent-context', {
					headers: { cookie, 'sec-fetch-site': site },
				}),
				headers,
			)
			return { signup, cleared: headers.get('set-cookie') }
		}
		const session = `puzzled_session=${fixtureToken}`
		const valid = consume(`${session}; ${pair}`)
		expect(valid.signup).toEqual({ method: 'email', id: expect.stringMatching(/^[\w-]{43}$/) })
		expect(valid.cleared).toContain('Max-Age=0')
		expect(consume(`${session}; ${pair}`).signup).toEqual(valid.signup)
		expect(consume(session).signup).toBeUndefined() // Reload / returning account.
		expect(consume(pair).signup).toBeUndefined() // Guest.
		expect(consume(`${session}; puzzled_signup=email`).signup).toBeUndefined()
		expect(consume(`${session}; ${pair.replace('=email.', '=oauth.')}`).signup).toBeUndefined()
		expect(consume(`${session}; ${pair}`, 'same-site').signup).toBeUndefined()
	} finally {
		if (previous === undefined) delete env.SYLPHX_AUTH_SECRET_KEY
		else env.SYLPHX_AUTH_SECRET_KEY = previous
	}
})
