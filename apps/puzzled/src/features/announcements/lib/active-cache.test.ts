import { describe, expect, test } from 'bun:test'
import { createActiveAnnouncementsCache } from './active-cache'
import type { BannerAnnouncement } from './visible'

const n = (id: string): BannerAnnouncement => ({
	id,
	title: id,
	body: 'b',
	type: 'info',
	dismissible: true,
})
const tick = () => new Promise((r) => setTimeout(r, 0))

function harness(over: Partial<Parameters<typeof createActiveAnnouncementsCache>[0]> = {}) {
	let clock = 0
	let calls = 0
	let impl: () => Promise<BannerAnnouncement[]> = async () => [n('a')]
	const cache = createActiveAnnouncementsCache({
		fetch: () => {
			calls++
			return impl()
		},
		now: () => clock,
		...over,
	})
	return {
		cache,
		calls: () => calls,
		advance: (ms: number) => {
			clock += ms
		},
		set: (f: () => Promise<BannerAnnouncement[]>) => {
			impl = f
		},
	}
}

describe('active announcements cache', () => {
	test('is fresh for 30s with one fetch, however many readers', async () => {
		const h = harness()
		const [a, b] = await Promise.all([h.cache.get(), h.cache.get()])
		expect(a).toEqual({ notices: [n('a')], freshUntil: 30_000 })
		expect(b).toEqual(a)
		expect(h.calls()).toBe(1)
		h.advance(29_000)
		await h.cache.get()
		expect(h.calls()).toBe(1)
	})

	test('once stale it serves the last list at once and refreshes once in the background', async () => {
		const h = harness()
		await h.cache.get()
		let release: () => void = () => {}
		const gate = new Promise<void>((r) => {
			release = r
		})
		h.set(async () => {
			await gate
			return [n('b')]
		})
		h.advance(31_000)
		expect(await h.cache.get()).toEqual({ notices: [n('a')], freshUntil: 30_000 })
		expect((await h.cache.get()).notices).toEqual([n('a')])
		release()
		await tick()
		expect(h.calls()).toBe(2)
		expect((await h.cache.get()).notices).toEqual([n('b')])
	})

	test('a failed refresh keeps serving the last good list, but only while it is young', async () => {
		const h = harness({ coldWaitMs: 20 })
		await h.cache.get()
		h.set(async () => {
			throw new Error('down')
		})
		h.advance(31_000)
		expect((await h.cache.get()).notices).toEqual([n('a')])
		await tick()
		expect((await h.cache.get()).notices).toEqual([n('a')])
		expect(h.calls()).toBe(2)
		h.advance(6_000)
		expect((await h.cache.get()).notices).toEqual([n('a')])
		expect(h.calls()).toBe(3)
		// Past the age limit the old list is no longer served, even during an outage.
		h.advance(5 * 60_000)
		expect((await h.cache.get()).notices).toEqual([])
	})

	test('a stale list past the age limit is not served while the refresh hangs', async () => {
		const h = harness({ coldWaitMs: 20 })
		await h.cache.get()
		h.set(() => new Promise(() => {}))
		h.advance(5 * 60_000 + 1)
		expect((await h.cache.get()).notices).toEqual([])
	})

	test('a cold read that fails or hangs shows nothing, within the cold wait', async () => {
		const failing = harness()
		failing.set(async () => {
			throw new Error('down')
		})
		expect((await failing.cache.get()).notices).toEqual([])
		const hanging = harness({ coldWaitMs: 20 })
		hanging.set(() => new Promise(() => {}))
		const started = Date.now()
		expect((await hanging.cache.get()).notices).toEqual([])
		expect(Date.now() - started).toBeLessThan(500)
	})

	test('invalidate makes the next read fetch again', async () => {
		const h = harness()
		await h.cache.get()
		h.cache.invalidate()
		await h.cache.get()
		await tick()
		expect(h.calls()).toBe(2)
	})

	test('the public read forwards no cookies or user agent', async () => {
		const originalBase = process.env.API_INTERNAL_URL
		const originalFetch = globalThis.fetch
		const seen: Request[] = []
		process.env.API_INTERNAL_URL = 'http://api.test'
		globalThis.fetch = (async (input, init) => {
			seen.push(new Request(input, init))
			return Response.json({ announcements: [n('public-notice')] })
		}) as typeof fetch
		try {
			const { getServerActiveAnnouncements } = await import('./public-announcements')
			expect((await getServerActiveAnnouncements()).notices).toEqual([
				{ ...n('public-notice'), endsAt: '' },
			])
			expect(seen).toHaveLength(1)
			expect(seen[0].url).toBe(
				'http://api.test/puzzled.v1.AnnouncementService/ListActiveAnnouncements',
			)
			expect(seen[0].headers.has('cookie')).toBe(false)
			expect(seen[0].headers.has('user-agent')).toBe(false)
		} finally {
			globalThis.fetch = originalFetch
			if (originalBase === undefined) delete process.env.API_INTERNAL_URL
			else process.env.API_INTERNAL_URL = originalBase
		}
	})
})
