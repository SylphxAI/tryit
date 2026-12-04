import { expect, mock, test } from 'bun:test'

const requestUser = mock(async () => null)
mock.module('@/lib/identity/request-identity', () => ({ requestUser }))

const { readHomeFacts } = await import('./home-data')

test('anonymous home and the Knative home probe never call requestUser', async () => {
	const originalFetch = globalThis.fetch
	const originalBase = process.env.API_INTERNAL_URL
	process.env.API_INTERNAL_URL = 'http://api.test'
	globalThis.fetch = (async () => Response.json({})) as unknown as typeof fetch
	try {
		for (const headers of [new Headers(), new Headers({ 'user-agent': 'kube-probe/1.0' })]) {
			const request = new Request('https://tryit.fun/', { headers })
			expect((await readHomeFacts(request, '2026-11-25')).facts.member).toBe(false)
		}
		expect(requestUser).not.toHaveBeenCalled()
	} finally {
		globalThis.fetch = originalFetch
		if (originalBase === undefined) delete process.env.API_INTERNAL_URL
		else process.env.API_INTERNAL_URL = originalBase
	}
})

test('degraded player count or empty announcements still keep Home eligible for s-maxage=300 caching', async () => {
	const originalFetch = globalThis.fetch
	const originalBase = process.env.API_INTERNAL_URL
	process.env.API_INTERNAL_URL = 'http://api.test'
	globalThis.fetch = (async () =>
		Response.json({ code: 'unavailable' }, { status: 503 })) as unknown as typeof fetch
	try {
		const request = new Request('https://tryit.fun/')
		const { facts, noticeEndsAt } = await readHomeFacts(request, '2026-11-25', async () => [])
		expect(facts.playerCount).toBeNull()
		expect(facts.notices).toEqual([])
		expect(noticeEndsAt).toBeNull()
	} finally {
		globalThis.fetch = originalFetch
		if (originalBase === undefined) delete process.env.API_INTERNAL_URL
		else process.env.API_INTERNAL_URL = originalBase
	}
})

test('noticeEndsAt clamps only to the earliest scheduled visible announcement end time', async () => {
	const originalFetch = globalThis.fetch
	const originalBase = process.env.API_INTERNAL_URL
	process.env.API_INTERNAL_URL = 'http://api.test'
	globalThis.fetch = (async () => Response.json({ playerCount: 75 })) as unknown as typeof fetch
	try {
		const request = new Request('https://tryit.fun/')
		const sooner = new Date(Date.now() + 90_000).toISOString()
		const later = new Date(Date.now() + 600_000).toISOString()
		const openEnded = await readHomeFacts(request, '2026-11-25', async () => [
			{ id: 'open', title: 'Open', body: 'Open', type: 'info', dismissible: true, endsAt: '' },
		])
		expect(openEnded.noticeEndsAt).toBeNull()

		const scheduled = await readHomeFacts(request, '2026-11-25', async () => [
			{ id: 'late', title: 'Late', body: 'Late', type: 'info', dismissible: true, endsAt: later },
			{
				id: 'soon',
				title: 'Soon',
				body: 'Soon',
				type: 'info',
				dismissible: true,
				endsAt: sooner,
			},
			{ id: 'open', title: 'Open', body: 'Open', type: 'info', dismissible: true },
		])
		expect(scheduled.noticeEndsAt).toBe(Date.parse(sooner))
	} finally {
		globalThis.fetch = originalFetch
		if (originalBase === undefined) delete process.env.API_INTERNAL_URL
		else process.env.API_INTERNAL_URL = originalBase
	}
})

test.each([1, 2])(
	'Home retries a transient progress read once and leaves repeated failures unknown (%i)',
	async (failures) => {
		const originalFetch = globalThis.fetch
		const originalBase = process.env.API_INTERNAL_URL
		process.env.API_INTERNAL_URL = 'http://api.test'
		const dayKey = '2026-11-30'
		const cookie = '__Host-puzzled_guest=reload-fixture'
		const requests: Request[] = []
		globalThis.fetch = (async (input, init) => {
			const request = new Request(input, init)
			if (!request.url.endsWith('/GetTodayProgress')) return Response.json({})
			requests.push(request)
			return requests.length <= failures
				? Response.json({ code: 'unavailable', message: 'fixture' }, { status: 503 })
				: Response.json({
						dayKey,
						freePicks: { gameSlugs: ['word-guess'] },
						games: [{ gameSlug: 'word-guess', hasCompleted: false }],
					})
		}) as typeof fetch
		try {
			const request = new Request('https://tryit.fun/', {
				headers: { cookie, 'user-agent': 'Chromium test' },
			})
			const { facts } = await readHomeFacts(request, dayKey)
			expect(facts.hasIdentity).toBe(true)
			expect(facts.freePicks).toBe(failures === 1 ? 1 : undefined)
			expect(requests.map(({ headers }) => headers.get('cookie'))).toEqual([cookie, cookie])
			expect(requests.map(({ headers }) => headers.get('user-agent'))).toEqual([
				'Chromium test',
				'Chromium test',
			])
		} finally {
			globalThis.fetch = originalFetch
			if (originalBase === undefined) delete process.env.API_INTERNAL_URL
			else process.env.API_INTERNAL_URL = originalBase
		}
	},
)
