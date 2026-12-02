import { describe, expect, test } from 'bun:test'
import { legacyPageRedirect, retiredOpenGraphImage } from './legacy-page-redirect'

const origin = 'http://web.example.internal'

describe('legacy public page redirects', () => {
	test.each([
		['/games/threads', '/games/quartet'],
		['/games/word-groups', '/games/quartet'],
		['/games/tango', '/games/duo'],
		['/games/queens', '/games/crowns'],
		['/games/paint', '/games/nonogram'],
		['/games/rungs', '/games/word-ladder'],
		['/games/hunt', '/games/word-search'],
		['/games/path', '/games/number-path'],
		['/games/five', '/games/word-guess'],
		['/games/quad', '/games/quad-words'],
		['/games/match', '/games/pattern-match'],
		['/games/spots', '/games/pip-place'],
		['/games/cage-sudoku', '/games/killer-sudoku'],
		['/games/slides', '/games/block-slide'],
		['/games/mini-grid', '/games/crossword'],
		['/games/cipher', '/games/cryptogram'],
		['/games/frame', '/games/word-box'],
		['/games/hive', '/games/word-hive'],
		['/games/spellbee', '/games/word-hive'],
		['/games/mini', '/games/crossword'],
		['/compare', '/vs'],
		['/cookies', '/privacy#cookies'],
		['/leaderboard', '/stats'],
	])('permanently redirects %s to %s', (path, target) => {
		const response = legacyPageRedirect(new Request(origin + path))
		expect(response?.status).toBe(301)
		expect(response?.headers.get('location')).toBe(target)
	})

	test.each([
		['/en-US', ''],
		['/en-GB', '/en-GB'],
		['/zh-hk', '/zh-HK'],
		['/zh-TW', '/zh-TW'],
		['/zh-CN', '/zh-CN'],
		['/ja', '/ja'],
		['/es', '/es'],
		['/pt-br', '/pt-BR'],
	])('canonicalizes %s and removes trailing slashes for both route families', (prefix, target) => {
		for (const [path, canonical] of [
			['/games/threads/', '/games/quartet'],
			['/compare/', '/vs'],
			['/leaderboard/', '/stats'],
		]) {
			const response = legacyPageRedirect(new Request(origin + prefix + path, { method: 'HEAD' }))
			expect(response?.status).toBe(301)
			expect(response?.headers.get('location')).toBe(target + canonical)
		}
	})

	test('keeps the encoded query without using it, the host, or a cookie to select the destination', () => {
		const query = '?date=2026-09-21&utm_source=a%20b&utm_source=share&next=%2F%2Fexample.invalid'
		const response = legacyPageRedirect(
			new Request(`${origin}/games/hive${query}`, {
				headers: { cookie: 'NEXT_LOCALE=es', 'x-forwarded-host': 'example.invalid' },
			}),
		)
		expect(response?.headers.get('location')).toBe(`/games/word-hive${query}`)
	})

	test.each([
		'/games/quartet',
		'/blogger/post',
		'/apps-other/post',
		'/zh/help',
		'/en/games/mini',
		'/sign-in',
		'/games/constructor',
		'/games/unknown',
		'/games/threadsville',
		'/games/threads/play',
		'/games/%2Fthreads',
		'/vs',
		'/compare/wordle',
		'/de/compare',
		'/de/leaderboard',
		'/leaderboard/archive',
		'/api/games/threads',
		'//example.invalid/compare',
		'/en-US//compare',
	])('leaves %s unchanged', (path) => {
		expect(legacyPageRedirect(new Request(origin + path))).toBeUndefined()
	})

	test('links to the localized cookie disclosure without dropping the query', () => {
		const response = legacyPageRedirect(new Request(`${origin}/ja/cookies?embed=app`))
		expect(response?.headers.get('location')).toBe('/ja/privacy?embed=app#cookies')
	})

	test('leaves writes to their owning endpoints', () => {
		expect(legacyPageRedirect(new Request(`${origin}/compare`, { method: 'POST' }))).toBeUndefined()
	})

	test.each([
		['/blog', '/'],
		['/blog/post/older', '/'],
		['/apps/name-fortune', '/games'],
		['/en/memes/old-meme', '/games'],
		['/en-US/avatars/old-avatar', '/games'],
		['/zh-hk/wallpapers/old-wallpaper', '/zh-HK/games'],
		['/stickers/old-sticker', '/games'],
		['/zh/blog/post', '/zh-TW'],
		['/zh/apps/fortune', '/zh-TW/games'],
	])('redirects retired page %s directly to %s', (path, target) => {
		for (const method of ['GET', 'HEAD']) {
			const response = legacyPageRedirect(
				new Request(`${origin + path}?utm_source=old%20link`, { method }),
			)
			expect(response?.status).toBe(301)
			expect(response?.headers.get('location')).toBe(`${target}?utm_source=old%20link`)
		}
	})

	test.each([
		'/opengraph-image',
		'/en-US/memes/old/opengraph-image/',
		'/apps/name-fortune/opengraph-image',
	])('returns a terminal 404 for %s', (path) => {
		const request = new Request(`${origin + path}?8549f2ec514e79e6`)
		expect(legacyPageRedirect(request)).toBeUndefined()
		const response = retiredOpenGraphImage(request)
		expect(response?.status).toBe(404)
		expect(response?.body).toBeNull()
	})
})
