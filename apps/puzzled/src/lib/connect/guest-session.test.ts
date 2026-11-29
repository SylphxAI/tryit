import { afterEach, beforeEach, describe, expect, test } from 'bun:test'
import { createClient } from '@connectrpc/connect'
import { StatsService } from '@/gen/connect/puzzled/v1/stats_pb'
import { GUEST_DAY_ID_KEY } from '@/lib/storage-keys'
import { startDaily } from './puzzle-client'
import { ensureGuestSession, getConnectTransport, resetConnectTransportCache } from './transport'

const originalFetch = globalThis.fetch
const previousWindow = Object.getOwnPropertyDescriptor(globalThis, 'window')
let calls: Request[] = []

beforeEach(() => {
	resetConnectTransportCache()
	calls = []
	Object.defineProperty(globalThis, 'window', { value: globalThis, configurable: true })
})
afterEach(() => {
	globalThis.fetch = originalFetch
	if (previousWindow) Object.defineProperty(globalThis, 'window', previousWindow)
	else Reflect.deleteProperty(globalThis, 'window')
	resetConnectTransportCache()
})

// A fresh module instance per tab, like separate browser tabs.
const tabModule = (tab: string): string => `./transport.ts?tab=${tab}`

function respond(body: unknown, status = 200) {
	return new Response(JSON.stringify(body), {
		status,
		headers: { 'content-type': 'application/json' },
	})
}

