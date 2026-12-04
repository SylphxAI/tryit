import { describe, expect, test } from 'bun:test'
import {
	classifyBrowserCausality,
	encodeBrowserReport,
	extractChunk,
	routeTemplate,
	sanitizeTraceId,
} from './browser-report'

describe('routeTemplate', () => {
	test('resolves known static and parameterized routes without locale or query leakage', () => {
		expect(routeTemplate('/')).toBe('/')
		expect(routeTemplate('/ja/')).toBe('/')
		expect(routeTemplate('/ja/games/sudoku?foo=bar#hash')).toBe('/games/[slug]')
		expect(routeTemplate('/en-GB/r/private-share?token=secret')).toBe('/r/[shareId]')
		expect(routeTemplate('/admin/games/nonogram')).toBe('/admin/games/[slug]')
		expect(routeTemplate('/changelog')).toBe('/changelog')
		expect(routeTemplate('/leaderboard')).toBe('/leaderboard')
		expect(routeTemplate('/vs')).toBe('/vs')
		expect(routeTemplate('/vs/nyt-games')).toBe('/vs/[rival]')
		expect(routeTemplate('/use-cases/daily-word-and-logic-puzzles-online')).toBe(
			'/use-cases/daily-word-and-logic-puzzles-online',
		)
		expect(routeTemplate('/use-cases/new-editorial-page')).toBe('/use-cases/[slug]')
	})

	test('unlisted routes never collapse to unknown while templatizing dynamic IDs and PII', () => {
		expect(routeTemplate('/collections/summer')).toBe('/collections/summer')
		expect(routeTemplate('/zh-HK/collections/summer?ref=123')).toBe('/collections/summer')
		expect(routeTemplate('/puzzles/123456')).toBe('/puzzles/[param]')
		expect(routeTemplate('/accounts/0199aa10-7b2c-7d3e-8f00-1234567890ab')).toBe(
			'/accounts/[param]',
		)
		expect(routeTemplate('/invite/ada@example.com')).toBe('/invite/[param]')
		expect(routeTemplate('/a/b/c/d/e/f')).toBe('/a/b/c/d/[...]')
		for (const sample of [
			'/collections/summer',
			'/puzzles/123456',
			'/accounts/0199aa10-7b2c-7d3e-8f00-1234567890ab',
			'/invite/ada@example.com',
		]) {
			expect(routeTemplate(sample)).not.toBe('unknown')
		}
	})
})

describe('browser causality extraction and encoding', () => {
	test('extracts only first-party build chunks and never arbitrary file paths', () => {
		expect(extractChunk('https://tryit.fun/_build/assets/game-board-a1b2c3.js:42:17')).toBe(
			'game-board-a1b2c3.js:42:17',
		)
		expect(
			extractChunk('TypeError: boom\n    at play (https://tryit.fun/assets/entry-9f8e7d.mjs:10:5)'),
		).toBe('entry-9f8e7d.mjs:10:5')
		expect(extractChunk('/private-file')).toBeUndefined()
		expect(extractChunk('https://third-party.test/user/ada@example.com/app.js')).toBeUndefined()
	})

	test('validates 32-hex x-request-id and W3C traceparent trace_id', () => {
		expect(sanitizeTraceId('4bf92f3577b34da6a3ce929d0e0e4736')).toBe(
			'4bf92f3577b34da6a3ce929d0e0e4736',
		)
		expect(sanitizeTraceId('00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01')).toBe(
			'4bf92f3577b34da6a3ce929d0e0e4736',
		)
		expect(sanitizeTraceId('00000000000000000000000000000000')).toBeUndefined()
		expect(sanitizeTraceId('private-id-value')).toBeUndefined()
	})

	test('retains PII-free high-cardinality causality without leaking raw exception text', () => {
		const chunkError = new TypeError(
			'Failed to fetch dynamically imported module: https://tryit.fun/_build/assets/sudoku-a1b2c3.js?email=private@test',
		)
		chunkError.stack =
			'TypeError: Failed to fetch\n    at load (https://tryit.fun/_build/assets/sudoku-a1b2c3.js:12:4)'
		const causality = classifyBrowserCausality(
			{ type: 'UnhandledRejection', selector: 'window' },
			'/games/[slug]',
			{
				error: chunkError,
				statusCode: 503,
				traceId: '4bf92f3577b34da6a3ce929d0e0e4736',
			},
		)
		expect(causality).toEqual({
			error_code: 'ChunkLoadError',
			error_reason: 'chunk_load_failed',
			chunk: 'sudoku-a1b2c3.js:12:4',
			route_template: '/games/[slug]',
			status_code: 503,
			trace_id: '4bf92f3577b34da6a3ce929d0e0e4736',
		})

		const payload = encodeBrowserReport(
			{ type: 'UnhandledRejection', selector: 'window' },
			'/games/[slug]',
			[{ kind: 'navigation', route: '/games/[slug]' }],
			causality,
		)
		expect(payload).toMatchObject({
			type: 'UnhandledRejection',
			message: 'Unhandled promise rejection [ChunkLoadError:chunk_load_failed]',
			path: '/games/[slug]',
			route_template: '/games/[slug]',
			error_code: 'ChunkLoadError',
			error_reason: 'chunk_load_failed',
			chunk: 'sudoku-a1b2c3.js:12:4',
			status_code: 503,
			trace_id: '4bf92f3577b34da6a3ce929d0e0e4736',
			tags: {
				selector: 'window',
				route_template: '/games/[slug]',
				error_code: 'ChunkLoadError',
				error_reason: 'chunk_load_failed',
				chunk: 'sudoku-a1b2c3.js:12:4',
				status_code: '503',
				trace_id: '4bf92f3577b34da6a3ce929d0e0e4736',
			},
		})
		expect(JSON.stringify(payload)).not.toContain('private@test')
	})

	test('free-form user messages never leak into encoded report', () => {
		const causality = classifyBrowserCausality(
			{ type: 'UncaughtError', selector: 'window' },
			'/daily',
			{
				error: new Error('private-user-secret-123'),
				filename: '/private-file',
			},
		)
		expect(causality).toEqual({
			error_code: 'Error',
			error_reason: 'unclassified_exception',
			route_template: '/daily',
		})
		expect(JSON.stringify(causality)).not.toContain('private-')
	})
})