describe('browser guest cookie admission', () => {
	test('single inflight request is shared and successful admission is memoized', async () => {
		let release!: (response: Response) => void
		globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
			calls.push(new Request(input, init))
			return new Promise<Response>((resolve) => {
				release = resolve
			})
		}) as unknown as typeof fetch
		const first = ensureGuestSession('https://puzzled.test')
		const second = ensureGuestSession('https://puzzled.test')
		expect(first).toBe(second)
		expect(calls).toHaveLength(1)
		expect(calls[0]?.url).toBe('https://puzzled.test/v1/guest/session')
		expect(calls[0]?.credentials).toBe('include')
		expect(await calls[0]?.json()).toEqual({})
		release(respond({ issued: true }))
		expect(await first).toEqual({ issued: true })
		expect(ensureGuestSession('https://puzzled.test')).toBe(first)
		expect(calls).toHaveLength(1)
	})

	test.each([
		[
			'network rejection',
			() => {
				throw new TypeError('Failed to fetch')
			},
		],
		['status 0', () => Response.error()],
		['HTTP 502', () => respond({}, 502)],
		['HTTP 503', () => respond({}, 503)],
		['HTTP 504', () => respond({}, 504)],
	] as const)('retries %s once and shares the successful bootstrap', async (_failure, fail) => {
		globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
			calls.push(new Request(input, init))
			return calls.length === 1 ? fail() : respond({ issued: true })
		}) as unknown as typeof fetch
		const first = ensureGuestSession('https://puzzled.test')
		// Join after the first fetch has failed, while the retry is pending.
		await Promise.resolve()
		expect(ensureGuestSession('https://puzzled.test')).toBe(first)
		expect(calls).toHaveLength(1)
		expect(await first).toEqual({ issued: true })
		expect(calls).toHaveLength(2)
	})

	test.each([400, 401, 403, 429, 500])('does not retry HTTP %i', async (status) => {
		globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
			calls.push(new Request(input, init))
			return respond({}, status)
		}) as unknown as typeof fetch
		await expect(ensureGuestSession('https://puzzled.test')).rejects.toThrow(
			'guest_session_unavailable',
		)
		expect(calls).toHaveLength(1)
	})

	test('two failed bootstraps reject StartDaily without sending it and allow a later Play', async () => {
		const input = { gameSlug: 'number-path', puzzleDate: '2026-11-26' }
		globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
			const request = new Request(input, init)
			calls.push(request)
			if (request.url.endsWith('/v1/guest/session')) {
				return calls.length <= 2 ? respond({}, 503) : respond({ issued: true })
			}
			return respond({ daily: { canPlay: true } })
		}) as unknown as typeof fetch
		await expect(startDaily(input)).rejects.toThrow('guest_session_unavailable')
		expect(calls.map((request) => new URL(request.url).pathname)).toEqual([
			'/v1/guest/session',
			'/v1/guest/session',
		])
		expect(await startDaily(input)).toMatchObject({
			daily: { canPlay: true },
			signalGuestStart: false,
		})
		expect(calls.map((request) => new URL(request.url).pathname).slice(2)).toEqual([
			'/v1/guest/session',
			'/puzzled.v1.PuzzleService/StartDaily',
		])
	})

	test('an invalid success response fails without retry and clears the cached attempt', async () => {
		let attempt = 0
		globalThis.fetch = (async () => {
			attempt += 1
			return attempt === 1 ? respond({}) : respond({ issued: false })
		}) as unknown as typeof fetch
		await expect(ensureGuestSession('https://puzzled.test')).rejects.toThrow(
			'guest_session_invalid_response',
		)
		expect(attempt).toBe(1)
		expect(await ensureGuestSession('https://puzzled.test')).toEqual({ issued: false })
		expect(attempt).toBe(2)
	})

	test('first RPC waits for bootstrap and sends cookies, never a raw guest id', async () => {
		globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
			const request = new Request(input, init)
			calls.push(request)
			if (request.url.endsWith('/v1/guest/session')) return respond({ issued: false })
			return respond({})
		}) as unknown as typeof fetch
		await createClient(StatsService, getConnectTransport('https://puzzled.test')).getTodayOverview(
			{},
		)
		expect(calls).toHaveLength(2)
		expect(calls[0]?.url).toContain('/v1/guest/session')
		expect(calls[1]?.url).toContain('.StatsService/GetTodayOverview')
		expect(calls[1]?.credentials).toBe('include')
		expect(calls[1]?.headers.get('x-puzzled-guest-id')).toBeNull()
	})

	test('SSR does not bootstrap a browser credential', async () => {
		Reflect.deleteProperty(globalThis, 'window')
		globalThis.fetch = (() => {
			throw new Error('must not fetch')
		}) as unknown as typeof fetch
		expect(await ensureGuestSession()).toEqual({ issued: false })
	})

	test('sends the legacy id once and forgets it after the server claims it', async () => {
		const store = new Map<string, string>()
		const id = '7f5d3b0a-1c2e-4a6b-9d8f-0123456789ab'
		const previousStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')
		Object.defineProperty(globalThis, 'localStorage', {
			configurable: true,
			value: {
				getItem: (k: string) => store.get(k) ?? null,
				setItem: (k: string, v: string) => void store.set(k, v),
				removeItem: (k: string) => void store.delete(k),
			},
		})
		try {
			store.set(GUEST_DAY_ID_KEY, id)
			globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
				calls.push(new Request(input, init))
				return respond({ issued: true, claimed: true })
			}) as unknown as typeof fetch
			await ensureGuestSession('https://puzzled.test')
			expect(await calls[0]?.json()).toEqual({ legacyGuestId: id })
			expect(store.has(GUEST_DAY_ID_KEY)).toBe(false)
		} finally {
			if (previousStorage) Object.defineProperty(globalThis, 'localStorage', previousStorage)
			else Reflect.deleteProperty(globalThis, 'localStorage')
		}
	})

	test('removes the legacy key on any 200, including a refused claim', async () => {
		const store = new Map<string, string>([
			[GUEST_DAY_ID_KEY, '7f5d3b0a-1c2e-4a6b-9d8f-0123456789ab'],
		])
		const previousStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')
		Object.defineProperty(globalThis, 'localStorage', {
			configurable: true,
			value: {
				getItem: (k: string) => store.get(k) ?? null,
				setItem: (k: string, v: string) => void store.set(k, v),
				removeItem: (k: string) => void store.delete(k),
			},
		})
		try {
			globalThis.fetch = (async () => respond({ issued: false })) as unknown as typeof fetch
			await ensureGuestSession('https://puzzled.test')
			expect(store.has(GUEST_DAY_ID_KEY)).toBe(false)
		} finally {
			if (previousStorage) Object.defineProperty(globalThis, 'localStorage', previousStorage)
			else Reflect.deleteProperty(globalThis, 'localStorage')
		}
	})

	test('two tabs bootstrap one after the other under the guest-session lock', async () => {
		const previousNav = Object.getOwnPropertyDescriptor(globalThis, 'navigator')
		let chain: Promise<unknown> = Promise.resolve()
		const lockNames: string[] = []
		Object.defineProperty(globalThis, 'navigator', {
			configurable: true,
			value: {
				locks: {
					request: (name: string, cb: () => Promise<unknown>) => {
						lockNames.push(name)
						const run = chain.then(cb)
						chain = run.catch(() => undefined)
						return run
					},
				},
			},
		})
		const store = new Map<string, string>([
			[GUEST_DAY_ID_KEY, '7f5d3b0a-1c2e-4a6b-9d8f-0123456789ab'],
		])
		const previousStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')
		Object.defineProperty(globalThis, 'localStorage', {
			configurable: true,
			value: {
				getItem: (k: string) => store.get(k) ?? null,
				setItem: (k: string, v: string) => void store.set(k, v),
				removeItem: (k: string) => void store.delete(k),
			},
		})
		const bodies: unknown[] = []
		const events: string[] = []
		const releases: Array<(r: Response) => void> = []
		globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
			bodies.push(JSON.parse(String(init?.body)))
			events.push(`start${releases.length}`)
			return new Promise<Response>((resolve) => {
				releases.push((r) => {
					events.push(`done${releases.length - 1}`)
					resolve(r)
				})
			})
		}) as unknown as typeof fetch
		try {
			const tabA = (await import(tabModule('a'))) as typeof import('./transport')
			const tabB = (await import(tabModule('b'))) as typeof import('./transport')
			const a = tabA.ensureGuestSession('https://puzzled.test')
			const b = tabB.ensureGuestSession('https://puzzled.test')
			await Promise.resolve()
			await new Promise((r) => setTimeout(r, 5))
			expect(releases).toHaveLength(1)
			releases[0]?.(respond({ issued: true }))
			expect(await a).toEqual({ issued: true })
			await new Promise((r) => setTimeout(r, 5))
			expect(releases).toHaveLength(2)
			releases[1]?.(respond({ issued: false }))
			expect(await b).toEqual({ issued: false })
			expect(events).toEqual(['start0', 'done0', 'start1', 'done1'])
			// Tab A claimed and dropped the key, so tab B never offers the legacy id again.
			expect(bodies[0]).toEqual({ legacyGuestId: '7f5d3b0a-1c2e-4a6b-9d8f-0123456789ab' })
			expect(bodies[1]).toEqual({})
			expect(lockNames).toEqual(['puzzled-guest-session', 'puzzled-guest-session'])
		} finally {
			if (previousStorage) Object.defineProperty(globalThis, 'localStorage', previousStorage)
			else Reflect.deleteProperty(globalThis, 'localStorage')
			if (previousNav) Object.defineProperty(globalThis, 'navigator', previousNav)
			else Reflect.deleteProperty(globalThis, 'navigator')
		}
	})

	test('a bootstrap failure never blocks an RPC', async () => {
		let rpc = 0
		globalThis.fetch = (async (input: RequestInfo | URL) => {
			if (String(input).endsWith('/v1/guest/session')) return respond({}, 503)
			rpc += 1
			return respond({})
		}) as unknown as typeof fetch
		const client = createClient(StatsService, getConnectTransport('https://puzzled.test'))
		await client.getUserStats({}).catch(() => undefined)
		expect(rpc).toBe(1)
	})
})
